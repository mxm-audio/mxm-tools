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

import math
import struct
import tempfile
import unittest
from pathlib import Path

import numpy as np

import audit
import ab_strip
import play_smoke
import vet_corpus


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
    B: float = 0.0,
    notch_harmonic: int | None = None,
    rumble_hz: float = 0.0,
    rumble_gain: float = 0.0,
    fade_end_s: float = 0.0,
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
        fk = k * f0 * math.sqrt((1.0 + B * k * k) / (1.0 + B))
        if fk >= 0.44 * fs:
            break
        amp = (1.0 / (k ** 1.3)) * (brightness ** (min(k - 1, 10) / 5.0))
        if notch_harmonic == k:
            amp *= 0.02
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
    if rumble_hz > 0 and rumble_gain > 0:
        t_all = np.arange(len(y), dtype=np.float64) / fs
        y += rumble_gain * (
            np.sin(2.0 * np.pi * rumble_hz * t_all + 0.3)
            + 0.6 * np.sin(2.0 * np.pi * (rumble_hz + 7.0) * t_all + 1.1)
        )
    if fade_end_s > 0:
        nf = min(len(y), int(fade_end_s * fs))
        if nf > 4:
            y[-nf:] *= np.linspace(1.0, 0.0, nf)
            y[-max(2, nf // 4):] = 0.0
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

    def test_play_smoke_brightness_reads_a_faint_treble_through_the_cut(self):
        # A flageolet's 1.6-10 kHz lies 60-70 dB under its lows. Cut while it sounds, an untapered
        # note's step leaked 10-30 dB over that, by where the cut fell in the wave (the strings'
        # harmonics, 2026-12-07): wherever it falls, the treble is read within 3 dB.
        fs = 48000
        t = np.arange(int(0.25 * fs)) / fs
        rise = np.minimum(t / 0.01, 1.0)
        for f0 in (196.0, 207.7, 220.0, 233.1):
            x = rise * np.exp(-t / 0.8) * (np.sin(2 * np.pi * f0 * t)
                                            + 10 ** (-70 / 20) * np.sin(2 * np.pi * 3100 * t))
            self.assertAlmostEqual(play_smoke.brightness_db(x, fs), -70.0, delta=3.0, msg=f0)

    def test_play_smoke_takes_the_loud_note_not_a_swell_after_it(self):
        # vel_ramp.wav's loud note is 2.0 s after its first. A key-up swell after it, darker than
        # every note (a string ringing along, 2026-12-07), was taken for it and read a flat ramp.
        fs = 48000
        t = np.arange(int(0.9 * fs)) / fs
        rise = np.minimum(t / 0.01, 1.0)

        def tone(g, hf_db, n):
            return g * rise[:n] * np.exp(-t[:n] / 0.8) * (
                np.sin(2 * np.pi * 220 * t[:n]) + 10 ** (hf_db / 20) * np.sin(2 * np.pi * 3100 * t[:n]))

        gap = np.zeros(int(0.1 * fs))
        x = np.concatenate([tone(0.1, -30, len(t)), gap, tone(0.3, -25, len(t)), gap,
                            tone(0.9, -20, len(t)), gap, tone(0.5, -45, int(0.6 * fs))])
        d = self.dir / "swelling"
        d.mkdir()
        write_wav_f32(d / "vel_ramp.wav", x, fs)
        findings = play_smoke.audit_smoke(d)["findings"]
        self.assertNotIn("FLAT_VELOCITY_TIMBRE", {f["code"] for f in findings}, findings)

    def test_play_smoke_catches_a_key_level_step(self):
        # A chromatic run whose third key is 14 dB under its neighbours (an open string under its
        # first fret, the owner 2026-12-06) blocks; the same run even passes.
        fs = 48000
        gap = np.zeros(int(0.1 * fs))

        def run(gains):
            notes = []
            for i, g in enumerate(gains):
                f0 = 82.4 * 2 ** (i / 12)
                notes += [synth_pluck(fs=fs, f0=f0, dur=0.5, lead_s=0.0, seed=i) * g, gap]
            return np.concatenate([np.zeros(int(0.05 * fs))] + notes + [np.zeros(int(1.5 * fs))])

        for name, gains, verdict in (("step", [0.5, 0.5, 0.1, 0.5, 0.5], "BLOCK"),
                                     ("even", [0.5, 0.45, 0.5, 0.55, 0.5], "PASS")):
            d = self.dir / name
            d.mkdir()
            write_wav_f32(d / "steps.wav", run(gains), fs)
            res = play_smoke.audit_smoke(d)
            self.assertEqual(res["verdict"], verdict, res["findings"])
            if verdict == "BLOCK":
                self.assertIn("KEY_LEVEL_STEP", {f["code"] for f in res["findings"]})

    def test_play_smoke_finds_a_note_at_the_first_sample(self):
        # A render starts on its first note: a scale whose first note, at sample 0, is 26 dB under
        # the rest blocks (it was never found, and the other three compared alone, 2026-12-07).
        fs = 48000
        notes = [synth_pluck(fs=fs, f0=f0, dur=1.0, lead_s=0.0, seed=i) * g
                 for i, (f0, g) in enumerate(((82.4, 0.02), (146.8, 0.4), (246.9, 0.4), (329.6, 0.4)))]
        d = self.dir / "first"
        d.mkdir()
        write_wav_f32(d / "scale.wav", np.concatenate(notes + [np.zeros(int(0.5 * fs))]), fs)
        res = play_smoke.audit_smoke(d)
        self.assertIn("REGISTER_LEVEL_JUMP", {f["code"] for f in res["findings"]}, res["findings"])
        self.assertEqual(play_smoke.segment_hits(notes[1], fs)[0], 0)

    def test_play_smoke_blocks_a_key_up_that_swells(self):
        # A note held 0.4 s whose key-up lets something it filled ring 8 dB over it (a string
        # ringing along at Open strings 100 %, 2026-12-07) blocks; a damped key-up passes.
        fs = 48000
        t = np.arange(int(1.6 * fs)) / fs
        note = 0.3 * np.sin(2 * np.pi * 220 * t) * np.exp(-t / 0.8)
        up = t >= 0.4
        damped = note * np.where(up, np.exp(-(t - 0.4) / 0.02), 1.0)
        ring = np.where(up, 2.5 * 0.3 * np.exp(-0.4 / 0.8) * np.sin(2 * np.pi * 220 * t)
                        * np.exp(-(t - 0.4) / 0.3), 0.0)
        for name, x, swell in (("swell", damped + ring, True), ("clean", damped, False)):
            d = self.dir / name
            d.mkdir()
            write_wav_f32(d / "release.wav", x, fs)
            codes = {f["code"] for f in play_smoke.audit_smoke(d)["findings"]}
            self.assertEqual("KEY_UP_SWELL" in codes, swell, (name, codes))

    def test_play_smoke_steps_hold_a_low_spiky_note_as_one(self):
        # A pickup's low string is a spike a period (D2's 13.6 ms, longer than a 10 ms window): a
        # window between two spikes dips 15 dB, the next one counted a new key, and the key after
        # it missed (the strings' electrics, 2026-12-07: a "7 dB step" that was D2 against its own
        # ring). An even run of such keys passes.
        fs = 48000
        t = np.arange(int(0.5 * fs)) / fs
        notes = []
        for i in range(8):
            f0 = 73.4 * 2 ** (i / 12)
            phase = (t * f0) % 1.0
            spikes = np.exp(-0.5 * ((phase - 0.5) / 0.03) ** 2) - 0.075
            notes += [0.5 * spikes * np.exp(-t / 1.5), np.zeros(int(0.1 * fs))]
        d = self.dir / "spiky"
        d.mkdir()
        write_wav_f32(d / "steps.wav", np.concatenate(notes + [np.zeros(int(1.5 * fs))]), fs)
        res = play_smoke.audit_smoke(d)
        self.assertNotIn("KEY_LEVEL_STEP", {f["code"] for f in res["findings"]}, res["findings"])

    def test_cut_take_skips_attack_false_positives(self):
        # Reference cut right at sample 0 mid-waveform (creates an artificial step click at sample 0)
        full = synth_pluck(f0=311.1, click_gain=0.05, lead_s=0.05, seed=1)
        lead = int(0.05 * 48000)
        cut_ref = full[lead + 40:].copy()  # cut mid-waveform past the 0.8 ms rise
        cand = synth_pluck(f0=311.1, click_gain=0.05, lead_s=0.05, seed=2)
        res = self._pair(cut_ref, cand, f0=311.1, row="pp", col="Eb4")
        self.assertTrue(res["take_cut"], f"Expected take_cut=True, anchor_ms={res['anchor_ms']}")
        codes = {f["code"] for f in res["findings"]}
        for bogus in ("HF_BURST", "ATTACK_PUNCH", "LATE_HF_ATTACK", "PRE_ONSET_LEAK"):
            self.assertNotIn(bogus, codes, f"Cut take should not flag {bogus}: {res['findings']}")
        self.assertIsNone(res["band_time"]["impact"]["brilliance"])

    def test_sub_f0_room_rumble_and_faded_tail_masked(self):
        # Reference on C4 (261.6 Hz) with loud 48 Hz room rumble AND digitally faded tail
        ref = synth_pluck(f0=261.6, dur=2.2, rumble_hz=48.0, rumble_gain=0.06, fade_end_s=0.35, seed=1)
        cand = synth_pluck(f0=261.6, dur=2.2, seed=2)
        res = self._pair(ref, cand, f0=261.6, row="mf", col="C4")
        self.assertEqual(res["verdict"], "PASS", f"Room rumble should not fail clean candidate: {res['findings']}")
        self.assertGreaterEqual(res["band_time"]["ring"]["sub_body"] or 0.0, -3.0)

    def test_pluck_point_comb_notch_not_flagged_as_extra_resonance(self):
        # Reference has a -34 dB pluck-point comb notch at harmonic 5; candidate has normal harmonic 5
        ref = synth_pluck(f0=220.0, notch_harmonic=5, seed=1)
        cand = synth_pluck(f0=220.0, notch_harmonic=None, seed=2)
        res = self._pair(ref, cand, f0=220.0, row="mf", col="A3")
        codes = {f["code"] for f in res["findings"]}
        self.assertNotIn("EXTRA_RESONANCE", codes, f"Pluck comb notch falsely flagged: {res['findings']}")

    def test_stiff_string_and_notched_partial_no_false_buzz(self):
        # Stiff string with notched 8th harmonic previously caused estimate_partials_and_B to grab
        # harmonic 9, blow up B to 0.003, and dump clean 9th-12th harmonics into UNWANTED_BUZZ.
        ref = synth_pluck(f0=154.0, B=0.0001, seed=1)
        cand = synth_pluck(f0=154.0, B=0.0003, notch_harmonic=8, seed=2)
        res = self._pair(ref, cand, f0=154.0, row="mf", col="Eb3")
        codes = {f["code"] for f in res["findings"]}
        self.assertNotIn("UNWANTED_BUZZ", codes, f"Clean stiff string falsely flagged as buzz: {res['findings']}")

    def test_neighbour_law_mode_ignores_outlier_take_and_catches_weak_model(self):
        # 5 adjacent notes at ff: C3 is a freak outlier take (+huge punch/click), others are normal
        notes_spec = [("A2", 110.0), ("B2", 123.47), ("C3", 130.81), ("D3", 146.83), ("E3", 164.81)]
        good_entries, bad_entries = [], []
        for idx, (col, f0) in enumerate(notes_spec):
            is_outlier = (col == "C3")
            r_arr = synth_pluck(
                f0=f0,
                click_gain=2.4 if is_outlier else 0.30,
                punch_gain=6.0 if is_outlier else 0.4,
                seed=20 + idx,
            )
            c_good = synth_pluck(f0=f0, click_gain=0.30, punch_gain=0.4, seed=40 + idx)
            c_bad = synth_pluck(f0=f0, click_gain=0.0, punch_gain=0.0, seed=60 + idx)
            rp = write_wav_f32(self.dir / f"law_r_{col}.wav", r_arr, 48000)
            gp = write_wav_f32(self.dir / f"law_cg_{col}.wav", c_good, 48000)
            bp = write_wav_f32(self.dir / f"law_cb_{col}.wav", c_bad, 48000)
            good_entries.append({"row": "ff", "col": col, "reference": str(rp), "candidate": str(gp), "f0": f0, "register": None})
            bad_entries.append({"row": "ff", "col": col, "reference": str(rp), "candidate": str(bp), "f0": f0, "register": None})

        notes_tsv = self.dir / "law_notes.tsv"
        notes_tsv.write_text(
            "ff-click\t\\bff$\tattack_burst\tband=5-12k,agg=median\tunder\t10\tbad\t-\tff click check\n",
            encoding="utf-8",
        )
        # Plain mode BLOCKs on the freak outlier C3 take (ATTACK_PUNCH / HF_BURST)
        rep_plain, _ = audit.run_audit(good_entries, self.dir / "plain_out", "plain", notes=notes_tsv, law=False)
        self.assertEqual(rep_plain["verdict"], "BLOCK")
        c3_plain_codes = {f["code"] for f in rep_plain["takes"][2]["findings"]}
        self.assertTrue({"ATTACK_PUNCH", "HF_BURST"} & c3_plain_codes, rep_plain["takes"][2]["findings"])
        # Neighbour law mode ignores the single freak take: 0 BLOCKs, no ATTACK_PUNCH/HF_BURST, owner note PASS
        rep_law_good, _ = audit.run_audit(good_entries, self.dir / "law_good", "law-good", notes=notes_tsv, law=True)
        self.assertNotEqual(rep_law_good["verdict"], "BLOCK", f"Good model should not BLOCK in --law: {rep_law_good['takes']}")
        c3_law_codes = {f["code"] for f in rep_law_good["takes"][2]["findings"]}
        self.assertFalse({"ATTACK_PUNCH", "HF_BURST"} & c3_law_codes, rep_law_good["takes"][2]["findings"])
        self.assertEqual(rep_law_good["owner_notes"][0]["status"], "PASS")
        # Weak model STILL BLOCKs in --law mode AND fails agg=median owner note!
        rep_law_bad, _ = audit.run_audit(bad_entries, self.dir / "law_bad", "law-bad", notes=notes_tsv, law=True)
        self.assertEqual(rep_law_bad["verdict"], "BLOCK")
        self.assertEqual(rep_law_bad["owner_notes"][0]["status"], "FAIL")

    def test_pre_release_press_thump_caught_even_when_anchor_moves(self):
        # Candidate has a low-frequency finger-press thump 12 ms BEFORE the crisp HF release,
        # which pulls find_anchor onto the press itself and hides it from naive pre-anchor checks.
        fs = 48000
        ref = synth_pluck(fs=fs, f0=110.0, click_gain=0.45, lead_s=0.06, seed=1)
        cand = synth_pluck(fs=fs, f0=110.0, click_gain=0.45, lead_s=0.06, seed=2)
        lead = int(0.06 * fs)
        n_press = int(0.014 * fs)
        tp = np.arange(n_press, dtype=np.float64) / fs
        thump = 0.16 * np.sin(np.pi * tp / 0.014) * np.sin(2.0 * np.pi * 110.0 * tp)
        cand[lead - n_press:lead] += thump
        res = self._pair(ref, cand, f0=110.0, row="ff", col="A2")
        codes = {f["code"] for f in res["findings"]}
        self.assertIn("PRE_ONSET_LEAK", codes, f"Pre-release press thump should trigger PRE_ONSET_LEAK: {res['findings']}")

    def test_thump_check_anchors_on_the_release_not_a_fret_graze(self):
        # A clean model's ff press: a slow low push 40 dB under the note for 25 ms, and a fret graze at 4 kHz 7 ms
        # before the release, 52 dB under the note and ringing on into it. The graze rises from silence more steeply
        # than the click-free release rises over its ring, and the release's later pitch-period bursts as steeply, but
        # only the release's 2-20 kHz builds (over 3.5 ms) to near its peak first: the thump check must anchor there
        # (it anchored on such grazes on a physical guitar's ff notes, 2026-12-03).
        fs = 48000
        cand = synth_pluck(fs=fs, f0=220.0, click_gain=0.0, lead_s=0.06, seed=2)  # no click, as the model's
        lead = int(0.06 * fs)
        pk = float(np.max(np.abs(cand)))
        n_push = int(0.025 * fs)
        tp = np.arange(n_push, dtype=np.float64) / fs
        cand[lead - n_push:lead] += 10 ** (-40 / 20) * pk * np.sin(np.pi * tp / 0.025) * np.sin(2 * np.pi * 80.0 * tp)
        g0 = lead - int(0.007 * fs)
        tg = np.arange(lead - g0, dtype=np.float64) / fs
        cand[g0:lead] += 10 ** (-52 / 20) * pk * np.exp(-tg / 0.01) * np.sin(2 * np.pi * 4000.0 * tg)
        x = audit.strip_sub_audio(cand, fs)
        a, _ = audit.find_anchor(x, fs)
        res = audit.pre_release_thump_db(x, a, fs)
        self.assertIsNotNone(res)
        step_s = a / fs + res[1] / 1000.0
        self.assertAlmostEqual(step_s, 0.0615, delta=0.002, msg=f"Thump check anchored at {step_s * 1e3:.1f} ms, not the release (60-63.5 ms)")
        self.assertLess(res[0], -18.0, f"A quiet press reads as a thump: {res}")

    def test_sub_half_f0_rumble_line_not_flagged_as_missing_line(self):
        # Reference on A5 (880 Hz) carries a strong 55 Hz mains/room hum (0.06x f0).
        ref = synth_pluck(f0=880.0, dur=2.0, rumble_hz=55.0, rumble_gain=0.08, seed=1)
        cand = synth_pluck(f0=880.0, dur=2.0, seed=2)
        res = self._pair(ref, cand, f0=880.0, row="pp", col="A5")
        codes = {f["code"] for f in res["findings"]}
        self.assertNotIn("MISSING_LINE", codes, f"55 Hz room hum should not trigger MISSING_LINE: {res['findings']}")

    def test_owner_notes_min_fail_and_progress_summary_and_zoom_alignment(self):
        # 5 ff notes: 1 outlier fails -> min_fail=3 PASSes; 3 notes fail -> min_fail=3 FAILs.
        notes_spec = [("A2", 110.0), ("B2", 123.47), ("C3", 130.81), ("D3", 146.83), ("E3", 164.81)]
        e_one_bad, e_three_bad = [], []
        for idx, (col, f0) in enumerate(notes_spec):
            r_arr = synth_pluck(f0=f0, click_gain=0.50, lead_s=0.05, seed=100 + idx)
            c1 = synth_pluck(f0=f0, click_gain=0.01 if idx == 0 else 0.50, lead_s=0.055, seed=200 + idx)
            c3 = synth_pluck(f0=f0, click_gain=0.01 if idx < 3 else 0.50, lead_s=0.055, seed=300 + idx)
            rp = write_wav_f32(self.dir / f"mf_r_{col}.wav", r_arr, 48000)
            p1 = write_wav_f32(self.dir / f"mf_c1_{col}.wav", c1, 48000)
            p3 = write_wav_f32(self.dir / f"mf_c3_{col}.wav", c3, 48000)
            e_one_bad.append({"row": "ff", "col": col, "reference": str(rp), "candidate": str(p1), "f0": f0, "register": None})
            e_three_bad.append({"row": "ff", "col": col, "reference": str(rp), "candidate": str(p3), "f0": f0, "register": None})

        notes_tsv = self.dir / "mf_notes.tsv"
        notes_tsv.write_text(
            "ff-click\t\\bff$\tattack_burst\tband=5-12k,min_fail=3\tunder\t14\tbad\tgood\tff click count check\n",
            encoding="utf-8",
        )
        rep3, looks3 = audit.run_audit(e_three_bad, self.dir / "out3", "three-bad", notes=notes_tsv, zooms=1)
        rep1, _ = audit.run_audit(e_one_bad, self.dir / "out1", "one-bad", base=self.dir / "out3", notes=notes_tsv)
        self.assertEqual(rep3["owner_notes"][0]["status"], "FAIL")
        self.assertEqual(rep1["owner_notes"][0]["status"], "PASS")
        # Progress MAE separates the better run from the worse run even when both BLOCK
        self.assertLess(rep1["summary"]["burst_5_12k_mae_db"], rep3["summary"]["burst_5_12k_mae_db"])
        # Aligned zoom image generated cleanly via sheets.py --ref-on / --cand-on
        self.assertEqual(len(looks3), 2, f"Expected audit.md + 1 fault zoom, got {looks3}")
        self.assertTrue(looks3[1].exists())

    def test_brightness_tone_tilt_and_owner_note_kind(self):
        # Brighter tone across mid-register notes (even after A-weighted loudness matching):
        # must trigger register TONE_BRIGHTNESS BLOCK and fail owner-note kind 'brightness'.
        notes_spec = [("Eb3", 155.56), ("G3", 196.0), ("A3", 220.0)]
        bright_entries, clean_entries = [], []
        for idx, (col, f0) in enumerate(notes_spec):
            r_arr = synth_pluck(f0=f0, brightness=0.8, click_gain=0.15, seed=400 + idx)
            cb = synth_pluck(f0=f0, brightness=1.8, click_gain=0.15, seed=500 + idx)
            cc = synth_pluck(f0=f0, brightness=0.8, click_gain=0.15, seed=600 + idx)
            rp = write_wav_f32(self.dir / f"br_r_{col}.wav", r_arr, 48000)
            bp = write_wav_f32(self.dir / f"br_cb_{col}.wav", cb, 48000)
            cp = write_wav_f32(self.dir / f"br_cc_{col}.wav", cc, 48000)
            bright_entries.append({"row": "mf", "col": col, "reference": str(rp), "candidate": str(bp), "f0": f0, "register": None})
            clean_entries.append({"row": "mf", "col": col, "reference": str(rp), "candidate": str(cp), "f0": f0, "register": None})

        notes_tsv = self.dir / "bright_notes.tsv"
        notes_tsv.write_text(
            "bright-tone\t.\tbrightness\tagg=median\tover\t3\tbad\tgood\tbrighter tone\n",
            encoding="utf-8",
        )
        rep_b, _ = audit.run_audit(bright_entries, self.dir / "out_bright", "bright", notes=notes_tsv)
        rep_c, _ = audit.run_audit(clean_entries, self.dir / "out_clean", "clean", notes=notes_tsv)
        set_b = {(f["code"], f["severity"]) for f in rep_b["set_findings"]}
        self.assertIn(("TONE_BRIGHTNESS", "BLOCK"), set_b, rep_b["set_findings"])
        self.assertEqual(rep_b["owner_notes"][0]["status"], "FAIL")
        self.assertEqual(rep_c["owner_notes"][0]["status"], "PASS")

    def test_sub_f0_cabinet_excess_under_high_notes_blocks(self):
        # High notes (>=400 Hz) with +6..+8 dB extra 120 Hz cabinet boom (under 0.72*f0, below
        # normal 9 dB register block threshold) on >=2/3 of takes must escalate to BLOCK.
        fs = 48000
        lead = int(0.05 * fs)
        notes_spec = [("A4", 440.0), ("C5", 523.25), ("E5", 659.25)]
        entries = []
        for idx, (col, f0) in enumerate(notes_spec):
            r_arr = synth_pluck(fs=fs, f0=f0, click_gain=0.15, lead_s=0.05, seed=700 + idx)
            c_arr = synth_pluck(fs=fs, f0=f0, click_gain=0.15, lead_s=0.05, seed=800 + idx)
            t = np.arange(len(r_arr) - lead, dtype=np.float64) / fs
            # Small natural cabinet thump in ref, +7 dB louder in candidate (120 Hz decaying over 120 ms)
            cab = np.exp(-t / 0.12) * np.sin(2.0 * np.pi * 120.0 * t)
            r_arr[lead:] += 0.030 * cab
            c_arr[lead:] += 0.072 * cab
            rp = write_wav_f32(self.dir / f"cab_r_{col}.wav", r_arr, fs)
            cp = write_wav_f32(self.dir / f"cab_c_{col}.wav", c_arr, fs)
            entries.append({"row": "mf", "col": col, "reference": str(rp), "candidate": str(cp), "f0": f0, "register": None})

        rep, _ = audit.run_audit(entries, self.dir / "out_cab", "cab-high")
        cab_blocks = [
            f for f in rep["set_findings"]
            if f["code"] == "REGISTER_BREAKDOWN" and f["band"] == "sub_body" and f["severity"] == "BLOCK"
        ]
        self.assertTrue(cab_blocks, f"Expected sub-f0 cabinet excess BLOCK, got {rep['set_findings']}")

    def test_vet_corpus_quarantines_cut_and_outlier_and_picks_medoids(self):
        corpus_dir = self.dir / "raw_corpus"
        corpus_dir.mkdir()
        # 7 chromatic-ish notes across E3..Bb3 at mf:
        # - E3 has a CUT take (sample 0) AND a clean take
        # - G3 is a freak OUTLIER pull (+huge punch & click)
        # - Remaining 5 are clean consistent takes
        notes_spec = [
            ("E3", 164.81), ("F3", 174.61), ("Gb3", 185.00),
            ("G3", 196.00), ("Ab3", 207.65), ("A3", 220.00), ("Bb3", 233.08),
        ]
        for idx, (col, f0) in enumerate(notes_spec):
            is_outlier = (col == "G3")
            arr = synth_pluck(
                f0=f0,
                brightness=1.0,
                click_gain=2.5 if is_outlier else 0.25,
                punch_gain=5.5 if is_outlier else 0.4,
                seed=900 + idx,
            )
            write_wav_f32(corpus_dir / f"Guitar.mf.sulD.mono.{col}.wav", arr, 48000)
        # Add an extra CUT take of E3 (starts mid-waveform)
        full_e3 = synth_pluck(f0=164.81, brightness=1.0, click_gain=0.25, punch_gain=0.4, lead_s=0.05, seed=999)
        cut_e3 = full_e3[int(0.05 * 48000) + 40:]
        write_wav_f32(corpus_dir / "Guitar.mf.sulA.mono.E3.wav", cut_e3, 48000)

        out_dir = self.dir / "vet_out"
        rep, md_path = vet_corpus.run_vet(corpus_dir, out_dir, title="synthetic-corpus", medoid_step=3)
        self.assertTrue(md_path.exists())
        self.assertEqual(rep["counts"]["cut"], 1, rep["takes"])
        self.assertGreaterEqual(rep["counts"]["outlier"], 1, rep["takes"])
        by_name = {t["name"]: t for t in rep["takes"]}
        self.assertEqual(by_name["Guitar.mf.sulA.mono.E3.wav"]["status"], "CUT")
        self.assertEqual(by_name["Guitar.mf.sulA.mono.E3.wav"]["weight"], 0.0)
        self.assertEqual(by_name["Guitar.mf.sulD.mono.G3.wav"]["status"], "OUTLIER")
        self.assertLess(by_name["Guitar.mf.sulD.mono.G3.wav"]["weight"], 0.3)
        # Medoids must never pick CUT or OUTLIER takes
        med_names = {Path(m["reference"]).name for m in rep["medoids"]}
        self.assertNotIn("Guitar.mf.sulA.mono.E3.wav", med_names)
        self.assertNotIn("Guitar.mf.sulD.mono.G3.wav", med_names)
        self.assertGreaterEqual(len(med_names), 2)
        # Smooth law curve exists for mf across E3..Bb3 (MIDI 52..58)
        self.assertIn("mf", rep["law_curves"])
        self.assertIn("55", rep["law_curves"]["mf"]["notes"])
        # vetted_manifest.tsv is directly loadable by audit.load_law_corpus
        vetted_tsv = out_dir / "vetted_manifest.tsv"
        corpus_recs = audit.load_law_corpus(vetted_tsv)
        self.assertEqual(len(corpus_recs), rep["counts"]["clean"])

    def test_vet_corpus_keeps_reproducible_body_mode_across_strings(self):
        # A real body mode (like Iowa's 222 Hz top mode draining A3/A4 on EVERY string)
        # gives high punch reproducibly across multiple strings at the exact same pitch:
        # vet_corpus must KEEP those takes as CLEAN (not quarantine them as player outliers),
        # while still quarantining a single-string freak pull at a non-mode pitch!
        corpus_dir = self.dir / "mode_corpus"
        corpus_dir.mkdir()
        notes_spec = [
            ("F3", 174.61), ("Gb3", 185.00), ("G3", 196.00), ("Ab3", 207.65),
            ("Bb3", 233.08), ("B3", 246.94), ("C4", 261.63),
        ]
        for idx, (col, f0) in enumerate(notes_spec):
            arr = synth_pluck(f0=f0, click_gain=0.25, punch_gain=0.4, seed=1000 + idx)
            write_wav_f32(corpus_dir / f"Guitar.ff.sulD.mono.{col}.wav", arr, 48000)
        # Body-mode pitch A3 (220 Hz) played on 3 different strings: ALL 3 have high punch!
        for s_idx, string_name in enumerate(("sulE", "sulA", "sulD")):
            arr = synth_pluck(f0=220.0, click_gain=0.25, punch_gain=5.5, seed=1100 + s_idx)
            write_wav_f32(corpus_dir / f"Guitar.ff.{string_name}.mono.A3.wav", arr, 48000)
        # Freak single-string pull on G3 (sulA only, disagrees with sulD G3)
        freak = synth_pluck(f0=196.0, click_gain=2.5, punch_gain=5.5, seed=1200)
        write_wav_f32(corpus_dir / "Guitar.ff.sulA.mono.G3.wav", freak, 48000)

        rep, _ = vet_corpus.run_vet(corpus_dir, self.dir / "mode_vet", title="mode-test")
        by_name = {t["name"]: t for t in rep["takes"]}
        for string_name in ("sulE", "sulA", "sulD"):
            t = by_name[f"Guitar.ff.{string_name}.mono.A3.wav"]
            self.assertEqual(t["status"], "CLEAN", f"Body-mode take {t['name']} should be kept CLEAN: {t}")
            self.assertTrue(t["body_mode_notes"], f"Expected body_mode_notes on {t['name']}")
        self.assertEqual(by_name["Guitar.ff.sulA.mono.G3.wav"]["status"], "OUTLIER")

    def test_multi_pickup_stratification_in_vet_law_and_velocity(self):
        # Multi-pickup headerless takes.tsv (col 8 = pickup) must stratify by "<pickup> <layer>"
        # in vet_corpus, audit --law-corpus, and analyse_velocity_contrast without mixing pickups!
        cdir = self.dir / "pickup_corpus"
        cdir.mkdir()
        rows = []
        notes = [("A2", 110.0), ("B2", 123.47), ("C3", 130.81), ("D3", 146.83), ("E3", 164.81)]
        for i, (note, f0) in enumerate(notes):
            # Bridge pickup is bright (1.6), neck pickup is dark (0.45); both have mp and mf layers
            for pickup, base_br in (("bridge", 1.5), ("neck", 0.45)):
                for layer, mult, clk in (("mp", 0.5, 0.05), ("mf", 1.5, 0.45)):
                    arr = synth_pluck(f0=f0, brightness=base_br * mult, click_gain=clk, seed=2000 + i)
                    wav = write_wav_f32(cdir / f"{pickup}_{note}_{layer}.wav", arr, 48000)
                    rows.append(f"{pickup}.{note}.{layer}\t{note}\t{layer}\t{wav}\t100\t0.0\tA2\t0\t{pickup}\t1")
        manifest = cdir / "takes.tsv"
        manifest.write_text("\n".join(rows) + "\n", encoding="utf-8")

        rep, _ = vet_corpus.run_vet(manifest, self.dir / "pickup_vet", title="pickup-test")
        for key in ("bridge mp", "bridge mf", "neck mp", "neck mf"):
            self.assertIn(key, rep["law_curves"], f"Expected stratified law curve for '{key}'")
        # Load directly from headerless takes.tsv AND from vetted_manifest.tsv
        recs_raw = audit.load_law_corpus(manifest)
        recs_vet = audit.load_law_corpus(self.dir / "pickup_vet" / "vetted_manifest.tsv")
        self.assertEqual({r["row"] for r in recs_raw}, {"bridge mp", "bridge mf", "neck mp", "neck mf"})
        self.assertEqual({r["row"] for r in recs_vet}, {"bridge mp", "bridge mf", "neck mp", "neck mf"})

        # Velocity contrast on stratified rows: static candidate across bridge mp/mf must flag NO_VELOCITY_CONTRAST
        entries = []
        for idx, (note, f0) in enumerate((("A2", 110.0), ("C3", 130.81), ("E3", 164.81))):
            flat_cand = write_wav_f32(
                self.dir / f"flat_{note}.wav",
                synth_pluck(f0=f0, brightness=1.0, click_gain=0.10, seed=2100 + idx),
                48000,
            )
            for layer in ("mp", "mf"):
                entries.append({
                    "row": f"bridge {layer}",
                    "col": note,
                    "f0": f0,
                    "register": None,
                    "reference": str(cdir / f"bridge_{note}_{layer}.wav"),
                    "candidate": str(flat_cand),
                })
        aud_rep, _ = audit.run_audit(entries, self.dir / "pickup_audit", "pickup-vel", law_corpus=manifest)
        set_codes = {f["code"] for f in aud_rep["set_findings"]}
        self.assertIn("NO_VELOCITY_CONTRAST", set_codes, aud_rep["set_findings"])

    def test_notes_scope_and_peak_normalized_float_headroom(self):
        # 1. --notes-scope isolates instrument checks so nylon-* never blocks strat and vice versa
        f0 = 220.0
        ref = synth_pluck(f0=f0, click_gain=0.4, seed=3001)
        # Peak-normalize ref to 0 dBFS (like EGFxSet / FreePats)
        ref = ref / np.max(np.abs(ref)) * 0.995
        # Candidate matches timbre cleanly, with slightly higher unclipped float crest factor (>1.0)
        cand = synth_pluck(f0=f0, click_gain=0.45, punch_gain=0.35, seed=3002)
        cand = cand / np.max(np.abs(cand)) * 1.45
        ref_p = write_wav_f32(self.dir / "ref_0db.wav", ref, 48000)
        cand_p = write_wav_f32(self.dir / "cand_float_over.wav", cand, 48000)

        notes_tsv = self.dir / "scoped_notes.tsv"
        notes_tsv.write_text(
            "nylon-fail\t^A3\\s\tband\tlo=40,hi=20000,t0=0.0,t1=0.5\tover\t-50\tr0\tr1\tImpossible nylon check\n"
            "strat-pass\t^A3\\s\tnasal\t-\tover\t10\tr0\tr1\tStrat check should pass\n",
            encoding="utf-8",
        )
        entries = [{"row": "bridge mf", "col": "A3", "f0": f0, "register": None,
                    "reference": str(ref_p), "candidate": str(cand_p)}]
        rep_strat, _ = audit.run_audit(entries, self.dir / "scope_strat", "scope-strat",
                                       notes=notes_tsv, notes_scope="strat")
        self.assertEqual([n["id"] for n in rep_strat["owner_notes"]], ["strat-pass"])
        self.assertEqual(rep_strat["owner_notes"][0]["status"], "PASS")
        # Unclipped float headroom against a 0-dBFS peak-normalized take must NOT false-flag CLIPPING
        codes = {f["code"] for f in rep_strat["takes"][0]["findings"]}
        self.assertNotIn("CLIPPING", codes, rep_strat["takes"][0]["findings"])

        # Hard-clipped candidate at +-1.0 MUST still flag CLIPPING BLOCK
        clipped_p = write_wav_f32(self.dir / "cand_clipped.wav", np.clip(cand * 2.0, -1.0, 1.0), 48000)
        res_clip = audit.audit_pair(str(ref_p), str(clipped_p), f0=f0, row="bridge mf", col="A3")
        self.assertIn("CLIPPING", {f["code"] for f in res_clip["findings"]})

        # Unclipped float >1.0 against a reference WITH headroom (<0.85) MUST still flag CLIPPING BLOCK
        ref_headroom_p = write_wav_f32(self.dir / "ref_headroom.wav", ref * 0.3, 48000)
        res_over = audit.audit_pair(str(ref_headroom_p), str(cand_p), f0=f0, row="bridge mf", col="A3")
        self.assertIn("CLIPPING", {f["code"] for f in res_over["findings"]})

        # Brightness index must be None when f0 >= 550 Hz (40-600 Hz holds only sub-f0 noise, not the fundamental)
        hi_ref = synth_pluck(f0=880.0, click_gain=0.2, hiss=0.005, seed=3010)
        hi_cand = synth_pluck(f0=880.0, click_gain=0.2, hiss=0.0, seed=3011)
        res_hi = self._pair(hi_ref, hi_cand, f0=880.0, row="bridge mf", col="A5")
        self.assertIsNone(res_hi["brightness_db"]["ref"])
        self.assertIsNone(res_hi["brightness_db"]["cand"])

    def test_neighbour_law_isolates_fretboard_strings(self):
        # On a full-fretboard guitar corpus (<string>-<fret>.wav), the same pitch on a plain string
        # (2-4.wav, bright) and a high-fret wound string (6-22.wav, dark) differ by >20 dB:
        # apply_neighbour_law must match same-string neighbours when >= 3 exist so wound takes
        # never drag down a plain string's brightness law.
        self.assertEqual(audit.parse_string_id("/tmp/Bridge/2-4.wav"), "2")
        self.assertEqual(audit.parse_string_id("/tmp/Bridge.6-22.wav"), "6")
        self.assertIsNone(audit.parse_string_id("/tmp/Guitar.mf.Eb4.wav"))

        cdir = self.dir / "fretboard_law"
        cdir.mkdir()
        rows = ["row\tcol\tf0\treference"]
        # 4 bright plain string-2 takes around Eb4 (MIDI 61..65)
        for fret, (col, f0) in zip((2, 3, 4, 5), (("Db4", 277.18), ("D4", 293.66), ("Eb4", 311.13), ("E4", 329.63))):
            p = write_wav_f32(cdir / f"2-{fret}.wav", synth_pluck(f0=f0, brightness=2.5, click_gain=0.35, seed=4000 + fret), 48000)
            rows.append(f"bridge mf\t{col}\t{f0}\t{p}")
        # 8 dark wound string-6 takes at the exact same MIDI pitches (frets 19..22, twice as many!)
        for fret, (col, f0) in zip((19, 20, 21, 22), (("B3", 246.94), ("C4", 261.63), ("Db4", 277.18), ("D4", 293.66))):
            p = write_wav_f32(cdir / f"6-{fret}.wav", synth_pluck(f0=f0, brightness=0.15, click_gain=0.05, seed=4100 + fret), 48000)
            rows.append(f"bridge mf\t{col}\t{f0}\t{p}")
        corpus_tsv = cdir / "corpus.tsv"
        corpus_tsv.write_text("\n".join(rows) + "\n", encoding="utf-8")

        # Candidate matches the bright string-2 Eb4 take
        cand_p = write_wav_f32(cdir / "cand_2-4.wav", synth_pluck(f0=311.13, brightness=2.5, click_gain=0.35, seed=4200), 48000)
        entries = [{
            "row": "bridge mf", "col": "Eb4", "f0": 311.13, "register": None,
            "reference": str(cdir / "2-4.wav"), "candidate": str(cand_p),
        }]
        rep, _ = audit.run_audit(entries, self.dir / "fretboard_audit", "fretboard-law", law_corpus=corpus_tsv)
        t0 = rep["takes"][0]
        # Must use only the 4 string-2 neighbours (not the 4 dark string-6 takes) -> no TONE_BRIGHTNESS fault
        self.assertEqual(t0["law_ref"]["n"], 4)
        self.assertNotIn("TONE_BRIGHTNESS", {f["code"] for f in t0["findings"]}, t0["findings"])

    def test_secondary_muted_decay_and_bass_hollow_detectors(self):
        fs = 48000
        # 1. Two-stage muted decay: ref holds gently 0-180 ms then drops sharply 180-360 ms;
        #    candidate uses a single smooth exponential (misses secondary mute drop -> SECONDARY_DECAY BLOCK).
        n = int(0.60 * fs)
        t = np.arange(n) / fs
        sig = np.sin(2 * np.pi * 110.0 * t) + 0.5 * np.sin(2 * np.pi * 220.0 * t)
        env_ref = np.where(t < 0.19, np.exp(-t / 0.25), np.exp(-0.19 / 0.25) * np.exp(-(t - 0.19) / 0.035))
        env_smooth = np.exp(-t / 0.22)
        pre = np.zeros(int(0.02 * fs))
        ref_m = np.concatenate([pre, 0.5 * sig * env_ref])
        cand_bad = np.concatenate([pre, 0.5 * sig * env_smooth])
        cand_ok = np.concatenate([pre, 0.5 * sig * env_ref])

        res_bad = self._pair(ref_m, cand_bad, f0=110.0, row="bridge mf", col="A2")
        sec = [f for f in res_bad["findings"] if f["code"] == "SECONDARY_DECAY"]
        self.assertTrue(sec and sec[0]["severity"] == "BLOCK", res_bad["findings"])
        res_ok = self._pair(ref_m, cand_ok, f0=110.0, row="bridge mf", col="A2")
        self.assertNotIn("SECONDARY_DECAY", {f["code"] for f in res_ok["findings"]}, res_ok["findings"])

        # 2. Bass-hollow balance: low/mid note with +12 dB excess 40-220 Hz relative to 220-1600 Hz -> BASS_HOLLOW BLOCK.
        n2 = int(1.0 * fs)
        t2 = np.arange(n2) / fs
        env2 = np.exp(-t2 / 0.8)
        ref_bh = np.concatenate([pre, 0.3 * env2 * (np.sin(2 * np.pi * 130.8 * t2) + 1.2 * np.sin(2 * np.pi * 261.6 * t2) + 0.9 * np.sin(2 * np.pi * 523.2 * t2))])
        cand_bh = np.concatenate([pre, 0.3 * env2 * (4.0 * np.sin(2 * np.pi * 130.8 * t2) + 1.2 * np.sin(2 * np.pi * 261.6 * t2) + 0.9 * np.sin(2 * np.pi * 523.2 * t2))])
        res_bh = self._pair(ref_bh, cand_bh, f0=130.8, row="neck mf", col="C3")
        bh = [f for f in res_bh["findings"] if f["code"] == "BASS_HOLLOW"]
        self.assertTrue(bh and bh[0]["severity"] == "BLOCK", res_bh["findings"])
        res_bh_ok = self._pair(ref_bh, ref_bh, f0=130.8, row="neck mf", col="C3")
        self.assertNotIn("BASS_HOLLOW", {f["code"] for f in res_bh_ok["findings"]}, res_bh_ok["findings"])

    def test_owner_note_band_windowed_against_low_f0_leakage(self):
        """Owner-note band checks must window non-onset slices so a loud low fundamental
        cut mid-cycle cannot leak spectral sidelobes into quiet 4.5-12 kHz decay bands."""
        fs = 48000
        n = int(0.80 * fs)
        t = np.arange(n) / fs
        pre = np.zeros(int(0.02 * fs))
        # Loud 110 Hz fundamental + faint 6 kHz decay harmonic (-36 dB in ref, -56 dB in cand)
        low = 0.6 * np.sin(2 * np.pi * 110.0 * t) * np.exp(-t / 1.0)
        ref_hi = 0.010 * np.sin(2 * np.pi * 6000.0 * t) * np.exp(-t / 0.4)
        cand_hi = 0.001 * np.sin(2 * np.pi * 6000.0 * t) * np.exp(-t / 0.4)
        ref_p = write_wav_f32(self.dir / "leak_ref.wav", np.concatenate([pre, low + ref_hi]), fs)
        cand_p = write_wav_f32(self.dir / "leak_cand.wav", np.concatenate([pre, low + cand_hi]), fs)

        notes_tsv = self.dir / "decay_dark_notes.tsv"
        notes_tsv.write_text(
            "decay-dark\t^A2\\s\tband\tlo=4500,hi=12000,t0=0.06,t1=0.25,agg=median\tunder\t4\tr0\t\tDarker in the decay\n",
            encoding="utf-8",
        )
        entries = [{"row": "mf", "col": "A2", "f0": 110.0, "register": "low",
                    "reference": str(ref_p), "candidate": str(cand_p)}]
        rep, _ = audit.run_audit(entries, self.dir / "leak_audit", "leak-check", notes=notes_tsv)
        note = rep["owner_notes"][0]
        self.assertEqual(note["status"], "FAIL", note)
        self.assertLess(note["value"], -15.0, note)

    def test_attack_metrics_no_low_f0_step_leakage(self):
        """attack_metrics must pad before `anchor` so a loud low-f0 wave (e.g. double bass A1=55 Hz)
        with nonzero amplitude at `anchor` never leaks fake 2-12 kHz edge-step energy into HF_BURST."""
        fs = 44100
        n = int(1.2 * fs)
        t = np.arange(n) / fs
        # Smoothly ramped 55 Hz low-frequency wave (zero true energy > 1 kHz), starting 20 ms before anchor
        env = np.clip((t - 0.015) / 0.025, 0.0, 1.0)
        low = 0.5 * env * np.sin(2 * np.pi * 55.0 * (t - 0.015)) * np.exp(-np.maximum(0.0, t - 0.04) / 1.0)
        # Anchor lands mid-wave at t = 0.045 s where |low| is large!
        anc = int(0.045 * fs)
        self.assertGreater(abs(low[anc]), 0.15)
        m_cand = audit.attack_metrics(low, anc, fs)
        # True 2-5 kHz and 5-12 kHz burst must be far below -55 dB (previously leaked to -15 dB!)
        self.assertLess(m_cand["burst_2_5k_re_ring_db"], -55.0, m_cand)
        self.assertLess(m_cand["burst_5_12k_re_ring_db"], -55.0, m_cand)
        # Against a reference with a genuine -22 dB 2-10 kHz fretboard slap at t=0.026 s (11 ms after onset), HF_BURST must BLOCK!
        rng = np.random.default_rng(7)
        slap = rng.standard_normal(n) * np.exp(-((t - 0.026) / 0.004) ** 2)
        slap = audit.bandpass_fft(slap, fs, 2000.0, 10000.0)
        slap *= 0.04 / (np.max(np.abs(slap)) + 1e-12)
        ref = low + slap
        res = self._pair(ref, low, f0=55.0, row="ff", col="A1")
        hfs = [f for f in res["findings"] if f["code"] == "HF_BURST" and f["severity"] == "BLOCK"]
        self.assertTrue(hfs, res["findings"])

    def test_find_anchor_low_f0_swell_ignores_zero_crossings(self):
        """find_anchor must use the analytic envelope so a slowly swelling low-f0 bass tone
        (e.g. C2 = 65.4 Hz resonating on A0) never traps the backward walk on a zero-crossing."""
        fs = 44100
        n = int(0.8 * fs)
        t = np.arange(n) / fs
        onset_s = 0.025
        dt = np.maximum(0.0, t - onset_s)
        # Slow 100 ms rise on a pure 65.4 Hz sine wave (zero crossings every 7.6 ms!)
        env = (1.0 - np.exp(-dt / 0.045)) * np.exp(-dt / 0.6) * (t >= onset_s)
        x = env * np.sin(2.0 * np.pi * 65.4 * dt)
        anc, _ = audit.find_anchor(x, fs)
        anc_ms = anc * 1000.0 / fs
        # Previously trapped near the peak (~95 ms) at a zero-crossing; must land near 25-33 ms!
        self.assertLess(anc_ms, 38.0, f"anchor drifted late to {anc_ms:.1f} ms")
        self.assertGreater(anc_ms, 22.0, f"anchor landed early at {anc_ms:.1f} ms")

    def test_double_attack_blocks_secondary_click_and_ignores_clean_pluck(self):
        """DOUBLE_ATTACK must BLOCK an isolated 4-18 kHz secondary click at 26 ms post-onset
        (e.g. abrupt pick follow-through corner) and pass a clean pluck without secondary spike."""
        fs = 48000
        lead_s = 0.05
        ref = synth_pluck(fs=fs, f0=92.5, dur=1.5, click_gain=0.22, lead_s=lead_s, seed=11)
        clean = synth_pluck(fs=fs, f0=92.5, dur=1.5, click_gain=0.22, lead_s=lead_s, seed=12)
        cand = clean.copy()
        # Inject an isolated 2 ms broadband 4-18 kHz secondary click 26 ms after onset
        t = np.arange(len(cand), dtype=np.float64) / fs
        rng = np.random.default_rng(13)
        burst = audit.bandpass_fft(rng.standard_normal(len(cand)), fs, 4500.0, 16000.0)
        burst *= np.exp(-((t - (lead_s + 0.026)) / 0.0008) ** 2)
        burst *= 0.20 / (np.max(np.abs(burst)) + 1e-12)
        cand += burst

        res_bad = self._pair(ref, cand, f0=92.5, row="pp", col="Gb2")
        da_bad = [f for f in res_bad["findings"] if f["code"] == "DOUBLE_ATTACK"]
        self.assertTrue(da_bad and da_bad[0]["severity"] == "BLOCK", res_bad["findings"])
        self.assertGreater(res_bad["double_attack"]["diff_db"], 8.0, res_bad["double_attack"])

        res_ok = self._pair(ref, clean, f0=92.5, row="pp", col="Gb2")
        da_ok = [f for f in res_ok["findings"] if f["code"] == "DOUBLE_ATTACK"]
        self.assertFalse(da_ok, res_ok["findings"])

    def test_pulsed_hf_buzz_catches_f0_rate_hf_pulse_train(self):
        """PULSED_HF_BUZZ must BLOCK a periodic f0-rate 2-10 kHz buzz riding on each cycle in
        15-150 ms (phase-locked waveguide corner / sawtooth buzz) and pass a dispersed ring."""
        fs = 48000
        lead_s = 0.05
        f0 = 130.81
        n = int(1.0 * fs)
        t = np.arange(n, dtype=np.float64) / fs
        dt = np.maximum(0.0, t - lead_s)
        gate = (t >= lead_s).astype(np.float64)
        # Clean reference: fundamental + dispersed steady HF shimmer
        rng = np.random.default_rng(21)
        base = gate * (np.sin(2.0 * np.pi * f0 * dt) * np.exp(-dt / 0.8)
                       + 0.4 * np.sin(2.0 * np.pi * 2.0 * f0 * dt) * np.exp(-dt / 0.6))
        shimmer = audit.bandpass_fft(rng.standard_normal(n), fs, 2500.0, 8000.0)
        shimmer *= gate * np.exp(-dt / 0.12)
        shimmer *= 0.10 / (np.max(np.abs(shimmer)) + 1e-12)
        ref = base + shimmer

        # Buzzing candidate: same HF level, but gated into sharp pulses once every 1/f0 period!
        phase = (f0 * dt) % 1.0
        pulse_gate = np.exp(-((phase - 0.15) / 0.08) ** 2)
        buzz = audit.bandpass_fft(rng.standard_normal(n), fs, 2500.0, 8000.0) * pulse_gate
        buzz *= gate * np.exp(-dt / 0.12)
        buzz *= 0.18 / (np.max(np.abs(buzz)) + 1e-12)
        cand = base + buzz

        res_bad = self._pair(ref, cand, f0=f0, row="ff", col="C3")
        pb_bad = [f for f in res_bad["findings"] if f["code"] == "PULSED_HF_BUZZ"]
        self.assertTrue(pb_bad and pb_bad[0]["severity"] == "BLOCK", res_bad["findings"])

        res_ok = self._pair(ref, ref.copy(), f0=f0, row="ff", col="C3")
        pb_ok = [f for f in res_ok["findings"] if f["code"] == "PULSED_HF_BUZZ"]
        self.assertFalse(pb_ok, res_ok["findings"])

    def test_low_metallic_centroid_catches_woody_non_metallic_steel_string(self):
        """LOW_METALLIC_CENTROID must BLOCK when 10-120 ms A-weighted energy sits an octave
        below a bright metallic reference (e.g. 700 Hz woody vs 1600 Hz steel) even with a crisp onset."""
        fs = 48000
        lead_s = 0.05
        f0 = 93.0
        n = int(1.0 * fs)
        t = np.arange(n, dtype=np.float64) / fs
        dt = np.maximum(0.0, t - lead_s)
        gate = (t >= lead_s).astype(np.float64)

        def build(hi_gain: float) -> np.ndarray:
            sig = gate * (
                1.0 * np.sin(2.0 * np.pi * f0 * dt) * np.exp(-dt / 1.2)
                + 0.7 * np.sin(2.0 * np.pi * 2 * f0 * dt) * np.exp(-dt / 0.9)
                + 0.5 * np.sin(2.0 * np.pi * 6 * f0 * dt) * np.exp(-dt / 0.4)
            )
            for k in (16, 19, 23, 28, 35, 42):
                sig += gate * hi_gain * np.sin(2.0 * np.pi * k * f0 * dt) * np.exp(-dt / 0.25)
            return sig

        ref = build(0.30)
        dull = build(0.03)
        res_bad = self._pair(ref, dull, f0=f0, row="ff", col="Gb2")
        mc_bad = [f for f in res_bad["findings"] if f["code"] == "LOW_METALLIC_CENTROID"]
        self.assertTrue(mc_bad and mc_bad[0]["severity"] == "BLOCK", res_bad["findings"])
        self.assertLess(res_bad["a_median"]["diff_oct"], -0.75, res_bad["a_median"])

        res_ok = self._pair(ref, ref.copy(), f0=f0, row="ff", col="Gb2")
        mc_ok = [f for f in res_ok["findings"] if f["code"] == "LOW_METALLIC_CENTROID"]
        self.assertFalse(mc_ok, res_ok["findings"])

    def test_yard_judges_each_key_against_a_second_real_instrument(self):
        """--yard: a likeness the other real instrument shares passes, one past it blocks its key, a recording's
        tone curve is taken out, and a fault of the candidate's own still blocks its take."""

        def take(col, row, reg, cells=None, findings=()):
            curve = 8.0 if row.startswith("B") else 0.0  # recording B's room and microphones
            bt = {p[0]: {b[0]: curve for b in audit.BANDS} for p in audit.PHASES}
            for (ph, b), v in (cells or {}).items():
                bt[ph][b] = v + curve
            return {"col": col, "row": row, "label": f"{col} {row}", "register": reg, "band_time": bt,
                    "findings": list(findings), "verdict": "BLOCK" if findings else "PASS"}

        rows = ("A soft", "B soft", "A loud", "B loud")
        model, yard = [], []
        for row in rows:
            mine = [{"code": "WRONG_DECAY", "severity": "BLOCK", "msg": "", "band": "mid", "diff_db": 15.0}]
            if row == "A loud":
                mine.append({"code": "CLIPPING", "severity": "BLOCK", "msg": "", "n_clip": 40})
            model.append(take("C3", row, "low", {("ring", "sub_body"): 14.0}, mine))
            yard.append(take("C3", row, "low", {("ring", "sub_body"): 13.0},
                             [{"code": "WRONG_DECAY", "severity": "BLOCK", "msg": "", "band": "mid", "diff_db": 14.0}]))
            model.append(take("C4", row, "mid", {("tail", "warmth"): 16.0}))
            yard.append(take("C4", row, "mid", {("tail", "warmth"): 1.0}))

        meta, found = audit.judge_by_yard(model, {"title": "yard", "takes": yard})
        self.assertEqual(meta["keys"], {"C3": "PASS", "C4": "BLOCK"}, found)
        c4 = [f for f in found if f.get("key") == "C4"]
        self.assertEqual([(f["code"], f["band"], f["phase"], f["severity"]) for f in c4], [("BAND_BALANCE", "warmth", "tail", "BLOCK")])
        self.assertEqual(meta["curves"]["B warmth"], 8.0)
        verdicts = {t["label"]: t["verdict"] for t in model}
        self.assertEqual(verdicts["C3 A loud"], "BLOCK")  # its own clipping
        self.assertEqual(verdicts["C3 A soft"], "PASS")
        self.assertEqual(verdicts["C4 B soft"], "BLOCK")
        self.assertEqual({t["verdict_per_take"] for t in model if t["col"] == "C3"}, {"BLOCK"})
        with self.assertRaises(SystemExit):
            audit.judge_by_yard(model, {"title": "yard", "takes": yard[:-1]})


if __name__ == "__main__":
    unittest.main()
