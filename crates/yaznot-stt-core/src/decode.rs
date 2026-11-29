//! Pairwise float32 log-softmax, runaway guards, and beam search helpers.

use crate::NEG_F32;
use crate::ctc::ctc_nll;

pub const MAX_REPEAT_RUN: usize = 6;
pub const RUNAWAY_RATIO: f64 = 1.5;
pub const RUNAWAY_SLACK: usize = 10;
pub const RUNAWAY_SLACK_SHORT: usize = 4;
pub const RUNAWAY_SHORT: usize = 8;

/// Pairwise float32 summation matching NumPy/JS `f32sum`.
pub fn f32_sum(arr: &[f32]) -> f32 {
    let n = arr.len();
    if n <= 8 {
        let mut s = 0.0f64;
        for &v in arr {
            s += f64::from(v);
        }
        return s as f32;
    }
    let mid = n >> 1;
    f32_sum(&arr[..mid]) + f32_sum(&arr[mid..])
}

/// Float32 log-softmax matching `ds-core.js:logSoftmaxRow`.
pub fn log_softmax_row(src: &[f32], dst: &mut [f32]) {
    let mut max = f64::NEG_INFINITY;
    for &v in src {
        let vf = f64::from(v);
        if vf > max {
            max = vf;
        }
    }
    for (d, &s) in dst.iter_mut().zip(src.iter()) {
        *d = (f64::from(s) - max).exp() as f32;
    }
    let log_sum = f64::from(f32_sum(&dst[..src.len()])).ln();
    for (d, &s) in dst.iter_mut().zip(src.iter()) {
        *d = (f64::from(s) - max - log_sum) as f32;
    }
}

pub fn runaway_bound(ctc_len: usize) -> usize {
    let slack = if ctc_len < RUNAWAY_SHORT {
        RUNAWAY_SLACK_SHORT
    } else {
        RUNAWAY_SLACK
    };
    (RUNAWAY_RATIO * (ctc_len as f64) + (slack as f64)).floor() as usize
}

