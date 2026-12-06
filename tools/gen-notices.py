"""THIRD-PARTY-NOTICES.txt üretir: kurucuyla dağıtılan ikililere giren üçüncü taraf bileşenler.

Kapsam (yalnızca dağıtılanlar):
  - Rust: `moniq` (arayüz) ve `moniq-service` paketlerinin normal (dev/build olmayan) bağımlılıkları,
    Windows x64 hedefi için `cargo metadata` çözümlemesinden.
  - npm: app/package.json `dependencies` ve geçişli bağımlılıkları (paketlenmiş arayüz koduna girenler).
  - NuGet: LHM köprüsünün win-x64 yayın çıktısına dosya bırakan paketleri (obj/project.assets.json).
Lisans metinleri paketlerin kendi dosyalarından alınır; dosya bulunamazsa bu açıkça yazılır, metin uydurulmaz.

Kullanım: python tools/gen-notices.py   (depo kökünden; çıktı THIRD-PARTY-NOTICES.txt)
"""

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "THIRD-PARTY-NOTICES.txt"
TARGET = "x86_64-pc-windows-msvc"
SHIPPED_CRATES = ("moniq", "moniq-service")
LICENSE_FILE = re.compile(r"^(licen[cs]e|copying|notice|unlicense|third-party-notices)([-._].*)?$", re.I)
# Yalnızca SPDX ifadesi taşıyan paketler için standart metinler; yereldeki gerçek lisans dosyalarından alınır.
STANDARD = {
    "MPL-2.0": lambda t: t.startswith("Mozilla Public License Version 2.0"),
    "Apache-2.0": lambda t: t.startswith("Apache License") and "Version 2.0, January 2004" in t[:200],
    "MIT": lambda t: (t.startswith("MIT License") or t.startswith("Copyright")) and "Permission is hereby granted, free of charge" in t,
}
RULE = "=" * 78


def license_files(directory: Path) -> list[Path]:
    if not directory.is_dir():
        return []
    return sorted(p for p in directory.iterdir() if p.is_file() and LICENSE_FILE.match(p.name))


def read_text(path: Path) -> str:
    return path.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip()


def rust_packages() -> list[dict]:
    meta = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", TARGET],
            cwd=ROOT,
        )
    )
    members = set(meta["workspace_members"])
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    roots = [pid for pid in members if packages[pid]["name"] in SHIPPED_CRATES]
    if len(roots) != len(SHIPPED_CRATES):
        sys.exit("dağıtılan crate'ler çalışma alanında bulunamadı")
    seen, stack = set(), list(roots)
    while stack:
        pid = stack.pop()
        if pid in seen:
            continue
        seen.add(pid)
        for dep in nodes[pid]["deps"]:
            if any(k["kind"] is None for k in dep["dep_kinds"]):
                stack.append(dep["pkg"])
    out = []
    for pid in seen - members:
        p = packages[pid]
        out.append(
            {
                "name": p["name"],
                "version": p["version"],
                "license": p.get("license") or "(belirtilmemiş)",
                "source": p.get("repository") or f"https://crates.io/crates/{p['name']}",
                "files": license_files(Path(p["manifest_path"]).parent),
                "license_file": p.get("license_file"),
                "dir": Path(p["manifest_path"]).parent,
            }
        )
    for p in out:
        # `license-file` alanı başka bir yolu gösterebilir.
        if p["license_file"]:
            extra = (p["dir"] / p["license_file"]).resolve()
            if extra.is_file() and extra not in p["files"]:
                p["files"].append(extra)
    return out


def npm_packages() -> list[dict]:
    app = ROOT / "app"
    modules = app / "node_modules"
    pending = list(json.loads((app / "package.json").read_text(encoding="utf-8"))["dependencies"])
    seen, out = set(), []
    while pending:
        name = pending.pop()
        if name in seen:
            continue
        seen.add(name)
        directory = modules / name
        manifest = directory / "package.json"
        if not manifest.is_file():
            sys.exit(f"npm paketi kurulu değil: {name} (önce app içinde npm ci)")
        pkg = json.loads(manifest.read_text(encoding="utf-8"))
        pending.extend(pkg.get("dependencies", {}))
        repo = pkg.get("repository")
        repo = repo.get("url") if isinstance(repo, dict) else repo
        out.append(
            {
                "name": name,
                "version": pkg.get("version", "?"),
                "license": pkg.get("license") or "(belirtilmemiş)",
                "source": repo or pkg.get("homepage") or f"https://www.npmjs.com/package/{name}",
                "files": license_files(directory),
            }
        )
    return out


