const { contextBridge, ipcRenderer } = require('electron');
// Bruecke zur Seite: Ordner waehlen/ueberwachen. Es wird nur Text einer JSON-Datei weitergegeben.
contextBridge.exposeInMainWorld('swWatch', {
  pick: () => ipcRenderer.invoke('sww:pick'),
  pickDir: () => ipcRenderer.invoke('sww:pickDir'),
  opts: (o) => ipcRenderer.invoke('sww:opts', { start: o && o.start, live: o && o.live }),
  stop: () => ipcRenderer.invoke('sww:stop'),
  state: () => ipcRenderer.invoke('sww:state'),
  onFile: (cb) => ipcRenderer.on('sww:file', (_e, f) => cb(f)),
  onLive: (cb) => ipcRenderer.on('sww:live', (_e, f) => cb(f)),
  onInfo: (cb) => ipcRenderer.on('sww:info', (_e, i) => cb(i))
});

// Gewählte Sprache der Oberfläche, für die Titel der Dateidialoge
contextBridge.exposeInMainWorld('swApp', { lang: (l) => ipcRenderer.send('sww:lang', l === 'en' ? 'en' : 'de') });

// SWARFARM-Daten: laden (nur auf Knopfdruck), ablegen und beim Start zurückgeben
contextBridge.exposeInMainWorld('swSwf', {
  api: (kind, page) => ipcRenderer.invoke('swf:api', kind, page),
  img: (kind, name) => ipcRenderer.invoke('swf:img', kind, name),
  save: (text) => ipcRenderer.invoke('swf:save', text),
  load: () => ipcRenderer.sendSync('swf:load')
});

// Schneller Suchkern (nur wenn das Hilfsprogramm mitgeliefert ist); die Seite benutzt sonst ihren eigenen WebAssembly-Kern
if (ipcRenderer.sendSync('swn:ok')) {
  contextBridge.exposeInMainWorld('swNative', {
    begin: () => ipcRenderer.invoke('swn:begin'),
    abort: () => ipcRenderer.invoke('swn:abort'),
    gpus: () => ipcRenderer.invoke('swn:gpus'),
    gpuTest: (id, n) => ipcRenderer.invoke('swn:gputest', id, n),
    progress: () => ipcRenderer.invoke('swn:progress'),
    run: (id, text) => ipcRenderer.invoke('swn:run', id, text).then((b) => b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength))
  });
}
