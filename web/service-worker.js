var CACHE_NAME = 'yaznot-app-v1';
var ASSETS = [
  './',
  './index.html',
  './style.css',
  './config.json',
  './boot.js',
  './pkg/yaznot_app.js',
  './pkg/yaznot_app_bg.wasm',
  './stt/stt-worker.js',
  './stt/duyu_core_wasm.js',
  './stt/duyu_core_wasm_bg.wasm',
  './stt/ort.wasm.min.js',
  './stt/ort-wasm-simd-threaded.mjs',
  './manifest.json',
  './logo-mark.png',
  './icon-192.png',
  './icon-512.png',
  './icon-maskable-512.png',
  './apple-touch-icon.png',
  './favicon-32.png'
];

self.addEventListener('install', function (event) {
  event.waitUntil(
    caches.open(CACHE_NAME).then(function (cache) {
      return Promise.all(ASSETS.map(function (url) {
        return cache.add(url).catch(function () { return null; });
      }));
    }).then(function () { return self.skipWaiting(); })
  );
});

self.addEventListener('activate', function (event) {
  event.waitUntil(
    caches.keys().then(function (keys) {
      return Promise.all(
        keys.filter(function (k) {
          return k !== CACHE_NAME && k.indexOf('yaznot-stt-') !== 0;
        }).map(function (k) {
          return caches.delete(k);
        })
      );
    }).then(function () { return self.clients.claim(); })
  );
});

self.addEventListener('fetch', function (event) {
  if (event.request.method !== 'GET') return;
  var url = new URL(event.request.url);
  if (url.origin !== self.location.origin) return;
  if (
    url.searchParams.has('code') ||
    url.searchParams.has('error') ||
    url.search.indexOf('?code=') !== -1 ||
    url.search.indexOf('?error=') !== -1 ||
    url.hash.indexOf('access_token=') !== -1 ||
    event.request.url.indexOf('access_token=') !== -1
  ) {
    return;
  }

  event.respondWith(
    caches.open(CACHE_NAME).then(function (cache) {
      return fetch(event.request).then(function (networkRes) {
        if (networkRes && networkRes.ok) {
          cache.put(event.request, networkRes.clone());
        }
        return networkRes;
      }).catch(function () {
        return cache.match(event.request).then(function (cached) {
          if (cached) return cached;
          if (event.request.mode === 'navigate') return cache.match('./index.html');
          return Response.error();
        });
      });
    })
  );
});
