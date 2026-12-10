//! Synthetic recordings with exact pitch ground truth, for the pitch editor's analysis.
//!
//! Additive synthesis (`additive`), whose f0 is the one it was made from, and the voice engine
//! (`voice`), a glottal source through a vocal tract made period by period, its f0 likewise the
//! one it was made from. The sets are in `sets`, all additive; a file's truth is written by
//! `truth`; case files are made by `cases`, on either engine.

pub mod additive;
pub mod cases;
pub mod dsp;
pub mod json;
pub mod measure;
pub mod reverb;
pub mod sets;
pub mod truth;
pub mod voice;

/// What a step that can fail returns: its error, whatever it came from, to be reported.
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// What wrote a file, for its sidecar.
pub const GENERATOR: &str = concat!("mxm-synthetic-audio ", env!("CARGO_PKG_VERSION"));