def nuget_packages() -> list[dict]:
    assets = json.loads((ROOT / "bridge/Moniq.LhmBridge/obj/project.assets.json").read_text(encoding="utf-8"))
    folder = Path(next(iter(assets["packageFolders"])))
    target = next(v for k, v in assets["targets"].items() if k.endswith("/win-x64"))
    out = []
    for key, lib in target.items():
        if lib.get("type") != "package":
            continue
        shipped = [
            f
            for section in ("runtime", "native", "runtimeTargets")
            for f, info in lib.get(section, {}).items()
            if not f.endswith("_._") and (section != "runtimeTargets" or info.get("rid") in ("win", "win-x64"))
        ]
        if not shipped:
            continue  # yayına dosya bırakmayan paket (ör. başka platformların yerel kitaplıkları)
        name, version = key.split("/")
        directory = folder / name.lower() / version.lower()
        nuspec = next(directory.glob("*.nuspec"), None)
        spec = read_text(nuspec) if nuspec else ""
        license_expr = re.search(r"<license[^>]*>([^<]+)</license>", spec)
        license_url = re.search(r"<licenseUrl>([^<]+)</licenseUrl>", spec)
        copyright_ = re.search(r"<copyright>([^<]+)</copyright>", spec)
        repo = re.search(r'<repository[^>]*url="([^"]+)"', spec) or re.search(r"<projectUrl>([^<]+)</projectUrl>", spec)
        lic = license_expr.group(1).strip() if license_expr else (f"bkz. {license_url.group(1)}" if license_url else "(belirtilmemiş)")
        files = license_files(directory)
        file_ref = re.search(r'<license type="file">([^<]+)</license>', spec)
        if file_ref and (directory / file_ref.group(1)).is_file():
            files = [directory / file_ref.group(1)]
            lic = "(lisans dosyası, aşağıda)"
        out.append(
            {
                "name": name,
                "version": version,
                "license": lic,
                "source": repo.group(1) if repo else f"https://www.nuget.org/packages/{name}",
                "files": files,
                "copyright": copyright_.group(1).strip() if copyright_ else None,
            }
        )
    return out


MPL_NOTE = (
    "Bu bileşen MPL-2.0 kapsamındadır ve değiştirilmeden, ikili (DLL) olarak dağıtılır.\n"
    "Kaynak kodu yukarıdaki kaynak adresinden ve https://www.nuget.org/packages/{name}/{version} üzerinden edinilebilir."
)


def standard_texts(packages: list[dict]) -> dict[str, tuple[str, str]]:
    """SPDX adı -> (metin, alındığı dosya). MIT'de telif satırları çıkarılır; paketin kendi telifi ayrıca yazılır."""
    found: dict[str, tuple[str, str]] = {}
    for p in sorted(packages, key=lambda p: (p["name"].lower(), p["version"])):
        for f in p["files"]:
            text = read_text(f)
            for spdx, match in STANDARD.items():
                if spdx not in found and match(text):
                    if spdx == "MIT":
                        text = "\n".join(l for l in text.splitlines() if not l.startswith("Copyright")).strip()
                    found[spdx] = (text, f"{p['name']} {p['version']} / {f.name}")
    return found


def spdx_ids(expr: str) -> set[str]:
    return set(re.findall(r"[A-Za-z0-9.+-]+", expr)) - {"AND", "OR", "WITH"}


