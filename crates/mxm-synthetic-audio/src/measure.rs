//! Reading a rendered note's harmonics: their levels, as set 4 measures back what it asked for.
//!
//! None of it touches the audio.

use std::f64::consts::TAU;

/// Each of the first `count` harmonics' amplitude, dB, over `[t0, t1]`: the power within a
/// quarter of f0 of each harmonic, Hann-windowed, as a sinusoid's amplitude (Parseval), so a
/// partial that wanders a cent or two (jitter) reads its full level, where a single DFT bin read
/// up to 5 dB low.
pub fn harmonic_levels(x: &[f64], rate: f64, t0: f64, t1: f64, f0: f64, count: usize) -> Vec<f64> {
    let a = ((t0 * rate) as usize).min(x.len());
    let b = ((t1 * rate) as usize).min(x.len());
    if b <= a + 64 {
        return vec![f64::NEG_INFINITY; count];
    }
    let len = b - a;
    let n = (len * 4).next_power_of_two();
    let mut planner = mxm_fft::Planner::<f64>::new();
    let fft = planner.real(n);
    let mut signal = vec![0.0; n];
    let mut window_energy = 0.0;
    for (j, v) in x[a..b].iter().enumerate() {
        let w = 0.5 - 0.5 * (TAU * j as f64 / len as f64).cos();
        signal[j] = v * w;
        window_energy += w * w;
    }
    let mut spectrum = vec![mxm_fft::Complex::new(0.0, 0.0); fft.spectrum_len()];
    let mut scratch = fft.make_scratch();
    fft.forward(&mut signal, &mut spectrum, &mut scratch)
        .expect("planned lengths");
    let bin = rate / n as f64;
    (1..=count)
        .map(|k| {
            let centre = k as f64 * f0;
            let lo = (((centre - f0 / 4.0) / bin).floor().max(1.0)) as usize;
            let hi = (((centre + f0 / 4.0) / bin).ceil() as usize).min(spectrum.len() - 1);
            let power: f64 = spectrum[lo..=hi].iter().map(|c| c.norm_sqr()).sum();
            // A sinusoid of amplitude A puts N·A²·Σw²/4 into its half of the spectrum.
            let amplitude = (4.0 * power / (n as f64 * window_energy)).sqrt();
            crate::dsp::gain_to_db(amplitude)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_harmonic_tones_levels() {
        let rate = 48_000.0;
        let f = 131.5;
        let x: Vec<f64> = (0..48_000)
            .map(|i| {
                let t = i as f64 / rate;
                (1..8)
                    .map(|k| (TAU * k as f64 * f * t + k as f64).sin() / k as f64)
                    .sum()
            })
            .collect();
        let levels = harmonic_levels(&x, rate, 0.1, 0.9, f, 3);
        assert!(levels[0].abs() < 0.05, "{levels:?}");
        assert!((levels[1] - crate::dsp::gain_to_db(0.5)).abs() < 0.05);
    }
}
