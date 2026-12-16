/* global ort, duyuCoreWasm */
importScripts('ort.wasm.min.js');
importScripts('duyu_core_wasm.js');

var SR = 16000, TAIL_PAD_S = 0.4, NEG = -1e30;
var state = null, initPromise = null, queue = Promise.resolve();
var uiLang = (function () {
  try {
    var nav = String((self.navigator && self.navigator.language) || 'tr').toLowerCase();
    return nav.indexOf('tr') === 0 ? 'tr' : 'en';
  } catch (e) {
    return 'tr';
  }
})();

function setUiLang(lang) {
  if (lang === 'tr' || lang === 'en') uiLang = lang;
}

function tr(trText, enText) {
  return uiLang === 'en' ? enText : trText;
}

function post(m) { self.postMessage(m); }
function prog(id, v, l) { post({ type: 'progress', id: id, value: Math.max(0, Math.min(1, v)), label: l }); }

async function init(msg) {
  setUiLang(msg && msg.uiLang);
  if (state) return { ms: 0 };
  if (initPromise) return initPromise;
  initPromise = (async function () {
    var t0 = Date.now(), f = msg.files;
    ort.env.wasm.numThreads = msg.threads || 1;
    ort.env.wasm.simd = true;
    ort.env.wasm.wasmPaths = new URL('./', self.location.href).href;
    ort.env.logLevel = 'error';
    await duyuCoreWasm({ module_or_path: new URL('duyu_core_wasm_bg.wasm', self.location.href) });
    if (f.ortWasm) { ort.env.wasm.wasmBinary = new Uint8Array(f.ortWasm); f.ortWasm = null; }
    var sessions = {}, names = ['pre', 'pass', 'post', 'decoder'];
    for (var i = 0; i < names.length; i++) {
      prog(null, i / 5, tr('Ses motoru hazırlanıyor...', 'Preparing speech engine...') + ' (' + (i + 1) + '/4)');
      sessions[names[i]] = await ort.InferenceSession.create(new Uint8Array(f[names[i]]), {
        executionProviders: ['wasm'], graphOptimizationLevel: 'all'
      });
      f[names[i]] = null;
    }
    prog(null, 0.9, tr('Ses tanıma modeli yükleniyor...', 'Loading speech model...'));
    var zf = duyuCoreWasm.unzip_entries_wasm(new Uint8Array(f.fbank));
    var zp = duyuCoreWasm.unzip_entries_wasm(new Uint8Array(f.passes));
    var win = duyuCoreWasm.parse_npy_wasm(zf['window.npy']), mel = duyuCoreWasm.parse_npy_wasm(zf['mel.npy']);
    var gates = duyuCoreWasm.parse_npy_wasm(zp['gates.npy']), embed = duyuCoreWasm.parse_npy_wasm(zp['pass_embed.npy']);
    var meta = JSON.parse(new TextDecoder('utf-8').decode(new Uint8Array(f.engine)));
    var lang = meta.lang || {}, style = meta.style || {};
    var ctrl = Object.keys(lang).map(function (k) { return lang[k]; }).concat(Object.keys(style).map(function (k) { return style[k]; }));
    state = {
      sessions: sessions,
      fbank: new duyuCoreWasm.WasmFbank(Float64Array.from(win.data), Float64Array.from(mel.data), mel.shape[0], mel.shape[1]),
      spm: new duyuCoreWasm.WasmSpeechPieces(new Uint8Array(f.spm)),
      gates: Float32Array.from(gates.data),
      passEmbed: Float32Array.from(embed.data),
      passCount: embed.shape[0],
      sp: {
        pad: meta.pad, bos: meta.bos, eos: meta.eos, lang: lang,
        langIds: Object.keys(lang).map(function (k) { return lang[k]; }).sort(function (a, b) { return a - b; }),
        styleCased: style.cased, control: Int32Array.from(ctrl), maxPos: meta.max_positions || 448
      }
    };
    prog(null, 1, tr('Hazır', 'Ready'));
    return { ms: Date.now() - t0 };
  })().catch(function (e) { initPromise = null; throw e; });
  return initPromise;
}

