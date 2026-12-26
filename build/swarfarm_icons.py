#!/usr/bin/env python3
"""Laedt die kleinen Symbole (Elemente, Buffs/Debuffs) von SWARFARM und macht daraus daten/swarfarm/icons.json (Data-URIs).
Aufruf: python3 build/swarfarm_icons.py PFAD/swarfarm_daten_v2.json CACHE-ORDNER
Nur privat nutzen (Spielgrafiken von Com2uS)."""
import base64, io, json, os, sys, time, urllib.request, urllib.error
from PIL import Image
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
d = json.load(open(sys.argv[1], encoding="utf-8"))
cache = sys.argv[2]; os.makedirs(cache, exist_ok=True)
BASE = "https://swarfarm.com/static/herders/images/"
HEAD = {"User-Agent": "SW-Run-Planer/1 (privates Hobbyprojekt, nicht kommerziell)"}
SIZE = 32

def hole(rel):
    p = os.path.join(cache, rel.replace("/", "__"))
    if os.path.exists(p) and os.path.getsize(p) > 0:
        return p
    for versuch in range(1, 4):
        try:
            with urllib.request.urlopen(urllib.request.Request(BASE + rel, headers=HEAD), timeout=60) as r:
                open(p, "wb").write(r.read())
            time.sleep(0.35)
            return p
        except urllib.error.HTTPError as e:
            if e.code == 404:
                return None
            time.sleep(8 * versuch)
        except Exception:
            time.sleep(8 * versuch)
    return None

def uri(path):
    im = Image.open(path).convert("RGBA")
    im.thumbnail((SIZE, SIZE), Image.LANCZOS)
    buf = io.BytesIO(); im.save(buf, "WEBP", quality=85, method=6)
    return "data:image/webp;base64," + base64.b64encode(buf.getvalue()).decode()

out = {"el": {}, "eff": {}}
for el in ["fire", "water", "wind", "light", "dark"]:
    p = hole("elements/" + el + ".png")
    if p: out["el"][el.capitalize()] = uri(p)
for e in d.get("skill_effects", []):
    fn = e.get("icon_filename")
    if not fn: continue
    p = hole("buffs/" + fn)
    if p: out["eff"][str(e["id"])] = uri(p)
op = os.path.join(root, "daten", "swarfarm", "icons.json")
json.dump(out, open(op, "w"), separators=(",", ":"))
print("Symbole:", len(out["el"]), "Elemente,", len(out["eff"]), "Effekte,", os.path.getsize(op) // 1024, "KB")