def section(title: str, packages: list[dict], printed: dict[str, str], standard: dict) -> list[str]:
    lines = [RULE, title, RULE, ""]
    for p in sorted(packages, key=lambda p: (p["name"].lower(), p["version"])):
        label = f"{p['name']} {p['version']}"
        lines += [label, f"  Lisans: {p['license']}", f"  Kaynak: {p['source']}"]
        if p.get("copyright"):
            lines.append(f"  Telif: {p['copyright']}")
        if "MPL" in p["license"]:
            lines += ["  " + l for l in MPL_NOTE.format(**p).splitlines()]
        lines.append("")
        if not p["files"]:
            refs = sorted(spdx_ids(p["license"]) & standard.keys())
            sibling = next(
                (q for q in packages if q is not p and q["files"] and q["source"] == p["source"] and q["license"] == p["license"]), None
            )
            if sibling:
                lines += [f"  (Pakette lisans dosyası yok; aynı depodan {sibling['name']} {sibling['version']} paketinin lisans metnine bakınız.)", ""]
            elif refs:
                lines += [f"  (Pakette lisans dosyası yok; metin için bkz. EK: {', '.join(refs)}.)", ""]
            else:
                lines += ["  (Pakette lisans dosyası yok ve standart metin eklenmedi; lisans ifadesi yukarıdaki gibidir.)", ""]
        for f in p["files"]:
            text = read_text(f)
            if text in printed:
                lines += [f"--- {f.name}: {printed[text]} ile aynı metin (yukarıda) ---", ""]
            else:
                printed[text] = label
                lines += [f"--- {f.name} ---", text, ""]
        lines += ["-" * 78, ""]
    return lines


def main() -> None:
    rust, npm, nuget = rust_packages(), npm_packages(), nuget_packages()
    header = [
        "MONIQ - ÜÇÜNCÜ TARAF BİLEŞEN BİLDİRİMLERİ / THIRD-PARTY NOTICES",
        "",
        "MONIQ, GNU Genel Kamu Lisansı sürüm 3 ya da daha sonraki bir sürüm (GPL-3.0-or-later) ile dağıtılır;",
        "lisans metni LICENSE.txt dosyasındadır.",
        "",
        "MONIQ aşağıdaki açık kaynak bileşenleri içerir. Her bileşen kendi lisansıyla dağıtılır;",
        "lisans metinleri bileşenlerin kendi paketlerinden alınmıştır.",
        "",
        "Ayrıca kurulan ancak MONIQ ile dağıtılmayan bileşenler:",
        "  - .NET 8 çalışma zamanı (Microsoft, MIT): kullanıcı ayrıca kurar.",
        "  - PawnIO sürücüsü (namazso/PawnIO): kullanıcı ayrıca kurar; MONIQ kurucusu içermez.",
        "  - Microsoft Edge WebView2 çalışma zamanı: Windows bileşeni / Microsoft kurulumu.",
        "",
        "Gömülü veri ve arayüz tanımları:",
        "  - The PCI ID Repository (https://pci-ids.ucw.cz/): GPU kod adları için alt küme",
        "    (crates/moniq-core/data/pci-gpu.ids). GPL-2.0-or-later veya BSD-3-Clause; MONIQ GPL altında kullanır.",
        "  - AMD Display Library (ADL) SDK yapı tanımları (GPUOpen display-library, Copyright (c) 2016 - 2022",
        "    Advanced Micro Devices, Inc., MIT lisansı). atiadlxx.dll AMD sürücüsüyle gelir, MONIQ ile dağıtılmaz.",
        "  - NVIDIA NVML (nvml.dll) NVIDIA sürücüsüyle gelir, MONIQ ile dağıtılmaz.",
        "",
        f"Rust crate: {len(rust)}  npm paketi: {len(npm)}  NuGet paketi: {len(nuget)}",
        "",
    ]
    standard = standard_texts(rust + npm + nuget)
    if len(standard) != len(STANDARD):
        sys.exit(f"standart lisans metni yerel paketlerde bulunamadı: {sorted(STANDARD.keys() - standard.keys())}")
    printed: dict[str, str] = {}
    body = (
        section("NuGet paketleri (LHM köprüsü, lhm-bridge\\)", nuget, printed, standard)
        + section("npm paketleri (arayüz)", npm, printed, standard)
        + section("Rust crate'leri (moniq.exe, moniq-service.exe)", rust, printed, standard)
        + [RULE, "EK: Standart lisans metinleri (lisans dosyası içermeyen paketler için)", RULE, ""]
    )
    for spdx, (text, origin) in standard.items():
        body += [f"--- {spdx} (metin kaynağı: {origin}) ---", text, ""]
    OUT.write_text("\n".join(header + body) + "\n", encoding="utf-8-sig", newline="\r\n")
    missing = [p["name"] for p in rust + npm + nuget if not p["files"]]
    print(f"{OUT.name}: {OUT.stat().st_size // 1024} KB, rust {len(rust)}, npm {len(npm)}, nuget {len(nuget)}")
    if missing:
        print(f"lisans dosyası olmayan ({len(missing)}): {', '.join(sorted(set(missing)))}")


if __name__ == "__main__":
    main()
