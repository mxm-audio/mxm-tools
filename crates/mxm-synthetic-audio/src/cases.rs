//! Cases from files: a case says what plays, in signal terms, and the generator makes it with
//! everything it knows written beside it (truth v2).
//!
//! A case file is JSON: `{"list": "<name>", "defaults": {…}, "cases": [{…}, …]}`. Each case is laid
//! over the defaults, then expanded: `variants` (`{"a": patch, "b": patch}`) make one case per
//! patch, `sweep` (`{"<path>": [values]}`, or `[{"path", "label", "values"}]`) one per value, axis
//! by axis, and `rates` a copy rendered at each further rate. The format is in this crate's
//! `README.md`; nothing in it names a tool that reads the files.
//!
//! A case's f0 is composed of parts, each written as a track of its own: the intended note, the
//! sung offset, drift, vibrato, jitter and the transitions (glides, scoops, dips, falls). The f0
//! is `440 · 2^((note − 69)/12 + (offset + drift + vibrato + jitter + transition)/1200)`, so a
//! scorer can rebuild whatever it expects from the parts, and the generator encodes no
//! corrector's law. `rerender` makes the same case again, every random stream the same, on any
//! f0 it is handed, with the formants where they were or moved by the ratio.

use crate::additive::{self, Line, Profile, Roughness};
use crate::dsp::{Biquad, Rng, db_to_gain, gain_to_db, slow_noise, white};
use crate::json::{Json, obj};
use crate::sets::{midi_hz, seed_of};
use crate::voice;
use crate::vst::Result;
use std::f64::consts::{PI, TAU};
use std::fmt::Write as _;
use std::path::Path;

/// One case, expanded: every default, variant and sweep value laid in.
#[derive(Clone, Debug)]
pub struct Expanded {
    pub list: String,
    pub name: String,
    /// `-44k`, `-96k`: a copy rendered at another rate.
    pub suffix: String,
    pub rate: f64,
    pub spec: Json,
    pub tiers: Vec<String>,
    /// The case's name before its variants and sweeps, and the value of each (`variant` for a
    /// variant's key, a sweep's label for its value).
    pub family: String,
    pub axes: Vec<(String, Json)>,
}

impl Expanded {
    pub fn slug(&self) -> String {
        format!("{}-{}{}", self.list, self.name, self.suffix)
    }

    /// FNV-1a of the slug without its rate suffix, so a copy at another rate plays the same.
    pub fn seed(&self) -> u64 {
        seed_of(&format!("{}-{}", self.list, self.name))
    }
}

fn check_name(name: &str) -> Result<()> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(format!("{name:?}: names are a-z, 0-9 and '-'").into());
    }
    Ok(())
}

fn rate_suffix(rate: f64) -> String {
    if (rate - 44_100.0).abs() < 0.5 {
        "-44k".into()
    } else {
        format!("-{}k", (rate / 1000.0).round() as u32)
    }
}

/// A sweep value in a name: `-28` is `m28`, `5.5` is `5p5`.
fn value_tag(value: &Json) -> String {
    match value {
        Json::Num(x) => {
            let text = if *x == x.trunc() {
                format!("{}", *x as i64)
            } else {
                format!("{x}")
            };
            text.replace('-', "m").replace('.', "p")
        }
        Json::Bool(b) => if *b { "on" } else { "off" }.into(),
        Json::Str(s) => s
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect(),
        other => other
            .compact()
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect(),
    }
}

/// A sweep axis's short label: its path's last key without a unit.
fn label_of(path: &str) -> String {
    let last = path.rsplit('.').next().unwrap_or(path);
    let mut last = last.to_owned();
    for unit in ["_c", "_db", "_ms", "_hz", "_s"] {
        if let Some(stem) = last.strip_suffix(unit) {
            last = stem.to_owned();
            break;
        }
    }
    last.replace('_', "")
}

/// Sets `value` at `path`, a `*` standing for every item of an array.
fn set_all(spec: &mut Json, path: &str, value: &Json) -> Result<()> {
    if let Some((head, rest)) = path.split_once(".*") {
        let items = match spec.at_path(head) {
            Some(Json::Arr(items)) => items.len(),
            _ => return Err(format!("{head:?} is not an array").into()),
        };
        let rest = rest.strip_prefix('.').unwrap_or(rest);
        for i in 0..items {
            let path = if rest.is_empty() {
                format!("{head}.{i}")
            } else {
                format!("{head}.{i}.{rest}")
            };
            set_all(spec, &path, value)?;
        }
        Ok(())
    } else {
        spec.set_path(path, value.clone()).map_err(Into::into)
    }
}

fn without(spec: &Json, keys: &[&str]) -> Json {
    Json::Obj(
        spec.pairs()
            .iter()
            .filter(|(k, _)| !keys.contains(&k.as_str()))
            .cloned()
            .collect(),
    )
}

type Item = (String, Json, Vec<(String, Json)>);

fn expand(name: &str, base: &Json) -> Result<Vec<Item>> {
    let mut items: Vec<Item> = vec![(
        name.to_owned(),
        without(base, &["variants", "sweep"]),
        Vec::new(),
    )];
    if let Some(Json::Obj(variants)) = base.get("variants") {
        items = items
            .into_iter()
            .flat_map(|(n, s, axes)| {
                variants.iter().map(move |(k, patch)| {
                    let mut axes = axes.clone();
                    axes.push(("variant".to_owned(), Json::Str(k.clone())));
                    (format!("{n}-{k}"), s.merged(patch), axes)
                })
            })
            .collect();
    }
    if let Some(sweep) = base.get("sweep") {
        let axes: Vec<(String, String, Vec<Json>)> = match sweep {
            Json::Obj(pairs) => pairs
                .iter()
                .map(|(p, v)| (p.clone(), label_of(p), v.as_arr().to_vec()))
                .collect(),
            Json::Arr(axes) => axes
                .iter()
                .map(|a| {
                    let path = a
                        .get("path")
                        .and_then(Json::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let label = a
                        .get("label")
                        .and_then(Json::as_str)
                        .map_or_else(|| label_of(&path), str::to_owned);
                    let values = a
                        .get("values")
                        .map(|v| v.as_arr().to_vec())
                        .unwrap_or_default();
                    (path, label, values)
                })
                .collect(),
            _ => return Err(format!("{name}: a sweep is an object or a list of axes").into()),
        };
        for (path, label, values) in axes {
            let mut next = Vec::new();
            for (n, s, axes) in &items {
                for (k, v) in values.iter().enumerate() {
                    let mut s = s.clone();
                    set_all(&mut s, &path, v).map_err(|e| format!("{name}: {path}: {e}"))?;
                    let mut axes = axes.clone();
                    axes.push((
                        if label.is_empty() {
                            label_of(&path)
                        } else {
                            label.clone()
                        },
                        v.clone(),
                    ));
                    // A list, an object or null is named by its place among the values, from 1.
                    let tag = match v {
                        Json::Arr(_) | Json::Obj(_) | Json::Null => format!("{}", k + 1),
                        _ => value_tag(v),
                    };
                    next.push((format!("{n}-{label}{tag}"), s, axes));
                }
            }
            items = next;
        }
    }
    Ok(items)
}

/// The cases of one file, expanded.
pub fn load(path: &Path) -> Result<Vec<Expanded>> {
    let text = std::fs::read_to_string(path)?;
    let file = Json::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let list = file
        .get("list")
        .and_then(Json::as_str)
        .ok_or_else(|| format!("{}: a case file names its list", path.display()))?
        .to_owned();
    check_name(&list)?;
    let defaults = file
        .get("defaults")
        .cloned()
        .unwrap_or(Json::Obj(Vec::new()));
    let mut out: Vec<Expanded> = Vec::new();
    for case in file.get("cases").map(Json::as_arr).unwrap_or(&[]) {
        let base = defaults.merged(case);
        let name = base
            .get("name")
            .and_then(Json::as_str)
            .ok_or_else(|| format!("{list}: every case has a name"))?
            .to_owned();
        let family = name.clone();
        for (name, spec, axes) in expand(&name, &base)? {
            check_name(&name)?;
            let tiers: Vec<String> = match spec.get("tiers") {
                Some(t) => t
                    .as_arr()
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect(),
                None => vec!["edge".into()],
            };
            let rate = spec.get("rate").and_then(Json::as_f64).unwrap_or(48_000.0);
            let mut rates = vec![(rate, String::new())];
            for r in spec.get("rates").map(Json::as_arr).unwrap_or(&[]) {
                if let Some(r) = r.as_f64()
                    && (r - rate).abs() > 0.5
                {
                    rates.push((r, rate_suffix(r)));
                }
            }
            for (rate, suffix) in rates {
                let mut spec = spec.clone();
                spec.set_path("rate", Json::Num(rate))?;
                out.push(Expanded {
                    list: list.clone(),
                    name: name.clone(),
                    suffix,
                    rate,
                    spec,
                    tiers: tiers.clone(),
                    family: family.clone(),
                    axes: axes.clone(),
                });
            }
        }
    }
    let mut slugs: Vec<String> = out.iter().map(Expanded::slug).collect();
    slugs.sort();
    if let Some(w) = slugs.windows(2).find(|w| w[0] == w[1]) {
        return Err(format!("{}: two cases are named {}", path.display(), w[0]).into());
    }
    Ok(out)
}

// ---------------------------------------------------------------------------------------------
// Pitches, keys and values that vary over a note.

/// A pitch as MIDI: a number, or a name like `G4`, `Bb3`, `F#2`.
pub fn midi_of(value: &Json) -> Result<f64> {
    if let Some(x) = value.as_f64() {
        return Ok(x);
    }
    let name = value.as_str().ok_or("a pitch is a number or a name")?;
    let mut chars = name.chars();
    let letter = chars.next().ok_or("an empty pitch name")?;
    let mut class = match letter.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return Err(format!("{name:?} is not a pitch").into()),
    };
    let rest: String = chars.collect();
    let mut octave = rest.as_str();
    while let Some(c) = octave.chars().next() {
        match c {
            '#' | '♯' => class += 1,
            'b' | '♭' => class -= 1,
            _ => break,
        }
        octave = &octave[c.len_utf8()..];
    }
    let octave: i32 = octave
        .parse()
        .map_err(|_| format!("{name:?} has no octave"))?;
    Ok(f64::from(12 * (octave + 1) + class))
}

/// A key's pitch classes as bits (bit 0 is C): `"C major"`, `"G minor"`, `"chromatic"`, or a list
/// of pitch classes.
pub fn key_mask(value: Option<&Json>) -> Result<u32> {
    let Some(value) = value else {
        return Ok(0xfff);
    };
    if let Json::Arr(classes) = value {
        return Ok(classes
            .iter()
            .filter_map(Json::as_f64)
            .fold(0, |m, c| m | 1 << ((c as i32).rem_euclid(12))));
    }
    let text = value.as_str().ok_or("a key is a name or a list")?;
    let text = text.to_lowercase();
    if text == "chromatic" {
        return Ok(0xfff);
    }
    let (tonic, scale) = text.split_once(' ').unwrap_or((&text, "major"));
    let mut letters = tonic.chars();
    let tonic: String = letters
        .next()
        .map(|c| c.to_ascii_uppercase())
        .into_iter()
        .chain(letters)
        .collect();
    let tonic = midi_of(&Json::Str(format!("{tonic}0")))? as i32 % 12;
    let steps: &[i32] = match scale.trim() {
        "major" | "ionian" => &[0, 2, 4, 5, 7, 9, 11],
        "minor" | "natural minor" | "aeolian" => &[0, 2, 3, 5, 7, 8, 10],
        "harmonic minor" => &[0, 2, 3, 5, 7, 8, 11],
        "melodic minor" => &[0, 2, 3, 5, 7, 9, 11],
        "dorian" => &[0, 2, 3, 5, 7, 9, 10],
        "mixolydian" => &[0, 2, 4, 5, 7, 9, 10],
        "pentatonic" | "major pentatonic" => &[0, 2, 4, 7, 9],
        "minor pentatonic" => &[0, 3, 5, 7, 10],
        "blues" => &[0, 3, 5, 6, 7, 10],
        other => return Err(format!("no scale {other:?}").into()),
    };
    Ok(steps
        .iter()
        .fold(0, |m, s| m | 1 << ((tonic + s).rem_euclid(12))))
}

