var CACHE_NAME = 'yaznot-1c4b7950';
var STT_RUNTIME_CACHE = 'yaznot-stt-runtime-v1';
var IS_DEV = CACHE_NAME === ('yaznot' + '-dev');

var CORE_ASSETS = [
  './',
  './index.html',
  './style.css',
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
  './icon-maskable-192.png',
  './icon-maskable-512.png',
  './apple-touch-icon.png',
  './favicon-32.png',
  './fonts/bricolage-latin-ext.woff2',
  './fonts/bricolage-latin.woff2',
  './fonts/jakarta-latin-ext.woff2',
  './fonts/jakarta-latin.woff2'
];

function isCacheable(res) {
  if (!res || !res.ok || res.status !== 200 || res.type !== 'basic') {
    return false;
  }
  var cc = res.headers && res.headers.get('cache-control');
  if (cc && cc.toLowerCase().indexOf('no-store') !== -1) {
    return false;
  }
  return true;
}

function safeCachePut(cache, req, res) {
  try {
    return cache.put(req, res).catch(function () {});
  } catch (e) {
    return Promise.resolve();
  }
}

function isSttRuntimeWasm(pathname) {
  return pathname.indexOf('/stt/ort-wasm') !== -1 && pathname.slice(-5) === '.wasm';
}

function isConfigRequest(pathname) {
  return pathname === '/config.json' || pathname.slice(-12) === '/config.json';
}

self.addEventListener('install', function (event) {
  event.waitUntil(
    caches.open(CACHE_NAME).then(function (cache) {
      return cache.addAll(CORE_ASSETS).then(function () {
        return cache.add('./config.json').catch(function () { return null; });
      });
    }).then(function () {
      // Activate immediately on first install or dev mode; upgrades wait for user-confirmed SKIP_WAITING.
      if (IS_DEV || !self.registration.active) {
        return self.skipWaiting();
      }
      return undefined;
    })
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

self.addEventListener('message', function (event) {
  if (event.data && event.data.type === 'SKIP_WAITING') {
    self.skipWaiting();
  }
});

self.addEventListener('fetch', function (event) {
  if (event.request.method !== 'GET') return;
  // Pass Range requests directly to network (critical for iOS Safari / WebKit media & audio).
  if (event.request.headers && event.request.headers.get('range')) return;
  var url = new URL(event.request.url);
  if (url.origin !== self.location.origin) return;
  if (
    url.searchParams.has('code') ||
    url.searchParams.has('error') ||
    url.searchParams.has('error_description') ||
    url.searchParams.has('access_token') ||
    url.searchParams.has('refresh_token') ||
    url.searchParams.get('type') === 'recovery'
  ) {
    return;
  }

  // Dedicated persistent cache for ONNX Runtime WASM (11.2 MB) so app deploys never break offline STT.
  if (isSttRuntimeWasm(url.pathname)) {
    event.respondWith(
      caches.open(STT_RUNTIME_CACHE).then(function (cache) {
        return cache.match(event.request).then(function (cached) {
          if (cached) return cached;
          return fetch(event.request).then(function (networkRes) {
            if (isCacheable(networkRes)) {
              safeCachePut(cache, event.request, networkRes.clone());
            }
            return networkRes;
          });
        });
      })
    );
    return;
  }

  // Navigation & config.json (plus dev mode): Network-First with clean offline fallback.
  if (IS_DEV || event.request.mode === 'navigate' || isConfigRequest(url.pathname)) {
    event.respondWith(
      caches.open(CACHE_NAME).then(function (cache) {
        return fetch(event.request).then(function (networkRes) {
          if (isCacheable(networkRes)) {
            safeCachePut(cache, event.request, networkRes.clone());
          }
          return networkRes;
        }).catch(function () {
          return cache.match(event.request).then(function (cached) {
            if (cached) return cached;
            if (event.request.mode === 'navigate') {
              return cache.match(event.request, { ignoreSearch: true }).then(function (noSearch) {
                if (noSearch) return noSearch;
                return cache.match('./index.html').then(function (idx) {
                  return idx || cache.match('./').then(function (root) {
                    return root || Response.error();
                  });
                });
              });
            }
            return Response.error();
          });
        });
      })
    );
    return;
  }

  // Production versioned app-shell assets (WASM, JS, CSS, icons): Cache-First for instant cold start.
  event.respondWith(
    caches.open(CACHE_NAME).then(function (cache) {
      return cache.match(event.request).then(function (cached) {
        if (cached) return cached;
        return fetch(event.request).then(function (networkRes) {
          if (isCacheable(networkRes)) {
            safeCachePut(cache, event.request, networkRes.clone());
          }
          return networkRes;
        }).catch(function () {
          return Response.error();
        });
      });
    })
  );
});
