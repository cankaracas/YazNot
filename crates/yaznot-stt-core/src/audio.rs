//! Long-audio energy-based chunk splitter (`audio.py` / `ds-core.js:chunks`).

use crate::SAMPLE_RATE;

/// Return `[start, end)` sample index ranges splitting audio longer than `limit_s` into ~`max_s` chunks
/// cut at minimum sliding-window RMS energy within `±search_s`.
pub fn chunk_bounds(
    audio: &[f32],
    max_s: f64,
    limit_s: f64,
    search_s: f64,
    sr: usize,
) -> Vec<(usize, usize)> {
    let max_s = if max_s > 0.0 { max_s } else { 25.0 };
    let limit_s = if limit_s > 0.0 { limit_s } else { 30.0 };
    let search_s = if search_s > 0.0 { search_s } else { 4.0 };
    let sr = if sr > 0 { sr } else { SAMPLE_RATE };

    let n = audio.len();
    let limit_samples = (limit_s * sr as f64) as usize;
    if n <= limit_samples {
        return vec![(0, n)];
    }

    let frame = sr / 50;
    let half_frame = frame >> 1;
    let mut rms = Vec::with_capacity(n);
    let mut sum = 0.0f64;
    for &sample in audio {
        let s = f64::from(sample);
        sum += s * s;
        rms.push(sum);
    }

    let max_samples = (max_s * sr as f64).floor() as usize;
    let search_samples = (search_s * sr as f64).floor() as usize;
    let frame_f = frame.max(1) as f64;

    let mut out = Vec::new();
    let mut start = 0usize;
    while n.saturating_sub(start) > limit_samples {
        let target = start + max_samples;
        let lo = (start + sr).max(target.saturating_sub(search_samples));
        let hi = n.saturating_sub(sr).min(target + search_samples);
        let mut cut = target;
        if hi > lo {
            cut = lo;
            let mut best = f64::INFINITY;
            for p in lo..hi {
                let a = p.saturating_sub(half_frame);
                let b = (a + frame).min(n);
                let prev = if a > 0 { rms[a - 1] } else { 0.0 };
                let e = (rms[b - 1] - prev) / frame_f;
                if e < best {
                    best = e;
                    cut = p;
                }
            }
        }
        out.push((start, cut));
        start = cut;
    }
    out.push((start, n));
    out
}

pub fn chunks(audio: &[f32], max_s: f64, limit_s: f64, search_s: f64, sr: usize) -> Vec<&[f32]> {
    chunk_bounds(audio, max_s, limit_s, search_s, sr)
        .into_iter()
        .map(|(a, b)| &audio[a..b])
        .collect()
}

/// Mix multi-channel audio to mono and resample to 16 kHz (matching `stt-app.js:toMono16k`).
pub fn to_mono_16k(channels: &[&[f32]], sample_rate: u32) -> Vec<f32> {
    if channels.is_empty() || sample_rate == 0 {
        return Vec::new();
    }
    let len = channels.iter().map(|c| c.len()).min().unwrap_or(0);
    if len == 0 {
        return Vec::new();
    }
    let ch_count = channels.len() as f32;
    let mut mono = vec![0.0f32; len];
    for ch in channels {
        for (i, &s) in ch[..len].iter().enumerate() {
            mono[i] += s / ch_count;
        }
    }
    if sample_rate == SAMPLE_RATE as u32 {
        return mono;
    }

    let ratio = f64::from(sample_rate) / SAMPLE_RATE as f64;
    let filtered = if ratio > 1.0 {
        let width = (ratio.round() as usize).max(1);
        let mut out = vec![0.0f32; len];
        let mut sum = 0.0f64;
        for i in 0..len {
            sum += f64::from(mono[i]);
            if i >= width {
                sum -= f64::from(mono[i - width]);
            }
            let count = (i + 1).min(width) as f64;
            out[i] = (sum / count) as f32;
        }
        out
    } else {
        mono
    };

    let out_len_f = ((len.saturating_sub(1)) as f64 / ratio).floor();
    if out_len_f < 1.0 {
        return Vec::new();
    }
    let out_len = out_len_f as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = i as f64 * ratio;
        let i0 = pos.floor() as usize;
        let frac = (pos - i0 as f64) as f32;
        let a = filtered.get(i0).copied().unwrap_or(0.0);
        let b = if i0 + 1 < len { filtered[i0 + 1] } else { a };
        out.push(a + (b - a) * frac);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::to_mono_16k;

    #[test]
    fn resamples_48k_stereo_to_16k_mono() {
        let left = vec![0.5f32; 4800];
        let right = vec![0.1f32; 4800];
        let out = to_mono_16k(&[&left, &right], 48_000);
        assert!(out.len() >= 1598 && out.len() <= 1600);
        assert!((out[800] - 0.3).abs() < 1e-4);
    }
}
