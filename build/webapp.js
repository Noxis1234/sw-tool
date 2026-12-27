// Web-App (GitHub Pages): Installieren, Offline-Betrieb, Aktualisierung. In der PC-App und beim Öffnen als Datei passiert hier nichts.
(function () {
  if (location.protocol !== 'https:' && location.hostname !== 'localhost') return;
  if (!/\/dist\/SW-Tool\.html$/.test(location.pathname) || !('serviceWorker' in navigator)) return;
  window.SW_WEBAPP = true; // Optionen zeigen dann, wie man das Symbol anlegt
  addEventListener('beforeinstallprompt', function (e) { e.preventDefault(); }); // Chrome soll die Installation nicht von selbst anbieten
  var add = function (rel, href) { var l = document.createElement('link'); l.rel = rel; l.href = href; document.head.appendChild(l); };
  add('manifest', '../manifest.webmanifest'); add('apple-touch-icon', '../web/icon-180.png');
  navigator.serviceWorker.register('../sw.js').catch(function () {});
  if (navigator.storage && navigator.storage.persist) navigator.storage.persist().catch(function () {});
  // Neue Version: erst die kleine Datei VERSION ansehen, die große Seite nur bei Bedarf laden
  var busy = false;
  var check = function () {
    if (busy || !navigator.onLine) return; busy = true;
    fetch('../VERSION?t=' + Date.now(), { cache: 'no-store' }).then(function (r) { return r.ok ? r.text() : ''; }).then(function (v) {
      v = v.trim(); if (!/^\d+(\.\d+)+$/.test(v) || v === window.SW_VERSION) return;
      return fetch('SW-Tool.html', { cache: 'reload' }).then(function (r) {
        if (!r.ok) return;
        return r.clone().text().then(function (t) {
          if (t.indexOf('window.SW_VERSION = "' + v + '"') < 0) return; // noch nicht überall verteilt: beim nächsten Mal
          return caches.open('sw-tool').then(function (c) { return c.put(new URL('SW-Tool.html', location.href).href, r); }).then(function () { bar(v); });
        });
      });
    }).catch(function () {}).then(function () { busy = false; });
  };
  var bar = function (v) {
    if (document.getElementById('sw-neu')) return;
    var T = window.swT || function (x) { return x; }, b = document.createElement('button'); b.id = 'sw-neu'; b.type = 'button';
    b.textContent = T('Neue Version laden'); b.title = v;
    b.style.cssText = 'position:fixed;left:50%;transform:translateX(-50%);top:calc(8px + env(safe-area-inset-top));z-index:90;min-height:44px;padding:0 18px;border-radius:22px;border:1px solid #3fb86a;background:#1f3a2b;color:#a6efc0;font:700 14px Inter,system-ui,sans-serif;box-shadow:0 6px 20px rgba(0,0,0,.5)';
    b.onclick = function () { location.reload(); };
    document.body.appendChild(b);
  };
  setTimeout(check, 4000);
  document.addEventListener('visibilitychange', function () { if (document.visibilityState === 'visible') check(); });
})();
