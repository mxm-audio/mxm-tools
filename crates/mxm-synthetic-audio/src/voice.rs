//! The voice engine: a glottal source through a vocal tract, sample by sample, so vowels move,
//! formants have their own bandwidths and every period is its own.
//!
//! - **Source**: the KLGLOTT88 glottal flow, `U(t) = (27/4)(t/Te)²(1 − t/Te)` over the open phase
//!   `Te = OQ · T0` and 0 while closed (D. H. Klatt and L. C. Klatt, *Analysis, synthesis, and
//!   perception of voice quality variations among female and male talkers*, JASA 87(2), 1990),
//!   made at four times the rate and decimated, so the closure doesn't alias. Its open quotient
//!   sets the breathy-to-pressed axis (a long open phase, a strong fundamental); a one-pole
//!   spectral tilt darkens it further. Each period's closure, where the flow stops, is its mark.
//! - **Aspiration**: white noise added to the flow, louder while the glottis is open (Klatt 1980).
//! - **Tract**: five second-order resonators in cascade, each 0 dB at 0 Hz (D. H. Klatt, *Software
//!   for a cascade/parallel formant synthesizer*, JASA 67(3), 1980), their centres and bandwidths
//!   given per sample, then the lips' radiation, a first difference.
//! - **Vowels**: the formant targets of Peterson and Barney's ten American English vowels, men's,
//!   women's and children's averages (G. E. Peterson and H. L. Barney, *Control methods used in a
//!   study of the vowels*, JASA 24(2), 1952), with a fourth and fifth formant set by voice.

use crate::dsp::{Biquad, Rng, db_to_gain};

/// A formant set: five `(centre Hz, bandwidth Hz)`.
pub type Formants = [(f64, f64); 5];

/// Which average a vowel's formants are taken from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Voice {
    Man,
    Woman,
    Child,
}

impl Voice {
    /// `bass`, `baritone`, `tenor` and `man` are a man's; `alto`, `mezzo`, `soprano` and
    /// `woman` a woman's; `child` a child's.
    pub fn named(name: &str) -> Option<Voice> {
        match name {
            "bass" | "baritone" | "tenor" | "man" | "male" => Some(Voice::Man),
            "alto" | "mezzo" | "soprano" | "woman" | "female" => Some(Voice::Woman),
            "child" => Some(Voice::Child),
            _ => None,
        }
    }
}

/// Peterson and Barney's F1, F2, F3 (Hz) for a vowel: `i` (heed), `I` (hid), `e` (head), `ae`
/// (had), `a` (hod), `o` (hawed), `U` (hood), `u` (who'd), `uh` (hud), `er` (heard); and the nasals
/// `m`, `n`, a low first formant with weak highs (approximations, not theirs).
fn targets(vowel: &str, voice: Voice) -> Option<[f64; 3]> {
    use Voice::*;
    let man_woman_child: [[f64; 3]; 3] = match vowel {
        "i" => [
            [270.0, 2290.0, 3010.0],
            [310.0, 2790.0, 3310.0],
            [370.0, 3200.0, 3730.0],
        ],
        "I" => [
            [390.0, 1990.0, 2550.0],
            [430.0, 2480.0, 3070.0],
            [530.0, 2730.0, 3600.0],
        ],
        "e" => [
            [530.0, 1840.0, 2480.0],
            [610.0, 2330.0, 2990.0],
            [690.0, 2610.0, 3570.0],
        ],
        "ae" => [
            [660.0, 1720.0, 2410.0],
            [860.0, 2050.0, 2850.0],
            [1010.0, 2320.0, 3320.0],
        ],
        "a" => [
            [730.0, 1090.0, 2440.0],
            [850.0, 1220.0, 2810.0],
            [1030.0, 1370.0, 3170.0],
        ],
        "o" => [
            [570.0, 840.0, 2410.0],
            [590.0, 920.0, 2710.0],
            [680.0, 1060.0, 3180.0],
        ],
        "U" => [
            [440.0, 1020.0, 2240.0],
            [470.0, 1160.0, 2680.0],
            [560.0, 1410.0, 3310.0],
        ],
        "u" => [
            [300.0, 870.0, 2240.0],
            [370.0, 950.0, 2670.0],
            [430.0, 1170.0, 3260.0],
        ],
        "uh" => [
            [640.0, 1190.0, 2390.0],
            [760.0, 1400.0, 2780.0],
            [850.0, 1590.0, 3360.0],
        ],
        "er" => [
            [490.0, 1350.0, 1690.0],
            [500.0, 1640.0, 1960.0],
            [560.0, 1820.0, 2160.0],
        ],
        "m" => [
            [250.0, 1100.0, 2200.0],
            [280.0, 1200.0, 2600.0],
            [320.0, 1400.0, 3000.0],
        ],
        "n" => [
            [250.0, 1600.0, 2600.0],
            [280.0, 1800.0, 2900.0],
            [320.0, 2100.0, 3300.0],
        ],
        _ => return None,
    };
    Some(
        man_woman_child[match voice {
            Man => 0,
            Woman => 1,
            Child => 2,
        }],
    )
}

