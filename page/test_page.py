"""Synthetic unit tests for tools/mxm-tools/page/page.py (pre-page gate + page generation)."""

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "audit"))
import test_audit  # noqa: E402


class PageGateTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.run_dir = self.root / "r1"
        (self.run_dir / "renders").mkdir(parents=True)
        wav = test_audit.synth_pluck(f0=220.0, dur=0.5)
        self.ref = test_audit.write_wav_f32(self.root / "take.wav", wav, 48000)
        self.cand = test_audit.write_wav_f32(self.run_dir / "renders" / "t1.wav", wav, 48000)
        self.manifest = self.root / "takes.tsv"
        self.manifest.write_text(f"t1\tA3\tmf\t{self.ref}\n", encoding="utf-8")

    def tearDown(self):
        self.tmp.cleanup()

    def _write_audit(self, verdict: str):
        (self.run_dir / "audit.json").write_text(json.dumps({
            "schema": 1,
            "title": "r1",
            "verdict": verdict,
            "counts": {"takes": 1, "block_takes": 1 if verdict == "BLOCK" else 0, "warn_takes": 0, "pass_takes": 0 if verdict == "BLOCK" else 1, "set_blocks": 1 if verdict == "BLOCK" else 0, "set_warns": 0},
            "set_findings": [{"code": "HF_BURST", "severity": "BLOCK", "msg": "Missing highs"}] if verdict == "BLOCK" else [],
            "takes": [{"col": "A3", "row": "mf", "verdict": verdict, "findings": [{"code": "HF_BURST", "severity": "BLOCK", "msg": "Missing highs"}] if verdict == "BLOCK" else []}],
        }), encoding="utf-8")

    def test_block_verdict_refuses_page_without_override(self):
        self._write_audit("BLOCK")
        r = subprocess.run(
            [sys.executable, "-E", "-P", str(HERE / "page.py"), str(self.manifest), str(self.root), "r1"],
            capture_output=True, text=True,
        )
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("PAGE GATE BLOCKED", r.stderr)
        self.assertFalse((self.root / "page" / "index.html").exists())

    def test_block_verdict_publishes_with_allow_faults_banner(self):
        self._write_audit("BLOCK")
        r = subprocess.run(
            [sys.executable, "-E", "-P", str(HERE / "page.py"), str(self.manifest), str(self.root), "r1",
             "--allow-faults", "early sanity listen"],
            capture_output=True, text=True,
        )
        self.assertEqual(r.returncode, 0, r.stderr)
        data_js = (self.root / "page" / "page-data.js").read_text(encoding="utf-8")
        self.assertIn("early sanity listen", data_js)
        self.assertIn("HF_BURST", data_js)
        self.assertTrue((self.root / "page" / "index.html").exists())

    def test_pass_verdict_publishes_cleanly(self):
        self._write_audit("PASS")
        r = subprocess.run(
            [sys.executable, "-E", "-P", str(HERE / "page.py"), str(self.manifest), str(self.root), "r1"],
            capture_output=True, text=True,
        )
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertTrue((self.root / "page" / "index.html").exists())

    def test_page_json_names_the_sounds_and_the_page(self):
        self._write_audit("PASS")
        (self.root / "page.json").write_text(json.dumps({
            "title": "Plain and scene", "lede": "Each object alone, then in a scene.",
            "names": {"take": "Plain object", "r1": "Scene"},
            "legend": [["C4", "A bar struck once."]],
        }), encoding="utf-8")
        r = subprocess.run(
            [sys.executable, "-E", "-P", str(HERE / "page.py"), str(self.manifest), str(self.root), "r1"],
            capture_output=True, text=True,
        )
        self.assertEqual(r.returncode, 0, r.stderr)
        data_js = (self.root / "page" / "page-data.js").read_text(encoding="utf-8")
        data = json.loads(data_js.split("const DATA = ", 1)[1].rstrip().rstrip(";"))
        self.assertEqual(data["names"], {"take": "Plain object", "r1": "Scene"})
        self.assertEqual(data["title"], "Plain and scene")
        self.assertEqual(data["legend"], [["C4", "A bar struck once."]])

    def test_a_sound_with_nothing_to_compare_it_to_plays_alone(self):
        self._write_audit("PASS")
        self.manifest.write_text("t1\tA3\tmf\t-\n", encoding="utf-8")
        r = subprocess.run(
            [sys.executable, "-E", "-P", str(HERE / "page.py"), str(self.manifest), str(self.root), "r1"],
            capture_output=True, text=True,
        )
        self.assertEqual(r.returncode, 0, r.stderr)
        data_js = (self.root / "page" / "page-data.js").read_text(encoding="utf-8")
        data = json.loads(data_js.split("const DATA = ", 1)[1].rstrip().rstrip(";"))
        self.assertEqual(data["takes"][0]["files"], {"r1": "audio/t1-r1.wav"})
        self.assertGreater(data["takes"][0]["duration"], 0.3)

    def test_a_pair_is_drawn_as_its_mix_at_its_own_pitch(self):
        import numpy as np
        sys.path.insert(0, str(HERE))
        import page as PG

        rate = 48000
        k = np.arange(rate)
        tone = 0.5 * np.sin(2 * np.pi * 1000.0 * k / rate)
        PG.write16(self.root / "pair.wav", np.stack([tone, tone], axis=1), rate)
        d = PG.picture_input(self.root / "pair.wav")
        self.assertEqual((d["x"].ndim, len(d["x"]), d["rate"]), (1, rate, rate))
        spectrum = np.abs(np.fft.rfft(d["x"]))
        self.assertAlmostEqual(np.argmax(spectrum) * rate / len(d["x"]), 1000.0, delta=2.0)

    def test_an_audit_judged_per_key_gates_by_the_keys_the_page_plays(self):
        block = {"code": "BAND_BALANCE", "severity": "BLOCK", "msg": "Eb4 too warm", "key": "Eb4"}
        (self.run_dir / "audit.json").write_text(json.dumps({
            "schema": 1, "title": "r1", "verdict": "BLOCK", "yard": {"enabled": True, "keys": {"A3": "PASS", "Eb4": "BLOCK"}},
            "counts": {"takes": 2, "block_takes": 1, "warn_takes": 0, "pass_takes": 1, "set_blocks": 1, "set_warns": 0},
            "set_findings": [block],
            "takes": [{"col": "A3", "row": "mf", "verdict": "PASS", "findings": []},
                      {"col": "Eb4", "row": "mf", "verdict": "BLOCK", "findings": []}],
        }), encoding="utf-8")
        run = [sys.executable, "-E", "-P", str(HERE / "page.py"), str(self.manifest), str(self.root), "r1"]
        r = subprocess.run(run, capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stderr)  # the page plays A3 alone
        self.assertNotIn("Eb4 too warm", (self.root / "page" / "page-data.js").read_text(encoding="utf-8"))
        self.manifest.write_text(f"t1\tA3\tmf\t{self.ref}\nt1\tEb4\tmf\t{self.ref}\n", encoding="utf-8")
        r = subprocess.run(run, capture_output=True, text=True)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("PAGE GATE BLOCKED", r.stderr)

    def test_cut_ignores_pre_pluck_rustle_and_aligns_on_transient(self):
        import numpy as np
        sys.path.insert(0, str(HERE))
        import page as PG
        fs = 48000
        sig = test_audit.synth_pluck(f0=330.0, dur=0.5, fs=fs)
        # 250 ms pre-roll containing a 2%-of-peak finger rustle 200 ms before the real hit
        pre = np.zeros(int(0.25 * fs))
        rustle_t = np.arange(int(0.005 * fs)) / fs
        pre[int(0.05 * fs):int(0.055 * fs)] = 0.025 * float(np.max(np.abs(sig))) * np.sin(2 * np.pi * 800 * rustle_t)
        with_rustle = np.concatenate([pre, sig])
        cropped = PG.cut(with_rustle, fs)
        # Cropped audio must start ~10 ms (LEAD_S) before the real hit, NOT 200 ms early at the rustle
        a_cropped, _ = PG.find_anchor(cropped, fs)
        self.assertLess(abs(a_cropped / fs - PG.LEAD_S), 0.006, f"anchor at {a_cropped/fs*1000:.1f} ms")

    def test_a_pair_of_microphones_is_played_as_a_pair(self):
        import numpy as np
        sys.path.insert(0, str(HERE))
        import page as PG
        fs = 48000
        left = test_audit.synth_pluck(f0=220.0, dur=0.5, fs=fs) * 0.5
        # The right microphone hears the same note upside down: mixed, the two would cancel
        pair = np.stack([left, -0.5 * left], axis=1)
        self._write_audit("PASS")
        PG.write16(self.root / "take.wav", pair, fs)
        PG.write16(self.run_dir / "renders" / "t1.wav", 0.5 * pair, fs)
        r = subprocess.run(
            [sys.executable, "-E", "-P", str(HERE / "page.py"), str(self.manifest), str(self.root), "r1"],
            capture_output=True, text=True,
        )
        self.assertEqual(r.returncode, 0, r.stderr)
        take, _ = PG.read_wav(self.root / "page" / "audio" / "t1-take.wav", mix=False)
        model, _ = PG.read_wav(self.root / "page" / "audio" / "t1-r1.wav", mix=False)
        self.assertEqual(take.shape[1], 2)
        self.assertEqual(take.shape, model.shape)
        # The sides keep their balance, and the model comes to its take's loudness
        self.assertAlmostEqual(float(np.abs(take[:, 1]).max() / np.abs(take[:, 0]).max()), 0.5, places=3)
        self.assertLess(float(np.abs(take - model).max()), 1e-3)

    def test_a_take_of_several_notes_is_matched_over_all_of_it(self):
        import numpy as np
        sys.path.insert(0, str(HERE))
        import page as PG
        fs = 48000
        note = test_audit.synth_pluck(f0=220.0, dur=1.5, fs=fs) * 0.2
        # The same two notes' loudness, the other way round: alike as a whole, 12 dB apart in the first second
        take, model = np.concatenate([note, 4 * note]), np.concatenate([4 * note, note])
        first = PG.loudness(model, fs) - PG.loudness(take, fs)
        whole = PG.loudness(model, fs, True) - PG.loudness(take, fs, True)
        self.assertAlmostEqual(first, 12.0, delta=0.5)
        self.assertAlmostEqual(whole, 0.0, delta=0.5)
        self.assertTrue(PG.parse_args(["m.tsv", ".", "r1", "--whole"])[-1])


if __name__ == "__main__":
    unittest.main()
