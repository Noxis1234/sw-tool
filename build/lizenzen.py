#!/usr/bin/env python3
"""Schreibt THIRD-PARTY-LICENSES.md: alle Rust-Bibliotheken des Suchkerns (Linux und Windows) mit ihren Lizenztexten.
Aufruf im Repo-Ordner: python3 build/lizenzen.py   (nach jeder Änderung an rust/swopt/Cargo.lock)"""
import glob, json, os, subprocess
R = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
pk = {}
for ziel in ("x86_64-unknown-linux-gnu", "x86_64-pc-windows-gnu"):
    d = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--features", "gpu", "--filter-platform", ziel, "--locked"], cwd=os.path.join(R, "rust", "swopt")))
    for p in d["packages"]:
        if p["source"]: pk[(p["name"], p["version"])] = p
texte, ohne = {}, []
for k, p in sorted(pk.items()):
    o = os.path.dirname(p["manifest_path"]); da = False
    for f in sorted(glob.glob(o + "/*")):
        n = os.path.basename(f).upper()
        if os.path.isfile(f) and n.startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE", "COPYRIGHT")):
            t = "\n".join(z.rstrip() for z in open(f, encoding="utf-8", errors="replace").read().strip().splitlines())
            texte.setdefault(t, []).append("%s %s" % k); da = True
    if not da: ohne.append("%s %s" % k)
z = ["# Third-party licenses", "",
     "Libraries in the search core (`swopt-helper`). Generated with `build/lizenzen.py`.", "",
     "| Library | Version | License | Source |", "|---|---|---|---|"]
z += ["| %s | %s | %s | %s |" % (k[0], k[1], p["license"] or "?", p["repository"] or "") for k, p in sorted(pk.items())]
if ohne: z += ["", "No license file in the package (see table): " + ", ".join(ohne)]
for t, n in texte.items(): z += ["", "---", "", "**" + ", ".join(n) + "**", "", "~~~text", t, "~~~"]
open(os.path.join(R, "THIRD-PARTY-LICENSES.md"), "w", encoding="utf-8").write("\n".join(z) + "\n")
print(len(pk), "Bibliotheken,", len(texte), "Texte, ohne Datei:", ohne, "| ohne Angabe:", [k for k, p in pk.items() if not p["license"]])
