//! The sets: what each case plays, built from the additive engine.

pub mod dynamics;
pub mod legato;
pub mod reentry;
pub mod repeated;
pub mod soft;
pub mod vibrato;
pub mod weak;

use crate::additive::{self, Line, Profile};
use crate::dsp::{Rng, db_to_gain, slow_noise, smoothstep};
use crate::json::{Json, obj};
use crate::truth::{Case, Note, Take};

pub fn midi_hz(midi: f64) -> f64 {
    440.0 * 2f64.powf((midi - 69.0) / 12.0)
}

pub fn cents(from: f64, to: f64) -> f64 {
    1200.0 * (to / from).log2()
}

/// The seed of a file: FNV-1a of its slug without a rate or reverb suffix, so a copy at 44.1 kHz
/// plays the same cases.
pub fn seed_of(name: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in name.bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// What renders the sets: the rate.
pub struct Context {
    pub rate: f64,
}

/// A note's intended centre: equal temperament from A 440, off by a player's few cents.
pub fn centre(rng: &mut Rng, midi: f64) -> (f64, f64) {
    let detune = (rng.normal() * 4.0).clamp(-10.0, 10.0);
    (midi_hz(midi + detune / 100.0), detune)
}

/// A few cents of pitch jitter per sample: a slow wander and a faster flutter.
pub fn jitter(rng: &mut Rng, n: usize, rate: f64, cents_rms: f64) -> Vec<f64> {
    let slow = slow_noise(rng, n, rate, 4.0);
    let fast = slow_noise(rng, n, rate, 18.0);
    slow.iter()
        .zip(&fast)
        .map(|(s, f)| cents_rms * (0.9 * s + 0.35 * f))
        .collect()
}

/// A slow level wander, as a gain per sample: `db_rms` dB RMS.
pub fn wander(rng: &mut Rng, n: usize, rate: f64, db_rms: f64) -> Vec<f64> {
    slow_noise(rng, n, rate, 1.2)
        .into_iter()
        .map(|v| db_to_gain(db_rms * v))
        .collect()
}

/// The attack's gain `t` s after a note starts.
pub fn attack(t: f64, time: f64) -> f64 {
    if t <= 0.0 { 0.0 } else { smoothstep(t / time) }
}

/// The release's gain `t` s after it starts: down 40 dB at `time`.
pub fn release(t: f64, time: f64) -> f64 {
    if t <= 0.0 {
        1.0
    } else {
        10f64.powf(-2.0 * t / time)
    }
}

/// Brightness for a level `db` under full.
pub fn brightness(db: f64) -> f64 {
    (0.75 + db / 30.0).clamp(0.0, 1.0)
}

/// An additive case's audio and f0 from a line: the f0 is the line's own, sampled each
/// millisecond where `sounding(t)`.
pub fn additive_case(
    case: &mut Case,
    profile: &Profile,
    line: &Line,
    rate: f64,
    rng: &mut Rng,
    at: f64,
    sounding: impl Fn(f64) -> bool,
) {
    let audio = additive::render(profile, line, rate, rng);
    case.mix(rate, at, &audio);
    let duration = line.hz.len() as f64 / rate;
    let hz = &line.hz;
    case.set_f0(at, at + duration, |t| {
        let local = t - at;
        if !sounding(local) {
            return 0.0;
        }
        let i = ((local * rate).round() as usize).min(hz.len() - 1);
        hz[i]
    });
}

/// A file of cases, spaced by seeded gaps of 0.5 to 1 s, normalised so its peak is -3 dBFS
/// (unless `absolute`, whose levels are the case's own).
pub fn take(
    set: &str,
    instrument: &str,
    nn: usize,
    rate: f64,
    cases: Vec<Case>,
    rng: &mut Rng,
    params: Json,
) -> Take {
    let gaps = (0..cases.len()).map(|_| rng.range(0.5, 1.0)).collect();
    Take {
        set: set.to_owned(),
        instrument: instrument.to_owned(),
        nn,
        suffix: String::new(),
        rate,
        seed: seed_of(&format!("{set}-{instrument}-{nn:02}")),
        cases,
        lead: 0.5,
        tail: 0.5,
        gaps,
        params,
    }
}

/// Scales `audio` so its peak is `peak_dbfs`; returns the gain, dB.
pub fn normalise(audio: &mut [f64], peak_dbfs: f64) -> f64 {
    let peak = audio.iter().fold(0.0f64, |p, v| p.max(v.abs()));
    if peak == 0.0 {
        return 0.0;
    }
    let gain = db_to_gain(peak_dbfs) / peak;
    for v in audio.iter_mut() {
        *v *= gain;
    }
    crate::dsp::gain_to_db(gain)
}
