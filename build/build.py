#!/usr/bin/env python3
"""Baut aus Main.dc.html + Dungeon-Daten EINE eigenstaendige HTML-Datei: dist/SW-Tool.html
Aufruf: python3 build/build.py   (im Repo-Ordner)
Rust-Variante: python3 build/build.py --wasm PFAD/swopt.wasm --out PFAD/index.html  (bettet den Rust-Rechenkern ein)"""
import re, json, glob, os, sys
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
src = open(os.path.join(root, "Main.dc.html"), encoding="utf-8").read()
version = open(os.path.join(root, "VERSION")).read().strip() if os.path.exists(os.path.join(root, "VERSION")) else "0"

helmet = re.search(r"<helmet>(.*?)</helmet>", src, re.S).group(1)
body = re.search(r"</helmet>(.*?)</x-dc>", src, re.S).group(1)
script = re.search(r'<script type="text/x-dc"[^>]*>(.*?)</script>', src, re.S).group(1)
props = re.search(r"data-props='([^']*)'", src).group(1)
defaults = {k: v.get("default") for k, v in json.loads(props).items() if isinstance(v, dict) and "default" in v}

# sc-for / sc-if -> <template>, damit der HTML-Parser sie auch in <select> nicht wegwirft
body = re.sub(r'<sc-for\s+list="\{\{\s*([^}]+?)\s*\}\}"\s+as="([^"]+)"[^>]*>', r'<template data-for="\1" data-as="\2">', body)
body = re.sub(r'<sc-if\s+value="\{\{\s*([^}]+?)\s*\}\}"[^>]*>', r'<template data-if="\1">', body)
body = body.replace("</sc-for>", "</template>").replace("</sc-if>", "</template>")
body = body.replace("min-height: 1900px", "min-height: 100vh")
body = re.sub(r'(\s)on([A-Z][A-Za-z]*)="\{\{', lambda m: m[1] + "ev-" + m[2].lower() + '="{{', body)  # onClick="{{ … }}" -> ev-click: sonst hält der Browser den Platzhalter für ein eingebettetes Skript (Sicherheitsregel unten)
assert not re.search(r'\son[a-zA-Z]+="', body)
assert "<sc-" not in body and "</sc-" not in body

dungeons = {}
for f in sorted(glob.glob(os.path.join(root, "daten", "dungeons", "*.json"))):
    dungeons[os.path.basename(f)[:-5]] = json.load(open(f, encoding="utf-8"))

sw_p = os.path.join(root, "daten", "swarfarm", "kompakt.json")
swarfarm = open(sw_p, encoding="utf-8").read() if os.path.exists(sw_p) else "null"
spr_j = os.path.join(root, "daten", "swarfarm", "sprite.json")
spr_w = os.path.join(root, "daten", "swarfarm", "sprite.webp")
sprite = "null"
if os.path.exists(spr_j) and os.path.exists(spr_w):
    import base64
    sj = json.load(open(spr_j))
    sprite = json.dumps({"cols": sj["cols"], "rows": sj["rows"], "tile": sj["tile"],
                         "src": "data:image/webp;base64," + base64.b64encode(open(spr_w, "rb").read()).decode()})
sk_j = os.path.join(root, "daten", "swarfarm", "skillsprite.json")
sk_w = os.path.join(root, "daten", "swarfarm", "skillsprite.webp")
sksprite = "null"
if os.path.exists(sk_j) and os.path.exists(sk_w):
    import base64
    kj = json.load(open(sk_j))
    sksprite = json.dumps({"cols": kj["cols"], "rows": kj["rows"], "tile": kj["tile"], "index": kj["index"],
                           "src": "data:image/webp;base64," + base64.b64encode(open(sk_w, "rb").read()).decode()})
ico_p = os.path.join(root, "daten", "swarfarm", "icons.json")
icons = open(ico_p, encoding="utf-8").read() if os.path.exists(ico_p) else "null"
art_p = os.path.join(root, "daten", "swarfarm", "artefakte.json")
arts = open(art_p, encoding="utf-8").read() if os.path.exists(art_p) else "null"
scr_p = os.path.join(root, "daten", "swarfarm", "schriftrollen.json")
scrolls = open(scr_p, encoding="utf-8").read() if os.path.exists(scr_p) else "null"
lea_p = os.path.join(root, "daten", "swarfarm", "anfuehrer.json")
leads = open(lea_p, encoding="utf-8").read() if os.path.exists(lea_p) else "null"
run_p = os.path.join(root, "daten", "swarfarm", "runen.json")
runen = open(run_p, encoding="utf-8").read() if os.path.exists(run_p) else "null"
sto_p = os.path.join(root, "daten", "steine", "steine.json")  # Juwelen und Schleifsteine, siehe daten/steine/README.md
stones = open(sto_p, encoding="utf-8").read() if os.path.exists(sto_p) else "null"
geg_p = os.path.join(root, "daten", "gegner", "gegner.json")  # Kristalle/Türme der Dungeons, siehe daten/gegner/bauen.py
gegner = open(geg_p, encoding="utf-8").read() if os.path.exists(geg_p) else "null"
lang_js = open(os.path.join(root, "build", "sprache.js"), encoding="utf-8").read()  # Sprachauswahl Deutsch/Englisch
lang_en = json.dumps(json.load(open(os.path.join(root, "daten", "sprache", "en.json"), encoding="utf-8")), ensure_ascii=False, separators=(",", ":")).replace("</", "<\\/")
webapp = open(os.path.join(root, "build", "webapp.js"), encoding="utf-8").read()  # nur aktiv, wenn die Seite über https im Ordner dist/ liegt
runtime = open(os.path.join(root, "build", "dc-runtime.js"), encoding="utf-8").read()
helmet = re.sub(r"<link[^>]*fonts\.g[^>]*>", "", helmet)  # keine Internetschrift noetig
import base64
def _arg(n):
    return sys.argv[sys.argv.index(n) + 1] if n in sys.argv else None
