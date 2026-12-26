// Service worker of the web app: makes SW-Tool work offline. New versions are fetched by build/webapp.js.
const CACHE = 'sw-tool', PAGE = new URL('dist/SW-Tool.html', self.registration.scope).href;
const FILES = [PAGE, 'manifest.webmanifest', 'web/icon-180.png', 'web/icon-192.png', 'web/icon-512.png', 'web/icon-maskable.png'];
self.addEventListener('install', (e) => { e.waitUntil(caches.open(CACHE).then((c) => c.addAll(FILES)).then(() => self.skipWaiting())); });
self.addEventListener('activate', (e) => { e.waitUntil(self.clients.claim()); });
self.addEventListener('fetch', (e) => {
  const u = new URL(e.request.url);
  if (e.request.method !== 'GET' || u.origin !== location.origin || u.pathname.endsWith('/VERSION') || e.request.cache === 'reload') return;
  const key = u.origin + u.pathname, isApp = e.request.mode === 'navigate' && (key === PAGE || key === self.registration.scope || key === self.registration.scope + 'index.html');
  if (isApp && key !== PAGE) { e.respondWith(Response.redirect(PAGE)); return; }
  e.respondWith(caches.open(CACHE).then((c) => c.match(key)).then((r) => r || fetch(e.request)));
});
