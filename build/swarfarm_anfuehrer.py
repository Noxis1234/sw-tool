#!/usr/bin/env python3
"""Lädt die Anführer-Bilder von SWARFARM und macht daraus daten/swarfarm/anfuehrer.json ("Attribut|Bereich oder Element" -> Data-URI). Braucht Pillow."""
import base64, io, json, os, urllib.request
from PIL import Image
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
d = json.load(open(os.path.join(root, "daten", "swarfarm", "kompakt.json"), encoding="utf-8"))
keys = sorted({(l[0], l[3] if l[2] == "Element" else l[2]) for l in (d["lead"].get(str(m[5])) for m in d["mon"].values() if m[5]) if l})
out = {}
for a, x in keys:
    n = "leader_skill_" + a.replace(" ", "_") + ("" if x == "General" else "_" + x) + ".png"
    try:
        rq = urllib.request.Request("https://swarfarm.com/static/herders/images/skills/leader/" + n, headers={"User-Agent": "Mozilla/5.0"})
        im = Image.open(io.BytesIO(urllib.request.urlopen(rq, timeout=30).read())).convert("RGBA").resize((80, 80), Image.LANCZOS)
    except Exception as e:
        print("fehlt:", n, e); continue
    b = io.BytesIO(); im.save(b, "WEBP", quality=82, method=6)
    out[a + "|" + x] = "data:image/webp;base64," + base64.b64encode(b.getvalue()).decode()
p = os.path.join(root, "daten", "swarfarm", "anfuehrer.json")
json.dump(out, open(p, "w", encoding="utf-8"), separators=(",", ":"))
print(len(out), "von", len(keys), "Bildern,", os.path.getsize(p) // 1024, "KB")
