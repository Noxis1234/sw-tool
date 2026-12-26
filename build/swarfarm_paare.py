#!/usr/bin/env python3
"""Findet Kollabo-Zwillinge (gleiche Werte/Faehigkeiten, andere Familie) und schreibt
"pair": {kollaboId: swId} in daten/swarfarm/kompakt.json. Aufruf: python3 build/swarfarm_paare.py"""
import collections, json, os
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
p = os.path.join(root, "daten", "swarfarm", "kompakt.json")
d = json.load(open(p, encoding="utf-8"))
mon, skl = d["mon"], d["skl"]
fam = collections.defaultdict(list)
for i, m in mon.items():
    fam[m[13]].append(i)
def sig(m):
    return (m[1], m[2], m[3], m[4], tuple(m[10]), tuple((skl[str(s)][1], skl[str(s)][2], skl[str(s)][3]) for s in m[6] if str(s) in skl))
S = collections.defaultdict(list)
for i, m in mon.items():
    S[sig(m)].append(i)
fp = collections.defaultdict(list)
for v in S.values():
    fs = sorted(set(mon[i][13] for i in v))
    if len(fs) > 2:                   # z. B. zusaetzliche nicht erhaeltliche "Enhanced"-Varianten: nur erhaeltliche Monster zaehlen
        v = [i for i in v if mon[i][8] == 1]
        fs = sorted(set(mon[i][13] for i in v))
    if len(fs) == 2 and len(v) >= 2:
        pick = lambda f: sorted([i for i in v if mon[i][13] == f], key=lambda i: (mon[i][8] != 1, int(i)))[0]
        a = pick(fs[0]); b = pick(fs[1])
        fp[(fs[0], fs[1])].append((a, b))
src = lambda f: sum(1 for i in fam[f] if mon[i][14])
pair = {}
for (fa, fb), lst in fp.items():
    if len(lst) < 3:
        continue
    sa, sb = src(fa), src(fb)
    if sa and sb:
        continue                      # beide normal erhaeltlich (z. B. Angelmon/King Angelmon)
    if sa or sb:
        sw_first = bool(sa)
    elif 24000 <= fa < 37000 and 24000 <= fb < 37000:
        sw_first = False              # Kollabo-Familien sind die frueheren, die SW-Neuauflage kommt danach
    else:
        continue
    for a, b in lst:
        sw, co = (a, b) if sw_first else (b, a)
        pair[co] = sw
# Zweiter Durchgang: Faehigkeiten weichen leicht ab (z. B. Legolas/Elder Horn) -> gleiche Familien-Paare, gleiches Element/Erweckung/Sterne/Werte genuegen
famp = collections.defaultdict(set)
for co, sw in pair.items():
    famp[mon[co][13]].add(mon[sw][13])
for fa, sws in famp.items():
    for i in fam[fa]:
        if i in pair or mon[i][8] != 1:
            continue
        m = mon[i]
        cand = [j for f2 in sws for j in fam[f2] if j not in pair.values() and mon[j][8] == 1 and mon[j][1] == m[1] and mon[j][4] == m[4] and mon[j][3] == m[3] and mon[j][10] == m[10]]
        if len(cand) == 1:
            pair[i] = cand[0]
# Dritter Durchgang: Kollabo-Monster mit nur einem Element (Familie Kollabo -> Familie SW-Gegenstueck), von Hand bestaetigt
EINZEL = {24100: 24600, 26200: 26700, 27300: 27800, 30200: 30800, 31700: 32400, 33000: 33500, 34300: 34900, 35600: 36200}
for fa, fb in EINZEL.items():
    for i in fam[fa]:
        if i in pair:
            continue
        m = mon[i]
        cand = [j for j in fam[fb] if j not in pair.values() and mon[j][1] == m[1] and mon[j][4] == m[4] and mon[j][3] == m[3]]
        if len(cand) == 1:
            pair[i] = cand[0]
kor = lambda n: any(ord(c) > 0x2fff for c in n)
def cname(co):
    n = mon[co][0]
    if not kor(n):
        return n
    for i in fam[mon[co][13]]:            # koreanischer Name -> englischer Name aus derselben Familie
        if mon[i][1] == mon[co][1] and not kor(mon[i][0]):
            return mon[i][0]
    return ""
out = {}
for co, sw in pair.items():
    nm = cname(co)
    if nm:
        out[co] = [sw, nm]
d["pair"] = out
pair = out
json.dump(d, open(p, "w", encoding="utf-8"), ensure_ascii=False, separators=(",", ":"))
print(len(pair), "Paare")
