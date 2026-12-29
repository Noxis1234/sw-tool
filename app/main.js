const { app, BrowserWindow, Menu, shell, ipcMain, dialog } = require('electron');
const path = require('path');
const fs = require('fs');

// Das Programm hieß bis 0.99.580 „SW Run-Planer“. Gibt es dessen Datenordner noch, wird er weiter benutzt (Teams, Decks, Einstellungen bleiben).
const altDir = path.join(app.getPath('appData'), 'sw-run-planer');
if (fs.existsSync(altDir) && !app.commandLine.hasSwitch('user-data-dir')) app.setPath('userData', altDir);

// AppImage: keine SUID-Sandbox moeglich; die App laedt nur die eigene lokale Seite.
if (process.platform === 'linux') app.commandLine.appendSwitch('no-sandbox');
// Wayland (KDE Plasma) automatisch erkennen
app.commandLine.appendSwitch('ozone-platform-hint', 'auto');
// Keine Verbindungen nach außen (Chromium-Komponenten-Updates, Hintergrund-Abfragen)
app.commandLine.appendSwitch('disable-component-update');
app.commandLine.appendSwitch('disable-background-networking');
// Chromium lädt sonst beim ersten Start von selbst etwas von Google (redirector.gvt1.com, Wörterbuch der Rechtschreibprüfung).
// Deshalb: der Browser-Teil darf gar keine Adresse auflösen. Der SWARFARM-Abruf (swfGet) läuft über Node und ist davon nicht betroffen.
app.commandLine.appendSwitch('no-proxy-server');
app.commandLine.appendSwitch('host-resolver-rules', 'MAP * ~NOTFOUND');

