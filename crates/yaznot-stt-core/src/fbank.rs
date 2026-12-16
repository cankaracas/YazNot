//! Kaldi-compatible 80-mel log Fbank extractor (`features.py` / `ds-core.js`).

use std::f64::consts::PI;

use crate::{EPS, HOP, NFFT, WIN};

/// Precomputed radix-2 FFT tables for power-of-two lengths (default 512).
#[derive(Debug, Clone)]
pub struct Radix2Fft {
    n: usize,
    rev: Vec<usize>,
    cos: Vec<f64>,
    sin: Vec<f64>,
}

impl Radix2Fft {
    pub fn new(n: usize) -> Result<Self, String> {
        if n == 0 || !n.is_power_of_two() {
            return Err("Error: FFT boyutu 2^n olmalı".to_string());
        }
        let levels = n.trailing_zeros() as usize;
        let mut rev = vec![0usize; n];
        for (i, slot) in rev.iter_mut().enumerate() {
            let mut x = i;
            let mut r = 0usize;
            for _ in 0..levels {
                r = (r << 1) | (x & 1);
                x >>= 1;
            }
            *slot = r;
        }
        let half = n / 2;
        let mut cos = Vec::with_capacity(half);
        let mut sin = Vec::with_capacity(half);
        for k in 0..half {
            let angle = -2.0 * PI * (k as f64) / (n as f64);
            cos.push(angle.cos());
            sin.push(angle.sin());
        }
        Ok(Self { n, rev, cos, sin })
    }

    pub fn forward(&self, input: &[f64], re: &mut [f64], im: &mut [f64]) {
        let n = self.n;
        for (i, &val) in input.iter().enumerate().take(n) {
            let r = self.rev[i];
            re[r] = val;
            im[r] = 0.0;
        }
        let mut size = 2usize;
        while size <= n {
            let half = size >> 1;
            let step = n / size;
            let mut start = 0usize;
            while start < n {
                let mut t = 0usize;
                for k in 0..half {
                    let a = start + k;
                    let b = a + half;
                    let tr = re[b] * self.cos[t] - im[b] * self.sin[t];
                    let ti = re[b] * self.sin[t] + im[b] * self.cos[t];
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                    t += step;
                }
                start += size;
            }
            size <<= 1;
        }
    }
}

#[derive(Debug, Clone)]
pub struct FbankOutput {
    pub data: Vec<f32>,
    pub frames: usize,
}

#[derive(Debug, Clone)]
pub struct Fbank {
    window: Vec<f64>,
    /// Pre-transposed sparse non-zero mel bands: `(mel_idx, start_r, weights)`.
    mel_bands: Vec<(usize, Vec<f64>)>,
    mel_cols: usize,
    fft: Radix2Fft,
}

impl Fbank {
    pub fn new(
        window: Vec<f64>,
        mel: Vec<f64>,
        mel_rows: usize,
        mel_cols: usize,
    ) -> Result<Self, String> {
        if window.len() < WIN {
            return Err("Error: fbank: window boyutu yetersiz".to_string());
        }
        if mel_rows > NFFT / 2 + 1 {
            return Err("Error: fbank: mel satır sayısı FFT boyutunu aşıyor".to_string());
        }
        if mel_rows
            .checked_mul(mel_cols)
            .is_none_or(|needed| mel.len() < needed)
        {
            return Err("Error: fbank: mel matrisi boyutu yetersiz".to_string());
        }
        // Transpose mel (mel_rows x mel_cols) and trim leading/trailing exact zeros per mel bin.
        let mut mel_bands = Vec::with_capacity(mel_cols);
        for m in 0..mel_cols {
            let mut first = mel_rows;
            let mut last = 0usize;
            for r in 0..mel_rows {
                if mel[r * mel_cols + m] != 0.0 {
                    if first == mel_rows {
                        first = r;
                    }
                    last = r + 1;
                }
            }
            if first < last {
                let mut weights = Vec::with_capacity(last - first);
                for r in first..last {
                    weights.push(mel[r * mel_cols + m]);
                }
                mel_bands.push((first, weights));
            } else {
                mel_bands.push((0, Vec::new()));
            }
        }
        Ok(Self {
            window,
            mel_bands,
            mel_cols,
            fft: Radix2Fft::new(NFFT)?,
        })
    }