wasm_p = _arg("--wasm")
# Rust-Rechenkern (build/swopt.wasm, erzeugt mit rust/build.sh) wird standardmäßig eingebettet; --no-wasm schaltet ihn ab
if not wasm_p and "--no-wasm" not in sys.argv and os.path.exists(os.path.join(root, "build", "swopt.wasm")):
    wasm_p = os.path.join(root, "build", "swopt.wasm")
wasm_tag = ""
if wasm_p:
    wasm_tag = "<script>window.SW_WASM_B64 = " + json.dumps(base64.b64encode(open(wasm_p, "rb").read()).decode()) + ";</script>\n"
# Ladebildschirm: sofort sichtbar, während die rund 12 MB laden; meldet auch, wenn der Start scheitert
laden = open(os.path.join(root, "build", "laden.html"), encoding="utf-8").read()
out = f"""<!doctype html>
<html lang="de"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<meta name="theme-color" content="#0d1016"><meta name="mobile-web-app-capable" content="yes"><meta name="apple-mobile-web-app-capable" content="yes"><meta name="apple-mobile-web-app-status-bar-style" content="black-translucent"><meta name="apple-mobile-web-app-title" content="SW-Tool">
<title>SW-Tool {version}</title>
{helmet}
</head><body>
{laden}<div id="app"></div>
<template id="tpl">{body}</template>
<script>window.SW_LANG_EN = {lang_en};</script>
<script>{lang_js}</script>
<script>{runtime}</script>
<script>window.SW_VERSION = {json.dumps(version)};</script>
<script>window.SW_ICONS = {icons};</script>
<script>window.SW_SPRITE = {sprite};</script>
<script>window.SW_SKSPRITE = {sksprite};</script>
<script>window.SW_ARTS = {arts};</script>
<script>window.SW_SCROLLS = {scrolls};</script>
<script>window.SW_LEADS = {leads};</script>
<script>window.SW_RUNEN = {runen};</script>
<script>window.SW_STONES = {stones};</script>
<script>window.SW_FOES = {gegner};</script>
<script>window.SW_SWARFARM = {swarfarm};</script>
{wasm_tag}<script>window.SW_DUNGEONS = {json.dumps(dungeons, ensure_ascii=False, separators=(",", ":"))};</script>
<script>
{script}
DCLogic.mount(Component, document.getElementById('app'), document.getElementById('tpl'), {json.dumps(defaults)});
</script>
<script>window.swLd&&swLd(100)</script>
<script>{webapp}</script>
</body></html>"""
# Fortschritt: nach jedem großen Datenblock den Anteil der bis dahin geladenen Seite melden
_t, _n, _i = [], len(out), 0
for _m in re.finditer(r"</script>\n(?=<script>window\.SW_)", out):
    _t += [out[_i:_m.end()], f"<script>swLd({min(99, _m.end() * 100 // _n)})</script>\n"]; _i = _m.end()
out = "".join(_t) + out[_i:]
# Sicherheitsregel (Content-Security-Policy): nur die hier eingebauten Skripte dürfen laufen (Prüfsumme je Skript), nichts Fremdes wird geladen oder gesendet.
# 'self' braucht nur die Web-App (VERSION, sw.js). Artifact und Handy-Vorschau entfernen die Zeile wieder.
import hashlib
_h = sorted({"'sha256-" + base64.b64encode(hashlib.sha256(x.encode()).digest()).decode() + "'" for x in re.findall(r"<script>(.*?)</script>", out, re.S)})
csp = "default-src 'none'; script-src 'wasm-unsafe-eval' " + " ".join(_h) + "; worker-src 'self' blob:; connect-src 'self'; img-src 'self' data: blob:; font-src data:; style-src 'unsafe-inline'; manifest-src 'self'; base-uri 'none'; form-action 'none'; frame-src 'none'; object-src 'none'"
assert out.count('<meta charset="utf-8">') == 1
out = out.replace('<meta charset="utf-8">', '<meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="' + csp + '">')
os.makedirs(os.path.join(root, "dist"), exist_ok=True)
p = _arg("--out") or os.path.join(root, "dist", "SW-Tool.html")
os.makedirs(os.path.dirname(os.path.abspath(p)), exist_ok=True)
open(p, "w", encoding="utf-8").write(out)
print("geschrieben:", p, len(out) // 1024, "KB,", len(dungeons), "Dungeons eingebettet")