/// A value over a note: a number, `{"ramp": [from, to]}` across it, or `{"points": [[s, v], …]}`
/// (seconds from the note's start, linear between, held past the ends).
#[derive(Clone, Debug)]
enum Curve {
    Const(f64),
    Ramp(f64, f64),
    Points(Vec<(f64, f64)>),
}

impl Curve {
    fn of(value: &Json) -> Option<Curve> {
        if let Some(x) = value.as_f64() {
            return Some(Curve::Const(x));
        }
        if let Some(r) = value.get("ramp") {
            let r = r.as_arr();
            return Some(Curve::Ramp(r.first()?.as_f64()?, r.get(1)?.as_f64()?));
        }
        if let Some(p) = value.get("points") {
            let points: Vec<(f64, f64)> = p
                .as_arr()
                .iter()
                .filter_map(|pt| {
                    Some((
                        pt.as_arr().first()?.as_f64()?,
                        pt.as_arr().get(1)?.as_f64()?,
                    ))
                })
                .collect();
            return (!points.is_empty()).then_some(Curve::Points(points));
        }
        None
    }

    /// At `t` s into a note `length` s long.
    fn at(&self, t: f64, length: f64) -> f64 {
        match self {
            Curve::Const(x) => *x,
            Curve::Ramp(a, b) => a + (b - a) * (t / length.max(1e-9)).clamp(0.0, 1.0),
            Curve::Points(points) => {
                if t <= points[0].0 {
                    return points[0].1;
                }
                for w in points.windows(2) {
                    if t <= w[1].0 {
                        let u = (t - w[0].0) / (w[1].0 - w[0].0).max(1e-12);
                        return w[0].1 + (w[1].1 - w[0].1) * u;
                    }
                }
                points[points.len() - 1].1
            }
        }
    }
}

fn num(spec: &Json, key: &str, default: f64) -> f64 {
    spec.get(key).and_then(Json::as_f64).unwrap_or(default)
}

/// A raised-cosine move from 0 to 1, or a straight one.
fn shape(u: f64, linear: bool) -> f64 {
    let u = u.clamp(0.0, 1.0);
    if linear {
        u
    } else {
        0.5 - 0.5 * (PI * u).cos()
    }
}

/// 0 → 1 over `rise`, held `hold`, 1 → 0 over `fall` (all s), from `at`.
fn trapezoid(t: f64, at: f64, rise: f64, hold: f64, fall: f64) -> f64 {
    let x = t - at;
    if x <= 0.0 {
        0.0
    } else if x < rise {
        shape(x / rise.max(1e-9), false)
    } else if x < rise + hold {
        1.0
    } else if x < rise + hold + fall {
        1.0 - shape((x - rise - hold) / fall.max(1e-9), false)
    } else {
        0.0
    }
}

// ---------------------------------------------------------------------------------------------
// A line: one monophonic voice, its notes and its unpitched sounds.

/// What a line is made of, per sample, and its parts' truth.
pub struct LineTruth {
    pub note: Vec<f64>,
    pub offset: Vec<f64>,
    pub drift: Vec<f64>,
    pub vibrato: Vec<f64>,
    pub jitter: Vec<f64>,
    pub transition: Vec<f64>,
    /// The pitched part's amplitude, its peak 1 over the line's loudest note at 0 dB.
    pub amp: Vec<f64>,
    /// The unpitched elements' kind where one sounds, per sample (an index into `kinds`).
    pub unvoiced: Vec<u16>,
    pub kinds: Vec<String>,
    pub events: Vec<Json>,
    /// Each note's truth: onset, end, intended MIDI, sung offset.
    pub notes: Vec<(f64, f64, f64, f64)>,
}

pub struct RenderedLine {
    pub profile: Profile,
    pub line: Line,
    pub truth: LineTruth,
    pub tone: Vec<f64>,
    /// The tone's own noise and the unpitched elements.
    pub noise: Vec<f64>,
    pub marks: Vec<f64>,
    pub sub_marks: Vec<f64>,
    /// The tone's RMS at full amplitude, for levels set against it.
    pub reference_rms: f64,
    /// The voice engine's formants every `FORMANT_BLOCK` samples, as sounded (moved by the ratio in
    /// a re-render that moves them), and its harmonics-to-aspiration ratio per sample, dB.
    pub formant_blocks: Option<Vec<voice::Formants>>,
    pub hnr_db: Option<Vec<f64>>,
}

/// The voice engine's formants are kept every this many samples.
const FORMANT_BLOCK: usize = 16;

struct NoteAt {
    index: usize,
    start: f64,
    length: f64,
    legato_in: bool,
    legato_out: bool,
    pitched: bool,
}

fn profile_for(spec: &Json) -> Result<Profile> {
    let name = spec
        .get("profile")
        .and_then(Json::as_str)
        .unwrap_or("voice");
    let mut p = match name {
        "saw" | "square" | "sine" | "flat" => Profile {
            name: "saw",
            tilt_soft: 6.02,
            tilt_loud: 6.02,
            resonances: &[],
            rolloff_hz: 20_000.0,
            rolloff_db_oct: 0.0,
            even_db: if name == "square" { -300.0 } else { 0.0 },
            even_until_hz: if name == "square" { 1e9 } else { 0.0 },
            formant_tuning: false,
            noise_db: -120.0,
            noise_band: (1000.0, 8000.0),
            inharmonicity: 0.0,
            shimmer_db: 0.0,
            attack: 0.01,
            release: 0.05,
        },
        other => {
            let known = [
                "violin",
                "viola",
                "cello",
                "double-bass",
                "plucked-bass",
                "voice",
                "soprano",
                "tenor",
                "bassoon",
                "trombone",
                "clarinet",
                "saxophone",
                "horn",
                "flute",
            ];
            if !known.contains(&other) {
                return Err(format!("no profile {other:?}").into());
            }
            additive::profile(other)
        }
    };
    if name == "sine" {
        p.tilt_soft = 400.0;
        p.tilt_loud = 400.0;
    }
    // `flat`: every harmonic at 0 dB until `source.harmonics_db` gives each its level.
    if name == "flat" {
        p.tilt_soft = 0.0;
        p.tilt_loud = 0.0;
    }
    let source = spec.get("source").cloned().unwrap_or(Json::Null);
    if let Some(x) = source.get("noise_db").and_then(Json::as_f64) {
        p.noise_db = x;
    }
    if let Some(x) = source.get("inharmonicity").and_then(Json::as_f64) {
        p.inharmonicity = x;
    }
    if let Some(x) = source.get("shimmer_db").and_then(Json::as_f64) {
        p.shimmer_db = x;
    }
    if let Some(x) = source.get("tilt_db").and_then(Json::as_f64) {
        p.tilt_soft = x;
        p.tilt_loud = x;
    }
    if let Some(x) = source.get("attack_ms").and_then(Json::as_f64) {
        p.attack = x / 1000.0;
    }
    if let Some(x) = source.get("release_ms").and_then(Json::as_f64) {
        p.release = x / 1000.0;
    }
    Ok(p)
}

/// The notes' places in time: `at` where given, else after the previous one's end and its
/// `gap`; legato where one starts as the one before ends.
fn place(notes: &[Json]) -> Result<Vec<NoteAt>> {
    let mut placed: Vec<NoteAt> = Vec::new();
    let mut end = 0.0f64;
    for (index, n) in notes.iter().enumerate() {
        let pitched = n.get("noise").is_none();
        if pitched && n.get("pitch").is_none() {
            return Err(format!("note {index} has no pitch and is no noise").into());
        }
        let length = n
            .get("length")
            .and_then(Json::as_f64)
            .ok_or_else(|| format!("note {index} has no length"))?;
        let start = match n.get("at").and_then(Json::as_f64) {
            Some(at) => at,
            None if index == 0 => num(n, "gap", 0.0),
            None => end + num(n, "gap", 0.0),
        };
        let legato_in = match placed.last() {
            Some(prev) => prev.pitched && pitched && (start - end).abs() < 1e-9,
            None => false,
        };
        if let Some(prev) = placed.last_mut() {
            prev.legato_out = legato_in;
        }
        placed.push(NoteAt {
            index,
            start,
            length,
            legato_in,
            legato_out: false,
            pitched,
        });
        end = start + length;
    }
    Ok(placed)
}

