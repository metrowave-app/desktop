/* MetroWave Desktop - keeps artwork for offline use. The interface itself is part of the program. */
const IMAGES = 'metrowave-images';
const ART = /(^|\.)(sndcdn\.com|ytimg\.com|googleusercontent\.com|ggpht\.com|scdn\.co|spotifycdn\.com)$/;

self.addEventListener('install', () => self.skipWaiting());
self.addEventListener('activate', (e) => e.waitUntil(self.clients.claim()));

async function image(request) {
  const cache = await caches.open(IMAGES);
  const hit = await cache.match(request);
  if (hit) return hit;
  const response = await fetch(request);
  if (response.ok || response.type === 'opaque') {
    await cache.put(request, response.clone()).catch(() => {});
    const keys = await cache.keys();
    if (keys.length > 800) await Promise.all(keys.slice(0, 100).map((k) => cache.delete(k)));
  }
  return response;
}
self.addEventListener('fetch', (e) => {
  const { request } = e;
  if (request.method !== 'GET') return;
  const url = new URL(request.url);
  const art = request.destination === 'image' && ART.test(url.hostname);
  if (art || (url.origin === location.origin && url.pathname === '/api/img')) e.respondWith(image(request));
});
