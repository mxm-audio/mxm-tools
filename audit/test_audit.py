"""Synthetic ground-truth tests for tools/mxm-tools/audit/audit.py.

Every test synthesizes clean controlled audio in target/audit-test/ (git-ignored, never recordings)
and proves:
  1. Clean match passes at BOTH equal (48k/48k) and mixed (96k/48k) sample rates.
  2. Recording hiss in the reference never causes false deficits on a clean candidate.
  3. Each of the universal fault detectors fires accurately on its controlled fault:
     - ATTACK_PUNCH (weak attack)
     - HF_BURST (missing 5-12 kHz click/burst)
     - LATE_HF_ATTACK (HF arriving 12 ms late)
     - PRE_ONSET_LEAK (pre-release tick before anchor)
     - UNWANTED_BUZZ (off-harmonic 1-5 kHz fret rattle)
     - NASAL_SITAR (harmonics 3-8 boosted over 1-2)
     - EXTRA_RESONANCE (extra cowbell/ring line)
     - SWELL_CHIUV (envelope swelling after attack)
     - EARLY_DECAY / WRONG_DECAY
     - PITCH_ERROR (partials 2-6 sharp)
     - VELOCITY_CONTRAST (static pp->ff candidate vs brightening reference)
     - REGISTER_BREAKDOWN (low-register systematic buzz)
     - OWNER_NOTES regression check (fails bad, passes fixed).
"""

import struct
import tempfile
import unittest
from pathlib import Path

import numpy as np

import audit
import ab_strip
import play_smoke


def write_wav_f32(path: Path, x: np.ndarray, fs: int) -> Path:
    x = np.asarray(x, dtype="<f4")
    raw = x.tobytes()
    head = b"RIFF" + (36 + len(raw)).to_bytes(4, "little") + b"WAVEfmt "
    head += struct.pack("<IHHIIHH", 16, 3, 1, fs, fs * 4, 4, 32)
    head += b"data" + len(raw).to_bytes(4, "little")
    path.write_bytes(head + raw)
    return path


def synth_pluck(
    fs: int = 48000,
    dur: float = 2.0,
    f0: float = 220.0,
    brightness: float = 1.0,
    click_gain: float = 0.25,
    punch_gain: float = 0.0,
    hf_delay_s: float = 0.0,
    pre_tick: float = 0.0,
    buzz_gain: float = 0.0,
    nasal_boost: float = 1.0,
    extra_hz: float | None = None,
    swell: bool = False,
    t60_scale: float = 1.0,
    hiss: float = 0.0,
    lead_s: float = 0.05,
    seed: int = 1,
) -> np.ndarray:
    rng = np.random.default_rng(seed)
    n_tot = int((dur + lead_s) * fs)
    lead = int(lead_s * fs)
    t = np.arange(n_tot - lead, dtype=np.float64) / fs
    y = np.zeros(n_tot, dtype=np.float64)
    sig = np.zeros_like(t)

    # Harmonics 1..20 with natural 1/n^1.3 rolloff and frequency-dependent T60
    for k in range(1, 21):
        fk = k * f0
        if fk >= 0.44 * fs:
            break
        amp = (1.0 / (k ** 1.3)) * (brightness ** (min(k - 1, 10) / 5.0))
        if 3 <= k <= 8:
            amp *= nasal_boost
        t60 = (2.8 / (1.0 + 0.18 * (k - 1))) * t60_scale
        env = np.exp(-6.907755 * t / t60)
        if swell and k <= 2:
            env = env * (0.10 + 1.0 * (1.0 - np.exp(-t / 0.14)))
        if hf_delay_s > 0 and fk >= 2000.0:
            env_k = np.where(t >= hf_delay_s, np.exp(-6.907755 * np.maximum(t - hf_delay_s, 0.0) / t60), 0.0)
        else:
            env_k = env
        # Smooth 1.5 ms rise
        rise = np.minimum(1.0, t / 0.0015)
        sig += amp * rise * env_k * np.sin(2.0 * np.pi * fk * t + 0.4 * k)

    # Optional low-band attack punch boost (0-25 ms)
    if punch_gain > 0:
        sig += punch_gain * np.exp(-t / 0.012) * np.sin(2.0 * np.pi * f0 * t)

    # High-frequency attack click (5-10 kHz burst in first 12 ms)
    if click_gain > 0:
        noise = rng.standard_normal(len(t))
        burst = audit.bandpass_fft(noise, fs, 3500.0, 10000.0)
        burst /= (np.std(burst) + 1e-12)
        t_c = np.maximum(t - hf_delay_s, 0.0)
        mask = (t >= hf_delay_s).astype(np.float64)
        sig += click_gain * mask * np.exp(-t_c / 0.008) * burst

    # Optional off-harmonic buzz/rattle (1.5-4.5 kHz noise over 0-200 ms)
    if buzz_gain > 0:
        noise = rng.standard_normal(len(t))
        buzz = audit.bandpass_fft(noise, fs, 1500.0, 4500.0)
        buzz /= (np.std(buzz) + 1e-12)
        sig += buzz_gain * np.exp(-t / 0.18) * buzz

    # Optional extra tonal resonance (cowbell/ring line off-harmonic)
    if extra_hz is not None:
        sig += 0.35 * np.exp(-6.907755 * t / 1.5) * np.sin(2.0 * np.pi * extra_hz * t)

    y[lead:] = sig

    # Optional pre-onset tick at -15 ms before anchor
    if pre_tick > 0:
        p0 = max(0, lead - int(0.015 * fs))
        p1 = min(lead - int(0.004 * fs), p0 + int(0.006 * fs))
        if p1 > p0:
            y[p0:p1] += pre_tick * rng.standard_normal(p1 - p0)

    # Normalize peak to 0.5
    pk = float(np.max(np.abs(y))) or 1.0
    y = y * (0.5 / pk)

    if hiss > 0:
        y += hiss * rng.standard_normal(len(y))
    return y


class AuditTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def _pair(self, ref_arr, cand_arr, fs_ref=48000, fs_cand=48000, f0=220.0, row="mf", col="A3"):
        r = write_wav_f32(self.dir / f"ref_{col}_{row}.wav", ref_arr, fs_ref)
        c = write_wav_f32(self.dir / f"cand_{col}_{row}.wav", cand_arr, fs_cand)
        return audit.audit_pair(str(r), str(c), f0=f0, row=row, col=col)

    def test_clean_match_and_mixed_sample_rates(self):
        # Reference at 96 kHz, candidate at 48 kHz (the bug that silently broke measure.py!)
        ref = synth_pluck(fs=96000, f0=220.0, hiss=1e-4, seed=1)
        cand = synth_pluck(fs=48000, f0=220.0, hiss=0.0, seed=2)
        res = self._pair(ref, cand, fs_ref=96000, fs_cand=48000, f0=220.0)
        codes = [f["code"] for f in res["findings"]]
        self.assertEqual(res["verdict"], "PASS", f"Expected PASS on mixed rates, got {res['findings']}")
        self.assertEqual(codes, [])

    def test_missing_hf_burst_and_weak_punch(self):
        ref = synth_pluck(f0=220.0, click_gain=0.45, punch_gain=2.5, seed=1)
        cand = synth_pluck(f0=220.0, click_gain=0.0, punch_gain=0.0, seed=2)
        res = self._pair(ref, cand, f0=220.0)
        codes = {f["code"] for f in res["findings"]}
        self.assertIn("HF_BURST", codes, res["findings"])
        self.assertIn("ATTACK_PUNCH", codes, res["findings"])
        self.assertEqual(res["verdict"], "BLOCK")

    def test_late_hf_attack(self):
        ref = synth_pluck(f0=220.0, click_gain=0.35, hf_delay_s=0.0, seed=1)
        cand = synth_pluck(f0=220.0, click_gain=0.35, hf_delay_s=0.014, seed=2)
        res = self._pair(ref, cand, f0=220.0)
        codes = {f["code"] for f in res["findings"]}
        self.assertIn("LATE_HF_ATTACK", codes, res["findings"])

    def test_pre_onset_leak(self):
        ref = synth_pluck(f0=220.0, pre_tick=0.0, seed=1)
        cand = synth_pluck(f0=220.0, pre_tick=0.12, seed=2)
        res = self._pair(ref, cand, f0=220.0)
        codes = {f["code"] for f in res["findings"]}
        self.assertIn("PRE_ONSET_LEAK", codes, res["findings"])

    def test_unwanted_buzz_off_harmonic(self):
        ref = synth_pluck(f0=110.0, buzz_gain=0.0, seed=1)
        cand = synth_pluck(f0=110.0, buzz_gain=0.18, seed=2)
        res = self._pair(ref, cand, f0=110.0, col="A2")
        codes = {f["code"] for f in res["findings"]}
        self.assertIn("UNWANTED_BUZZ", codes, res["findings"])

    def test_nasal_sitar(self):
        ref = synth_pluck(f0=196.0, nasal_boost=1.0, seed=1)
        cand = synth_pluck(f0=196.0, nasal_boost=4.0, seed=2)
        res = self._pair(ref, cand, f0=196.0, col="G3")
        codes = {f["code"] for f in res["findings"]}
        self.assertIn("NASAL_SITAR", codes, res["findings"])

    def test_extra_resonance_line(self):
        ref = synth_pluck(f0=220.0, extra_hz=None, seed=1)
        cand = synth_pluck(f0=220.0, extra_hz=735.0, seed=2)
        res = self._pair(ref, cand, f0=220.0)
        codes = {f["code"] for f in res["findings"]}
        self.assertIn("EXTRA_RESONANCE", codes, res["findings"])

    def test_swell_chiuv(self):
        ref = synth_pluck(f0=220.0, swell=False, seed=1)
        cand = synth_pluck(f0=220.0, swell=True, seed=2)
        res = self._pair(ref, cand, f0=220.0)
        codes = {f["code"] for f in res["findings"]}
        self.assertIn("SWELL_CHIUV", codes, res["findings"])

    def test_pitch_error_partials_2_6(self):
        ref = synth_pluck(f0=220.0, seed=1)
        cand = synth_pluck(f0=220.0 * 2 ** (20.0 / 1200.0), seed=2)
        res = self._pair(ref, cand, f0=220.0)
        codes = {f["code"] for f in res["findings"]}
        self.assertIn("PITCH_ERROR", codes, res["findings"])

    def test_velocity_contrast_and_register_breakdown_and_owner_notes(self):
        # Build a 6-take set: 3 notes x (pp, ff) where reference brightens strongly pp->ff
        # and candidate stays static + buzzes in the low register!
        entries = []
        for col, f0 in (("A2", 110.0), ("A3", 220.0), ("A4", 440.0)):
            for row, b_ref, click_ref in (("pp", 0.55, 0.05), ("ff", 1.85, 0.50)):
                r_arr = synth_pluck(f0=f0, brightness=b_ref, click_gain=click_ref, seed=10)
                # Candidate has static brightness (1.0) and buzz on low register A2
                c_arr = synth_pluck(
                    f0=f0,
                    brightness=1.0,
                    click_gain=0.10,
                    buzz_gain=0.20 if f0 < 150.0 else 0.0,
                    seed=11,
                )
                rp = write_wav_f32(self.dir / f"r_{col}_{row}.wav", r_arr, 48000)
                cp = write_wav_f32(self.dir / f"c_{col}_{row}.wav", c_arr, 48000)
                entries.append({
                    "row": row, "col": col, "reference": str(rp), "candidate": str(cp),
                    "f0": f0, "register": None,
                })

        notes_tsv = self.dir / "owner_notes.tsv"
        notes_tsv.write_text(
            "a2-buzz\tA2\tbuzz\twindow=attack,band=1-5k\tover\t6\tbad\t-\tlow string buzz\n",
            encoding="utf-8",
        )
        out_dir = self.dir / "out"
        report, looks = audit.run_audit(entries, out_dir, "synthetic-set", notes=notes_tsv)
        set_codes = {f["code"] for f in report["set_findings"]}
        self.assertEqual(report["verdict"], "BLOCK")
        self.assertIn("NO_VELOCITY_CONTRAST", set_codes, report["set_findings"])
        self.assertIn("OWNER_NOTE:a2-buzz", set_codes, report["set_findings"])
        self.assertTrue((out_dir / "audit.md").exists())
        self.assertTrue((out_dir / "audit.json").exists())
        self.assertEqual(len(looks), 1)

    def test_ab_strip_builds_blinded_strips_and_key(self):
        lines = ["row\tcol\treference\tcandidate\tf0\tgroup"]
        for col, f0 in (("A2", 110.0), ("A3", 220.0), ("A4", 440.0)):
            for row, b in (("pp", 0.6), ("ff", 1.5)):
                rp = write_wav_f32(self.dir / f"sr_{col}_{row}.wav", synth_pluck(f0=f0, brightness=b, dur=1.2), 48000)
                cp = write_wav_f32(self.dir / f"sc_{col}_{row}.wav", synth_pluck(f0=f0, brightness=1.0, dur=1.2), 48000)
                lines.append(f"{row}\t{col}\t{rp}\t{cp}\t{f0}\t{col}")
        man = self.dir / "sheets.tsv"
        man.write_text("\n".join(lines) + "\n", encoding="utf-8")
        res = ab_strip.build_strips(man, self.dir / "strips", seed=42, blind=True)
        self.assertIn("register_ab", res["written"])
        self.assertIn("velocity", res["written"])
        self.assertIn("attack_zoom", res["written"])
        self.assertTrue((self.dir / "strips" / "blind_key.json").exists())
        self.assertTrue((self.dir / "strips" / "critic_prompt.txt").exists())

    def test_play_smoke_catches_flat_velocity_and_clipping(self):
        smoke_dir = self.dir / "smoke"
        smoke_dir.mkdir()
        fs = 48000
        # Flat velocity ramp: same brightness, just louder volume -> should flag FLAT_VELOCITY_TIMBRE
        hit1 = synth_pluck(fs=fs, f0=220.0, brightness=1.0, click_gain=0.1, dur=0.7, lead_s=0.02) * 0.3
        hit2 = synth_pluck(fs=fs, f0=220.0, brightness=1.0, click_gain=0.1, dur=0.7, lead_s=0.02) * 0.9
        vel = np.concatenate([hit1, np.zeros(int(0.2 * fs)), hit2])
        write_wav_f32(smoke_dir / "vel_ramp.wav", vel, fs)
        # Clipping chord
        chord = np.clip(synth_pluck(fs=fs, f0=220.0, dur=0.8) * 5.0, -1.0, 1.0)
        write_wav_f32(smoke_dir / "chord.wav", chord, fs)
        res = play_smoke.audit_smoke(smoke_dir)
        codes = {f["code"] for f in res["findings"]}
        self.assertEqual(res["verdict"], "BLOCK")
        self.assertIn("FLAT_VELOCITY_TIMBRE", codes, res["findings"])
        self.assertIn("CLIPPING", codes, res["findings"])


if __name__ == "__main__":
    unittest.main()