/// Builds and renders one line. `f0_override`, when given, replaces the composed f0 sample by
/// sample where it is above 0 (a re-render); `formants_moved` then stretches the envelope by the
/// ratio. `stream` names the line among the case's, so its draws are its own.
pub fn render_line(
    spec: &Json,
    rate: f64,
    seed: u64,
    stream: &str,
    f0_override: Option<&[f64]>,
    formants_moved: bool,
) -> Result<RenderedLine> {
    let profile = profile_for(spec)?;
    let notes_json = spec.get("notes").map(Json::as_arr).unwrap_or(&[]);
    if notes_json.is_empty() {
        return Err("a line has no notes".into());
    }
    let placed = place(notes_json)?;
    let total = placed
        .iter()
        .map(|p| p.start + p.length)
        .fold(0.0f64, f64::max);
    let n = (total * rate).ceil() as usize + 1;
    let mut truth = LineTruth {
        note: vec![0.0; n],
        offset: vec![0.0; n],
        drift: vec![0.0; n],
        vibrato: vec![0.0; n],
        jitter: vec![0.0; n],
        transition: vec![0.0; n],
        amp: vec![0.0; n],
        unvoiced: vec![0; n],
        kinds: vec![String::new()],
        events: Vec::new(),
        notes: Vec::new(),
    };
    let line_source = spec.get("source").cloned().unwrap_or(Json::Null);
    let mut sub_db = vec![f64::NEG_INFINITY; n];
    let mut weaker_db = vec![0.0; n];
    let mut pulse_weaker_db = vec![0.0; n];
    let mut formant_segments: Vec<(usize, Vec<(f64, f64)>)> = Vec::new();
    // The voice engine's: its voice, each note's vowel (formants every block), its source.
    let engine_voice = spec.get("engine").and_then(Json::as_str) == Some("voice");
    let voice_kind = spec
        .get("voice")
        .and_then(Json::as_str)
        .and_then(voice::Voice::named)
        .unwrap_or(voice::Voice::Man);
    let line_vowel = spec
        .get("vowel")
        .and_then(Json::as_str)
        .unwrap_or("a")
        .to_owned();
    let default_set =
        voice::vowel(&line_vowel, voice_kind).ok_or_else(|| format!("no vowel {line_vowel:?}"))?;
    let mut blocks: Vec<voice::Formants> = vec![default_set; n / FORMANT_BLOCK + 1];
    let mut open = vec![0.6; n];
    let mut voice_tilt = vec![0.0; n];
    let mut aspiration = vec![-35.0; n];
    let mut shimmer_db = 0.0f64;
    let mut rough_depth = vec![0.0; n];
    let mut relatives: Vec<(usize, usize, Vec<f64>)> = Vec::new();
    let mut bright = vec![num(&line_source, "brightness", 0.6); n];
    let mut noise_amount = vec![0.0; n];
    let mut jitter_pct = vec![0.0; n];
    let mut alternate_pct = vec![0.0; n];
    let mut jitter_corr = 0.0f64;
    let mut rough_spec: Option<Json> = line_source.get("roughness").cloned();
    let sample = |t: f64| ((t * rate).round().max(0.0) as usize).min(n - 1);
    let mut prev_cents: Option<f64> = None;
    let mut unpitched: Vec<(usize, usize, Json)> = Vec::new();

    for p in &placed {
        let n_json = &notes_json[p.index];
        let a = sample(p.start);
        let b = sample(p.start + p.length);
        if !p.pitched {
            unpitched.push((a, b, n_json.clone()));
            continue;
        }
        let midi = midi_of(n_json.get("pitch").expect("checked"))?;
        let offset = num(n_json, "offset_c", 0.0);
        let cents_here = midi * 100.0 + offset;
        let source = line_source.merged(n_json.get("source").unwrap_or(&Json::Null));
        let len = p.length;
        let attack = if p.legato_in {
            0.0
        } else {
            num(n_json, "attack_ms", profile.attack * 1000.0) / 1000.0
        };
        let release = if p.legato_out {
            0.0
        } else {
            (num(n_json, "release_ms", profile.release * 1000.0) / 1000.0).min(0.5 * len)
        };
        let level = Curve::of(n_json.get("level_db").unwrap_or(&Json::Num(0.0)))
            .unwrap_or(Curve::Const(0.0));
        let tremolo = n_json.get("tremolo").cloned();
        // The way in.
        let way_in = n_json.get("in").cloned().unwrap_or(Json::Null);
        let kind = way_in.get("kind").and_then(Json::as_str).unwrap_or("step");
        let way_ms = num(&way_in, "ms", 0.0) / 1000.0;
        let linear = way_in.get("shape").and_then(Json::as_str) == Some("linear");
        let from_prev = prev_cents.filter(|_| p.legato_in).unwrap_or(cents_here);
        let way = |t: f64| -> f64 {
            match kind {
                "glide" if t < way_ms => {
                    (from_prev - cents_here) * (1.0 - shape(t / way_ms, linear))
                }
                "scoop" if t < way_ms => {
                    num(&way_in, "from_c", -100.0) * (1.0 - shape(t / way_ms, linear))
                }
                "overshoot" if t < way_ms => {
                    num(&way_in, "by_c", 40.0) * (1.0 - shape(t / way_ms, linear))
                }
                "pause" => {
                    let from = num(&way_in, "from_c", -150.0);
                    let at = num(&way_in, "at_c", -60.0);
                    let hold = num(&way_in, "pause_ms", 20.0) / 1000.0;
                    let leg = ((way_ms - hold) / 2.0).max(1e-4);
                    if t < leg {
                        from + (at - from) * shape(t / leg, linear)
                    } else if t < leg + hold {
                        at
                    } else if t < 2.0 * leg + hold {
                        at * (1.0 - shape((t - leg - hold) / leg, linear))
                    } else {
                        0.0
                    }
                }
                _ => 0.0,
            }
        };
        let settled = match kind {
            "glide" | "scoop" | "overshoot" | "pause" => p.start + way_ms,
            _ => p.start,
        };
        // Vibrato.
        let vib = n_json.get("vibrato").cloned();
        let mut vib_phase = vib
            .as_ref()
            .map_or(0.0, |v| num(v, "phase_deg", 0.0).to_radians());
        // Drift.
        let drift = n_json.get("drift").cloned();
        let mut drift_noise = Vec::new();
        if let Some(d) = &drift
            && d.get("rms_c").is_some()
        {
            let mut rng = Rng::stream(seed, &format!("{stream} drift {}", p.index));
            drift_noise = slow_noise(&mut rng, b - a + 1, rate, num(d, "smooth_hz", 1.0));
        }
        let events = n_json
            .get("events")
            .map(|e| e.as_arr().to_vec())
            .unwrap_or_default();
        let falls: Vec<(f64, f64)> = events
            .iter()
            .filter(|e| e.get("kind").and_then(Json::as_str) == Some("fall"))
            .map(|e| (num(e, "by_c", -200.0), num(e, "ms", 150.0) / 1000.0))
            .collect();
        let jitter_here = n_json.get("jitter").or_else(|| spec.get("jitter")).cloned();
        if let Some(j) = &jitter_here {
            jitter_corr = num(j, "corr", 0.0);
        }
        // Source values per sample.
        if let Some(f) = source.get("formants") {
            let pairs: Vec<(f64, f64)> = f
                .as_arr()
                .iter()
                .filter_map(|p| Some((p.as_arr().first()?.as_f64()?, p.as_arr().get(1)?.as_f64()?)))
                .collect();
            if !pairs.is_empty() {
                formant_segments.push((a, pairs));
            }
        }
        let sub_curve = source.get("sub_db").and_then(Curve::of);
        let weaker_curve = source.get("every_other_period_db").and_then(Curve::of);
        let pulse_curve = source.get("every_other_pulse_db").and_then(Curve::of);
        let rel: Vec<(usize, usize, Curve)> = {
            let mut rel = Vec::new();
            if let Some(c) = source.get("h1_re_h2_db").and_then(Curve::of) {
                rel.push((1, 2, c));
            }
            if let Some(c) = source.get("h3_re_h2_db").and_then(Curve::of) {
                rel.push((3, 2, c));
            }
            for r in source.get("relative").map(Json::as_arr).unwrap_or(&[]) {
                if let (Some(h), Some(to), Some(c)) = (
                    r.get("harmonic").and_then(Json::as_f64),
                    r.get("to").and_then(Json::as_f64),
                    r.get("db").and_then(Curve::of),
                ) {
                    rel.push((h as usize, to as usize, c));
                }
            }
            rel
        };
        if let Some(r) = source.get("roughness") {
            rough_spec = Some(r.clone());
        }
        let rough_curve = source
            .get("roughness")
            .and_then(|r| r.get("depth"))
            .and_then(Curve::of);
        let bright_curve = source.get("brightness").and_then(Curve::of);
        let open_curve = source.get("open").and_then(Curve::of);
        let voice_tilt_curve = source.get("tilt_db").and_then(Curve::of);
        let aspiration_curve = source.get("aspiration_db").and_then(Curve::of);
        if let Some(x) = source.get("shimmer_db").and_then(Json::as_f64) {
            shimmer_db = x;
        }
        if engine_voice {
            let name = n_json
                .get("vowel")
                .and_then(Json::as_str)
                .unwrap_or(&line_vowel)
                .to_owned();
            let from =
                voice::vowel(&name, voice_kind).ok_or_else(|| format!("no vowel {name:?}"))?;
            let to = match n_json.get("vowel_to").and_then(Json::as_str) {
                Some(v) => voice::vowel(v, voice_kind).ok_or_else(|| format!("no vowel {v:?}"))?,
                None => from,
            };
            let given: Option<voice::Formants> = n_json
                .get("formants")
                .or_else(|| spec.get("formants"))
                .map(|f| {
                    let mut set = from;
                    for (k, p) in f.as_arr().iter().enumerate().take(5) {
                        if let (Some(c), Some(b)) = (
                            p.as_arr().first().and_then(Json::as_f64),
                            p.as_arr().get(1).and_then(Json::as_f64),
                        ) {
                            set[k] = (c, b);
                        }
                    }
                    set
                });
            let at = num(n_json, "vowel_at", 0.0);
            let glide = num(n_json, "vowel_ms", 150.0) / 1000.0;
            let singer = spec.get("singer").and_then(Json::as_bool).unwrap_or(false);
            let tune_f1 = spec.get("tune_f1").and_then(Json::as_bool).unwrap_or(false);
            let midi_here = midi_of(n_json.get("pitch").expect("checked"))?;
            for blk in a / FORMANT_BLOCK..=(b / FORMANT_BLOCK).min(blocks.len() - 1) {
                let t = (blk * FORMANT_BLOCK).saturating_sub(a) as f64 / rate;
                let u = ((t - at) / glide.max(1e-6)).clamp(0.0, 1.0);
                let mut set = given.unwrap_or(from);
                if given.is_none() {
                    for k in 0..5 {
                        set[k].0 = from[k].0 + (to[k].0 - from[k].0) * shape(u, false);
                        set[k].1 = from[k].1 + (to[k].1 - from[k].1) * shape(u, false);
                    }
                }
                if singer {
                    // The singer's formant: F3 to F5 drawn together near 3 kHz (Sundberg 1987).
                    let base = match voice_kind {
                        voice::Voice::Man => 2600.0,
                        voice::Voice::Woman => 2900.0,
                        voice::Voice::Child => 3200.0,
                    };
                    set[2].0 = base;
                    set[3].0 = base * 1.12;
                    set[4].0 = base * 1.25;
                }
                if tune_f1 {
                    set[0].0 = set[0].0.max(1.05 * midi_hz(midi_here));
                }
                blocks[blk] = set;
            }
        }
        let noise_on = num(&source, "noise", 1.0);
        for (h, to, _) in &rel {
            if !relatives.iter().any(|(rh, rt, _)| rh == h && rt == to) {
                relatives.push((*h, *to, vec![f64::NAN; n]));
            }
        }
        let mut gaps: Vec<(f64, f64, Option<Json>)> = Vec::new();
        for e in &events {
            if e.get("kind").and_then(Json::as_str) == Some("gap") {
                gaps.push((
                    num(e, "at", 0.0),
                    num(e, "ms", 20.0) / 1000.0,
                    e.get("fill").cloned(),
                ));
            }
        }
        for i in a..=b.min(n - 1) {
            let t = (i - a) as f64 / rate;
            if i == b && p.legato_out {
                break;
            }
            truth.note[i] = midi;
            truth.offset[i] = offset;
            let mut transition = way(t);
            for e in &events {
                let kind = e.get("kind").and_then(Json::as_str);
                if let Some("dip" | "excursion" | "step") = kind {
                    let depth = num(e, "depth_c", num(e, "by_c", -100.0));
                    let in_s = num(e, "in_ms", 10.0) / 1000.0;
                    let hold = if kind == Some("step") {
                        1e9
                    } else {
                        num(e, "hold_ms", 50.0) / 1000.0
                    };
                    let out_s = num(e, "out_ms", 10.0) / 1000.0;
                    transition += depth * trapezoid(t, num(e, "at", 0.0), in_s, hold, out_s);
                }
            }
            for &(by, ms) in &falls {
                let from = len - release - ms;
                if t > from {
                    transition += by * shape((t - from) / ms.max(1e-9), false);
                }
            }
            truth.transition[i] = transition;
            if let Some(v) = &vib {
                let u = t / len.max(1e-9);
                let rate_hz = num(v, "rate_hz", 5.5)
                    + (num(v, "rate_to_hz", num(v, "rate_hz", 5.5)) - num(v, "rate_hz", 5.5)) * u;
                let depth = num(v, "depth_c", 50.0)
                    + (num(v, "depth_to_c", num(v, "depth_c", 50.0)) - num(v, "depth_c", 50.0)) * u;
                let delay = num(v, "delay_ms", 0.0) / 1000.0;
                let rise = num(v, "rise_ms", 0.0) / 1000.0;
                let onset = if t < delay {
                    0.0
                } else if rise > 0.0 {
                    shape((t - delay) / rise, false)
                } else {
                    1.0
                };
                let s = vib_phase.sin();
                let wave = match v.get("shape").and_then(Json::as_str).unwrap_or("sine") {
                    "triangle" => (2.0 / PI) * s.asin(),
                    "square" => {
                        let beta = 0.01 + 10.0 * num(v, "squareness", 1.0);
                        (beta * s).tanh() / beta.tanh()
                    }
                    _ => s,
                };
                let value = match v.get("asym").map(Json::as_arr) {
                    Some([up, down]) => {
                        if wave >= 0.0 {
                            wave * up.as_f64().unwrap_or(depth)
                        } else {
                            wave * down.as_f64().unwrap_or(depth)
                        }
                    }
                    _ => wave * depth,
                };
                truth.vibrato[i] = num(v, "centre_c", 0.0) + onset * value;
                if t >= delay {
                    vib_phase += TAU * rate_hz / rate;
                }
            }
            if let Some(d) = &drift {
                truth.drift[i] = if d.get("rms_c").is_some() {
                    num(d, "rms_c", 5.0) * drift_noise.get(i - a).copied().unwrap_or(0.0)
                } else {
                    let over = num(d, "over_s", len);
                    num(d, "from_c", 0.0)
                        + (num(d, "to_c", 0.0) - num(d, "from_c", 0.0))
                            * (t / over.max(1e-9)).min(1.0)
                };
            }
            // Amplitude.
            let mut g = db_to_gain(level.at(t, len));
            if attack > 0.0 {
                g *= crate::sets::attack(t, attack);
            }
            if release > 0.0 && t > len - release {
                g *= crate::sets::release(t - (len - release), release);
                // The last 5 ms fade from -40 dB to silence.
                let left = len - t;
                if left < 0.005 {
                    g *= (left / 0.005).max(0.0);
                }
            }
            if let Some(tr) = &tremolo {
                let depth = num(tr, "depth_db", 6.0);
                let phase = TAU * num(tr, "rate_hz", 6.0) * t;
                g *= db_to_gain(-depth * (0.5 - 0.5 * phase.cos()));
            }
            for e in &events {
                if e.get("kind").and_then(Json::as_str) == Some("level") {
                    let x = trapezoid(
                        t,
                        num(e, "at", 0.0),
                        num(e, "in_ms", 10.0) / 1000.0,
                        num(e, "hold_ms", 50.0) / 1000.0,
                        num(e, "out_ms", 10.0) / 1000.0,
                    );
                    g *= db_to_gain(num(e, "db", -6.0) * x);
                }
            }
            for &(at, ms, _) in &gaps {
                g *= 1.0 - trapezoid(t, at - 0.002, 0.002, ms, 0.002);
            }
            truth.amp[i] = g;
            noise_amount[i] = g * noise_on;
            if let Some(c) = &sub_curve {
                sub_db[i] = c.at(t, len);
            }
            if let Some(c) = &weaker_curve {
                weaker_db[i] = c.at(t, len);
            }
            if let Some(c) = &pulse_curve {
                pulse_weaker_db[i] = c.at(t, len);
            }
            if let Some(c) = &rough_curve {
                rough_depth[i] = c.at(t, len);
            }
            if let Some(c) = &bright_curve {
                bright[i] = c.at(t, len);
            }
            if let Some(c) = &open_curve {
                open[i] = c.at(t, len);
            }
            if let Some(c) = &voice_tilt_curve {
                voice_tilt[i] = c.at(t, len);
            }
            if let Some(c) = &aspiration_curve {
                aspiration[i] = c.at(t, len);
            }
            for (h, to, c) in &rel {
                if let Some((_, _, v)) =
                    relatives.iter_mut().find(|(rh, rt, _)| rh == h && rt == to)
                {
                    v[i] = c.at(t, len);
                }
            }
            if let Some(j) = &jitter_here {
                jitter_pct[i] = num(j, "percent", 0.0);
                alternate_pct[i] = num(j, "alternate_percent", 0.0);
            }
        }
        for &(at, ms, ref fill) in &gaps {
            let from = p.start + at;
            truth.events.push(obj(vec![
                ("kind", "gap".into()),
                ("start", from.into()),
                ("end", (from + ms).into()),
                ("fill", fill.clone().unwrap_or(Json::Null)),
            ]));
            if let Some(fill) = fill {
                let mut element = obj(vec![("noise", fill.clone()), ("length", ms.into())]);
                element.push("at", from);
                unpitched.push((sample(from), sample(from + ms), element));
            }
        }
        for e in &events {
            let mut e = e.clone();
            if let Some(at) = e.get("at").and_then(Json::as_f64) {
                e.push("start", p.start + at);
            }
            e.push("note", Json::from(truth.notes.len() + 1));
            truth.events.push(e);
        }
        truth.events.push(obj(vec![
            ("kind", "note".into()),
            ("n", Json::from(truth.notes.len() + 1)),
            ("midi", midi.into()),
            ("offset_c", offset.into()),
            ("onset", p.start.into()),
            ("end", (p.start + p.length).into()),
            ("settled", settled.into()),
            ("legato_in", p.legato_in.into()),
            ("in", way_in.clone()),
            ("vibrato", vib.clone().unwrap_or(Json::Null)),
            ("drift", drift.clone().unwrap_or(Json::Null)),
            ("source", source.clone()),
        ]));
        truth
            .notes
            .push((p.start, p.start + p.length, midi, offset));
        prev_cents = Some(cents_here);
    }

    // Between notes the pitch holds the nearest note's, so the phase runs on smoothly.
    let mut last = placed
        .iter()
        .find(|p| p.pitched)
        .and_then(|p| midi_of(notes_json[p.index].get("pitch")?).ok())
        .unwrap_or(69.0);
    let mut cents = vec![0.0; n];
    for (i, c) in cents.iter_mut().enumerate() {
        if truth.note[i] > 0.0 {
            last = truth.note[i] + truth.offset[i] / 100.0;
            *c = truth.note[i] * 100.0
                + truth.offset[i]
                + truth.drift[i]
                + truth.vibrato[i]
                + truth.transition[i];
        } else {
            *c = last * 100.0;
        }
    }
    // Jitter: a new value each period of the pitch without it, correlated with the last; and
    // diplophonia, the period's length alternating longer and shorter by a share of itself.
    let mut rng = Rng::stream(seed, &format!("{stream} jitter"));
    let mut cycles = 0.0f64;
    let mut value = 0.0f64;
    let mut longer = true;
    let mut hz = vec![0.0; n];
    for i in 0..n {
        let base = midi_hz(cents[i] / 100.0);
        let before = cycles;
        cycles += base / rate;
        let new_period = cycles.floor() > before.floor();
        if new_period && jitter_pct[i] > 0.0 {
            let sigma = 1200.0 * (1.0 + jitter_pct[i] / 100.0).log2();
            value = jitter_corr * value
                + (1.0 - jitter_corr * jitter_corr).max(0.0).sqrt() * sigma * rng.normal();
        }
        if jitter_pct[i] == 0.0 {
            value = 0.0;
        }
        if new_period {
            longer = !longer;
        }
        let alternate = if alternate_pct[i] > 0.0 {
            let share = alternate_pct[i] / 100.0;
            // A period `share` longer is a pitch that much lower, and the next `share` shorter.
            if longer {
                -1200.0 * (1.0 + share).log2()
            } else {
                -1200.0 * (1.0 - share).log2()
            }
        } else {
            0.0
        };
        truth.jitter[i] = value + alternate;
        hz[i] = midi_hz((cents[i] + value + alternate) / 100.0);
    }
    let mut formant_scale = None;
    if let Some(over) = f0_override {
        let mut scale = vec![1.0; n];
        for i in 0..n {
            if let Some(&v) = over.get(i)
                && v > 0.0
            {
                if formants_moved {
                    scale[i] = v / hz[i];
                }
                hz[i] = v;
            }
        }
        if formants_moved {
            formant_scale = Some(scale);
        }
    }

    let lowest = hz
        .iter()
        .zip(&truth.amp)
        .filter(|(_, a)| **a > 0.0)
        .map(|(h, _)| *h)
        .fold(f64::INFINITY, f64::min);
    let harmonics = if lowest.is_finite() {
        ((0.42 * rate / lowest).ceil() as usize).clamp(additive::MAX_HARMONICS, 400)
    } else {
        additive::MAX_HARMONICS
    };
    let roughness = rough_spec.map(|r| Roughness {
        odd: r.get("odd").and_then(Json::as_bool).unwrap_or(true),
        even: r.get("even").and_then(Json::as_bool).unwrap_or(false),
        from: num(&r, "from", 3.0) as usize,
        depth: rough_depth.clone(),
        smooth_s: num(&r, "smooth_ms", 2.0) / 1000.0,
    });
    // Every odd harmonic from the 3rd weaker by `odd_db` against the envelope (a voice whose odd
    // series is weak throughout, not only its fundamental).
    let odd_db = num(&line_source, "odd_db", 0.0);
    let mut harmonic_db: Vec<(usize, f64)> = if odd_db != 0.0 {
        (3..=harmonics).step_by(2).map(|k| (k, odd_db)).collect()
    } else {
        Vec::new()
    };
    // Each harmonic's level given outright, dB, from the 1st; those past the list are silent.
    if let Some(levels) = line_source.get("harmonics_db") {
        let levels: Vec<f64> = levels.as_arr().iter().filter_map(Json::as_f64).collect();
        for k in 1..=harmonics {
            harmonic_db.push((k, levels.get(k - 1).copied().unwrap_or(-300.0)));
        }
    }
    let line = Line {
        hz,
        amp: truth.amp.clone(),
        noise: noise_amount,
        bright,
        harmonic_db,
        only: None,
        centre_hz: None,
        harmonics,
        relative: relatives,
        sub_db: sub_db.iter().any(|v| v.is_finite()).then_some(sub_db),
        roughness,
        formant_scale,
        formants: (!formant_segments.is_empty()).then_some(formant_segments),
        follow: line_source.get("follow_db_per_100c").map(|slopes| {
            let slopes: Vec<f64> = slopes.as_arr().iter().filter_map(Json::as_f64).collect();
            let deviation: Vec<f64> = (0..n)
                .map(|i| {
                    (truth.drift[i] + truth.vibrato[i] + truth.transition[i])
                        .clamp(-FOLLOW_REACH_C, FOLLOW_REACH_C)
                })
                .collect();
            (slopes, deviation)
        }),
    };
    let mut rng = Rng::stream(seed, stream);
    let mut formant_blocks = None;
    let mut hnr_db = None;
    let mut parts = if engine_voice {
        // A re-render that moves the formants moves them by the f0's ratio, block by block.
        if let Some(scale) = &line.formant_scale {
            for (blk, set) in blocks.iter_mut().enumerate() {
                let r = scale[(blk * FORMANT_BLOCK).min(n - 1)];
                for f in set.iter_mut() {
                    f.0 *= r;
                }
            }
        }
        let mut shimmer_rng = Rng::stream(seed, &format!("{stream} shimmer"));
        let periods = (line.hz.iter().sum::<f64>() / rate) as usize + 2;
        let gains: Vec<f64> = (0..periods)
            .map(|_| db_to_gain(shimmer_db * shimmer_rng.normal()))
            .collect();
        let formants = |i: usize| blocks[(i / FORMANT_BLOCK).min(blocks.len() - 1)];
        // Every second glottal pulse weaker at the source (`every_other_pulse_db`), held for its
        // period from where it starts, so the alternation rings through the tract into the next.
        let period_gain = |k: usize, start: usize| {
            let shimmer = gains.get(k).copied().unwrap_or(1.0);
            let weaker = pulse_weaker_db[start.min(n - 1)];
            if k % 2 == 1 && weaker != 0.0 {
                shimmer * db_to_gain(-weaker.abs())
            } else {
                shimmer
            }
        };
        let voiced = voice::render(
            &voice::VoiceLine {
                hz: &line.hz,
                amp: &line.amp,
                open: &open,
                tilt_db: &voice_tilt,
                aspiration_db: &aspiration,
                formants: &formants,
                period_gain: &period_gain,
            },
            rate,
            &mut rng,
        );
        formant_blocks = Some(blocks.clone());
        hnr_db = Some(aspiration.iter().map(|a| -a).collect());
        // The doubled period's marks: each strong pulse's closure where the pulses alternate.
        let sub_marks: Vec<f64> = voiced
            .marks
            .iter()
            .enumerate()
            .filter(|&(k, &m)| {
                k % 2 == 0 && pulse_weaker_db[(m.max(0.0) as usize).min(n - 1)] != 0.0
            })
            .map(|(_, &m)| m)
            .collect();
        if !sub_marks.is_empty() {
            truth.events.push(obj(vec![
                ("kind", "every_other_pulse_weaker".into()),
                (
                    "max_db",
                    pulse_weaker_db
                        .iter()
                        .fold(0.0f64, |m, d| m.max(d.abs()))
                        .into(),
                ),
            ]));
        }
        additive::Parts {
            tone: voiced.tone,
            noise: voiced.noise,
            marks: voiced.marks,
            sub_marks,
        }
    } else {
        additive::render_parts(&profile, &line, rate, &mut rng)
    };
    // Period doubling in time: every other period of the tone weaker by `every_other_period_db`,
    // switched at the period marks over a twentieth of a period. Its doubled period's marks are
    // every second mark.
    if weaker_db.iter().any(|&d| d != 0.0) {
        let mut gain = vec![1.0; n];
        let mut doubled = Vec::new();
        for (k, w) in parts.marks.windows(2).enumerate() {
            let (a, b) = (w[0].max(0.0) as usize, (w[1].max(0.0) as usize).min(n));
            let weak = k % 2 == 1;
            if !weak && weaker_db[a.min(n - 1)] != 0.0 {
                doubled.push(w[0]);
            }
            let ramp = ((w[1] - w[0]) / 20.0).max(1.0);
            for i in a..b {
                let d = weaker_db[i];
                if d == 0.0 {
                    continue;
                }
                let low = db_to_gain(-d.abs());
                let (from, to) = if weak { (1.0, low) } else { (low, 1.0) };
                let x = ((i as f64 - w[0]) / ramp).clamp(0.0, 1.0);
                gain[i] = from + (to - from) * shape(x, false);
            }
        }
        for (v, g) in parts.tone.iter_mut().zip(&gain) {
            *v *= g;
        }
        parts.sub_marks.extend(doubled);
        parts.sub_marks.sort_by(f64::total_cmp);
        truth.events.push(obj(vec![
            ("kind", "every_other_period_weaker".into()),
            (
                "max_db",
                weaker_db.iter().fold(0.0f64, |m, d| m.max(d.abs())).into(),
            ),
        ]));
    }
    let peak_amp = truth.amp.iter().fold(0.0f64, |p, &a| p.max(a));
    let full: Vec<usize> = (0..n).filter(|&i| truth.amp[i] > 0.7 * peak_amp).collect();
    let reference_rms = if full.is_empty() {
        0.1
    } else {
        (full
            .iter()
            .map(|&i| (parts.tone[i] / truth.amp[i]).powi(2))
            .sum::<f64>()
            / full.len() as f64)
            .sqrt()
    };
    let mut noise = parts.noise;
    // The unpitched elements: band-limited noise at a level against the tone's.
    for (k, (a, b, element)) in unpitched.iter().enumerate() {
        let spec = element.get("noise").cloned().unwrap_or(Json::Null);
        let band = spec.get("band").map(Json::as_arr).unwrap_or(&[]);
        let lo = band.first().and_then(Json::as_f64).unwrap_or(4000.0);
        let hi = band.get(1).and_then(Json::as_f64).unwrap_or(10_000.0);
        let kind = spec
            .get("kind")
            .and_then(Json::as_str)
            .unwrap_or("noise")
            .to_owned();
        let level = num(&spec, "level_db", -20.0);
        let attack = num(&spec, "attack_ms", 5.0) / 1000.0;
        let release = num(&spec, "release_ms", 10.0) / 1000.0;
        let len = b.saturating_sub(*a);
        let mut rng = Rng::stream(seed, &format!("{stream} unpitched {k}"));
        let mut burst = white(&mut rng, len);
        for f in [
            Biquad::highpass(rate, lo, 0.707),
            Biquad::highpass(rate, lo, 0.707),
            Biquad::lowpass(rate, hi.min(0.45 * rate), 0.707),
            Biquad::lowpass(rate, hi.min(0.45 * rate), 0.707),
        ] {
            let mut f = f;
            f.run_all(&mut burst);
        }
        let rms = (burst.iter().map(|v| v * v).sum::<f64>() / len.max(1) as f64)
            .sqrt()
            .max(1e-300);
        let gain = reference_rms * db_to_gain(level) / rms;
        let code = match truth.kinds.iter().position(|k| *k == kind) {
            Some(c) => c,
            None => {
                truth.kinds.push(kind.clone());
                truth.kinds.len() - 1
            }
        } as u16;
        for (j, v) in burst.iter().enumerate() {
            let t = j as f64 / rate;
            let left = (len - j) as f64 / rate;
            let env = shape(t / attack.max(1e-9), false) * shape(left / release.max(1e-9), false);
            if a + j < n {
                noise[a + j] += v * gain * env;
                truth.unvoiced[a + j] = code;
            }
        }
        truth.events.push(obj(vec![
            ("kind", "unpitched".into()),
            ("noise", kind.as_str().into()),
            ("start", (*a as f64 / rate).into()),
            ("end", (*b as f64 / rate).into()),
            ("band_hz", Json::from(vec![lo, hi])),
            ("level_db", level.into()),
        ]));
    }
    Ok(RenderedLine {
        profile,
        line,
        truth,
        tone: parts.tone,
        noise,
        marks: parts.marks,
        sub_marks: parts.sub_marks,
        reference_rms,
        formant_blocks,
        hnr_db,
    })
}

