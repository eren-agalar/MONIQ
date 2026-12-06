# Marka varlıkları (MONIQ)

Kaynak: kullanıcının verdiği logo (2000×2000, siyah zemin, yeşil "M" + "MONIQ" yazısı). Marka yeşili `#9de511`.

| Dosya | Ne | Nerede |
|---|---|---|
| `moniq-logo.png` | Tam logo, 1024×1024 | Hakkında penceresi |
| `moniq-mark.png` | Yalnızca "M" işareti, saydam zemin, 1024×1024 | Uygulama simgelerinin kaynağı |
| `moniq-mark-64.png` | İşaretin küçüğü | Üst çubuk |

Logo değişirse (ffmpeg ile, kaynak dosya `logo.webp` varsayımıyla):

```powershell
ffmpeg -i logo.webp -vf scale=1024:1024 moniq-logo.png
ffmpeg -i logo.webp -vf "crop=1087:808:457:388,pad=1087:1087:0:139:black,colorkey=0x000000:0.18:0.08,scale=1024:1024,format=rgba" moniq-mark.png
ffmpeg -i moniq-mark.png -vf scale=64:64 moniq-mark-64.png
cd .. ; cargo tauri icon brand/moniq-mark.png   # src-tauri/icons; android/ios klasörleri silinir
```
Kırpma değerleri bu logonun yerleşimine göredir; yeni logoda yeniden ölçülmeli.
