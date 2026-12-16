//! CTC greedy decoder and exact forward-DP negative log-likelihood (`decode.py`).

use crate::NEG;

/// Collapse consecutive duplicate argmax token IDs and drop `blank`.
pub fn ctc_greedy_ids(logp: &[f32], t_steps: usize, vocab: usize, blank: i32) -> Vec<i32> {
    let mut out = Vec::new();
    let mut prev: i32 = -1;
    for t in 0..t_steps {
        let base = t * vocab;
        if base + vocab > logp.len() {
            break;
        }
        let mut best: i32 = 0;
        let mut best_val = f32::NEG_INFINITY;
        for v in 0..vocab {
            let val = logp[base + v];
            if val > best_val {
                best_val = val;
                best = v as i32;
            }
        }
        if best != prev && best != blank {
            out.push(best);
        }
        prev = best;
    }
    out
}

/// Exact forward dynamic programming CTC negative log-likelihood (matches Python reference).
pub fn ctc_nll(logp: &[f32], t_steps: usize, vocab: usize, seq: &[i32], blank: i32) -> f64 {
    let blank_u = match usize::try_from(blank) {
        Ok(b) if b < vocab => b,
        _ => return f64::INFINITY,
    };
    if seq.is_empty() {
        let mut sum = 0.0f64;
        for t in 0..t_steps {
            let idx = t * vocab + blank_u;
            if idx >= logp.len() {
                return f64::INFINITY;
            }
            sum += f64::from(logp[idx]);
        }
        return -sum;
    }

    let mut ext = Vec::with_capacity(seq.len() * 2 + 1);
    ext.push(blank_u);
    for &tok in seq {
        let Ok(tok_u) = usize::try_from(tok) else {
            return f64::INFINITY;
        };
        if tok_u >= vocab {
            return f64::INFINITY;
        }
        ext.push(tok_u);
        ext.push(blank_u);
    }

    let s_len = ext.len();
    if t_steps < (s_len + 1) >> 1 || t_steps * vocab > logp.len() {
        return f64::INFINITY;
    }

    let mut skip = vec![false; s_len];
    for s in 2..s_len {
        if ext[s] != blank_u && ext[s] != ext[s - 2] {
            skip[s] = true;
        }
    }

    let mut alpha = vec![NEG; s_len];
    let mut next = vec![NEG; s_len];
    alpha[0] = f64::from(logp[blank_u]);
    if s_len > 1 {
        alpha[1] = f64::from(logp[ext[1]]);
    }

    let half_neg = NEG / 2.0;
    for t in 1..t_steps {
        let row = t * vocab;
        for s in 0..s_len {
            let from0 = alpha[s];
            let from1 = if s > 0 { alpha[s - 1] } else { NEG };
            let from2 = if s > 1 && skip[s] { alpha[s - 2] } else { NEG };
            let m = from0.max(from1.max(from2));
            let val = if m <= half_neg {
                NEG
            } else {
                let mut sum_exp = (from0 - m).exp();
                if from1 > half_neg {
                    sum_exp += (from1 - m).exp();
                }
                if from2 > half_neg {
                    sum_exp += (from2 - m).exp();
                }
                m + sum_exp.ln()
            };
            next[s] = val + f64::from(logp[row + ext[s]]);
        }
        std::mem::swap(&mut alpha, &mut next);
    }

    let tail = if s_len > 1 {
        let a1 = alpha[s_len - 2];
        let a2 = alpha[s_len - 1];
        let mm = a1.max(a2);
        if mm <= half_neg {
            NEG
        } else {
            mm + ((a1 - mm).exp() + (a2 - mm).exp()).ln()
        }
    } else {
        alpha[s_len - 1]
    };

    if tail > half_neg {
        -tail
    } else {
        f64::INFINITY
    }
}