// ---------------------------------------------------------------------------------------------
// A case: its lines, its mix, its level, and its truth.

pub struct Made {
    pub mix: Vec<f64>,
    /// The mix before its nonlinear stages, when it has any.
    pub clean: Option<Vec<f64>>,
    pub stems: Vec<(&'static str, Vec<f64>)>,
    pub lead: RenderedLine,
    /// Where the lead starts in the file, samples.
    pub lead_at: usize,
    pub gain: f64,
    pub events: Vec<Json>,
    pub measured: Json,
}

fn lines_of(spec: &Json) -> Result<Vec<Json>> {
    let lines = spec.get("lines").map(Json::as_arr).unwrap_or(&[]);
    if lines.is_empty() {
        return Err("a case has no lines".into());
    }
    let mut out = Vec::new();
    for line in lines {
        if let Some(copy) = line.get("copy").and_then(Json::as_f64) {
            let mut source = lines
                .get(copy as usize)
                .ok_or("a copy of a line that isn't there")?
                .clone();
            source = without(&source, &["role", "gain_db"]).merged(&without(line, &["copy"]));
            let transpose = num(line, "transpose", 0.0);
            let cents = num(line, "cents", 0.0);
            let delay = num(line, "delay_ms", 0.0) / 1000.0;
            let notes = source
                .get("notes")
                .map(|n| n.as_arr().to_vec())
                .unwrap_or_default();
            let mut moved = Vec::new();
            for (i, note) in notes.iter().enumerate() {
                let mut note = note.clone();
                if let Some(p) = note.get("pitch") {
                    let midi = midi_of(p)? + transpose;
                    note.set_path("pitch", Json::Num(midi))?;
                    note.set_path("offset_c", Json::Num(num(&note, "offset_c", 0.0) + cents))?;
                }
                if i == 0 {
                    let at = num(&note, "at", num(&note, "gap", 0.0));
                    note.set_path("at", Json::Num(at + delay))?;
                } else if let Some(at) = note.get("at").and_then(Json::as_f64) {
                    note.set_path("at", Json::Num(at + delay))?;
                }
                moved.push(note);
            }
            source.set_path("notes", Json::Arr(moved))?;
            out.push(source);
        } else {
            out.push(line.clone());
        }
    }
    Ok(out)
}

/// Makes a case. `f0_override` re-renders its lead on another f0, sample by sample from the
/// lead's start, with `gain` fixed when given (a re-render keeps the original's level).
pub fn make(
    case: &Expanded,
    f0_override: Option<&[f64]>,
    formants_moved: bool,
    gain: Option<f64>,
) -> Result<Made> {
    let spec = &case.spec;
    let rate = case.rate;
    let seed = case.seed();
    let lead_s = num(spec, "lead", 0.3);
    let tail_s = num(spec, "tail", 0.3);
    let lines = lines_of(spec)?;
    let lead_index = lines
        .iter()
        .position(|l| l.get("role").and_then(Json::as_str) == Some("lead"))
        .unwrap_or(0);
    let mut rendered = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let over = if i == lead_index { f0_override } else { None };
        rendered.push(render_line(
            line,
            rate,
            seed,
            &format!("line {i}"),
            over,
            formants_moved && i == lead_index,
        )?);
    }
    let lead_at = (lead_s * rate).round() as usize;
    let length = rendered.iter().map(|r| r.tone.len()).max().unwrap_or(0)
        + lead_at
        + (tail_s * rate).round() as usize;
    let mut voice = vec![0.0; length];
    let mut noise = vec![0.0; length];
    let mut bleed = vec![0.0; length];
    let mut background = vec![0.0; length];
    let reference = rendered[lead_index].reference_rms;
    let mut events = Vec::new();
    for (i, (r, line)) in rendered.iter().zip(&lines).enumerate() {
        if i == lead_index {
            for (j, (t, z)) in r.tone.iter().zip(&r.noise).enumerate() {
                voice[lead_at + j] += t;
                noise[lead_at + j] += z;
            }
        } else {
            let g =
                db_to_gain(num(line, "gain_db", -20.0)) * reference / r.reference_rms.max(1e-12);
            for (j, (t, z)) in r.tone.iter().zip(&r.noise).enumerate() {
                bleed[lead_at + j] += g * (t + z);
            }
            for &(onset, end, midi, offset) in &r.truth.notes {
                events.push(obj(vec![
                    ("kind", "bleed".into()),
                    ("line", Json::from(i)),
                    (
                        "role",
                        line.get("role")
                            .cloned()
                            .unwrap_or(Json::Str("bleed".into())),
                    ),
                    ("midi", midi.into()),
                    ("offset_c", offset.into()),
                    ("onset", (onset + lead_s).into()),
                    ("end", (end + lead_s).into()),
                ]));
            }
        }
    }
    for e in &rendered[lead_index].truth.events {
        let mut e = e.clone();
        for key in ["onset", "end", "settled", "start"] {
            if let Some(t) = e.get(key).and_then(Json::as_f64) {
                e.set_path(key, Json::Num(t + lead_s))?;
            }
        }
        events.push(e);
    }
    let mix_elements = spec
        .get("mix")
        .map(|m| m.as_arr().to_vec())
        .unwrap_or_default();
    let mut room = vec![0.0; length];
    let extend = |v: &mut Vec<f64>, to: usize| {
        if v.len() < to {
            v.resize(to, 0.0);
        }
    };
    for (k, m) in mix_elements.iter().enumerate() {
        if let Some(h) = m.get("hum") {
            let hz = num(h, "hz", 50.0);
            let levels: Vec<f64> = h
                .get("harmonics_db")
                .map(|v| v.as_arr().iter().filter_map(Json::as_f64).collect())
                .unwrap_or_else(|| vec![0.0, -6.0, -10.0, -14.0]);
            let level = db_to_gain(num(h, "level_db", -30.0)) * reference;
            let mut rng = Rng::stream(seed, &format!("hum {k}"));
            let phases: Vec<f64> = levels.iter().map(|_| rng.range(0.0, TAU)).collect();
            let norm = levels
                .iter()
                .map(|d| db_to_gain(*d).powi(2))
                .sum::<f64>()
                .sqrt()
                / std::f64::consts::SQRT_2;
            let (from, to) = (
                (num(h, "from", 0.0) * rate) as usize,
                h.get("to")
                    .and_then(Json::as_f64)
                    .map_or(length, |t| (t * rate) as usize),
            );
            for (i, out) in background
                .iter_mut()
                .enumerate()
                .take(to.min(length))
                .skip(from)
            {
                let t = i as f64 / rate;
                let mut v = 0.0;
                for (j, d) in levels.iter().enumerate() {
                    v += db_to_gain(*d) * (TAU * hz * (j + 1) as f64 * t + phases[j]).sin();
                }
                *out += level * v / norm;
            }
            events.push(obj(vec![("kind", "hum".into()), ("spec", h.clone())]));
        }
        if let Some(r) = m.get("room") {
            let rt60 = num(r, "rt60", 1.0);
            let wet = db_to_gain(num(r, "wet_db", 0.0));
            let dry: Vec<f64> = (0..length)
                .map(|i| voice[i] + noise[i] + bleed[i])
                .collect();
            let (convolved, params) = crate::reverb::apply(&dry, rt60, rate, seed);
            let to = convolved.len();
            for v in [
                &mut voice,
                &mut noise,
                &mut bleed,
                &mut background,
                &mut room,
            ] {
                extend(v, to);
            }
            for i in 0..to {
                let d = dry.get(i).copied().unwrap_or(0.0);
                room[i] += wet * (convolved[i] - d);
            }
            events.push(obj(vec![
                ("kind", "room".into()),
                ("spec", r.clone()),
                ("params", params),
            ]));
        }
        for (key, highpass) in [("highpass", true), ("lowpass", false)] {
            if let Some(f) = m.get(key) {
                let hz = num(f, "hz", if highpass { 100.0 } else { 8000.0 });
                let order = num(f, "order", 2.0) as usize;
                for v in [
                    &mut voice,
                    &mut noise,
                    &mut bleed,
                    &mut background,
                    &mut room,
                ] {
                    for _ in 0..(order / 2).max(1) {
                        let mut filter = if highpass {
                            Biquad::highpass(rate, hz, 0.707)
                        } else {
                            Biquad::lowpass(rate, hz.min(0.45 * rate), 0.707)
                        };
                        filter.run_all(v);
                    }
                }
                events.push(obj(vec![("kind", key.into()), ("spec", f.clone())]));
            }
        }
    }
    let sum: Vec<f64> = (0..voice.len())
        .map(|i| voice[i] + noise[i] + bleed[i] + background[i] + room[i])
        .collect();
    let level = spec.get("level").cloned().unwrap_or(Json::Null);
    let gain = match gain {
        Some(g) => g,
        None => {
            if let Some(g) = level.get("gain_db").and_then(Json::as_f64) {
                db_to_gain(g)
            } else if let Some(r) = level.get("rms_dbfs").and_then(Json::as_f64) {
                let voiced: Vec<f64> = (0..voice.len())
                    .filter(|&i| {
                        i >= lead_at
                            && rendered[lead_index]
                                .truth
                                .amp
                                .get(i - lead_at)
                                .copied()
                                .unwrap_or(0.0)
                                > 0.5
                    })
                    .map(|i| voice[i])
                    .collect();
                let rms =
                    (voiced.iter().map(|v| v * v).sum::<f64>() / voiced.len().max(1) as f64).sqrt();
                db_to_gain(r) / rms.max(1e-300)
            } else {
                let peak = sum.iter().fold(0.0f64, |p, v| p.max(v.abs()));
                db_to_gain(num(&level, "peak_dbfs", -6.0)) / peak.max(1e-300)
            }
        }
    };
    let mut stems: Vec<(&'static str, Vec<f64>)> = vec![
        ("voice", voice),
        ("noise", noise),
        ("bleed", bleed),
        ("background", background),
        ("room", room),
    ];
    for (_, v) in stems.iter_mut() {
        for x in v.iter_mut() {
            *x *= gain;
        }
    }
    let mut mix: Vec<f64> = sum.iter().map(|v| v * gain).collect();
    // Absolute additions after the level: a noise floor, DC.
    for (k, m) in mix_elements.iter().enumerate() {
        if let Some(f) = m.get("noise_floor") {
            let level = db_to_gain(num(f, "dbfs", -60.0));
            let mut rng = Rng::stream(seed, &format!("floor {k}"));
            let floor = &mut stems[3].1;
            for i in 0..mix.len() {
                let v = level * rng.normal();
                mix[i] += v;
                floor[i] += v;
            }
            events.push(obj(vec![
                ("kind", "noise_floor".into()),
                ("spec", f.clone()),
            ]));
        }
        if let Some(d) = m.get("dc") {
            let value = num(d, "value", 0.01);
            let drift = num(d, "drift_per_s", 0.0);
            let background = &mut stems[3].1;
            for i in 0..mix.len() {
                let v = value + drift * i as f64 / rate;
                mix[i] += v;
                background[i] += v;
            }
            events.push(obj(vec![("kind", "dc".into()), ("spec", d.clone())]));
        }
    }
    // Nonlinear stages: the stems stay the clean mix's.
    let mut clean = None;
    for m in &mix_elements {
        if let Some(c) = m.get("clip") {
            let drive = db_to_gain(num(c, "drive_db", 6.0));
            let soft = c.get("kind").and_then(Json::as_str) == Some("soft");
            clean.get_or_insert_with(|| mix.clone());
            for v in mix.iter_mut() {
                let x = *v * drive;
                *v = if soft { x.tanh() } else { x.clamp(-1.0, 1.0) };
            }
            events.push(obj(vec![("kind", "clip".into()), ("spec", c.clone())]));
        }
    }
    let peak = mix.iter().fold(0.0f64, |p, v| p.max(v.abs()));
    let over = level
        .get("over_full_scale")
        .and_then(Json::as_bool)
        .unwrap_or(false);
    if peak > db_to_gain(-1.0) && clean.is_none() && !over && gain_override_free(&level) {
        return Err(format!(
            "{}: peak {:.2} dBFS is above -1 (set level.over_full_scale for a case meant to be)",
            case.slug(),
            gain_to_db(peak)
        )
        .into());
    }
    let lead = rendered.swap_remove(lead_index);
    let lead_rms = {
        let v: Vec<f64> = (0..lead.tone.len())
            .filter(|&i| lead.truth.amp[i] > 0.5)
            .map(|i| lead.tone[i] * gain)
            .collect();
        (v.iter().map(|x| x * x).sum::<f64>() / v.len().max(1) as f64).sqrt()
    };
    let measured = obj(vec![
        ("gain_db", gain_to_db(gain).into()),
        ("peak_dbfs", gain_to_db(peak).into()),
        ("lead_rms_dbfs", gain_to_db(lead_rms).into()),
        ("lead_harmonics", Json::from(lead.line.harmonics)),
    ]);
    Ok(Made {
        mix,
        clean,
        stems,
        lead,
        lead_at,
        gain,
        events,
        measured,
    })
}