pub fn is_runaway(seq: &[i32], ctc_len: usize) -> bool {
    if seq.len() > runaway_bound(ctc_len) {
        return true;
    }
    for n in [1usize, 2, 3, 4] {
        let mut run = 1usize;
        let mut i = n;
        while i + n <= seq.len() {
            if seq[i..i + n] == seq[i - n..i] {
                run += 1;
                if run >= MAX_REPEAT_RUN {
                    return true;
                }
            } else {
                run = 1;
            }
            i += n;
        }
    }
    false
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BeamResult {
    pub ids: Vec<i32>,
    pub lang: i32,
}

#[derive(Debug, Clone)]
pub struct BeamStepOutput {
    pub tokens: Vec<i32>,
    pub lens: Vec<i32>,
    pub finished: Vec<u8>,
    pub scores: Vec<f32>,
    pub all_done: bool,
}

/// Execute one synchronous beam-search expansion step over decoder `logits` `[K, L, V]`.
#[allow(clippy::too_many_arguments)]
pub fn beam_step(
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
) -> BeamStepOutput {
    let mut row = vec![0.0f32; vocab];
    let mut cand_score = vec![0.0f32; k_beams * vocab];
    let mut keep = vec![NEG_F32; vocab];
    for &id in lang_forced {
        if let Ok(u) = usize::try_from(id)
            && u < vocab
        {
            keep[u] = 0.0;
        }
    }

    for k in 0..k_beams {
        let last = (k * seq_len + (seq_len - 1)) * vocab;
        log_softmax_row(&logits[last..last + vocab], &mut row);

        if step_t == 0 {
            for v in 0..vocab {
                row[v] += keep[v];
            }
        } else if step_t == 1 {
            row.fill(NEG_F32);
            if let Ok(u) = usize::try_from(style_cased)
                && u < vocab
            {
                row[u] = 0.0;
            }
        } else {
            if let Ok(u) = usize::try_from(pad)
                && u < vocab
            {
                row[u] = NEG_F32;
            }
            if let Ok(u) = usize::try_from(bos)
                && u < vocab
            {
                row[u] = NEG_F32;
            }
            for &c in control {
                if let Ok(u) = usize::try_from(c)
                    && u < vocab
                {
                    row[u] = NEG_F32;
                }
            }
        }
        if finished[k] != 0 {
            row.fill(NEG_F32);
            if let Ok(u) = usize::try_from(eos)
                && u < vocab
            {
                row[u] = 0.0;
            }
        }
        let s = scores[k];
        let base = k * vocab;
        for v in 0..vocab {
            cand_score[base + v] = s + row[v];
        }
    }

    let mut best_score = vec![f32::NEG_INFINITY; k_beams];
    let mut best_idx = vec![0usize; k_beams];
    for (c, &cs) in cand_score.iter().enumerate() {
        if cs <= best_score[k_beams - 1] {
            continue;
        }
        let mut pos = k_beams - 1;
        while pos > 0 && best_score[pos - 1] < cs {
            best_score[pos] = best_score[pos - 1];
            best_idx[pos] = best_idx[pos - 1];
            pos -= 1;
        }
        best_score[pos] = cs;
        best_idx[pos] = c;
    }

    let mut new_tokens = vec![0i32; k_beams * stride];
    let mut new_lens = vec![0i32; k_beams];
    let mut new_finished = vec![0u8; k_beams];
    let mut new_scores = vec![0.0f32; k_beams];

    for i in 0..k_beams {
        let src = best_idx[i] / vocab;
        let tok = (best_idx[i] % vocab) as i32;
        let src_len = lens[src] as usize;
        let src_base = src * stride;
        let dst_base = i * stride;
        new_tokens[dst_base..dst_base + src_len]
            .copy_from_slice(&tokens[src_base..src_base + src_len]);
        new_tokens[dst_base + src_len] = tok;
        new_lens[i] = lens[src] + 1;
        new_finished[i] = u8::from(finished[src] != 0 || tok == eos);
        new_scores[i] = best_score[i];
    }

    let all_done = new_finished.iter().all(|&f| f != 0);
    BeamStepOutput {
        tokens: new_tokens,
        lens: new_lens,
        finished: new_finished,
        scores: new_scores,
        all_done,
    }
}

/// Rescore beams with CTC NLL, length-normalize, and apply runaway guards (`ds-core.js:finalize`).
#[allow(clippy::too_many_arguments)]
pub fn beam_finalize(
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
) -> BeamResult {
    let mut hyps: Vec<Vec<i32>> = Vec::with_capacity(k_beams);
    let mut total = vec![0.0f64; k_beams];
    let mut hyp_lens = vec![0.0f64; k_beams];

    for k in 0..k_beams {
        let mut seq = Vec::new();
        let len_k = lens[k].max(0) as usize;
        for j in n_prefix..len_k {
            let tok = tokens[k * stride + j];
            if tok == eos {
                break;
            }
            seq.push(tok);
        }
        hyp_lens[k] = (seq.len() + 1) as f64;
        total[k] = f64::from(scores[k]);
        hyps.push(seq);
    }

    if ctc_weight > 0.0 {
        for k in 0..k_beams {
            let nll = ctc_nll(logp, t_steps, vocab, &hyps[k], pad);
            total[k] = (1.0 - ctc_weight) * total[k] - ctc_weight * nll;
        }
    }

    for k in 0..k_beams {
        total[k] = if total[k].is_finite() {
            total[k] / hyp_lens[k].max(1.0)
        } else {
            f64::NEG_INFINITY
        };
    }

    let mut order: Vec<usize> = (0..k_beams).collect();
    order.sort_by(|&a, &b| {
        total[b]
            .partial_cmp(&total[a])
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let lang_used = tokens.get(1).copied().unwrap_or(0);
    if ctc_weight > 0.0 {
        if ctc_seq.len() <= 1 && hyps[order[0]].len() > ctc_seq.len() + 1 {
            return BeamResult {
                ids: Vec::new(),
                lang: lang_used,
            };
        }
        for &idx in &order {
            if total[idx].is_finite() && !is_runaway(&hyps[idx], ctc_seq.len()) {
                return BeamResult {
                    ids: hyps[idx].clone(),
                    lang: tokens[idx * stride + 1],
                };
            }
        }
        return BeamResult {
            ids: ctc_seq.to_vec(),
            lang: lang_used,
        };
    }

    BeamResult {
        ids: hyps[order[0]].clone(),
        lang: lang_used,
    }
}