async function runChunk(audio, msg, onFrac) {
  var padded = new Float32Array(audio.length + Math.round(TAIL_PAD_S * SR));
  padded.set(audio);
  var feats = state.fbank.compute(padded), T = feats.frames;
  if (T < 1) throw new Error(tr('Ses çok kısa', 'Audio is too short'));
  onFrac(0.03, tr('Ses çözümleniyor...', 'Decoding audio...'));
  var x = (await state.sessions.pre.run({ feats: new ort.Tensor('float32', feats.data, [1, T, 160]) })).x;
  var Tp = x.dims[1], D = x.dims[2], cur = new Float32Array(x.data);
  for (var p = 0; p < state.passCount; p++) {
    var inp = new Float32Array(Tp * D), eb = p * D;
    for (var fr = 0; fr < Tp; fr++) for (var d = 0; d < D; d++) inp[fr * D + d] = cur[fr * D + d] + state.passEmbed[eb + d];
    var y = (await state.sessions.pass.run({ x: new ort.Tensor('float32', inp, [1, Tp, D]) })).y;
    if (p === 0) cur.set(y.data);
    else { var g = state.gates[p]; for (var i = 0; i < cur.length; i++) cur[i] += g * (y.data[i] - cur[i]); }
    onFrac(0.05 + 0.5 * (p + 1) / state.passCount, tr('Ses işleniyor...', 'Processing audio...'));
  }
  var logpT = (await state.sessions.post.run({ x: new ort.Tensor('float32', cur, [1, Tp, D]) })).log_probs;
  var logp = logpT.data, V = logpT.dims[2], sp = state.sp;
  var ctcSeq = duyuCoreWasm.ctc_greedy_ids_wasm(logp, Tp, V, sp.pad);
  if (msg.mode === 'ctc') { onFrac(0.95, tr('Yazıya çevriliyor...', 'Transcribing...')); return state.spm.decode(ctcSeq, sp.control); }

  var K = msg.beam || 5, nPrefix = 3, lang = msg.lang === undefined ? 'mix' : msg.lang;
  var langForced = Int32Array.from(lang === null ? sp.langIds : [sp.lang[lang]]);
  var maxLen = Math.min(sp.maxPos - 4, 8 + Math.floor(Tp / 3), Math.floor(1.5 * ctcSeq.length + (ctcSeq.length < 8 ? 4 : 10)));
  var maxT = maxLen + nPrefix - 1, stride = maxT + 2;
  var tokens = new Int32Array(K * stride), lens = new Int32Array(K).fill(1), scores = new Float32Array(K).fill(NEG), finished = new Uint8Array(K);
  for (var k = 0; k < K; k++) tokens[k] = sp.bos;
  scores[0] = 0;
  var mem = new ort.Tensor('float32', cur, [1, Tp, 256]);
  for (var t = 0; t < maxT; t++) {
    var L = lens[0], toks = new BigInt64Array(K * L);
    for (k = 0; k < K; k++) for (var j = 0; j < L; j++) toks[k * L + j] = BigInt(tokens[k * stride + j]);
    var logits = (await state.sessions.decoder.run({ tokens: new ort.Tensor('int64', toks, [K, L]), memory: mem })).logits.data;
    var step = duyuCoreWasm.beam_step_wasm(logits, tokens, lens, finished, scores, K, L, V, stride, t, sp.pad, sp.bos, sp.eos, sp.styleCased, sp.control, langForced);
    tokens = step.tokens; lens = step.lens; finished = step.finished; scores = step.scores;
    if (t % 4 === 3) onFrac(0.55 + 0.42 * (t + 1) / maxT, tr('Yazıya çevriliyor...', 'Transcribing...'));
    if (t >= nPrefix && step.allDone) break;
  }
  var fin = duyuCoreWasm.beam_finalize_wasm(tokens, lens, scores, stride, nPrefix, K, sp.pad, sp.eos, logp, Tp, V, ctcSeq, 0.3);
  return state.spm.decode(fin.ids, sp.control);
}

async function transcribe(msg) {
  setUiLang(msg && msg.uiLang);
  if (!state) throw new Error(tr('Ses motoru hazır değil', 'Speech engine is not ready'));
  var audio = msg.audio;
  if (!audio || !audio.length) throw new Error(tr('Ses verisi boş', 'Audio data is empty'));
  var t0 = Date.now(), seconds = audio.length / SR;
  var bounds = duyuCoreWasm.chunk_bounds_wasm(audio, 25, 30, 4, SR), nParts = bounds.length >> 1, texts = [];
  for (var i = 0; i < nParts; i++) {
    var sfx = nParts > 1 ? ' (' + (i + 1) + '/' + nParts + ')' : '';
    var txt = await runChunk(audio.subarray(bounds[i * 2], bounds[i * 2 + 1]), msg, (function (base, span, s) {
      return function (f, l) { prog(msg.id, base + span * f, l + s); };
    })(i / nParts, 1 / nParts, sfx));
    if (txt) texts.push(txt);
  }
  prog(msg.id, 1, tr('Tamamlandı', 'Done'));
  return { text: texts.join(' ').replace(/\s+/g, ' ').trim(), ms: Date.now() - t0, seconds: seconds, chunks: nParts };
}

self.onmessage = function (e) {
  var m = e.data || {};
  if (m.type === 'dispose') { state = null; initPromise = null; post({ type: 'disposed' }); return; }
  queue = queue.then(async function () {
    try {
      if (m.type === 'init') post({ type: 'ready', ms: (await init(m)).ms });
      else if (m.type === 'transcribe') {
        var r = await transcribe(m);
        post({ type: 'result', id: m.id, text: r.text, ms: r.ms, rtf: r.seconds ? r.ms / 1000 / r.seconds : null, seconds: r.seconds, chunks: r.chunks });
      }
    } catch (err) { post({ type: 'error', id: m.id || null, message: (err && err.message) || String(err) }); }
  });
};
