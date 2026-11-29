//! Parity & unit tests for `yaznot-stt-core` mirroring `tests/stt.test.js`.

use yaznot_stt_core::audio::{chunk_bounds, chunks};
use yaznot_stt_core::ctc::{ctc_greedy_ids, ctc_nll};
use yaznot_stt_core::decode::{beam_finalize, beam_step, is_runaway, log_softmax_row};
use yaznot_stt_core::fbank::Fbank;
use yaznot_stt_core::npz::{NpyData, parse_npy};
use yaznot_stt_core::spm::SpeechPieces;
use yaznot_stt_core::{MELS, NEG_F32, NFFT, SAMPLE_RATE, WIN};

fn varint(mut n: usize) -> Vec<u8> {
    let mut out = Vec::new();
    while n >= 0x80 {
        out.push(((n & 0x7f) | 0x80) as u8);
        n >>= 7;
    }
    out.push(n as u8);
    out
}

fn len_field(field: usize, bytes: &[u8]) -> Vec<u8> {
    let mut out = varint((field << 3) | 2);
    out.extend(varint(bytes.len()));
    out.extend_from_slice(bytes);
    out
}

fn build_spm(pieces: &[&str]) -> Vec<u8> {
    let mut out = Vec::new();
    for p in pieces {
        let mut inner = len_field(1, p.as_bytes());
        inner.extend(varint((2 << 3) | 5));
        inner.extend([0u8; 4]);
        out.extend(len_field(1, &inner));
    }
    out
}

