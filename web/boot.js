(function () {
  function detectLang() {
    try {
      var saved = localStorage.getItem('yaznot_lang');
      if (saved === 'en' || saved === 'tr') return saved;
    } catch (e) {}
    try {
      var nav = String(navigator.language || 'tr').toLowerCase();
      return nav.indexOf('tr') === 0 ? 'tr' : 'en';
    } catch (e) {
      return 'tr';
    }
  }

  var lang = detectLang();
  try {
    document.documentElement.lang = lang;
    document.documentElement.dataset.lang = lang;
  } catch (e) {}

  var STRINGS = lang === 'en'
    ? {
        title: 'Could not load YazNot',
        wasmLoader: 'WASM loader (pkg/yaznot_app.js) failed to load.',
        networkError: 'network error',
        reload: 'Reload'
      }
    : {
        title: 'YazNot yüklenemedi',
        wasmLoader: 'WASM başlatıcı (pkg/yaznot_app.js) yüklenemedi.',
        networkError: 'ağ hatası',
        reload: 'Yeniden dene'
      };

  function showBootError(msg) {
    var el = document.getElementById('app');
    if (!el) return;
    el.textContent = '';
    var box = document.createElement('div');
    box.className = 'boot-error';
    var h = document.createElement('strong');
    h.textContent = STRINGS.title;
    var p = document.createElement('p');
    p.textContent = msg;
    var btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'boot-error-btn';
    btn.textContent = STRINGS.reload;
    btn.addEventListener('click', function () {
      try { location.reload(); } catch (e) {}
    });
    box.appendChild(h);
    box.appendChild(p);
    box.appendChild(btn);
    el.appendChild(box);
  }

  if (typeof yaznotAppWasm !== 'function') {
    showBootError(STRINGS.wasmLoader);
    return;
  }

  fetch('pkg/yaznot_app_bg.wasm')
    .then(function (res) {
      if (!res || !res.ok) {
        throw new Error('WASM HTTP ' + (res ? res.status : STRINGS.networkError));
      }
      return yaznotAppWasm({ module_or_path: res });
    })
    .catch(function (err) {
      showBootError((err && err.message) || String(err));
    });
})();