/// A level that only sets a gain may go over full scale on purpose; a normalised one never does.
fn gain_override_free(level: &Json) -> bool {
    level.get("gain_db").is_none()
}

// ---------------------------------------------------------------------------------------------
// Writing.

fn write_wav(path: &Path, audio: &[f64], rate: f64) -> Result<()> {
    let samples: Vec<f32> = audio.iter().map(|&v| v as f32).collect();
    mxm_audio_file::write(
        path,
        &samples,
        1,
        rate as u32,
        mxm_audio_file::Target::WavFloat32,
    )?;
    Ok(())
}

/// The voice range a case is for: its own, or read from its lead's notes.
fn range_of(spec: &Json, lead: &RenderedLine) -> String {
    if let Some(r) = spec.get("range").and_then(Json::as_str) {
        return r.to_owned();
    }
    let hz: Vec<f64> = lead.truth.notes.iter().map(|n| midi_hz(n.2)).collect();
    let lo = hz.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = hz.iter().copied().fold(0.0, f64::max);
    if lo < 80.0 {
        "low".into()
    } else if hi > 1000.0 {
        "high".into()
    } else {
        "middle".into()
    }
}

/// Writes a case under `out/<list>/`: `<slug>.wav`, and `<slug>/` with its truth. Returns its
/// listing line.
pub fn write(out: &Path, case: &Expanded, made: &Made, generator: &str) -> Result<String> {
    let slug = case.slug();
    let rate = case.rate;
    let folder = out.join(&case.list);
    let truth_dir = folder.join(&slug);
    std::fs::create_dir_all(truth_dir.join("stems"))?;
    write_wav(&folder.join(format!("{slug}.wav")), &made.mix, rate)?;
    if let Some(clean) = &made.clean {
        write_wav(&truth_dir.join("clean.wav"), clean, rate)?;
    }
    for (name, stem) in &made.stems {
        if stem.iter().any(|v| *v != 0.0) {
            write_wav(
                &truth_dir.join("stems").join(format!("{name}.wav")),
                stem,
                rate,
            )?;
        }
    }
    let lead = &made.lead;
    let t0 = made.lead_at as f64 / rate;
    let duration = made.mix.len() as f64 / rate;
    let peak_amp = lead.truth.amp.iter().fold(0.0f64, |p, &a| p.max(a));
    let voiced_at = |i: usize| lead.truth.amp.get(i).is_some_and(|&a| a > 0.01 * peak_amp);
    // The dense truth, every millisecond of the file.
    let resonances: Vec<additive::Resonance> =
        lead.profile.resonances.iter().take(4).copied().collect();
    // The formants at a sample: the line's cascade where it has one (centre, bandwidth), else the
    // profile's resonances (centre, a Gaussian bump's width as its full width at half power).
    let formants_at = |i: usize| -> Vec<(f64, f64)> {
        if let Some(blocks) = &lead.formant_blocks {
            return blocks[(i / FORMANT_BLOCK).min(blocks.len() - 1)][..4].to_vec();
        }
        if let Some(segments) = &lead.line.formants {
            return segments
                .iter()
                .rev()
                .find(|(from, _)| *from <= i)
                .or(segments.first())
                .map(|(_, f)| f.iter().take(4).copied().collect())
                .unwrap_or_default();
        }
        resonances
            .iter()
            .map(|res| {
                let half = 2f64.powf(res.1 * 0.8326);
                (res.0, res.0 * (half - 1.0 / half))
            })
            .collect()
    };
    let mut text = String::from(
        "t_s\tf0_hz\tnote_midi\tvoicing\toffset_c\tdrift_c\tvibrato_c\tjitter_c\ttransition_c\tamp_db\thnr_db\tsub_db\tF1_hz\tF2_hz\tF3_hz\tF4_hz\tB1_hz\tB2_hz\tB3_hz\tB4_hz\n",
    );
    let rows = (duration * 1000.0).floor() as usize;
    for r in 0..=rows {
        let t = r as f64 / 1000.0;
        let local = t - t0;
        let i = (local * rate).round();
        let inside = i >= 0.0 && (i as usize) < lead.truth.amp.len();
        let i = i.max(0.0) as usize;
        let voiced = inside && voiced_at(i);
        let unvoiced = inside && lead.truth.unvoiced[i] > 0;
        let voicing = if voiced {
            "V".to_owned()
        } else if unvoiced {
            format!("U:{}", lead.truth.kinds[lead.truth.unvoiced[i] as usize])
        } else {
            "S".to_owned()
        };
        let (f0, note, off, dr, vib, jit, tr, amp_db, sub) = if voiced {
            let sub = lead
                .line
                .sub_db
                .as_ref()
                .map_or(f64::NEG_INFINITY, |s| s[i]);
            (
                lead.line.hz[i],
                lead.truth.note[i],
                lead.truth.offset[i],
                lead.truth.drift[i],
                lead.truth.vibrato[i],
                lead.truth.jitter[i],
                lead.truth.transition[i],
                gain_to_db(lead.truth.amp[i]),
                sub,
            )
        } else {
            (
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            )
        };
        let scale = if inside {
            lead.line.formant_scale.as_ref().map_or(1.0, |s| s[i])
        } else {
            1.0
        };
        let _ = write!(
            text,
            "{t:.3}\t{f0:.4}\t{note:.2}\t{voicing}\t{off:.2}\t{dr:.3}\t{vib:.3}\t{jit:.3}\t{tr:.3}\t{}\t{}\t{}",
            fmt_db(amp_db),
            if voiced {
                match &lead.hnr_db {
                    Some(h) => fmt_db(h[i]),
                    None => fmt_db(-lead.profile.noise_db),
                }
            } else {
                "-".into()
            },
            fmt_db(sub)
        );
        let set = formants_at(i.min(lead.truth.amp.len().saturating_sub(1)));
        for k in 0..4 {
            match set.get(k) {
                Some(&(centre, _)) => {
                    let _ = write!(text, "\t{:.1}", centre * scale);
                }
                None => text.push_str("\t-"),
            }
        }
        for k in 0..4 {
            match set.get(k) {
                Some(&(_, bandwidth)) => {
                    let _ = write!(text, "\t{:.1}", bandwidth * scale);
                }
                None => text.push_str("\t-"),
            }
        }
        text.push('\n');
    }
    std::fs::write(truth_dir.join("truth.tsv"), text)?;
    // Period marks where the lead sounds: the fundamental's whole cycles, and the half-integer
    // series' (every second period) where period doubling sounds.
    let mut text = String::from("sample\tseries\n");
    let mut all: Vec<(f64, &str)> = lead
        .marks
        .iter()
        .map(|&m| (m, "period"))
        .chain(lead.sub_marks.iter().map(|&m| (m, "doubled")))
        .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (m, series) in all {
        let i = m.round().max(0.0) as usize;
        let audible = match series {
            "doubled" => voiced_at(i),
            _ => voiced_at(i),
        };
        if audible {
            let _ = writeln!(text, "{:.3}\t{series}", m + made.lead_at as f64);
        }
    }
    std::fs::write(truth_dir.join("periods.tsv"), text)?;
    // URMP notes and F0s every 10 ms, for the tools that read those.
    let mut text = String::new();
    for &(onset, end, midi, offset) in &lead.truth.notes {
        let _ = writeln!(
            text,
            "{:.6}\t{:.4}\t{:.6}",
            onset + t0,
            midi_hz(midi + offset / 100.0),
            end - onset
        );
    }
    std::fs::write(truth_dir.join(format!("Notes_1_{slug}.txt")), text)?;
    let mut text = String::new();
    for k in 0..=((duration * 100.0).floor() as usize) {
        let t = k as f64 / 100.0;
        let i = ((t - t0) * rate).round();
        let v = if i >= 0.0 && voiced_at(i as usize) {
            lead.line.hz[i as usize]
        } else {
            0.0
        };
        let _ = writeln!(text, "{t:.2}\t{v:.4}");
    }
    std::fs::write(truth_dir.join(format!("F0s_1_{slug}.txt")), text)?;
    std::fs::write(
        truth_dir.join("events.json"),
        Json::Arr(made.events.clone()).pretty(),
    )?;
    let mask = key_mask(case.spec.get("key"))?;
    let range = range_of(&case.spec, lead);
    let sidecar = obj(vec![
        ("slug", slug.as_str().into()),
        ("list", case.list.as_str().into()),
        ("case", case.name.as_str().into()),
        ("sample_rate_hz", rate.into()),
        ("duration_s", duration.into()),
        ("lead_s", t0.into()),
        ("key_mask", Json::from(mask as usize)),
        ("range", range.as_str().into()),
        (
            "tiers",
            Json::from(case.tiers.iter().map(String::as_str).collect::<Vec<_>>()),
        ),
        ("family", case.family.as_str().into()),
        ("axes", Json::Obj(case.axes.clone())),
        ("generator", generator.into()),
        ("seed", Json::Str(format!("{:#018x}", case.seed()))),
        ("measured", made.measured.clone()),
        ("spec", case.spec.clone()),
    ]);
    std::fs::write(truth_dir.join("case.json"), sidecar.pretty())?;
    Ok(format!(
        "{slug}\t{}/{slug}.wav\t{}\t{}\t{rate}\t{mask}\t{range}\t{}\t{duration:.3}\t{}",
        case.list,
        case.list,
        case.name,
        case.tiers.join(","),
        lead.truth.notes.len()
    ))
}

