#!/usr/bin/env python3
"""Baut aus den geladenen Faehigkeits-Symbolen EIN Sprite-Bild (nur privat nutzen).
Aufruf: python3 build/swarfarm_skillbilder.py SKILL_ICONS.json BILDER-ORDNER
  SKILL_ICONS.json: {"<com2us_skill_id>": "<dateiname>.png"}; BILDER-ORDNER: schon geladene PNGs
Ergebnis: daten/swarfarm/skillsprite.webp + skillsprite.json (cols, rows, tile, index: Skill-ID -> Nummer)"""
import json, os, sys
from PIL import Image
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ic = json.load(open(sys.argv[1], encoding="utf-8"))
ordner = sys.argv[2]
kompakt = json.load(open(os.path.join(root, "daten", "swarfarm", "kompakt.json"), encoding="utf-8"))
benutzt = set()
for m in kompakt["mon"].values():
    for s in m[6]:
        benutzt.add(str(s))
TILE, COLS = 40, 64
pos, order, index = {}, [], {}
for sid in sorted(benutzt, key=int):
    fn = ic.get(sid)
    if not fn or not os.path.exists(os.path.join(ordner, fn)) or os.path.getsize(os.path.join(ordner, fn)) < 100:
        continue   # fehlende oder leere Bilder (bei SwarFarm selbst nicht vorhanden) überspringen
    if fn not in pos:
        pos[fn] = len(order); order.append(fn)
    index[sid] = pos[fn]
rows = (len(order) + COLS - 1) // COLS
sheet = Image.new("RGBA", (COLS * TILE, rows * TILE), (0, 0, 0, 0))
for i, fn in enumerate(order):
    im = Image.open(os.path.join(ordner, fn)).convert("RGBA").resize((TILE, TILE), Image.LANCZOS)
    sheet.paste(im, ((i % COLS) * TILE, (i // COLS) * TILE))
sheet.save(os.path.join(root, "daten", "swarfarm", "skillsprite.webp"), "WEBP", quality=78, method=6)
json.dump({"cols": COLS, "rows": rows, "tile": TILE, "index": index}, open(os.path.join(root, "daten", "swarfarm", "skillsprite.json"), "w"), separators=(",", ":"))
print(len(order), "Bilder,", len(index), "Faehigkeiten,", COLS, "x", rows)
