#!/usr/bin/env python3
"""Macht aus der grossen SWARFARM-Datei (swarfarm_download_v2.py) eine kleine Datei fuer die App.
Aufruf: python3 build/swarfarm_kompakt.py PFAD/swarfarm_daten_v2.json   -> daten/swarfarm/kompakt.json
Schluessel = com2us_id (passt zu unit_master_id bzw. Skill-ID der Spiel-Exportdatei)."""
import json, os, sys
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
d = json.load(open(sys.argv[1], encoding="utf-8"))
skills_by_id = {s["id"]: s for s in d["skills"]}

def mult_of(raw):
    """Multiplikator nur, wenn die Formel NUR aus ANG*Zahl (ggf. +/- Zahl in %) besteht, sonst None."""
    try:
        r = json.loads(raw or "[]")
    except ValueError:
        return None
    if len(r) == 1 and isinstance(r[0], list) and r[0][:2] == ["ATK", "*"] and len(r[0]) == 3:
        return r[0][2]
    return None

sprite_p = os.path.join(root, "daten", "swarfarm", "sprite.json")
sprite = json.load(open(sprite_p)) if os.path.exists(sprite_p) else {"index": {}}
skl = {}
for s in d["skills"]:
    skl[str(s["com2us_id"])] = [s["name"], s["slot"], s["cooltime"], s["hits"], mult_of(s["multiplier_formula_raw"]),
                                s["multiplier_formula"] or "", 1 if s["passive"] else 0, 1 if s["aoe"] else 0,
                                s.get("description") or "", s.get("level_progress_description") or [],
                                [[e["effect"]["id"], 1 if e.get("self_effect") else 0, e.get("chance") or 0, 1 if e.get("on_crit") else 0] for e in (s.get("effects") or []) if e.get("effect")], s.get("max_level"), s.get("scales_with") or [], 1 if "FIXED" in (s.get("multiplier_formula_raw") or "") else 0]
dbid = {m["id"]: m["com2us_id"] for m in d["monsters"]}
mon = {}
for m in d["monsters"]:
    lead = m["leader_skill"]["id"] if m.get("leader_skill") else None
    sk = [skills_by_id[i]["com2us_id"] for i in m["skills"] if i in skills_by_id]
    mon[str(m["com2us_id"])] = [m["name"], m["element"], m["archetype"], m["natural_stars"], m["awaken_level"], lead, sk,
                               sprite["index"].get(str(m["com2us_id"])), 1 if m.get("obtainable") else 0, 1 if m.get("can_awaken") else 0,
                               [m.get("max_lvl_hp"), m.get("max_lvl_attack"), m.get("max_lvl_defense"), m.get("speed"), m.get("crit_rate"), m.get("crit_damage"), m.get("resistance"), m.get("accuracy")],
                               dbid.get(m.get("awakens_to")), dbid.get(m.get("awakens_from")), m.get("family_id"),
                               [x["id"] for x in (m.get("source") or [])]]
lead = {str(l["id"]): [l["attribute"], l["amount"], l["area"], l["element"]] for l in d["leader_skills"]}
eff = {str(e["id"]): [e["name"], e["type"], 1 if e["is_buff"] else 0] for e in d["skill_effects"]}
src = {str(x["id"]): [x["name"], 1 if x["farmable_source"] else 0] for x in d["monster_sources"]}
fus = [[dbid[f["product"]], f["cost"], [dbid[i] for i in f["ingredients"] if i in dbid]] for f in d.get("fusions", []) if f["product"] in dbid]
craft = {str(m["com2us_id"]): [[x["item"]["name"], x["quantity"]] for x in m["craft_materials"]] for m in d["monsters"] if m.get("craft_materials")}
out = {"fus": fus, "craft": craft, "eff": eff, "src": src, "meta": {"quelle": "SWARFARM API v2", "abgerufen": d["meta"]["abgerufen"]}, "mon": mon, "skl": skl, "lead": lead}
p = os.path.join(root, "daten", "swarfarm", "kompakt.json")
json.dump(out, open(p, "w", encoding="utf-8"), ensure_ascii=False, separators=(",", ":"))
print(p, os.path.getsize(p) // 1024, "KB;", len(mon), "Monster,", len(skl), "Skills,", len(lead), "Leader")
