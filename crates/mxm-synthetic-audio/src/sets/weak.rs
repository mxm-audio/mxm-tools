//! Set 4, weak-fundamental: notes from A#1 to F4 whose fundamental lies 0, 10, 20, 30 or 40 dB
//! under the second harmonic, the odd harmonics 3, 5 and 7 each 20 to 40 dB under the loudest.
//! The truth is the fundamental. Controls, both at the upper octave: a note an octave up (nothing
//! at all at half its pitch), and a tone of even harmonics only, whose true pitch is the octave
//! above its missing fundamental.
//!
//! Additive, the harmonics set by level; every note's levels are measured back into the sidecar.

use super::*;
use crate::measure::harmonic_levels;

pub const INSTRUMENTS: [&str; 2] = ["bassoon", "trombone"];

const UNDER_H2_DB: [f64; 5] = [0.0, 10.0, 20.0, 30.0, 40.0];

fn range(instrument: &str) -> (f64, f64) {
    match instrument {
        "bassoon" => (34.0, 65.0),
        "trombone" => (40.0, 65.0),
        other => panic!("no weak-fundamental range for {other}"),
    }
}

/// The targets: H1 `under` dB under H2, H3, H5 and H7 each `odd[i]` under the loudest of the
/// others (H2, H4, H6, H8), from the levels `l` (dB, H1 first).
fn targets(l: &[f64], under: f64, odd: [f64; 3]) -> Vec<(usize, f64)> {
    let loudest = [2usize, 4, 6, 8]
        .iter()
        .map(|&k| l[k - 1])
        .fold(f64::MIN, f64::max);
    vec![
        (1, l[1] - under),
        (3, loudest - odd[0]),
        (5, loudest - odd[1]),
        (7, loudest - odd[2]),
    ]
}

/// What a note's harmonics came to: H1 under H2 and H3, H5, H7 under the loudest even one, dB.
fn achieved(l: &[f64]) -> Json {
    let loudest = [2usize, 4, 6, 8]
        .iter()
        .map(|&k| l[k - 1])
        .fold(f64::MIN, f64::max);
    obj(vec![
        ("measured_h1_under_h2_db", (l[1] - l[0]).into()),
        ("measured_h3_under_loudest_db", (loudest - l[2]).into()),
        ("measured_h5_under_loudest_db", (loudest - l[4]).into()),
        ("measured_h7_under_loudest_db", (loudest - l[6]).into()),
        ("measured_harmonic_levels_db", Json::from(l.to_vec())),
    ])
}