    /// Compute `(T', 160)` float32 stacked log-mel features from 16 kHz mono float32 audio.
    pub fn compute(&self, wav: &[f32]) -> FbankOutput {
        let len = wav.len().max(WIN);
        let frames = ((len - WIN) / HOP + 1).max(1);
        let mel_cols = self.mel_cols;

        let mut frame = [0.0f64; WIN];
        let mut buf = [0.0f64; NFFT];
        let mut re = [0.0f64; NFFT];
        let mut im = [0.0f64; NFFT];
        let mut power = [0.0f64; NFFT / 2 + 1];
        let mut logmel = vec![0.0f64; frames * mel_cols];

        for f in 0..frames {
            let off = f * HOP;
            let mut mean = 0.0f64;
            for (i, slot) in frame.iter_mut().enumerate() {
                let v = wav.get(off + i).map_or(0.0, |&s| f64::from(s) * 32768.0);
                *slot = v;
                mean += v;
            }
            mean /= WIN as f64;
            for v in &mut frame {
                *v -= mean;
            }

            buf[0] = frame[0] * (1.0 - 0.97) * self.window[0];
            for i in 1..WIN {
                buf[i] = (frame[i] - 0.97 * frame[i - 1]) * self.window[i];
            }
            for v in &mut buf[WIN..NFFT] {
                *v = 0.0;
            }

            self.fft.forward(&buf, &mut re, &mut im);
            for k in 0..=NFFT / 2 {
                power[k] = re[k] * re[k] + im[k] * im[k];
            }

            let row_base = f * mel_cols;
            for (m, (start_r, weights)) in self.mel_bands.iter().enumerate() {
                let mut acc = 0.0f64;
                let slice = &power[*start_r..*start_r + weights.len()];
                for (&p_val, &w) in slice.iter().zip(weights.iter()) {
                    acc += p_val * w;
                }
                logmel[row_base + m] = acc.max(EPS).ln();
            }
        }

        // Utterance CMVN (ddof = 1) using row-major traversal for cache locality.
        let mut means = vec![0.0f64; mel_cols];
        for f in 0..frames {
            let row = &logmel[f * mel_cols..(f + 1) * mel_cols];
            for (mean, &val) in means.iter_mut().zip(row.iter()) {
                *mean += val;
            }
        }
        let inv_frames = 1.0 / frames as f64;
        for mean in &mut means {
            *mean *= inv_frames;
        }

        let mut vars = vec![0.0f64; mel_cols];
        if frames > 1 {
            for f in 0..frames {
                let row = &logmel[f * mel_cols..(f + 1) * mel_cols];
                for ((var, &val), &mean) in vars.iter_mut().zip(row.iter()).zip(means.iter()) {
                    let d = val - mean;
                    *var += d * d;
                }
            }
        }
        let mut inv_std = vec![0.0f64; mel_cols];
        for (slot, &v) in inv_std.iter_mut().zip(vars.iter()) {
            let var = if frames > 1 {
                v / (frames - 1) as f64
            } else {
                1.0
            };
            *slot = 1.0 / (var + 1e-7).sqrt();
        }
        for f in 0..frames {
            let row = &mut logmel[f * mel_cols..(f + 1) * mel_cols];
            for ((val, &mean), &scale) in row.iter_mut().zip(means.iter()).zip(inv_std.iter()) {
                *val = (*val - mean) * scale;
            }
        }

        let t = frames - (frames % 2);
        let out_frames = t >> 1;
        let stride = 2 * mel_cols;
        let mut out = vec![0.0f32; out_frames * stride];
        for f in 0..out_frames {
            let dst = f * stride;
            let src0 = (2 * f) * mel_cols;
            let src1 = (2 * f + 1) * mel_cols;
            for m in 0..mel_cols {
                out[dst + m] = logmel[src0 + m] as f32;
                out[dst + mel_cols + m] = logmel[src1 + m] as f32;
            }
        }

        FbankOutput {
            data: out,
            frames: out_frames,
        }
    }
}
