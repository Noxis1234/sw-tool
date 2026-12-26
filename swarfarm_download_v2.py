#!/usr/bin/env python3
"""
SWARFARM-Daten herunterladen (Version 2)

Holt Monster, Fähigkeiten (mit Skalierungs-Formeln), Anführer-Fähigkeiten,
Dungeons und Dungeon-Level (Wellen mit Gegnerwerten) von der öffentlichen
SWARFARM-API und schreibt alles in EINE Datei:  swarfarm_daten_v2.json

- Nur zum privaten Gebrauch. Die API ist laut SWARFARM kostenlos, aber mit
  Rate-Limits. Das Skript wartet deshalb zwischen den Anfragen und bricht
  bei Fehlern sauber ab. Bitte nicht ständig neu starten.
- Quelle (in den Credits nennen): SWARFARM, https://swarfarm.com
- Braucht nur Python 3, keine zusätzlichen Pakete.
"""
import datetime
import json
import sys
import time
import urllib.error
import urllib.request

BASE = "https://swarfarm.com/api/v2/"
PAUSE = 1.5  # Sekunden zwischen zwei Anfragen
AUSGABE = "swarfarm_daten_v2.json"
MAX_SEITEN = 500  # Sicherheits-Obergrenze pro Datenart
HEADERS = {
    "User-Agent": "SW-Run-Planer/1 (privates Hobbyprojekt, nicht kommerziell)",
    "Accept": "application/json",
}

MONSTER_FELDER = [
    "id", "com2us_id", "name", "element", "archetype", "natural_stars",
    "base_stars", "awaken_level", "awakens_from", "awakens_to", "family_id",
    "skills", "leader_skill", "speed", "base_hp", "base_attack", "base_defense",
    "image_filename", "obtainable", "can_awaken", "fusion_food", "homunculus",
    "max_lvl_hp", "max_lvl_attack", "max_lvl_defense",
    "crit_rate", "crit_damage", "resistance", "accuracy", "source", "craft_cost", "craft_materials",
]
SKILL_FELDER = [
    "id", "com2us_id", "name", "description", "slot", "cooltime", "hits",
    "passive", "aoe", "random", "max_level", "effects", "multiplier_formula",
    "multiplier_formula_raw", "scales_with", "level_progress_description",
]


def hole(url):
    """Eine Seite laden, bei Überlastung (429/5xx) oder Netzfehlern warten und wiederholen."""
    for versuch in range(1, 7):
        try:
            anfrage = urllib.request.Request(url, headers=HEADERS)
            with urllib.request.urlopen(anfrage, timeout=60) as antwort:
                return json.loads(antwort.read().decode("utf-8"))
        except urllib.error.HTTPError as fehler:
            if fehler.code == 429 or fehler.code >= 500:
                try:
                    warte = int(fehler.headers.get("Retry-After", "0") or 0)
                except ValueError:
                    warte = 0
                warte = warte or 15 * versuch
                print(f"  Server meldet {fehler.code}, warte {warte} s ...", flush=True)
                time.sleep(warte)
            else:
                raise
        except (urllib.error.URLError, TimeoutError) as fehler:
            warte = 10 * versuch
            print(f"  Netzwerkfehler ({fehler}), warte {warte} s ...", flush=True)
            time.sleep(warte)
    raise RuntimeError("Zu viele Fehlversuche, bitte später noch einmal starten.")


def hole_alles(name, felder=None):
    url = f"{BASE}{name}/?format=json"
    ergebnis = []
    seite = 0
    gesehen = set()
    while url:
        if url in gesehen or seite >= MAX_SEITEN:
            print(f"  Abbruch-Sicherung bei {name}: Adresse wiederholt oder {MAX_SEITEN} Seiten erreicht.", flush=True)
            break
        gesehen.add(url)
        seite += 1
        daten = hole(url)
        for eintrag in daten.get("results", []):
            if felder:
                eintrag = {k: eintrag.get(k) for k in felder}
            ergebnis.append(eintrag)
        print(f"{name}: Seite {seite}, {len(ergebnis)} von {daten.get('count', '?')}", flush=True)
        url = daten.get("next")
        if url:
            time.sleep(PAUSE)
    return ergebnis


def main():
    print("Lade SWARFARM-Daten, das dauert etwa 3 bis 5 Minuten ...", flush=True)
    paket = {
        "meta": {
            "quelle": "SWARFARM (https://swarfarm.com), öffentliche API v2",
            "abgerufen": datetime.datetime.now().isoformat(timespec="seconds"),
            "hinweis": "Nur privat nutzen, Quelle in den Credits nennen.",
        }
    }
    for name, felder in [
        ("monsters", MONSTER_FELDER),
        ("skills", SKILL_FELDER),
        ("leader-skills", None),
        ("skill-effects", None),
        ("monster-sources", None),
        ("fusions", None),
        ("dungeons", None),
        ("levels", None),
    ]:
        paket[name.replace("-", "_")] = hole_alles(name, felder)
        time.sleep(PAUSE)
    with open(AUSGABE, "w", encoding="utf-8") as datei:
        json.dump(paket, datei, ensure_ascii=False, separators=(",", ":"))
    print(f"Fertig. Datei gespeichert: {AUSGABE}")


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        print("\nAbgebrochen.")
        sys.exit(1)
    except Exception as fehler:  # noqa: BLE001
        print(f"\nFehler: {fehler}")
        sys.exit(1)
