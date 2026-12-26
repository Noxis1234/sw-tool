#!/usr/bin/env node
/* Prüft die Übersetzung im echten Programm (braucht Playwright mit Chromium).
   node build/sprache_pruefen.js [Seite.html] [--alt alte-Seite.html] [--daten export.json] [--nur leer|voll] [--alle] [--teil 1/3]
   1. Englisch: geht alle Seiten, Reiter und Fenster durch, drückt auf jeder Seite jede Art von Knopf einmal und listet
      deutschen Text auf (sichtbarer Text, title, placeholder, aria-label). Ziel: 0.
   2. Mit --alt: vergleicht dieselben Schritte auf Deutsch mit einer älteren Fassung, Text für Text. Ziel: 0 Unterschiede.
   3. Meldet Knöpfe und Tabellenzellen, die nur auf Englisch überlaufen.
   --daten: eigene Exportdatei, bleibt auf dem Rechner. Ausgaben damit nicht weitergeben. --alle: zeigt auch Texte ohne Wörterbucheintrag. */
const fs = require('fs'), path = require('path');
let chromium; try { ({ chromium } = require('playwright')); } catch (e) { ({ chromium } = require(require('child_process').execSync('npm root -g').toString().trim() + '/playwright')); }
const root = path.dirname(__dirname), A = process.argv.slice(2), opt = (n) => { const i = A.indexOf(n); return i < 0 ? null : A[i + 1]; };
const neu = path.resolve(A[0] && !A[0].startsWith('--') ? A[0] : path.join(root, 'dist', 'SW-Run-Planer.html')), alt = opt('--alt'), daten = opt('--daten'), nur = opt('--nur'), alle = A.includes('--alle');
const [teil, teile] = (opt('--teil') || '1/1').split('/').map(Number);

// Seiten: [Name, Zustand]. Die Knöpfe darauf findet der Durchlauf selbst.
const S = [
  ['Start', { page: 'home' }], ['Monster', { page: 'mondex', mdFold: false }], ['Monsterseite', { page: 'mdetail', mdSel: '13413', mdUnit: -1 }], ['Monsterseite Fusion', { page: 'mdetail', mdSel: '15313', mdUnit: -1 }],
  ['Optimizer', { page: 'monster', goalOpen: false }], ['Schadenscheck', { page: 'monster', goalOpen: true }], ['Optimizer Team', { page: 'monster', teamSel: 1, goalOpen: true }],
  ['Speed Tick', { page: 'team', view: 'tick' }], ['Speed Turn', { page: 'team', view: 'turn' }], ['Speed Tuning', { page: 'team', view: 'tune' }], ['Speed Beispiel', { page: 'team', view: 'tune' }, 'demo'], ['Speed Beispiel Tick', { page: 'team', view: 'tick' }, 'demo'], ['Schadenscheck Beispiel', { page: 'monster', goalOpen: true }, 'demo'],
  ...['runen', 'art', 'rel', 'gem', 'theo'].flatMap((t) => [['Runen ' + t, { page: 'runes', rnTab: t, rrOn: false, stOn: false }], ['Bewertung ' + t, { page: 'runes', rnTab: t, rrOn: true, rrHelp: true, stOn: false }], ['Statistik ' + t, { page: 'runes', rnTab: t, rrOn: false, stOn: true }]]),
  ['Decks', { page: 'decks' }], ['Decks eigene', { page: 'decks', deckOwn: true }], ['Tierliste', { page: 'tier' }], ['Dungeons', { page: 'dun' }],
  ...['session', 'lds', 'log'].map((t) => ['Beschwörung ' + t, { page: 'sm' }, 'sm:' + t]),
  ...['calc', 'fx', 'skins', 'plan'].map((t) => ['Information ' + t, { page: 'calc', helpTab: t }]),
  ['Optionen', { page: 'settings', esOpen: true, svOpen: true }],
  ['Suche Monster', { page: 'monster', goalOpen: false }, 'suche'], ['Suche Team', { page: 'monster', goalOpen: false }, 'suche2'] // zuletzt, weil die Ergebnisse stehen bleiben
];
const NIE = /lösch|leeren|neu starten|^optimieren|team optimieren|kopier|vorlage für eigene|diagnose|webkit|ordner|daten aktualisieren|messen|sichern|einführung|english|deutsch|als text/i;

