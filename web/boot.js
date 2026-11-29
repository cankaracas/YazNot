yaznotAppWasm({ module_or_path: fetch('pkg/yaznot_app_bg.wasm') }).catch(function (err) {
  var el = document.getElementById('app');
  if (el) el.textContent = 'Uygulama yuklenemedi: ' + ((err && err.message) || err);
});