fn build_npy_f32(values: &[f32]) -> Vec<u8> {
    let mut header = format!(
        "{{'descr': '<f4', 'fortran_order': False, 'shape': ({},), }}",
        values.len()
    );
    let total = 10 + header.len() + 1;
    let pad = (64 - (total % 64)) % 64;
    header.push_str(&" ".repeat(pad));
    header.push('\n');
    let hb = header.as_bytes();
    let mut out = vec![0x93, 0x4e, 0x55, 0x4d, 0x50, 0x59, 1, 0];
    out.push((hb.len() & 0xff) as u8);
    out.push((hb.len() >> 8) as u8);
    out.extend_from_slice(hb);
    for &v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn build_npy_f64(values: &[f64]) -> Vec<u8> {
    let mut header = format!(
        "{{'descr': '<f8', 'fortran_order': False, 'shape': ({},), }}",
        values.len()
    );
    let total = 10 + header.len() + 1;
    let pad = (64 - (total % 64)) % 64;
    header.push_str(&" ".repeat(pad));
    header.push('\n');
    let hb = header.as_bytes();
    let mut out = vec![0x93, 0x4e, 0x55, 0x4d, 0x50, 0x59, 1, 0];
    out.push((hb.len() & 0xff) as u8);
    out.push((hb.len() >> 8) as u8);
    out.extend_from_slice(hb);
    for &v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

#[test]
fn sentencepiece_decode_and_byte_fallback() {
    let pieces = [
        "<pad>",
        "<unk>",
        "<s>",
        "</s>",
        "<tr>",
        "<en>",
        "<mix>",
        "<cased>",
        "<plain>",
        "\u{2581}Hello",
        "\u{2581}world",
        ".",
        "<0xE2>",
        "<0x82>",
        "<0xAC>",
        "\u{2581}ve",
    ];
    let spm = SpeechPieces::from_bytes(&build_spm(&pieces)).expect("parse spm");
    let control = [4, 5, 6, 7, 8];
    assert_eq!(spm.pieces.len(), pieces.len());
    assert_eq!(spm.decode(&[9, 10, 11], &control), "Hello world.");
    assert_eq!(spm.decode(&[0, 2, 3, 4, 5, 6, 7, 8, 9], &control), "Hello");
    assert_eq!(spm.decode(&[12, 13, 14], &control), "€");
    assert_eq!(spm.decode(&[15, 9], &control), "ve Hello");
}

#[test]
fn npy_f32_and_f64() {
    let a = parse_npy(&build_npy_f32(&[1.5, -2.25, 3.0])).expect("npy f32");
    assert_eq!(a.shape, vec![3]);
    assert_eq!(a.data, NpyData::F32(vec![1.5, -2.25, 3.0]));

    let b = parse_npy(&build_npy_f64(&[0.1, 0.2])).expect("npy f64");
    assert_eq!(b.shape, vec![2]);
    assert_eq!(b.data, NpyData::F64(vec![0.1, 0.2]));
}

#[test]
fn ctc_greedy_and_python_reference_nll() {
    let v = 5usize;
    let t = 6usize;
    let mut logp = vec![-10.0f32; t * v];
    logp[1] = 0.0;
    logp[v + 1] = 0.0;
    logp[2 * v] = 0.0;
    logp[3 * v + 2] = 0.0;
    logp[4 * v + 2] = 0.0;
    logp[5 * v + 3] = 0.0;
    assert_eq!(ctc_greedy_ids(&logp, t, v, 0), vec![1, 2, 3]);

    #[expect(clippy::excessive_precision, reason = "exact Python reference logits")]
    let ref_logp: Vec<f32> = vec![
        -1.4230088, -1.1254934, -1.6983768, -2.3148308, -1.8789097, -2.8482234, -1.7964333,
        -0.5163617, -2.3487835, -2.4770517, -1.2217271, -1.3546822, -1.6061549, -2.6420372,
        -1.7408210, -0.5054551, -2.5449729, -1.6583741, -3.1019812, -2.4902961,
    ];
    assert!((ctc_nll(&ref_logp, 4, 5, &[1], 0) - 3.2365182110289243).abs() < 1e-5);
    assert!((ctc_nll(&ref_logp, 4, 5, &[2, 3], 0) - 3.817583021421912).abs() < 1e-5);
    assert!((ctc_nll(&ref_logp, 4, 5, &[1, 1], 0) - 5.13076918087516).abs() < 1e-5);
    assert!((ctc_nll(&ref_logp, 4, 5, &[4, 0, 2], 0) - 7.607234358787537).abs() < 1e-5);
    assert!((ctc_nll(&ref_logp, 4, 5, &[], 0) - 5.998414039611816).abs() < 1e-5);
    assert!(ctc_nll(&ref_logp, 1, 5, &[1, 2, 3], 0).is_infinite());
}

#[test]
fn runaway_and_chunking() {
    assert!(!is_runaway(&[1, 2, 3, 4], 10));
    assert!(is_runaway(&vec![1; 60], 5));
    assert!(is_runaway(&[1, 2, 2, 2, 2, 2, 2, 3], 10));

    let audio: Vec<f32> = (0..70 * SAMPLE_RATE)
        .map(|i| ((i as f64) / 100.0).sin() as f32 * 0.1)
        .collect();
    let parts = chunks(&audio, 25.0, 30.0, 4.0, SAMPLE_RATE);
    assert!(parts.len() >= 2);
    assert!(parts.iter().all(|p| p.len() <= 30 * SAMPLE_RATE));
    assert_eq!(parts.iter().map(|p| p.len()).sum::<usize>(), audio.len());
    assert_eq!(
        chunk_bounds(&vec![0.0; 5 * SAMPLE_RATE], 25.0, 30.0, 4.0, SAMPLE_RATE),
        vec![(0, 5 * SAMPLE_RATE)]
    );
}

#[test]
fn fbank_and_beam_step_finalize() {
    let window = vec![1.0f64; WIN];
    let mel = vec![0.01f64; (NFFT / 2 + 1) * MELS];
    let fb = Fbank::new(window, mel, NFFT / 2 + 1, MELS).expect("fbank");
    let wav: Vec<f32> = (0..1600).map(|i| (i as f32 * 0.05).sin() * 0.25).collect();
    let out = fb.compute(&wav);
    assert!(out.frames >= 1);
    assert_eq!(out.data.len(), out.frames * 160);
    assert!(out.data.iter().all(|v| v.is_finite()));

    let mut dst = [0.0f32; 4];
    log_softmax_row(&[1.0, 2.0, 3.0, 4.0], &mut dst);
    let prob_sum: f32 = dst.iter().map(|x| x.exp()).sum();
    assert!((prob_sum - 1.0).abs() < 1e-5);

    // Beam search synthetic test mirroring tests/stt.test.js
    let vb = 16usize;
    let k = 3usize;
    let stride = 12usize;
    let control = [4, 5, 6, 7, 8];
    let mut tokens = vec![0i32; k * stride];
    for slot in tokens.iter_mut().take(k) {
        *slot = 2; // bos
    }
    let mut lens = vec![1i32; k];
    let mut scores = vec![NEG_F32; k];
    scores[0] = 0.0;
    let mut finished = vec![0u8; k];

    for t in 0..6 {
        let l = lens[0] as usize;
        let mut logits = vec![0.0f32; k * l * vb];
        for b in 0..k {
            let base = (b * l + (l - 1)) * vb;
            if l == 3 {
                logits[base + 9] = 12.0;
            } else if l == 4 {
                logits[base + 10] = 12.0;
            } else if l >= 5 {
                logits[base + 3] = 12.0;
            }
        }
        let step = beam_step(
            &logits,
            &tokens,
            &lens,
            &finished,
            &scores,
            k,
            l,
            vb,
            stride,
            t,
            0,
            2,
            3,
            7,
            &control,
            &[6],
        );
        tokens = step.tokens;
        lens = step.lens;
        finished = step.finished;
        scores = step.scores;
        if t >= 3 && step.all_done {
            break;
        }
    }
    let ctc = vec![-10.0f32; 12 * vb];
    let res = beam_finalize(
        &tokens,
        &lens,
        &scores,
        stride,
        3,
        k,
        0,
        3,
        &ctc,
        12,
        vb,
        &[],
        0.0,
    );
    assert_eq!(res.ids, vec![9, 10]);
    assert_eq!(res.lang, 6);
}