fn fmt_db(db: f64) -> String {
    if db.is_finite() {
        format!("{db:.2}")
    } else {
        "-".into()
    }
}

/// The listing's header; its rows are `write`'s lines, merged by slug with what is there.
pub const LISTING_HEADER: &str =
    "slug\tpath\tlist\tcase\trate\tkey_mask\trange\ttiers\tseconds\tnotes";

/// How far from its note the pitch moves a `follow_db_per_100c` level, cents: a slope measured
/// on a vibrato holds near its note, and a glide across a leap would otherwise move a harmonic
/// by tens of dB (an octave at 6 dB per 100 c is 72).
pub const FOLLOW_REACH_C: f64 = 300.0;

pub fn write_listing(out: &Path, lines: &[String]) -> Result<()> {
    let path = out.join("listing.tsv");
    let new: Vec<&str> = lines.iter().filter_map(|l| l.split('\t').next()).collect();
    let mut rows: Vec<String> = Vec::new();
    if let Ok(old) = std::fs::read_to_string(&path) {
        for line in old.lines().skip(1) {
            let mut cols = line.split('\t');
            let slug = cols.next().unwrap_or("");
            // An old row stays while its sound does: a case renamed or dropped since, its files
            // removed, leaves no row behind.
            let kept = cols.next().is_some_and(|file| out.join(file).exists());
            if kept && !new.contains(&slug) {
                rows.push(line.to_owned());
            }
        }
    }
    rows.extend(lines.iter().cloned());
    rows.sort();
    let mut text = String::from(LISTING_HEADER);
    text.push('\n');
    for row in rows {
        text.push_str(&row);
        text.push('\n');
    }
    std::fs::write(path, text)?;
    Ok(())
}

