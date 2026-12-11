"""Unit tests for tools/mxm-tools/mem_guard.py."""

from __future__ import annotations

import os
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))
import mem_guard  # noqa: E402


class TestMemGuard(unittest.TestCase):
    def test_guard_env_clamps_blas_and_thp(self):
        old = {k: os.environ.get(k) for k in ("NUMPY_MADVISE_HUGEPAGE", "OPENBLAS_NUM_THREADS", "OMP_NUM_THREADS", "MXM_ALLOW_MULTITHREAD_BLAS")}
        try:
            os.environ.pop("MXM_ALLOW_MULTITHREAD_BLAS", None)
            os.environ["NUMPY_MADVISE_HUGEPAGE"] = "1"
            os.environ["OPENBLAS_NUM_THREADS"] = "16"
            os.environ["OMP_NUM_THREADS"] = "8"
            mem_guard.guard_env()
            self.assertEqual(os.environ["NUMPY_MADVISE_HUGEPAGE"], "0")
            self.assertEqual(os.environ["OPENBLAS_NUM_THREADS"], "1")
            self.assertEqual(os.environ["OMP_NUM_THREADS"], "1")
        finally:
            for k, v in old.items():
                if v is None:
                    os.environ.pop(k, None)
                else:
                    os.environ[k] = v

    @unittest.skipUnless(sys.platform == "linux", "flock serialization is Linux-only")
    def test_sibling_heavy_jobs_are_blocked_and_children_inherit(self):
        with tempfile.TemporaryDirectory() as td:
            lock_path = Path(td) / "test.lock"
            ready_path = Path(td) / "ready"
            holder_code = f"""
import sys, time
from pathlib import Path
sys.path.insert(0, {str(HERE)!r})
import mem_guard
mem_guard._LOCK_PATH = Path({str(lock_path)!r})
mem_guard.guard_heavy("holder", max_gib=8, min_avail_gib=0.0, allow_reexec=False)
Path({str(ready_path)!r}).write_text("ready")
time.sleep(3.0)
"""
            sibling_code = f"""
import sys
from pathlib import Path
sys.path.insert(0, {str(HERE)!r})
import mem_guard
mem_guard._LOCK_PATH = Path({str(lock_path)!r})
mem_guard.guard_heavy("sibling", max_gib=8, min_avail_gib=0.0, allow_reexec=False)
"""
            child_parent_code = f"""
import subprocess, sys
from pathlib import Path
sys.path.insert(0, {str(HERE)!r})
import mem_guard
mem_guard._LOCK_PATH = Path({str(lock_path)!r})
mem_guard.guard_heavy("parent", max_gib=8, min_avail_gib=0.0, allow_reexec=False)
r = subprocess.run([sys.executable, "-c", {sibling_code!r}], capture_output=True, text=True)
sys.exit(r.returncode)
"""
            env = {k: v for k, v in os.environ.items() if k not in ("MXM_HEAVY_LOCK_OWNER", "MXM_SKIP_HEAVY_LOCK")}
            p1 = subprocess.Popen([sys.executable, "-c", holder_code], env=env)
            try:
                for _ in range(50):
                    if ready_path.exists():
                        break
                    time.sleep(0.05)
                self.assertTrue(ready_path.exists(), "holder did not acquire lock")
                p2 = subprocess.run([sys.executable, "-c", sibling_code], env=env, capture_output=True, text=True)
                self.assertNotEqual(p2.returncode, 0, "sibling must be refused while holder holds lock")
                self.assertIn("another heavy job is already running", p2.stderr)
            finally:
                p1.terminate()
                p1.wait(timeout=5)

            # Once released, a parent + direct child subprocess succeeds cleanly.
            p3 = subprocess.run([sys.executable, "-c", child_parent_code], env=env, capture_output=True, text=True)
            self.assertEqual(p3.returncode, 0, f"child should inherit parent's lock: {p3.stderr}")


if __name__ == "__main__":
    unittest.main()