// Läuft in der Seite: alles Lesbare einsammeln
const lesen = () => {
  const out = [], own = window.__swApp.langNames ? new Set(window.__swApp.langNames()) : new Set();
  const w = document.createTreeWalker(document.documentElement, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT);
  for (let n = w.nextNode(); n; n = w.nextNode()) {
    if (n.nodeType === 3) { const p = n.parentElement; if (/^(SCRIPT|STYLE|TEMPLATE|TITLE)$/.test(p.tagName) || p.closest('template')) continue; const t = n.nodeValue.replace(/\s+/g, ' ').trim(); if (t) out.push(['Text', t, own.has(t) ? 1 : 0]); continue; }
    for (const a of ['title', 'placeholder', 'aria-label', 'alt']) { const v = n.getAttribute(a); if (v && v.trim()) out.push([a, v.trim(), own.has(v.trim()) ? 1 : 0]); }
  }
  return out;
};
async function lauf(br, file, lang, voll, wort) {
  const ctx = await br.newContext({ viewport: { width: 1440, height: 950 }, locale: 'de-DE' }), p = await ctx.newPage(), err = [];
  p.on('pageerror', (e) => err.push(String(e).slice(0, 300))); p.on('dialog', (d) => d.dismiss());
  await p.clock.setFixedTime(new Date('2026-12-26T12:00:00'));
  await p.addInitScript((l) => { window.SW_NOTOUR = 1; localStorage.setItem('swrp-lang', l); }, lang);
  await p.goto('file://' + path.resolve(file)); await p.waitForFunction(() => window.__swApp);
  if (voll) await p.evaluate((t) => window.__swApp.importText(t, 1766700000000), fs.readFileSync(daten, 'utf8'));
  await p.waitForTimeout(300);
  await p.evaluate(() => { const a = window.__swApp; window.__basis = { ...a.state }; if (window.swLangDebug) window.__fehlt = window.swLangDebug(true); });
  const seiten = {}, breit = {};
  for (const [k, [name, zu, art]] of S.entries()) {
    if (k % teile !== teil - 1 || /^suche/.test(art || '') && !voll) continue;
    const start = () => p.evaluate(([z, art]) => { const a = window.__swApp; window.confirm = () => false; Object.keys(a.state).forEach((x) => { if (!(x in window.__basis)) delete a.state[x]; }); if (a._demo) a._demo = a._demoLib = null; Object.assign(a.state, window.__basis);
      if (art === 'demo') swTourDemo(a, true); if (art && art.startsWith('sm:')) a.state.sm = { ...a.state.sm, tab: art.slice(3) };
      a.setState(z); return new Promise((r) => setTimeout(r, 25)); }, [zu, art || '']);
    await start(); await p.waitForTimeout(150); await start();
    if (/^suche/.test(art || '')) { // echte Suche: Ergebnisse und Meldungen lesen (Zahlen und Reihenfolge schwanken, deshalb nur Texte ohne Ziffern vergleichen)
      if (art === 'suche2') await p.evaluate(() => { const a = window.__swApp, r = a.state.lib.map((m, i) => (m.hasRunes ? i : -1)).filter((i) => i >= 0).slice(0, 3); a.setState({ teams: [r, [], [], []], teamSel: 1, libSel: r[0] }); });
      await p.waitForTimeout(200); let auf = [];
      await p.evaluate((team) => { const B = [...document.querySelectorAll('button')], t = B.find((x) => x.textContent.trim() === 'TEAM'); if (team && t) t.click(); }, art === 'suche2'); await p.waitForTimeout(200);
      await p.evaluate(() => document.querySelector('button.kpri').click());
      for (let i = 0; i < (art === 'suche2' ? 28 : 8); i++) { await p.waitForTimeout(i < 4 ? 300 : 1000); auf = auf.concat(await p.evaluate(lesen)); }
      seiten[name] = [...new Map(auf.map((x) => [x[0] + x[1], x])).values()]; await p.evaluate(() => { window.__basis.teams = window.__swApp.state.teams; }); continue;
    }
    const add = async (q) => { seiten[name + ' › ' + q] = await p.evaluate(lesen); };
    await add('');
    breit[name] = await p.evaluate(() => [...document.querySelectorAll('button, th, td, label, select, summary, h1, h2, h3')].filter((e) => e.offsetParent && e.clientWidth > 4 && (e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).textOverflow !== 'ellipsis' || (() => { const r = e.getBoundingClientRect(); return e.tagName === 'BUTTON' && r.right > innerWidth + 1; })())).map((e) => e.textContent.trim().slice(0, 60)));
    // jede Art Knopf höchstens zweimal (Art = Stelle in der Vorlage), danach alles zurück
    const n = await p.evaluate((nie) => { const c = new Map(), R = new RegExp(nie, 'i'), l = []; document.querySelectorAll('#app button, #app summary, #app [onclick]').forEach((e, i) => { const o = e.__t || e, q = c.get(o) || 0; c.set(o, q + 1); if (q < 2 && !e.classList.contains('sbn') && !e.disabled) l.push(i); }); return l; }, NIE.source);
    for (const i of n) {
      const t = await p.evaluate(([i, nie]) => { const e = document.querySelectorAll('#app button, #app summary, #app [onclick]')[i]; if (!e) return ''; const de = window.__de && window.__de[i], x = de != null ? de : (e.textContent + ' ' + (e.title || '') + ' ' + (e.getAttribute('aria-label') || '')); if (new RegExp(nie, 'i').test(x)) return ''; e.click(); return '#' + i; }, [i, NIE.source + '|delete|clear|restart|^optimize|optimize team|copy|template for own|diagnos|folder|update data|measure|back up|introduction|as text']);
      if (!t) continue;
      await p.waitForTimeout(20); await add(t); await start();
    }
  }
  const fehlt = await p.evaluate(() => (window.__fehlt ? window.__fehlt() : []));
  const namen = await p.evaluate(() => { const o = []; if (typeof SWF !== 'undefined' && SWF) { Object.values(SWF.mon).forEach((m) => o.push(m[0])); Object.values(SWF.skl).forEach((k) => { o.push(k[0], k[8], k[5], k[11]); (k[9] || []).forEach((x) => o.push(x)); }); Object.values(SWF.eff).forEach((e) => o.push(e[0], e[2], e[1])); } return o.filter((x) => typeof x === 'string' && x); });
  const spiel = await p.evaluate(() => (typeof SWF !== 'undefined' && SWF ? Object.values(SWF.mon).map((m) => m[0]).concat(Object.values(SWF.skl).map((k) => k[0])) : []));
  await ctx.close(); return { seiten, breit, err, fehlt, namen: new Set(namen), spiel };
}
(async () => {
  // Wörter, die nur in den deutschen Schlüsseln vorkommen
  const D = JSON.parse(fs.readFileSync(path.join(root, 'daten', 'sprache', 'en.json'), 'utf8')), W = /[A-Za-zÄÖÜäöüß]{2,}/g, en = new Set(), de = new Set();
  Object.values(D).forEach((v) => (v.match(W) || []).forEach((w) => en.add(w.toLowerCase())));
  Object.keys(D).forEach((k) => (k.replace(/^\w+::/, '').match(W) || []).forEach((w) => { if (!en.has(w.toLowerCase())) de.add(w.toLowerCase()); }));
  const dun = new Set(); fs.readdirSync(path.join(root, 'daten', 'dungeons')).filter((f) => f.endsWith('.json')).forEach((f) => (function geh(o, k) { if (typeof o === 'string') { if (k === 'name' || k === 'dungeon') (o.match(W) || []).forEach((w) => dun.add(w.toLowerCase())); } else if (o && typeof o === 'object') for (const a in o) geh(o[a], Array.isArray(o) ? k : a); })(JSON.parse(fs.readFileSync(path.join(root, 'daten', 'dungeons', f), 'utf8'))));
  const erlaubt = /SW Run-Planer|SW-Run-Planer|Sprache \/ Language|^Deutsch$|^Hell Lady$/g;
  const br = await chromium.launch(); let schlecht = 0;
  for (const voll of [false, true]) {
    if (voll && !daten || nur && nur !== (voll ? 'voll' : 'leer')) continue;
    const E = await lauf(br, neu, 'en', voll), art = voll ? 'mit Daten' : 'ohne Daten', rest = new Map(); let zahl = 0;
    // Namen aus dem Spiel zählen nicht, jedes andere Wort muss im englischen Teil des Wörterbuchs oder in den Spieldaten vorkommen
    const NR = new RegExp('(^|[^A-Za-z])(' + [...new Set(E.spiel)].filter((x) => x && x.length > 1).sort((a, b) => b.length - a.length).map((x) => x.replace(/[.*+?^${}()|[\]\\/]/g, '\\$&')).join('|') + ')(?![A-Za-z])', 'g'), ohne = (t) => t.replace(NR, '$1 ').replace(NR, '$1 ');
    const kennt = new Set([...en, ...'jan feb mar apr may jun jul aug sep oct nov dec hoh lifesteal strip mon hell lady'.split(' ')]); E.namen.forEach((n) => (n.match(W) || []).forEach((w) => kennt.add(w.toLowerCase()))); dun.forEach((w) => kennt.add(w));
    for (const s in E.seiten) for (const [a, t, own] of E.seiten[s]) { zahl++; if (own || E.namen.has(t)) continue; const x = ohne(t.replace(erlaubt, '')), g = (x.match(W) || []).filter((w) => de.has(w.toLowerCase()) || /[äöüß]/i.test(w) || !kennt.has(w.toLowerCase())); if (g.length && !rest.has(t)) rest.set(t, a + ' · ' + s + ' · ' + g.slice(0, 4).join(',')); }
    console.log(`Englisch ${art}: ${Object.keys(E.seiten).length} Ansichten, ${zahl} Texte, ${rest.size} mit deutschem Rest, ${E.err.length} Fehler`);
    for (const [t, w] of rest) console.log('  [' + w + '] ' + t.slice(0, 260)); E.err.forEach((e) => console.log('  FEHLER ' + e)); schlecht += rest.size + E.err.length;
    if (alle) E.fehlt.filter((t) => !E.namen.has(t) && !/^[\d\W]*$/.test(t)).forEach((t) => console.log('  ohne Eintrag: ' + t.slice(0, 200)));
    const N = await lauf(br, neu, 'de', voll);
    for (const s in E.breit) { const d = N.breit[s] || [], m = E.breit[s].length - d.length; if (m > 0) console.log(`  Überlauf nur auf Englisch, ${s}: +${m}: ` + E.breit[s].filter((x) => !d.includes(x)).slice(0, 6).join(' | ')); }
    if (alt) {
      const O = await lauf(br, alt, 'de', voll); let u = 0, z = 0; const neuText = /^(v0\.\d+\.\d+|Sprache \/ Language|Deutsch|English)$/;
      for (const s in O.seiten) { const o = O.seiten[s].filter((x) => !neuText.test(x[1])).map((x) => x[0] + ':' + x[1]), n = (N.seiten[s] || []).filter((x) => !neuText.test(x[1])).map((x) => x[0] + ':' + x[1]); z += o.length; if (s.startsWith('Suche')) continue; for (let i = 0; i < Math.max(o.length, n.length); i++) if (o[i] !== n[i]) { u++; console.log(`  UNTERSCHIED ${s}: ${o[i]} <> ${n[i]}`.slice(0, 300)); break; } }
      console.log(`Deutsch ${art}: ${Object.keys(O.seiten).length} Ansichten, ${z} Texte verglichen, ${u} Ansichten mit Unterschied`); schlecht += u;
    }
  }
  await br.close(); process.exit(schlecht ? 1 : 0);
})();
