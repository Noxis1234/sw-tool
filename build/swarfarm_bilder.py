#!/usr/bin/env python3
"""Laedt die Monster-Symbole von SWARFARM (einzeln, mit Pause) und baut daraus EIN Sprite-Bild.
Aufruf: python3 build/swarfarm_bilder.py PFAD/swarfarm_daten_v2.json CACHE-ORDNER [MINDEST_STERNE [alle]]
Ergebnis: daten/swarfarm/sprite.webp + daten/swarfarm/sprite.json (cols, rows, tile, index: com2us_id -> Nummer)
Nur privat nutzen. Schon geladene Bilder im Cache-Ordner werden nicht erneut geholt."""
import json, os, sys, time, urllib.request, urllib.error
from PIL import Image
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
data = json.load(open(sys.argv[1], encoding="utf-8"))
cache = sys.argv[2]; os.makedirs(cache, exist_ok=True)
min_stars = int(sys.argv[3]) if len(sys.argv) > 3 else 3
alle = len(sys.argv) > 4 and sys.argv[4] == "alle"   # 4. Argument "alle": auch nicht erweckte Formen und Gegner
BASE = "https://swarfarm.com/static/herders/images/monsters/"
HEAD = {"User-Agent": "SW-Run-Planer/1 (privates Hobbyprojekt, nicht kommerziell)"}
TILE, COLS = 56, 40
PAUSE = 0.35

mons = [m for m in data["monsters"] if m.get("image_filename") and (alle or (m["awaken_level"] >= 1 and m["natural_stars"] >= min_stars))]
mons.sort(key=lambda m: (-m["natural_stars"], m["name"], m["com2us_id"]))
files = []
seen = set()
for m in mons:
    if m["image_filename"] not in seen:
        seen.add(m["image_filename"]); files.append(m["image_filename"])
print(len(mons), "Monster,", len(files), "verschiedene Bilder", flush=True)

def hole(fn):
    p = os.path.join(cache, fn)
    if os.path.exists(p) and os.path.getsize(p) > 0:
        return p
    for versuch in range(1, 5):
        try:
            with urllib.request.urlopen(urllib.request.Request(BASE + fn, headers=HEAD), timeout=60) as r:
                open(p, "wb").write(r.read())
            time.sleep(PAUSE)
            return p
        except urllib.error.HTTPError as e:
            if e.code == 404:
                return None
            time.sleep(10 * versuch)
        except Exception:
            time.sleep(10 * versuch)
    return None

n = 0
for fn in files:
    hole(fn); n += 1
    if n % 100 == 0:
        print(n, "von", len(files), flush=True)

index, order = {}, []
pos = {}
for m in mons:
    fn = m["image_filename"]
    p = os.path.join(cache, fn)
    if not (os.path.exists(p) and os.path.getsize(p) > 0):
        continue
    if fn not in pos:
        pos[fn] = len(order); order.append(fn)
    index[str(m["com2us_id"])] = pos[fn]
rows = (len(order) + COLS - 1) // COLS
sheet = Image.new("RGB", (COLS * TILE, rows * TILE), (15, 18, 24))
for i, fn in enumerate(order):
    im = Image.open(os.path.join(cache, fn)).convert("RGB").resize((TILE, TILE), Image.LANCZOS)
    sheet.paste(im, ((i % COLS) * TILE, (i // COLS) * TILE))
out = os.path.join(root, "daten", "swarfarm")
sheet.save(os.path.join(out, "sprite.webp"), "WEBP", quality=78, method=6)
json.dump({"cols": COLS, "rows": rows, "tile": TILE, "index": index}, open(os.path.join(out, "sprite.json"), "w"), separators=(",", ":"))
print("Sprite:", len(order), "Bilder,", len(index), "Monster,", os.path.getsize(os.path.join(out, "sprite.webp")) // 1024, "KB")