/// A vowel's five formants for a voice: Peterson and Barney's three, a fourth and fifth by voice
/// (3500 and 4500 Hz for a man, 4100 and 4950 for a woman, 4500 and 5500 for a child), and the
/// bandwidths of Klatt's defaults (60, 90, 150, 200, 200 Hz), wider for a nasal.
pub fn vowel(vowel: &str, voice: Voice) -> Option<Formants> {
    let [f1, f2, f3] = targets(vowel, voice)?;
    let (f4, f5) = match voice {
        Voice::Man => (3500.0, 4500.0),
        Voice::Woman => (4100.0, 4950.0),
        Voice::Child => (4500.0, 5500.0),
    };
    let nasal = matches!(vowel, "m" | "n");
    let b = if nasal { 2.0 } else { 1.0 };
    Some([
        (f1, 60.0 * b),
        (f2, 90.0 * b),
        (f3, 150.0 * b),
        (f4, 200.0),
        (f5, 200.0),
    ])
}

/// What one line of voice plays, per sample at the output rate.
pub struct VoiceLine<'a> {
    pub hz: &'a [f64],
    pub amp: &'a [f64],
    /// The open quotient, the share of each period the glottis is open: 0.3 pressed to 0.9 breathy.
    pub open: &'a [f64],
    /// A further spectral tilt, dB at 3 kHz.
    pub tilt_db: &'a [f64],
    /// Aspiration against the voiced flow's RMS, dB (`-inf` none).
    pub aspiration_db: &'a [f64],
    /// Each sample's formants.
    pub formants: &'a dyn Fn(usize) -> Formants,
    /// Each glottal pulse's gain by its period's index, from 0, and the sample its period starts
    /// at (shimmer; every other pulse weaker).
    pub period_gain: &'a dyn Fn(usize, usize) -> f64,
}

/// The voice's parts: the voiced tone, its aspiration (both through the tract), and each
/// period's closure as a fractional sample.
pub struct VoiceParts {
    pub tone: Vec<f64>,
    pub noise: Vec<f64>,
    pub marks: Vec<f64>,
}

const OVERSAMPLE: usize = 4;

