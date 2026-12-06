"""pci.ids'ten crates/moniq-core/data/pci-gpu.ids alt kümesini üretir.

Kullanım: python tools/gen-pci-gpu.py <pci.ids yolu>
pci.ids: https://pci-ids.ucw.cz/ (GPL-2.0-or-later veya BSD-3-Clause).
"""
import sys
from pathlib import Path

VENDORS = ("10de", "1002", "8086")
lines = Path(sys.argv[1]).read_text(encoding="utf-8").split("\n")
hdr = [l.replace("#\t", "# ") for l in lines[:40] if l.startswith("#") and ("Version" in l or "Date" in l)]
out, ven = [], None
for l in lines:
    if l.startswith("#") or not l.strip():
        continue
    if not l.startswith("\t"):
        if l.startswith("C "):
            break
        ven = l[:4]
        continue
    if ven in VENDORS and not l.startswith("\t\t"):
        name = l[7:]
        if " [" in name and name.endswith("]"):
            out.append(f"{ven} {l[1:5]} {name}")
dst = Path(__file__).resolve().parent.parent / "crates/moniq-core/data/pci-gpu.ids"
head = [
    "# The PCI ID Repository (https://pci-ids.ucw.cz/) alt kümesi: NVIDIA (10de), AMD (1002), Intel (8086)",
    '# aygıtlarından "kod adı [model]" biçimindeki girdiler. Biçim: satıcı aygıt kod-adı [model].',
    "# Kaynak dosya GNU GPL (sürüm 2 ya da üstü) veya 3 maddeli BSD lisansıyla dağıtılabilir; burada GPL altında kullanılır.",
    "# Yeniden üretmek için: tools/gen-pci-gpu.py <pci.ids>",
]
dst.write_text("\n".join(head + hdr + out) + "\n", encoding="utf-8", newline="\n")
print(f"{len(out)} girdi -> {dst}")
