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


if __name__ == "__main__":
    unittest.main()
