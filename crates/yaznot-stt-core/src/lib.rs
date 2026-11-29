//! YazNot on-device Speech-to-Text core (`ui/stt/ds-core.js` Rust port).

#![forbid(unsafe_code)]

pub mod audio;
pub mod ctc;
pub mod decode;
pub mod fbank;
pub mod npz;
pub mod spm;

#[cfg(feature = "wasm")]
pub mod wasm;

pub const SAMPLE_RATE: usize = 16_000;
pub const WIN: usize = 400;
pub const HOP: usize = 160;
pub const NFFT: usize = 512;
pub const MELS: usize = 80;
pub const EPS: f64 = 1.192092955078125e-07;
pub const TAIL_PAD_S: f64 = 0.4;
pub const NEG: f64 = -1e30;
pub const NEG_F32: f32 = -1e30;