/// An additive weak-fundamental note (or, with `even`, its even harmonics only).
fn additive_note(
    profile: &Profile,
    rate: f64,
    rng: &mut Rng,
    midi: f64,
    length: f64,
    under: Option<(f64, [f64; 3])>,
    even: bool,
) -> Case {
    let profile = Profile {
        shimmer_db: 0.15,
        ..*profile
    };
    let (hz, detune) = centre(rng, midi);
    let bright = 0.6;
    let tilt = profile.tilt_soft + (profile.tilt_loud - profile.tilt_soft) * bright;
    let natural: Vec<f64> = (1..=12)
        .map(|k| {
            let mut db =
                -tilt * (k as f64).log2() + profile_envelope(&profile, k as f64 * hz, hz, bright);
            if k % 2 == 0 && (k as f64 * hz) < profile.even_until_hz {
                db += profile.even_db;
            }
            db
        })
        .collect();
    let mut overrides = Vec::new();
    let mut params = obj(vec![("note_s", length.into())]);
    if let Some((level, odd)) = under {
        for (k, target) in targets(&natural, level, odd) {
            overrides.push((k, target - natural[k - 1]));
        }
        params.push("h1_under_h2_db", level);
        params.push("h3_h5_h7_under_loudest_db", Json::from(odd.to_vec()));
    }
    let duration = length + profile.release * 1.3;
    let n = (duration * rate).round() as usize;
    let jit = jitter(rng, n, rate, 1.5);
    let level = db_to_gain(-6.0);
    let mut line = Line::from_fn(rate, duration, |t| {
        let i = ((t * rate) as usize).min(n - 1);
        let amp = level * attack(t, profile.attack) * release(t - length, profile.release);
        (hz * 2f64.powf(jit[i] / 1200.0), amp, amp, bright)
    });
    line.harmonic_db = overrides;
    if even {
        line.only = Some(|k| k % 2 == 0);
    }
    let onset = line
        .amp
        .iter()
        .position(|&a| a >= 0.01 * level)
        .unwrap_or(0) as f64
        / rate;
    let end = length + profile.release;
    let mut case = Case::new(
        if even {
            "even harmonics only"
        } else if under.is_some() {
            "weak fundamental"
        } else {
            "octave-up note"
        },
        "additive",
        under.is_none(),
    );
    let sounding_hz = if even { 2.0 * hz } else { hz };
    let audio = additive::render(&profile, &line, rate, rng);
    case.mix(rate, 0.0, &audio);
    let hz_line = line.hz.clone();
    case.set_f0(onset, end, |t| {
        let i = ((t * rate).round() as usize).min(hz_line.len() - 1);
        if even { 2.0 * hz_line[i] } else { hz_line[i] }
    });
    let measured = harmonic_levels(&case.audio, rate, onset + 0.2, length - 0.05, hz, 8);
    let mut note_params = obj(vec![("detune_cents", detune.into())]);
    if (under.is_some() || even)
        && let Json::Obj(pairs) = achieved(&measured)
    {
        for (k, v) in pairs {
            note_params.push(&k, v);
        }
    }
    if even {
        params.push("missing_fundamental_hz", hz);
        params.push(
            "sounding",
            "harmonics 2, 4, 6 ... of the missing fundamental: the octave above it",
        );
    }
    case.notes.push(Note {
        onset,
        end,
        hz: sounding_hz,
        params: note_params,
    });
    case.params = params;
    case
}

fn profile_envelope(profile: &Profile, f: f64, f0: f64, bright: f64) -> f64 {
    profile.envelope_db_at(f, f0, bright)
}

pub fn files(ctx: &Context, instrument: &str) -> Vec<Take> {
    let seed = seed_of(&format!("weak-fundamental-{instrument}"));
    let mut draw = Rng::stream(seed, "notes");
    let (lo, hi) = range(instrument);
    let profile = additive::profile(instrument);
    let mut cases = Vec::new();
    // Three pitches per level, spread over the range.
    for (i, &under) in UNDER_H2_DB.iter().enumerate() {
        for j in 0..3 {
            let span = (hi - lo) / 3.0;
            let midi = (lo + span * j as f64 + draw.range(0.0, span)).round();
            let odd = [
                draw.range(20.0, 40.0),
                draw.range(20.0, 40.0),
                draw.range(20.0, 40.0),
            ];
            let length = draw.range(1.0, 1.6);
            let mut rng = Rng::stream(seed, &format!("note{i}-{j}"));
            cases.push(additive_note(
                &profile,
                ctx.rate,
                &mut rng,
                midi,
                length,
                Some((under, odd)),
                false,
            ));
        }
    }
    // Shuffled, so the levels don't come in order.
    for i in (1..cases.len()).rev() {
        let j = ((draw.unit() * (i + 1) as f64) as usize).min(i);
        cases.swap(i, j);
    }
    // The controls, at the upper octave of a note low in the range.
    let midi = (lo + draw.range(0.0, (hi - lo) / 2.0 - 12.0).max(0.0)).round();
    let mut rng = Rng::stream(seed, "controls");
    let up = additive_note(&profile, ctx.rate, &mut rng, midi + 12.0, 1.4, None, false);
    let mut even = additive_note(&profile, ctx.rate, &mut rng, midi, 1.4, None, true);
    even.control = true;
    cases.insert(cases.len() / 3, up);
    cases.insert(2 * cases.len() / 3, even);
    vec![take(
        "weak-fundamental",
        instrument,
        1,
        ctx.rate,
        cases,
        &mut Rng::stream(seed, "gaps"),
        Json::Obj(Vec::new()),
    )]
}