/// A one-pole low-pass's coefficient that is `db` down at `f` Hz.
fn tilt_coefficient(db: f64, f: f64, rate: f64) -> f64 {
    if db <= 0.0 {
        return 0.0;
    }
    let want = db_to_gain(-db);
    let w = std::f64::consts::TAU * f / rate;
    let gain = |a: f64| (1.0 - a) / (1.0 - 2.0 * a * w.cos() + a * a).sqrt();
    let (mut lo, mut hi) = (0.0, 0.999);
    for _ in 0..50 {
        let mid = 0.5 * (lo + hi);
        if gain(mid) > want {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// A second-order resonator with Klatt's coefficients, 0 dB at 0 Hz.
#[derive(Clone, Copy, Default)]
struct Resonator {
    a: f64,
    b: f64,
    c: f64,
    y1: f64,
    y2: f64,
}

impl Resonator {
    fn set(&mut self, centre: f64, bandwidth: f64, rate: f64) {
        let t = 1.0 / rate;
        let r = (-std::f64::consts::PI * bandwidth * t).exp();
        self.c = -r * r;
        self.b = 2.0 * r * (std::f64::consts::TAU * centre * t).cos();
        self.a = 1.0 - self.b - self.c;
    }

    fn run(&mut self, x: f64) -> f64 {
        let y = self.a * x + self.b * self.y1 + self.c * self.y2;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// Renders a line of voice at `rate`; `rng` draws the aspiration.
pub fn render(line: &VoiceLine, rate: f64, rng: &mut Rng) -> VoiceParts {
    let n = line.hz.len();
    let fast = rate * OVERSAMPLE as f64;
    // An eighth-order Butterworth low-pass at 0.45 of the output rate, run at the fast rate.
    let mut lowpass: Vec<Biquad> = [0.5098, 0.6013, 0.9000, 2.5629]
        .iter()
        .map(|&q| Biquad::lowpass(fast, 0.45 * rate, q))
        .collect();
    let mut flow = vec![0.0; n];
    let mut opening = vec![0.0; n];
    let mut marks = Vec::new();
    let mut phase = 0.0f64;
    let (mut period, mut start) = (0usize, 0usize);
    for i in 0..n {
        let f0 = line.hz[i].max(1.0);
        let oq = line.open[i].clamp(0.05, 0.98);
        let gain = (line.period_gain)(period, start);
        let mut last = 0.0;
        let mut open_share = 0.0;
        for k in 0..OVERSAMPLE {
            let before = phase;
            phase += f0 / fast;
            if before < oq && phase >= oq {
                // The flow stops: this period's closure.
                let frac = (oq - before) / (phase - before);
                marks.push(i as f64 - 1.0 + (k as f64 + frac) / OVERSAMPLE as f64);
            }
            if phase >= 1.0 {
                phase -= 1.0;
                period += 1;
                start = i;
            }
            let u = if phase < oq {
                let x = phase / oq;
                open_share += 1.0 / OVERSAMPLE as f64;
                6.75 * x * x * (1.0 - x)
            } else {
                0.0
            };
            let mut v = u * gain;
            for f in lowpass.iter_mut() {
                v = f.run(v);
            }
            last = v;
        }
        flow[i] = last * line.amp[i];
        opening[i] = open_share;
    }
    // Aspiration, against the voiced flow's RMS where it sounds.
    let peak = line.amp.iter().fold(0.0f64, |p, &a| p.max(a));
    let voiced: Vec<f64> = (0..n)
        .filter(|&i| line.amp[i] > 0.5 * peak)
        .map(|i| flow[i] / line.amp[i])
        .collect();
    let mean = voiced.iter().sum::<f64>() / voiced.len().max(1) as f64;
    let flow_rms = (voiced.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>()
        / voiced.len().max(1) as f64)
        .sqrt()
        .max(1e-12);
    let mut breath = vec![0.0; n];
    for i in 0..n {
        let level = line.aspiration_db[i];
        let white = rng.normal();
        if level.is_finite() {
            breath[i] =
                white * flow_rms * db_to_gain(level) * line.amp[i] * (0.5 + 0.5 * opening[i]);
        }
    }
    // Tilt, the tract and the lips, alike for the flow and its breath.
    let mut tone = vec![0.0; n];
    let mut noise = vec![0.0; n];
    let mut tract = [Resonator::default(); 5];
    let mut breath_tract = [Resonator::default(); 5];
    let (mut tilt_state, mut tilt_db_now, mut tilt_a) = (0.0f64, f64::NAN, 0.0f64);
    let (mut lip, mut breath_lip) = (0.0f64, 0.0f64);
    for i in 0..n {
        if i % 16 == 0 {
            let set = (line.formants)(i);
            for (k, &(centre, bandwidth)) in set.iter().enumerate() {
                let centre = centre.min(0.45 * rate);
                tract[k].set(centre, bandwidth, rate);
                let (a, b, c) = (tract[k].a, tract[k].b, tract[k].c);
                breath_tract[k].a = a;
                breath_tract[k].b = b;
                breath_tract[k].c = c;
            }
            if line.tilt_db[i] != tilt_db_now {
                tilt_db_now = line.tilt_db[i];
                tilt_a = tilt_coefficient(tilt_db_now, 3000.0, rate);
            }
        }
        tilt_state = (1.0 - tilt_a) * flow[i] + tilt_a * tilt_state;
        let mut v = tilt_state;
        let mut w = breath[i];
        for k in 0..5 {
            v = tract[k].run(v);
            w = breath_tract[k].run(w);
        }
        tone[i] = v - lip;
        lip = v;
        noise[i] = w - breath_lip;
        breath_lip = w;
    }
    VoiceParts { tone, noise, marks }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steady(hz: f64, vowel_name: &str, voice: Voice, seconds: f64) -> (VoiceParts, f64) {
        let rate = 48_000.0;
        let n = (seconds * rate) as usize;
        let hz = vec![hz; n];
        let amp = vec![1.0; n];
        let open = vec![0.6; n];
        let tilt = vec![0.0; n];
        let asp = vec![f64::NEG_INFINITY; n];
        let set = vowel(vowel_name, voice).unwrap();
        let formants = move |_| set;
        let gain = |_, _| 1.0;
        let line = VoiceLine {
            hz: &hz,
            amp: &amp,
            open: &open,
            tilt_db: &tilt,
            aspiration_db: &asp,
            formants: &formants,
            period_gain: &gain,
        };
        (render(&line, rate, &mut Rng::new(1)), rate)
    }

    /// The marks are a period apart and fall on the waveform's own period.
    #[test]
    fn the_closures_are_a_period_apart() {
        let (parts, rate) = steady(196.0, "a", Voice::Man, 0.5);
        let gaps: Vec<f64> = parts.marks.windows(2).map(|w| w[1] - w[0]).collect();
        for g in &gaps[2..] {
            assert!((g - rate / 196.0).abs() < 0.01, "{g}");
        }
        // The waveform repeats at that period.
        let p = (rate / 196.0).round() as usize;
        let x = &parts.tone[4800..4800 + 2000];
        let y = &parts.tone[4800 + p..4800 + p + 2000];
        let d: f64 = x.iter().zip(y).map(|(a, b)| (a - b).powi(2)).sum::<f64>()
            / x.iter().map(|a| a * a).sum::<f64>();
        assert!(d < 0.01, "{d}");
    }

    /// An /i/'s second formant and an /u/'s are where Peterson and Barney put them: the harmonic
    /// nearest each target outweighs its neighbours an octave away.
    #[test]
    fn a_vowels_formants_shape_its_harmonics() {
        let level = |parts: &VoiceParts, rate: f64, f: f64| {
            let x = &parts.tone[12_000..36_000];
            let (re, im) = x.iter().enumerate().fold((0.0, 0.0), |(re, im), (i, v)| {
                let w = std::f64::consts::TAU * f * i as f64 / rate;
                (re + v * w.cos(), im + v * w.sin())
            });
            (re * re + im * im).sqrt()
        };
        let (i, rate) = steady(110.0, "i", Voice::Man, 1.0);
        let (u, _) = steady(110.0, "u", Voice::Man, 1.0);
        // /i/ has F2 near 2290 Hz, /u/ near 870: compare the 21st harmonic (2310) and the 8th (880).
        let i_ratio = level(&i, rate, 2310.0) / level(&i, rate, 880.0);
        let u_ratio = level(&u, rate, 2310.0) / level(&u, rate, 880.0);
        assert!(i_ratio > 10.0 * u_ratio, "{i_ratio} {u_ratio}");
    }
}
