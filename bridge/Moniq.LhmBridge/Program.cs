// MONIQ LHM köprüsü.
//
// Protokol: stdin'den satır komutları, stdout'a satır başına bir JSON nesnesi.
//   başlangıç   → {"type":"hello","admin":bool,"lhm":"<sürüm>"}
//   list        → {"type":"list","sensors":[{id,hw,hwType,hwName,type,name,index,value}]}
//   sub <json>  → abone olunacak sensör kimlikleri (JSON dizi); {"type":"ok","count":n}
//   poll        → yalnızca abone sensörlerin donanımını günceller; {"type":"values","values":{id:değer|null}}
//   quit        → çıkış
// Hata: {"type":"error","message":"..."}
//
// Bu süreç yalnızca okuma yapar. Hangi donanım sınıflarının açılacağı argümanla seçilir
// (ör. "--cpu"); MONIQ'in kendi sağlayıcılarının okuduğu sınıflar burada açılmaz.

using System.Security.Principal;
using System.Text.Json;
using LibreHardwareMonitor.Hardware;

var argset = new HashSet<string>(args, StringComparer.OrdinalIgnoreCase);
var computer = new Computer
{
    IsCpuEnabled = argset.Contains("--cpu"),
    IsMotherboardEnabled = argset.Contains("--motherboard"),
    IsGpuEnabled = argset.Contains("--gpu"),
};
// Bellek grubu SMBus'ta SPD taraması yapar ve açılışın en yavaş kısmıdır (~1,2 sn): ayrı Computer ile
// diğer gruplarla paralel açılır.
var memory = new Computer { IsMemoryEnabled = argset.Contains("--memory") || argset.Contains("--spd") };
Computer[] computers = [computer, memory];

var stdout = Console.OpenStandardOutput();
var jsonOpts = new JsonSerializerOptions { PropertyNamingPolicy = JsonNamingPolicy.CamelCase };

void Send(object o)
{
    var bytes = JsonSerializer.SerializeToUtf8Bytes(o, jsonOpts);
    stdout.Write(bytes);
    stdout.WriteByte((byte)'\n');
    stdout.Flush();
}

bool admin;
using (var id = WindowsIdentity.GetCurrent())
{
    admin = new WindowsPrincipal(id).IsInRole(WindowsBuiltInRole.Administrator);
}

try
{
    Task.WaitAll(computers.Select(c => Task.Run(c.Open)).ToArray());
}
catch (Exception e)
{
    var inner = e is AggregateException a ? a.InnerException ?? e : e;
    Send(new { type = "error", message = $"LHM açılamadı: {inner.Message}" });
    return 2;
}

var lhmVersion = typeof(Computer).Assembly.GetName().Version?.ToString() ?? "?";
Send(new { type = "hello", admin, lhm = lhmVersion });

// --spd: LHM'nin bellek grubunun bulduğu SMBus'lardaki SPD EEPROM'larının ham içeriği bir kez yazılır
// ve süreç çıkar (systemInfo için; çözümleme MONIQ tarafında JEDEC tablolarına göre yapılır).
if (argset.Contains("--spd"))
{
    var modules = new List<object>();
    string? error = null;
    try
    {
        var buses = RAMSPDToolkit.I2CSMBus.SMBusManager.RegisteredSMBuses;
        if (buses.Count == 0) error = admin ? "SMBus denetleyicisi bulunamadı ya da erişilemedi" : "yönetici yetkisi yok: SMBus'a erişilemiyor";
        for (var b = 0; b < buses.Count; b++)
        {
            for (byte addr = 0x50; addr <= 0x57; addr++)
            {
                var acc = new RAMSPDToolkit.SPD.SPDDetector(buses[b], addr, 0).Accessor;
                if (acc == null) continue;
                // DDR5 SPD 1024, DDR4 512 bayttır; erişimci sayfa geçişini kendisi yapar.
                var size = acc is RAMSPDToolkit.SPD.DDR5AccessorBase ? 1024 : 512;
                var bytes = new byte[size];
                for (var i = 0; i < size; i++) bytes[i] = acc.At((ushort)i);
                modules.Add(new
                {
                    bus = b,
                    address = addr,
                    index = acc.Index,
                    moduleManufacturer = acc.GetModuleManufacturerString(),
                    dramManufacturer = acc.GetDRAMManufacturerString(),
                    hex = Convert.ToHexString(bytes),
                });
            }
        }
    }
    catch (Exception e)
    {
        error = $"SPD okunamadı: {e.Message}";
    }
    Send(new { type = "spd", modules, error });
    foreach (var c in computers) c.Close();
    return 0;
}

IEnumerable<IHardware> AllHardware()
{
    foreach (var h in computers.SelectMany(c => c.Hardware))
    {
        yield return h;
        foreach (var s in h.SubHardware) yield return s;
    }
}

var sensorsById = new Dictionary<string, (ISensor sensor, IHardware hw)>();
void Refresh()
{
    sensorsById.Clear();
    foreach (var h in AllHardware())
    {
        h.Update();
        foreach (var s in h.Sensors) sensorsById[s.Identifier.ToString()] = (s, h);
    }
}

// NaN/sonsuz değerler ölçüm değildir ve JSON'da yazılamaz: null olarak gönderilir.
static float? Clean(float? v) => v is float f && float.IsFinite(f) ? f : null;

var subscribed = new List<string>();
string? line;
while ((line = Console.ReadLine()) != null)
{
    try
    {
        var cmd = line.Trim();
        if (cmd == "quit") break;
        if (cmd == "list")
        {
            Refresh();
            Send(new
            {
                type = "list",
                sensors = sensorsById.Values.Select(x => new
                {
                    id = x.sensor.Identifier.ToString(),
                    hw = x.hw.Identifier.ToString(),
                    hwType = x.hw.HardwareType.ToString(),
                    hwName = x.hw.Name,
                    type = x.sensor.SensorType.ToString(),
                    name = x.sensor.Name,
                    index = x.sensor.Index,
                    value = Clean(x.sensor.Value),
                }),
            });
        }
        else if (cmd.StartsWith("sub "))
        {
            subscribed = JsonSerializer.Deserialize<List<string>>(cmd[4..]) ?? new();
            if (sensorsById.Count == 0) Refresh();
            Send(new { type = "ok", count = subscribed.Count });
        }
        else if (cmd == "poll")
        {
            // Yalnızca abone sensörlerin bulunduğu donanım güncellenir.
            var hws = subscribed.Where(sensorsById.ContainsKey).Select(i => sensorsById[i].hw).Distinct();
            foreach (var h in hws) h.Update();
            var values = new Dictionary<string, float?>();
            foreach (var i in subscribed)
                values[i] = sensorsById.TryGetValue(i, out var x) ? Clean(x.sensor.Value) : null;
            Send(new { type = "values", values });
        }
        else
        {
            Send(new { type = "error", message = $"bilinmeyen komut: {cmd}" });
        }
    }
    catch (Exception e)
    {
        Send(new { type = "error", message = e.Message });
    }
}

foreach (var c in computers) c.Close();
return 0;
