/* Sprachumschaltung Deutsch/Englisch.
   Die App rechnet und speichert immer mit den deutschen Wörtern. Übersetzt wird erst beim Anzeigen: dc-runtime.js schickt jeden
   Text und jedes title/placeholder/aria-label/alt durch swT(). Auf Deutsch gibt swT den Text unverändert zurück.
   Wörterbuch: daten/sprache/en.json (build.py bettet es als window.SW_LANG_EN ein). Schreibweise der Schlüssel:
     {0}   beliebiger Text, wird selbst wieder übersetzt      {0?}  dasselbe, darf leer sein
     {#0}  Zahl                                                {=0}  eigener Name o. Ä., bleibt wörtlich
     ‹en›  Wortende, das fehlen darf (Mehrzahl)                Übersetzung: {0|hit|hits} = Einzahl/Mehrzahl nach der Zahl
     kontext::Text  gilt nur an Stellen mit hint-tx="kontext" in der Vorlage
     val::Text      mitgelieferter Name oder Feldinhalt, den der Nutzer ändern kann (Eingabefelder mit hint-tx="val")
   Fehlt ein Eintrag, bleibt der deutsche Text stehen. */
(function () {
  var KEY = 'swrp-lang', lang = 'de', EXACT = null, PATS = null, ANY = null, CACHE = new Map(), RAW = {}, rawKey = '';
  var MON = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
  var LET = 'A-Za-zÄÖÜäöüß';
  var WORD = new RegExp('[' + LET + ']+', 'g'), HASL = new RegExp('[' + LET + ']');
  var has = Object.prototype.hasOwnProperty;

  function start() {
    var v = null, st = null;
    try { v = localStorage.getItem(KEY); st = localStorage.getItem('swrp-state-v1'); } catch (e) {}
    if (v !== 'de' && v !== 'en') {
      // Erster Start: Systemsprache. Wer schon Daten hat (vor der Sprachauswahl), bleibt bei Deutsch.
      v = st ? 'de' : /^de/i.test(navigator.language || '') ? 'de' : 'en';
      try { localStorage.setItem(KEY, v); } catch (e) {}
    }
    lang = v;
  }

  // ---- Wörterbuch vorbereiten (erst beim ersten Bedarf) ----
  var TOK = /\{([#=]?)(\d+)(\??)\}|‹([^›]*)›/g;
  function esc(s) { return s.replace(/[.*+?^${}()|[\]\\\/]/g, '\\$&'); }
  function load() {
    EXACT = {}; PATS = {}; ANY = [];
    var D = window.SW_LANG_EN || {};
    for (var k in D) {
      if (k.indexOf('{') < 0 && k.indexOf('‹') < 0) { EXACT[k] = D[k]; continue; }
      var re = '', last = 0, kinds = [], lit = '', m; TOK.lastIndex = 0;
      while ((m = TOK.exec(k))) {
        var part = k.slice(last, m.index); re += esc(part); lit += part + '\u0001'; last = TOK.lastIndex;
        if (m[4] != null) { re += '(?:' + esc(m[4]) + ')?'; continue; }
        kinds.push([m[1], m[2]]);
        re += m[1] === '#' ? '([+\\-−]?\\d[\\d.,]*|–|\\?)' : m[3] ? '([\\s\\S]*?)' : '([\\s\\S]+?)';
      }
      re += esc(k.slice(last)); lit += k.slice(last);
      var p = { re: new RegExp('^' + re + '$'), kinds: kinds, out: D[k], lit: lit, w: lit.replace(/[\u0001\s]/g, '').length + kinds.filter(function (x) { return x[0] === '#'; }).length * 0.4 };
      // Leitwort: das längste Wort, das sicher als ganzes Wort im Text steht
      var best = '', w; WORD.lastIndex = 0;
      while ((w = WORD.exec(lit))) if (lit[w.index - 1] !== '\u0001' && lit[w.index + w[0].length] !== '\u0001' && w[0].length > best.length) best = w[0];
      if (best) (has.call(PATS, best) ? PATS[best] : (PATS[best] = [])).push(p); else ANY.push(p);
    }
  }
  function cands(s) {
    var ws = s.match(WORD) || [], seen = {}, l = ANY.slice();
    for (var i = 0; i < ws.length; i++) { var w = ws[i]; if (has.call(seen, w)) continue; seen[w] = 1; if (has.call(PATS, w)) l = l.concat(PATS[w]); }
    return l.sort(function (a, b) { return b.w - a.w; });
  }

  // ---- Zahlen, Prozent und Datum ----
  function nums(s) {
    if (!/\d/.test(s) || /[\dA-Za-z)]\s?\*\s?[\dA-Za-z(]/.test(s)) return s; // Formeln bleiben, wie sie sind
    return s.replace(/(^|[^\d.])(\d{1,2})\.(\d{1,2})\.(?:(\d{4}|\d{2})(?!\d|\.\d)|(?!\d))/g, function (a, pre, d, m, y) {
      if (+m < 1 || +m > 12 || +d < 1 || +d > 31 || (!y && m.length < 2)) return a;
      return pre + (+d) + ' ' + MON[m - 1] + (y ? ' ' + (y.length === 2 ? '20' + y : y) : '');
    }).replace(/(^|[^\d.,A-Za-z])((?!0\.)\d{1,3}(?:\.\d{3})+(?:,\d+)?|\d+,\d+)(?![.,]?\d)/g, function (a, pre, n) {
      return pre + n.replace(/[.,]/g, function (c) { return c === '.' ? ',' : '.'; });
    }).replace(/(\d)[ \u00a0]%/g, '$1%').replace(/(^|[^A-Za-z\d])F([1-4])(?![A-Za-z\d])/g, '$1S$2'); // F1 = Fähigkeit 1 = Skill 1
  }

  // ---- Übersetzen ----
  function split(s, sep) { // nur außerhalb von Klammern und Anführungszeichen teilen
    var out = [], depth = 0, from = 0;
    for (var i = 0; i < s.length; i++) {
      var c = s[i];
      if (c === '(' || c === '[' || c === '„') depth++;
      else if ((c === ')' || c === ']' || c === '“') && depth) depth--;
      else if (!depth && c === sep[0] && s.substr(i, sep.length) === sep) { out.push(s.slice(from, i)); i += sep.length - 1; from = i + 1; }
    }
    out.push(s.slice(from)); return out;
  }
  var SEPS = [': ', ' + ', ', ', ' / ', '/', ' → ', ' – ', ' = ', ' | '];
  var MISS = null, MEMO = new Map(), bad = 0; // bad: Wörter ohne Eintrag; es gewinnt die Zerlegung mit den wenigsten
  var GAME = {};
  function words(s) { return (s.match(WORD) || []).length; }
  function sub(k, m) { if (k === '=') { bad += words(m) * 0.5; return m; } return k === '#' ? nums(m) : tr(m); }
  function fill(p, m) {
    var v = {}, n = {};
    for (var j = 0; j < p.kinds.length; j++) { var kd = p.kinds[j]; n[kd[1]] = m[j + 1]; v[kd[1]] = sub(kd[0], m[j + 1]); }
    return p.out.replace(/\{[=#]?(\d+)\??(?:\|([^|}]*)\|([^}]*))?\}/g, function (a, q, one, many) { return one == null ? (v[q] == null ? '' : v[q]) : n[q] === '1' ? one : many; });
  }
  function pats(s, must) { // nur Muster, die `must` enthalten (Kontext)
    var l = cands(s);
    for (var i = 0; i < l.length; i++) { if (l[i].lit.indexOf(must) < 0) continue; var m = l[i].re.exec(s); if (m) return fill(l[i], m); }
    return null;
  }
  function tr(s) {
    var m = /^(\s*)([\s\S]*?)(\s*)$/.exec(s), c = m[2];
    if (!c) return s;
    var e = MEMO.get(c);
    if (!e) { var b0 = bad; bad = 0; var r = core(c); e = [r, bad]; bad = b0; if (MEMO.size > 40000) MEMO.clear(); MEMO.set(c, e); }
    bad += e[1];
    return m[1] + e[0] + m[3];
  }
  function core(c) {
    if (has.call(RAW, c) || has.call(GAME, c)) return c;
    if (!HASL.test(c)) return nums(c);
    if (has.call(EXACT, c)) return EXACT[c];
    var best = null, bv = words(c) + 0.01, i, a, e, l, m;
    // eine mögliche Zerlegung ausprobieren; true = alles übersetzt, fertig
    function go(f) { bad = 0; var r = f(); if (bad < bv) { bv = bad; best = r; } bad = 0; return bv === 0; }
    function join(x, sep) { return function () { return x.map(tr).join(sep); }; }
    if (c.indexOf('\n') >= 0 && (a = c.split('\n')).length > 1 && go(join(a, '\n'))) return best;
    l = cands(c);
    for (i = 0; i < l.length; i++) if ((m = l[i].re.exec(c)) && go(fill.bind(null, l[i], m))) return best;
    if (c.indexOf(' · ') >= 0 && (a = split(c, ' · ')).length > 1 && go(join(a, ' · '))) return best;
    // Zeichen am Rand („▸ Text“, „Text ✓“, „Text.“)
    if ((e = /^([^A-Za-zÄÖÜäöüß\d]+)([\s\S]+)$/.exec(c)) && go(function () { return e[1] + tr(e[2]); })) return best;
    if ((e = /^([\s\S]+?)(\s*[▾▸▴◀▲▼✓✗✝→×]+)$/.exec(c)) && go(function () { return tr(e[1]) + e[2]; })) return best;
    if ((e = /^([\s\S]+?)([.!?…:,;]+)$/.exec(c)) && go(function () { return tr(e[1]) + e[2]; })) return best;
    if ((e = /^([\s\S]*[A-Za-zÄÖÜäöüß\d%])([^A-Za-zÄÖÜäöüß\d%]+)$/.exec(c)) && go(function () { return tr(e[1]) + e[2]; })) return best;
    a = c.split(/([.!?…]\s+)(?=[A-ZÄÖÜ„\d])/);
    if (a.length > 1 && go(function () { var o = ''; for (var j = 0; j < a.length; j += 2) { var p = a[j + 1] || ''; o += tr(a[j] + p.charAt(0)) + p.slice(1); } return o; })) return best;
    if ((e = /^([\s\S]+?)(\s*)\(([\s\S]+)\)$/.exec(c)) && go(function () { return tr(e[1]) + e[2] + '(' + tr(e[3]) + ')'; })) return best;
    for (i = 0; i < SEPS.length; i++) if (c.indexOf(SEPS[i]) >= 0 && (a = split(c, SEPS[i])).length > 1 && go(join(a, SEPS[i]))) return best;
    if ((e = /^([\s\S]+?)( [+×≥≤−]?\d[\d.,]*(?:★?(?: ?%)?)?)$/.exec(c)) && go(function () { return tr(e[1]) + nums(e[2]); })) return best; // „Stat 12“
    if ((e = /^([+×≥≤−]?\d[\d.,]*%? )([\s\S]+)$/.exec(c)) && go(function () { return nums(e[1]) + tr(e[2]); })) return best; // „12 Stat“
    if (best != null) { bad = bv; return best; }
    if (MISS) MISS[c] = 1;
    bad = words(c);
    return nums(c);
  }
  function inCtx(ctx, n) { var k = ctx + '::' + n; if (!EXACT) load(); return has.call(EXACT, k) ? EXACT[k] : ctx === 'val' ? pats(k, 'val::') : null; }
  function swT(s, ctx) {
    if (lang === 'de' || s == null) return s;
    s = String(s); if (!s) return s;
    var ck = ctx ? ctx + '::' + s : s, r = CACHE.get(ck);
    if (r !== undefined) return r;
    if (!EXACT) load();
    var t = s.replace(/\u00ad/g, ''), n = t.trim();
    if (/\s{2}|[\t\u00a0]/.test(n) && n.indexOf('\n') < 0) n = n.replace(/[ \t\u00a0]+/g, ' ');
    var x = ctx ? inCtx(ctx, n) : null;
    if (x != null) r = t.replace(t.trim(), function () { return x; });
    else r = ctx === 'val' ? s : tr(t.trim() === n ? t : t.replace(t.trim(), function () { return n; }));
    if (CACHE.size > 60000) CACHE.clear(), MEMO.clear();
    CACHE.set(ck, r);
    return r;
  }
  // Fester Text aus der Vorlage: Zeilenumbrüche im Quelltext zählen als Leerzeichen, eigene Namen gelten hier nicht
  function fixed(s, ctx) {
    var a = /^(\s*)([\s\S]*?)(\s*)$/.exec(s), keep = RAW; if (!a[2]) return s;
    var n = a[2].replace(/\s+/g, ' '), ck = ctx ? ctx + '::' + n : n, r;
    RAW = {}; CACHE.delete(ck); MEMO.clear();
    try { r = a[1] + swT(n, ctx) + a[3]; } finally { RAW = keep; CACHE.delete(ck); MEMO.clear(); }
    return r;
  }

  window.swT = swT;
  window.swTfix = fixed;
  window.swLang = function () { return lang; };
  // Suche: findet deutsche und (auf Englisch) auch die angezeigten englischen Wörter
  window.swSuchText = function (s) { s = String(s == null ? '' : s); return lang === 'de' ? s : s + ' ' + swT(s); };
  // Eigene Namen (Decks, Tierlisten …), die nie übersetzt werden
  window.swLangNames = function (list) {
    var k = list.join('\u0001'); if (k === rawKey) return;
    rawKey = k; RAW = {}; CACHE.clear(), MEMO.clear();
    // Mitgelieferte Namen (Einträge val::… im Wörterbuch) werden trotzdem übersetzt
    for (var i = 0; i < list.length; i++) { var n = String(list[i]).trim(); if (n && inCtx('val', n) == null) RAW[n] = 1; }
  };
  // Texte aus dem Spiel (Monster, Fähigkeiten, Formeln), die schon englisch sind
  window.swLangGame = function (list) { for (var i = 0; i < list.length; i++) if (list[i]) String(list[i]).split('\n').concat(String(list[i])).forEach(function (x) { x = x.trim(); if (x) GAME[x] = 1; }); CACHE.clear(); MEMO.clear(); };
  window.swSetLang = function (l) {
    lang = l === 'en' ? 'en' : 'de';
    try { localStorage.setItem(KEY, lang); } catch (e) {}
    CACHE.clear(), MEMO.clear(); apply();
  };
  function apply() {
    document.documentElement.lang = lang;
    try { if (window.swApp && window.swApp.lang) window.swApp.lang(lang); } catch (e) {}
  }
  // Nur für die Prüfung (build/sprache_pruefen.js): sammelt Texte ohne Übersetzung
  window.swLangDebug = function (on) { MISS = on ? {} : null; CACHE.clear(), MEMO.clear(); return function () { return Object.keys(MISS || {}); }; };
  start(); apply();
})();
