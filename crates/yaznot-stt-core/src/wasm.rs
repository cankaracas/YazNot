//! Zero-bundler `wasm-bindgen` bindings (`--target no-modules`) for `ui/stt/ds-core.js` and `ds-worker.js`.

use js_sys::{Float32Array, Int32Array, Object, Reflect, Uint8Array, Uint32Array};
use wasm_bindgen::prelude::*;

use crate::audio;
use crate::ctc;
use crate::decode;
use crate::fbank::Fbank;
use crate::npz::{self, NpyData};
use crate::spm::SpeechPieces;

#[wasm_bindgen]
pub struct WasmFbank {
    inner: Fbank,
}

#[wasm_bindgen]
impl WasmFbank {
    #[wasm_bindgen(constructor)]
    pub fn new(
        window: &[f64],
        mel: &[f64],
        mel_rows: usize,
        mel_cols: usize,
    ) -> Result<Self, JsValue> {
        let inner = Fbank::new(window.to_vec(), mel.to_vec(), mel_rows, mel_cols)
            .map_err(|e| JsValue::from_str(&e))?;
        Ok(Self { inner })
    }

    pub fn compute(&self, wav: &[f32]) -> Result<JsValue, JsValue> {
        let res = self.inner.compute(wav);
        let obj = Object::new();
        let data = Float32Array::from(res.data.as_slice());
        Reflect::set(&obj, &JsValue::from_str("data"), &data)?;
        Reflect::set(
            &obj,
            &JsValue::from_str("frames"),
            &JsValue::from_f64(res.frames as f64),
        )?;
        Ok(obj.into())
    }
}

#[wasm_bindgen]
pub struct WasmSpeechPieces {
    inner: SpeechPieces,
}

#[wasm_bindgen]
impl WasmSpeechPieces {
    #[wasm_bindgen(constructor)]
    pub fn new(buf: &[u8]) -> Result<Self, JsValue> {
        let inner = SpeechPieces::from_bytes(buf).map_err(|e| JsValue::from_str(&e))?;
        Ok(Self { inner })
    }

    pub fn len(&self) -> usize {
        self.inner.pieces.len()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.pieces.is_empty()
    }

    pub fn decode(&self, ids: &[i32], control: &[i32]) -> String {
        self.inner.decode(ids, control)
    }
}

#[wasm_bindgen]
pub fn parse_npy_wasm(buf: &[u8]) -> Result<JsValue, JsValue> {
    let arr = npz::parse_npy(buf).map_err(|e| JsValue::from_str(&e))?;
    let obj = Object::new();
    match arr.data {
        NpyData::F32(v) => {
            Reflect::set(
                &obj,
                &JsValue::from_str("data"),
                &Float32Array::from(v.as_slice()),
            )?;
        }
        NpyData::F64(v) => {
            Reflect::set(
                &obj,
                &JsValue::from_str("data"),
                &js_sys::Float64Array::from(v.as_slice()),
            )?;
        }
    }
    let shape: Vec<u32> = arr.shape.into_iter().map(|s| s as u32).collect();
    Reflect::set(
        &obj,
        &JsValue::from_str("shape"),
        &Uint32Array::from(shape.as_slice()),
    )?;
    Ok(obj.into())
}

#[wasm_bindgen]
pub fn unzip_entries_wasm(buf: &[u8]) -> Result<JsValue, JsValue> {
    let entries = npz::unzip_entries(buf).map_err(|e| JsValue::from_str(&e))?;
    let obj = Object::new();
    for (name, bytes) in entries {
        Reflect::set(
            &obj,
            &JsValue::from_str(&name),
            &Uint8Array::from(bytes.as_slice()),
        )?;
    }
    Ok(obj.into())
}

#[wasm_bindgen]
pub fn ctc_greedy_ids_wasm(logp: &[f32], t: usize, v: usize, blank: i32) -> Int32Array {
    let ids = ctc::ctc_greedy_ids(logp, t, v, blank);
    Int32Array::from(ids.as_slice())
}

#[wasm_bindgen]
pub fn ctc_nll_wasm(logp: &[f32], t: usize, v: usize, seq: &[i32], blank: i32) -> f64 {
    ctc::ctc_nll(logp, t, v, seq, blank)
}

#[wasm_bindgen]
pub fn is_runaway_wasm(seq: &[i32], ctc_len: usize) -> bool {
    decode::is_runaway(seq, ctc_len)
}

#[wasm_bindgen]
pub fn chunk_bounds_wasm(
    audio_samples: &[f32],
    max_s: f64,
    limit_s: f64,
    search_s: f64,
    sr: usize,
) -> Uint32Array {
    let bounds = audio::chunk_bounds(audio_samples, max_s, limit_s, search_s, sr);
    let mut flat = Vec::with_capacity(bounds.len() * 2);
    for (a, b) in bounds {
        flat.push(a as u32);
        flat.push(b as u32);
    }
    Uint32Array::from(flat.as_slice())
}

#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn beam_step_wasm(
    logits: &[f32],
    tokens: &[i32],
    lens: &[i32],
    finished: &[u8],
    scores: &[f32],
    k_beams: usize,
    seq_len: usize,
    vocab: usize,
    stride: usize,
    step_t: usize,
    pad: i32,
    bos: i32,
    eos: i32,
    style_cased: i32,
    control: &[i32],
    lang_forced: &[i32],
) -> Result<JsValue, JsValue> {
    let res = decode::beam_step(
        logits,
        tokens,
        lens,
        finished,
        scores,
        k_beams,
        seq_len,
        vocab,
        stride,
        step_t,
        pad,
        bos,
        eos,
        style_cased,
        control,
        lang_forced,
    );
    let obj = Object::new();
    Reflect::set(
        &obj,
        &JsValue::from_str("tokens"),
        &Int32Array::from(res.tokens.as_slice()),
    )?;
    Reflect::set(
        &obj,
        &JsValue::from_str("lens"),
        &Int32Array::from(res.lens.as_slice()),
    )?;
    Reflect::set(
        &obj,
        &JsValue::from_str("finished"),
        &Uint8Array::from(res.finished.as_slice()),
    )?;
    Reflect::set(
        &obj,
        &JsValue::from_str("scores"),
        &Float32Array::from(res.scores.as_slice()),
    )?;
    Reflect::set(
        &obj,
        &JsValue::from_str("allDone"),
        &JsValue::from_bool(res.all_done),
    )?;
    Ok(obj.into())
}

#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn beam_finalize_wasm(
    tokens: &[i32],
    lens: &[i32],
    scores: &[f32],
    stride: usize,
    n_prefix: usize,
    k_beams: usize,
    pad: i32,
    eos: i32,
    logp: &[f32],
    t_steps: usize,
    vocab: usize,
    ctc_seq: &[i32],
    ctc_weight: f64,
) -> Result<JsValue, JsValue> {
    let res = decode::beam_finalize(
        tokens, lens, scores, stride, n_prefix, k_beams, pad, eos, logp, t_steps, vocab, ctc_seq,
        ctc_weight,
    );
    let obj = Object::new();
    Reflect::set(
        &obj,
        &JsValue::from_str("ids"),
        &Int32Array::from(res.ids.as_slice()),
    )?;
    Reflect::set(
        &obj,
        &JsValue::from_str("lang"),
        &JsValue::from_f64(f64::from(res.lang)),
    )?;
    Ok(obj.into())
}