/// The f0 of a re-render, per sample from the lead's start: `own` is the case's own; a file is
/// `t_s` and `f0_hz` columns (a header line, any step), linear between its rows, 0 where none.
pub fn f0_track(path: &str, rate: f64, lead_s: f64, n: usize) -> Result<Option<Vec<f64>>> {
    if path == "own" {
        return Ok(None);
    }
    let text = std::fs::read_to_string(path)?;
    let mut rows: Vec<(f64, f64)> = Vec::new();
    for line in text.lines() {
        let mut cols = line.split(['\t', ',', ' ']).filter(|c| !c.is_empty());
        if let (Some(Ok(t)), Some(Ok(f))) = (
            cols.next().map(str::parse::<f64>),
            cols.next().map(str::parse::<f64>),
        ) {
            rows.push((t, f));
        }
    }
    if rows.is_empty() {
        return Err(format!("{path}: no rows of seconds and hertz").into());
    }
    let mut out = vec![0.0; n];
    let mut k = 0;
    for (i, v) in out.iter_mut().enumerate() {
        let t = lead_s + i as f64 / rate;
        while k + 1 < rows.len() && rows[k + 1].0 <= t {
            k += 1;
        }
        let (t0, f0) = rows[k];
        let next = rows.get(k + 1).copied();
        *v = match next {
            Some((t1, f1)) if t >= t0 && f0 > 0.0 && f1 > 0.0 => {
                f0 + (f1 - f0) * (t - t0) / (t1 - t0)
            }
            Some((t1, f1)) if t >= t0 => {
                if t - t0 < t1 - t {
                    f0
                } else {
                    f1
                }
            }
            _ if (t - t0).abs() < 0.002 => f0,
            _ => 0.0,
        };
    }
    Ok(Some(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(json: &str) -> Expanded {
        let file = Json::parse(json).unwrap();
        let defaults = file
            .get("defaults")
            .cloned()
            .unwrap_or(Json::Obj(Vec::new()));
        let spec = defaults.merged(&file.get("cases").unwrap().as_arr()[0]);
        Expanded {
            list: "t".into(),
            name: "c".into(),
            suffix: String::new(),
            rate: 48_000.0,
            spec,
            tiers: vec!["edge".into()],
            family: "c".into(),
            axes: Vec::new(),
        }
    }

    const HELD: &str = r#"{"cases": [{"name": "c", "lines": [{"profile": "voice",
        "notes": [{"pitch": "A3", "length": 1.0, "offset_c": 30,
                   "vibrato": {"rate_hz": 5.5, "depth_c": 60}}]}]}]}"#;

    #[test]
    fn the_f0_is_the_sum_of_its_parts() {
        let made = make(&case(HELD), None, false, None).unwrap();
        let t = &made.lead.truth;
        for i in (1000..40_000).step_by(997) {
            let cents = t.note[i] * 100.0
                + t.offset[i]
                + t.drift[i]
                + t.vibrato[i]
                + t.jitter[i]
                + t.transition[i];
            assert!((midi_hz(cents / 100.0) - made.lead.line.hz[i]).abs() < 1e-9);
        }
    }

    #[test]
    fn the_period_marks_fall_where_the_fundamental_completes_a_cycle() {
        let made = make(&case(HELD), None, false, None).unwrap();
        let marks = &made.lead.marks;
        let hz = &made.lead.line.hz;
        for w in marks.windows(2).skip(20).take(100) {
            let i = w[0].round() as usize;
            let expected = 48_000.0 / hz[i];
            assert!(
                (w[1] - w[0] - expected).abs() < 0.05 * expected,
                "{} {}",
                w[1] - w[0],
                expected
            );
        }
    }

    #[test]
    fn a_re_render_on_its_own_f0_is_the_same_and_the_stems_sum_to_the_mix() {
        let c = case(HELD);
        let a = make(&c, None, false, None).unwrap();
        let own: Vec<f64> = a.lead.line.hz.clone();
        let b = make(&c, Some(&own), false, Some(a.gain)).unwrap();
        assert_eq!(a.mix, b.mix);
        for i in (0..a.mix.len()).step_by(101) {
            let sum: f64 = a.stems.iter().map(|(_, s)| s[i]).sum();
            assert!((sum - a.mix[i]).abs() < 1e-12);
        }
    }

    /// A line's source reaches every note without one of its own: its held levels, its period
    /// doubling, its formants (the first lists lost them all to a merge with nothing).
    #[test]
    fn a_lines_source_reaches_its_notes() {
        let c = case(
            r#"{"cases": [{"name": "c", "lines": [{"profile": "flat", "source": {
                "h1_re_h2_db": -30, "sub_db": -12, "formants": [[800, 60], [1600, 80]]},
                "notes": [{"pitch": "G4", "length": 0.5}, {"pitch": "A4", "length": 0.5}]}]}]}"#,
        );
        let made = make(&c, None, false, None).unwrap();
        let line = &made.lead.line;
        assert!(line.formants.as_ref().is_some_and(|f| f.len() == 2));
        assert!(
            line.sub_db
                .as_ref()
                .is_some_and(|s| s[1000].is_finite() && s[30_000].is_finite())
        );
        let held = line
            .relative
            .iter()
            .find(|(h, to, _)| *h == 1 && *to == 2)
            .unwrap();
        assert_eq!((held.2[1000], held.2[30_000]), (-30.0, -30.0));
    }

    /// A voice line sings its vowels: the truth's formants are the vowel's and glide to the next,
    /// its marks are its closures a period apart, and it repeats on its own f0 bit for bit.
    #[test]
    fn a_voice_line_sings_its_vowels() {
        let c = case(
            r#"{"cases": [{"name": "c", "lines": [{"engine": "voice", "voice": "tenor", "vowel": "a",
                "notes": [{"pitch": "A3", "length": 0.6},
                          {"pitch": "A3", "length": 0.6, "vowel": "a", "vowel_to": "i", "vowel_at": 0.1, "vowel_ms": 200}]}]}]}"#,
        );
        let made = make(&c, None, false, None).unwrap();
        let blocks = made.lead.formant_blocks.as_ref().unwrap();
        let at = |s: f64| blocks[(s * 48_000.0) as usize / FORMANT_BLOCK];
        assert_eq!(at(0.3)[1].0, 1090.0);
        assert_eq!(at(1.1)[1].0, 2290.0);
        assert!(at(0.8)[1].0 > 1090.0 && at(0.8)[1].0 < 2290.0);
        let gaps: Vec<f64> = made.lead.marks.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(
            gaps[10..40]
                .iter()
                .all(|g| (g - 48_000.0 / 220.0).abs() < 0.05)
        );
        let own = made.lead.line.hz.clone();
        assert_eq!(
            made.mix,
            make(&c, Some(&own), false, Some(made.gain)).unwrap().mix
        );
    }

    #[test]
    fn sweeps_and_variants_expand_and_name_their_cases() {
        let base = Json::parse(
            r#"{"name": "c", "lines": [{"notes": [{"pitch": 60, "length": 1}, {"pitch": 62, "length": 1}]}],
                "variants": {"a": {"rate": 48000}, "b": {"rate": 44100}},
                "sweep": {"lines.0.notes.*.offset_c": [-12.5, 30]}}"#,
        )
        .unwrap();
        let items = expand("c", &base).unwrap();
        let names: Vec<&str> = items.iter().map(|(n, _, _)| n.as_str()).collect();
        assert_eq!(
            names,
            [
                "c-a-offsetm12p5",
                "c-a-offset30",
                "c-b-offsetm12p5",
                "c-b-offset30"
            ]
        );
        assert_eq!(
            items[1]
                .1
                .at_path("lines.0.notes.1.offset_c")
                .and_then(Json::as_f64),
            Some(30.0)
        );
    }

    #[test]
    fn keys_are_pitch_class_masks() {
        assert_eq!(
            key_mask(Some(&Json::Str("C major".into()))).unwrap(),
            0b1010_1011_0101
        );
        assert_eq!(
            key_mask(Some(&Json::Str("G minor".into()))).unwrap(),
            key_mask(Some(&Json::Str("Bb major".into()))).unwrap()
        );
        assert_eq!(midi_of(&Json::Str("Bb3".into())).unwrap(), 58.0);
        assert_eq!(midi_of(&Json::Str("F#2".into())).unwrap(), 42.0);
    }

    #[test]
    fn a_listing_keeps_an_old_row_only_while_its_sound_is_there() {
        let out = std::env::temp_dir().join(format!("synthetic-listing-{}", std::process::id()));
        std::fs::create_dir_all(out.join("l")).unwrap();
        std::fs::write(out.join("l/kept.wav"), b"").unwrap();
        let header = LISTING_HEADER;
        std::fs::write(
            out.join("listing.tsv"),
            format!(
                "{header}\nkept\tl/kept.wav\tl\nrenamed\tl/renamed.wav\tl\nmade\tl/made.wav\tl\n"
            ),
        )
        .unwrap();
        write_listing(&out, &["made\tl/made.wav\tl\tnew".to_owned()]).unwrap();
        let text = std::fs::read_to_string(out.join("listing.tsv")).unwrap();
        let slugs: Vec<&str> = text
            .lines()
            .skip(1)
            .filter_map(|l| l.split('\t').next())
            .collect();
        assert_eq!(slugs, ["kept", "made"]);
        assert!(text.contains("made\tl/made.wav\tl\tnew"));
        std::fs::remove_dir_all(&out).unwrap();
    }

    #[test]
    fn a_glide_across_a_leap_moves_the_followed_levels_no_further_than_their_reach() {
        // A glide from an octave below strays -1200 c: at -6 dB per 100 c, H4 would rise 72 dB.
        let leap = r#"{"cases": [{"name": "c", "lines": [{"profile": "flat",
            "source": {"harmonics_db": [0, 0, 0, 0], "follow_db_per_100c": [0, 0, 0, -6]},
            "notes": [{"pitch": "G3", "length": 0.5},
                      {"pitch": "G4", "length": 0.5, "in": {"kind": "glide", "ms": 200}}]}]}]}"#;
        let still = r#"{"cases": [{"name": "c", "lines": [{"profile": "flat",
            "source": {"harmonics_db": [0, 0, 0, 0]},
            "notes": [{"pitch": "G3", "length": 0.5}, {"pitch": "G4", "length": 0.5}]}]}]}"#;
        let gain = |text: &str| {
            let made = make(&case(text), None, false, None).unwrap();
            made.measured.get("gain_db").and_then(Json::as_f64).unwrap()
        };
        // Held to 300 c, H4 rises at most 18 dB: four harmonics' peak moves under 20 dB.
        let moved = gain(still) - gain(leap);
        assert!((0.0..20.0).contains(&moved), "the peak moved {moved} dB");
    }

    /// Every other glottal pulse weaker, at the source: the waveform repeats after two periods and
    /// not after one, and, unlike every other period weakened in the waveform, one period is no
    /// scaled copy of the last, the tract ringing each pulse into the next; the truth marks every
    /// second closure as the doubled period's.
    #[test]
    fn a_weaker_pulse_rings_into_the_next_period() {
        let voice = |source: &str| {
            format!(
                r#"{{"cases": [{{"name": "c", "lines": [{{"engine": "voice", "voice": "tenor",
                "vowel": "a", "source": {{{source}}}, "notes": [{{"pitch": "G4", "length": 1.0}}]}}]}}]}}"#
            )
        };
        let made = |source: &str| make(&case(&voice(source)), None, false, None).unwrap();
        // One period after another, plain and with the level free: the normalised squared
        // difference, and one less the correlation.
        let apart = |m: &Made, lag: usize| {
            let x = &m.lead.tone[12_000..24_000];
            let (mut d, mut e, mut c, mut ea, mut eb) = (0.0, 0.0, 0.0, 0.0, 0.0);
            for i in 0..x.len() - lag {
                let (a, b) = (x[i], x[i + lag]);
                d += (a - b) * (a - b);
                e += a * a + b * b;
                c += a * b;
                ea += a * a;
                eb += b * b;
            }
            (d / e, 1.0 - c / (ea * eb).sqrt())
        };
        let period = (48_000.0 / 392.0f64).round() as usize;
        let plain = made("");
        let pulse = made(r#""every_other_pulse_db": 6"#);
        let waveform = made(r#""every_other_period_db": 6"#);
        let (one, _) = apart(&pulse, period);
        let (two, _) = apart(&pulse, 2 * period);
        let (still, _) = apart(&plain, period);
        assert!(
            one > 0.05 && two < 0.01 && still < 0.01,
            "{one} {two} {still}"
        );
        // One period from a closure against the next: the share of their difference a change of
        // level cannot explain. The waveform weakened at the marks is a scaled copy there.
        let share = |m: &Made| {
            let (mut plain_sum, mut free_sum) = (0.0, 0.0);
            let marks = m.lead.marks.iter().map(|&x| x.round() as usize);
            for at in marks.filter(|&x| (12_000..24_000).contains(&x)) {
                let (a, b) = (
                    &m.lead.tone[at..at + period],
                    &m.lead.tone[at + period..at + 2 * period],
                );
                let (ea, eb): (f64, f64) =
                    (a.iter().map(|v| v * v).sum(), b.iter().map(|v| v * v).sum());
                let c: f64 = a.iter().zip(b).map(|(x, y)| x * y).sum();
                plain_sum += (ea + eb - 2.0 * c) / (ea + eb);
                free_sum += 1.0 - c / (ea * eb).sqrt();
            }
            free_sum / plain_sum
        };
        let (rings, scaled) = (share(&pulse), share(&waveform));
        assert!(rings > 4.0 * scaled, "{rings} {scaled}");
        let marks = pulse.lead.marks.len() as f64;
        let doubled = pulse.lead.sub_marks.len() as f64;
        assert!((doubled - marks / 2.0).abs() <= 2.0, "{doubled} of {marks}");
        assert!(
            pulse
                .events
                .iter()
                .any(|e| e.get("kind").and_then(Json::as_str) == Some("every_other_pulse_weaker"))
        );
    }
}