// ---- Ordner ueberwachen (SW-Exporter) ----
let poll = null, win = null, watcher = null, lwatcher = null, wdir = '', timer = null, lastSig = {}, liveSeen = {};
let opt = { start: true, live: true }; // start: beim Öffnen prüfen, live: während das Programm läuft
const cfgFile = () => path.join(app.getPath('userData'), 'watch.json');
const saveCfg = () => { try { fs.writeFileSync(cfgFile(), JSON.stringify({ dir: wdir, start: opt.start, live: opt.live })); } catch (e) {} };
const info = (msg) => { if (win && !win.isDestroyed()) win.webContents.send('sww:info', { dir: wdir, start: opt.start, live: opt.live, msg: msg || '' }); };
function readNewest(name) {
  const f = path.join(wdir, name);
  let st; try { st = fs.statSync(f); } catch (e) { return; }
  if (!st.isFile() || st.size < 1000) return;
  const sig = st.size + ':' + st.mtimeMs;
  if (lastSig[name] === sig) return;
  setTimeout(() => {
    try {
      const st2 = fs.statSync(f);
      if (st2.size !== st.size) return readNewest(name);   // Datei wird noch geschrieben
      const text = fs.readFileSync(f, 'utf8');
      JSON.parse(text);
      lastSig[name] = sig;
      if (!isGame(text)) return;
      if (win && !win.isDestroyed()) win.webContents.send('sww:file', { name, text, mtime: st2.mtimeMs });
    } catch (e) { info('Datei ' + name + ' konnte nicht gelesen werden.'); }
  }, 800);
}
function sendNow(name, force) {
  try {
    const f = path.join(wdir, name); const st = fs.statSync(f);
    const text = fs.readFileSync(f, 'utf8'); JSON.parse(text);
    lastSig[name] = st.size + ':' + st.mtimeMs;
    if (win && !win.isDestroyed()) win.webContents.send('sww:file', { name, text, mtime: st.mtimeMs, force: !!force });
  } catch (e) { info('Datei ' + name + ' konnte nicht gelesen werden.'); }
}
// Nur echte Spieldateien: im Ordner dürfen auch andere JSON-Dateien liegen (z. B. eine Sicherung von SW-Tool)
const isGame = (text) => /"unit_list"\s*:/.test(text) && !/^\s*\{\s*"swrp"/.test(text);
function newestJson() {
  let l = [];
  try { l = fs.readdirSync(wdir).filter((n) => /\.json$/i.test(n)).map((n) => { try { const st = fs.statSync(path.join(wdir, n)); return st.isFile() && st.size >= 1000 ? { n, t: st.mtimeMs } : null; } catch (e) { return null; } }).filter(Boolean); } catch (e) {}
  l.sort((a, b) => b.t - a.t);
  for (const x of l.slice(0, 15)) { try { if (isGame(fs.readFileSync(path.join(wdir, x.n), 'utf8'))) return x.n; } catch (e) {} }
  return '';
}
// LiveSync-Plugin des Exporters: einzelne Aenderungen (neue Rune, verkauft, aufgewertet ...) als kleine Dateien in <Ordner>/live
function sendLive(name) {
  if (liveSeen[name]) return;
  liveSeen[name] = 1;
  const f = path.join(liveDir(), name);
  setTimeout(() => {
    try {
      const text = fs.readFileSync(f, 'utf8'); const o = JSON.parse(text);
      if (win && !win.isDestroyed()) win.webContents.send('sww:live', { name, data: o, mtime: fs.statSync(f).mtimeMs });
    } catch (e) { delete liveSeen[name]; }
  }, 400);
}
function liveDir() {
  const a = path.join(wdir, 'live'), b = path.join(path.dirname(wdir), 'live');
  for (const d of [a, b]) { try { if (fs.statSync(d).isDirectory()) return d; } catch (e) {} }
  return a;
}
function liveExisting() {
  try { fs.readdirSync(liveDir()).filter((n) => /\.json$/i.test(n)).sort().slice(-500).forEach(sendLive); } catch (e) {}
}
function watchLive() {
  if (lwatcher || !wdir) return;
  const ld = liveDir();
  try { if (!fs.statSync(ld).isDirectory()) return; } catch (e) { return; }
  try { lwatcher = fs.watch(ld, (ev, name) => { if (name && /\.json$/i.test(name)) sendLive(name); }); lwatcher.on('error', () => { lwatcher = null; }); } catch (e) { lwatcher = null; }
}
function stopWatch() {
  clearInterval(poll); poll = null;
  if (lwatcher) { try { lwatcher.close(); } catch (e) {} } lwatcher = null; liveSeen = {}; if (watcher) { try { watcher.close(); } catch (e) {} } watcher = null; clearTimeout(timer); }
function startWatch(dir) {
  stopWatch(); wdir = dir || ''; lastSig = {};
  if (!wdir) { saveCfg(); return info(''); }
  try {
    // vorhandene Dateien nur merken, nicht einlesen: eingelesen wird erst, wenn der Exporter etwas Neues schreibt
    fs.readdirSync(wdir).filter((n) => /\.json$/i.test(n)).forEach((n) => { try { const st = fs.statSync(path.join(wdir, n)); lastSig[n] = st.size + ':' + st.mtimeMs; } catch (e) {} });
    if (!opt.live) { fs.readdirSync(wdir); saveCfg(); return info(''); }
    watcher = fs.watch(wdir, (ev, name) => { if (name === 'live') { watchLive(); liveExisting(); } if (name && /\.json$/i.test(name)) { clearTimeout(timer); timer = setTimeout(() => readNewest(name), 300); } });
    watchLive();
    poll = setInterval(() => { if (!wdir) return; watchLive(); liveExisting(); }, 3000);
    watcher.on('error', () => info('Ordner nicht mehr erreichbar.'));
    saveCfg(); info(fs.existsSync(liveDir()) ? 'Live-Ordner: ' + liveDir() : 'Noch kein Live-Ordner gefunden (LiveSync im Exporter eingeschaltet?)');
  } catch (e) { wdir = ''; saveCfg(); info('Ordner konnte nicht geoeffnet werden.'); }
}
let lang = 'de'; // kommt von der Seite (Optionen › Sprache)
ipcMain.on('sww:lang', (_e, l) => { lang = l === 'en' ? 'en' : 'de'; });
ipcMain.handle('sww:pick', async () => {
  const r = await dialog.showOpenDialog(win, { title: lang === 'en' ? 'Choose the JSON file of the SW Exporter (its folder will then be watched)' : 'JSON-Datei des SW-Exporters waehlen (ihr Ordner wird danach ueberwacht)', properties: ['openFile'], filters: [{ name: 'JSON', extensions: ['json'] }] });
  if (!r.canceled && r.filePaths[0]) { let d = path.dirname(r.filePaths[0]); const inLive = path.basename(d).toLowerCase() === 'live'; if (inLive) d = path.dirname(d); startWatch(d); if (wdir) { if (!inLive) sendNow(path.basename(r.filePaths[0]), true); else { const n = newestJson(); if (n) sendNow(n, false); } liveExisting(); } }
  return { dir: wdir };
});
ipcMain.handle('sww:pickDir', async () => {
  const r = await dialog.showOpenDialog(win, { title: lang === 'en' ? 'Choose the folder where the SW Exporter stores its JSON files' : 'Ordner wählen, in dem der SW-Exporter seine JSON-Dateien ablegt', defaultPath: wdir || undefined, properties: ['openDirectory'] });
  if (!r.canceled && r.filePaths[0]) { let d = r.filePaths[0]; if (path.basename(d).toLowerCase() === 'live') d = path.dirname(d); startWatch(d); if (wdir) { const n = newestJson(); if (n) sendNow(n, false); else info('Ordner gespeichert. Darin liegt noch keine Datei aus dem Spiel.'); if (opt.live) liveExisting(); } }
  return { dir: wdir, start: opt.start, live: opt.live };
});
ipcMain.handle('sww:opts', (e, o) => { ['start', 'live'].forEach((k) => { if (o && typeof o[k] === 'boolean') opt[k] = o[k]; }); if (wdir) startWatch(wdir); else saveCfg(); if (wdir && opt.live) liveExisting(); return { dir: wdir, start: opt.start, live: opt.live }; });
ipcMain.handle('sww:stop', () => { stopWatch(); wdir = ''; saveCfg(); return { dir: '' }; });
ipcMain.handle('sww:state', () => ({ dir: wdir, start: opt.start, live: opt.live }));

// ---- SWARFARM-Daten aktualisieren ----
// Einzige Internetverbindung der App, nur auf Knopfdruck: feste Adressen bei swarfarm.com, es wird nichts von dir gesendet.
// Die Seite rechnet die Antworten um; hier wird nur geladen und das Ergebnis in <Einstellungsordner>/swarfarm.json abgelegt.
const SWF_KINDS = ['monsters', 'skills', 'leader-skills', 'skill-effects', 'monster-sources', 'fusions'];
const swfFile = () => path.join(app.getPath('userData'), 'swarfarm.json');
const SWF_MAX = 40 * 1024 * 1024;
async function swfGet(url, max) {
  for (let n = 1; ; n++) {
    let r = null;
    try { r = await fetch(url, { redirect: 'error', signal: AbortSignal.timeout(60000), headers: { 'User-Agent': 'Mozilla/5.0 (private, non-commercial data client)' } }); } catch (e) { if (n >= 4) throw new Error('keine Verbindung zu SWARFARM'); }
    if (r && r.status === 404) return null;
    if (r && r.ok) { const b = Buffer.from(await r.arrayBuffer()); if (b.length > max) throw new Error('Antwort zu groß'); return b; }
    if (r && r.status !== 429 && r.status < 500) throw new Error('SWARFARM meldet Fehler ' + r.status);
    if (n >= 4) throw new Error('SWARFARM ist gerade überlastet (' + (r ? r.status : '-') + ')');
    const ra = r ? Number(r.headers.get('retry-after')) || 0 : 0;
    await new Promise((ok) => setTimeout(ok, Math.min(120, ra || 10 * n) * 1000));
  }
}
ipcMain.handle('swf:api', async (e, kind, page) => {
  if (SWF_KINDS.indexOf(kind) < 0 || !Number.isInteger(page) || page < 1 || page > 500) throw new Error('ungültige Anfrage');
  const b = await swfGet('https://swarfarm.com/api/v2/' + kind + '/?format=json&page=' + page, 20 * 1024 * 1024);
  if (!b) throw new Error('Seite nicht gefunden'); return b.toString('utf8');
});
ipcMain.handle('swf:img', async (e, kind, name) => {
  if ((kind !== 'monsters' && kind !== 'skills') || !/^[A-Za-z0-9_-]+\.png$/.test(String(name))) return '';
  const b = await swfGet('https://swarfarm.com/static/herders/images/' + kind + '/' + name, 2 * 1024 * 1024);
  return b && b.length > 100 ? 'data:image/png;base64,' + b.toString('base64') : '';
});
ipcMain.handle('swf:save', (e, text) => {
  text = String(text); if (text.length > SWF_MAX) throw new Error('Daten zu groß');
  JSON.parse(text);
  const f = swfFile(); fs.writeFileSync(f + '.neu', text); fs.renameSync(f + '.neu', f); return true;   // erst fertig schreiben, dann austauschen
});
ipcMain.on('swf:load', (e) => { try { e.returnValue = fs.readFileSync(swfFile(), 'utf8'); } catch (err) { e.returnValue = ''; } });

// ---- Schneller Suchkern (Rust-Hilfsprogramm) ----
// Das Hilfsprogramm rechnet die Optimizer-Suche; Electron reicht Aufträge weiter. Fehlt es oder fällt aus, rechnet die Seite wie bisher selbst (WebAssembly).
const { spawn } = require('child_process');
let hp = null, hbuf = Buffer.alloc(0), hpend = new Map(), hid = 0;
const HNAME = process.platform === 'win32' ? 'swopt-helper.exe' : 'swopt-helper';
const helperFile = () => [path.join(process.resourcesPath || '', HNAME), path.join(__dirname, HNAME)].find((p) => { try { return fs.statSync(p).isFile(); } catch (e) { return false; } });
function helperStart() {
  const f = helperFile(); if (!f) return null;
  const p = spawn(f, [], { stdio: ['pipe', 'pipe', 'ignore'], windowsHide: true });
  p.stdin.on('error', () => {});
  p.stdout.on('data', (d) => {
    hbuf = Buffer.concat([hbuf, d]);
    for (;;) {
      if (hbuf.length < 9) return;
      const n = hbuf.readUInt32LE(5); if (hbuf.length < 9 + n) return;
      const id = hbuf.readUInt32LE(0), st = hbuf[4], body = Buffer.from(hbuf.subarray(9, 9 + n));
      hbuf = hbuf.subarray(9 + n);
      const w = hpend.get(id); if (!w) continue; hpend.delete(id);
      if (st === 0) w.res(body); else w.rej(new Error(body.toString('utf8')));
    }
  });
  p.on('exit', () => { if (hp === p) hp = null; hbuf = Buffer.alloc(0); hpend.forEach((w) => w.rej(new Error('Suchkern beendet'))); hpend.clear(); });
  return p;
}
function hcall(op, payload) {
  if (!hp) hp = helperStart();
  if (!hp) return Promise.reject(new Error('Suchkern fehlt'));
  return new Promise((res, rej) => {
    const id = ++hid; hpend.set(id, { res, rej });
    const h = Buffer.alloc(9); h[0] = op; h.writeUInt32LE(id, 1); h.writeUInt32LE(payload.length, 5);
    hp.stdin.write(Buffer.concat([h, payload]));
  });
}
ipcMain.on('swn:ok', (e) => { e.returnValue = !!helperFile(); });
ipcMain.handle('swn:begin', () => hcall(1, Buffer.alloc(0)).then(() => null));
ipcMain.handle('swn:abort', () => hcall(2, Buffer.alloc(0)).then(() => null));
ipcMain.handle('swn:progress', () => hcall(3, Buffer.alloc(0)).then((b) => JSON.parse(b.toString('utf8'))));
// Karten suchen und testen: jeweils ein eigener kurzer Prozess, damit ein Absturz im Grafiktreiber weder die Suche noch die App trifft
const honce = (args, ms) => new Promise((res) => { const f = helperFile(); if (!f) { res(null); return; } require('child_process').execFile(f, args, { timeout: ms, windowsHide: true, killSignal: 'SIGKILL', maxBuffer: 1 << 22 }, (err, out) => { try { res(JSON.parse(String(out))); } catch (e) { res(null); } }); });
ipcMain.handle('swn:gpus', async () => (await honce(['--list', 'vulkan'], 15000)) || []);
ipcMain.handle('swn:gputest', (e, id, n) => (/^(cpu|vulkan:\d+)$/.test(String(id)) ? honce(['--test', String(id), String(Math.max(1, Math.min(64, Number(n) || 1)))], 45000) : null));
ipcMain.handle('swn:run', (e, id, text) => { const j = Buffer.alloc(4); j.writeUInt32LE(id >>> 0, 0); return hcall(4, Buffer.concat([j, Buffer.from(String(text), 'utf8')])); });
app.on('before-quit', () => { try { if (hp) hp.kill(); } catch (e) {} });

// Nur echte https-Adressen gehen an den Browser: andere Arten (file:, smb:, eigene Programm-Links) koennten sonst Programme starten
function openWeb(url) { try { const u = new URL(url); if (u.protocol === 'https:') shell.openExternal(u.href); } catch (e) {} }

function createWindow() {
  Menu.setApplicationMenu(null);
  win = new BrowserWindow({
    width: 1440, height: 950, backgroundColor: '#0f1218', title: 'SW-Tool',
    icon: path.join(__dirname, 'icon.png'),
    webPreferences: { contextIsolation: true, nodeIntegration: false, sandbox: false, spellcheck: false, preload: path.join(__dirname, 'preload.js') }
  });
  win.loadFile(path.join(__dirname, 'SW-Tool.html'));
  win.webContents.on('did-finish-load', () => { try { const c = JSON.parse(fs.readFileSync(cfgFile(), 'utf8')); opt = { start: c.start !== false, live: c.live !== false }; if (c.dir && !watcher) { startWatch(c.dir); const n = wdir && opt.start && newestJson(); if (n) sendNow(n, false); if (wdir && opt.live) setTimeout(liveExisting, 1500); } else info(''); } catch (e) { info(''); } });
  // Links nach aussen im normalen Browser oeffnen, nie in der App. Das Fenster selbst zeigt nur die eigene Seite, auch keine andere lokale Datei
  const own = require('url').pathToFileURL(path.join(__dirname, 'SW-Tool.html')).href;
  win.webContents.setWindowOpenHandler(({ url }) => { openWeb(url); return { action: 'deny' }; });
  win.webContents.on('will-navigate', (e, url) => { if (url.split(/[?#]/)[0] !== own) { e.preventDefault(); openWeb(url); } });
  win.webContents.on('before-input-event', (e, input) => {
    if (input.type === 'keyDown' && input.key === 'F12') win.webContents.toggleDevTools();
  });
}
app.whenReady().then(createWindow);
app.on('window-all-closed', () => app.quit());
