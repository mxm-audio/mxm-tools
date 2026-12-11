"""Process-level memory, BLAS-thread, and single-heavy-job guards for mxm-tools scripts.

Imported BEFORE `numpy` in analysis/plotting entrypoints (`page.py`, `sheets.py`, `audit.py`,
`vet_corpus.py`, `play_smoke.py`, `ab_strip.py`):
  1. `guard_env()` forces `NUMPY_MADVISE_HUGEPAGE=0` and caps `OPENBLAS_NUM_THREADS`,
     `OMP_NUM_THREADS`, `MKL_NUM_THREADS`, and `NUMEXPR_NUM_THREADS` to `"1"` (unless
     `MXM_ALLOW_MULTITHREAD_BLAS=1`), preventing OpenBLAS scratch-buffer spikes and THP bloat.
  2. `guard_heavy(name, max_gib=8, min_avail_gib=8)` called at CLI `main()` entry:
     - Refuses to start if Linux `MemAvailable` is below `min_avail_gib`.
     - Acquires a non-blocking `fcntl.flock` on `/tmp/mxm-heavy-job.lock` (shared with
       `guitar3d/_mem_guard.py`) so two heavy jobs can NEVER run concurrently. Direct child
       subprocesses of an already-locked parent (e.g., `audit.py --zooms` calling `sheets.py zoom`)
       inherit the parent's lock via `MXM_HEAVY_LOCK_OWNER` verified against `/proc/self/stat`.
     - Re-execs inside `systemd-run --user --scope --quiet --slice=heavy.slice -p MemoryMax=...
       -p MemorySwapMax=0` when uncapped and user D-Bus is reachable; falls back to
       `resource.setrlimit(RLIMIT_AS, ...)` otherwise.
"""

from __future__ import annotations

import os
import shutil
import sys
from pathlib import Path

_LOCK_FD = None
_LOCK_PATH = Path("/tmp/mxm-heavy-job.lock")


def guard_env() -> None:
    """Clamp BLAS thread counts and disable NumPy THP before `numpy` is imported."""
    os.environ["NUMPY_MADVISE_HUGEPAGE"] = "0"
    if os.environ.get("MXM_ALLOW_MULTITHREAD_BLAS") != "1":
        for var in ("OPENBLAS_NUM_THREADS", "OMP_NUM_THREADS", "MKL_NUM_THREADS", "NUMEXPR_NUM_THREADS"):
            val = os.environ.get(var)
            if val is None or (val.isdigit() and int(val) > 2):
                os.environ[var] = "1"


def _mem_available_gib() -> float | None:
    try:
        for line in Path("/proc/meminfo").read_text().splitlines():
            if line.startswith("MemAvailable:"):
                kb = int(line.split()[1])
                return kb / (1024.0 * 1024.0)
    except OSError:
        return None
    return None


def _cgroup_memory_max_gib() -> float | None:
    """Return the tightest cgroup v2 `memory.max` in GiB for this process, or None if uncapped/unavailable."""
    try:
        cg = Path("/proc/self/cgroup").read_text().strip()
        rel = None
        for line in cg.splitlines():
            parts = line.split(":", 2)
            if len(parts) == 3 and parts[0] == "0":
                rel = parts[2].lstrip("/")
                break
        if rel is None:
            return None
        cur = Path("/sys/fs/cgroup") / rel
        tightest: float | None = None
        while True:
            mf = cur / "memory.max"
            if mf.exists():
                txt = mf.read_text().strip()
                if txt.isdigit():
                    gib = int(txt) / (1024.0 ** 3)
                    tightest = gib if tightest is None else min(tightest, gib)
            if cur == Path("/sys/fs/cgroup") or cur.parent == cur:
                break
            cur = cur.parent
        return tightest
    except OSError:
        return None


def _has_ancestor_pid(target_pid: int) -> bool:
    """Return True if `target_pid` is this process or one of its Linux ancestors."""
    cur = os.getpid()
    seen: set[int] = set()
    while cur > 1 and cur not in seen:
        if cur == target_pid:
            return True
        seen.add(cur)
        try:
            stat = Path(f"/proc/{cur}/stat").read_text()
            rparen = stat.rfind(")")
            if rparen < 0:
                return False
            fields = stat[rparen + 2 :].split()
            cur = int(fields[1])  # ppid
        except (OSError, ValueError, IndexError):
            return False
    return False


def guard_heavy(
    name: str,
    max_gib: int = 8,
    min_avail_gib: float = 8.0,
    *,
    allow_reexec: bool = True,
) -> None:
    """Enforce single-heavy-job serialization, RAM headroom, and memory cap at `main()` entry."""
    guard_env()
    if sys.platform != "linux":
        return

    import resource

    # 1. Re-exec inside `heavy.slice` if uncapped and systemd-run is reachable (before acquiring lock).
    cap = _cgroup_memory_max_gib()
    if allow_reexec and (cap is None or cap > max_gib + 0.5) and os.environ.get("MXM_HEAVY_REEXEC") != "1":
        if shutil.which("systemd-run") and os.environ.get("MXM_ALLOW_UNSCOPED") != "1":
            env = dict(os.environ)
            env["MXM_HEAVY_REEXEC"] = "1"
            cmd = [
                "systemd-run", "--user", "--scope", "--quiet",
                "--slice=heavy.slice",
                "-p", f"MemoryMax={max_gib}G",
                "-p", "MemorySwapMax=0",
                sys.executable, *sys.argv,
            ]
            runtime_dir = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
            if Path(runtime_dir, "bus").exists():
                try:
                    os.execvpe(cmd[0], cmd, env)
                except OSError:
                    pass

    # 2. Check available RAM before doing any large allocation.
    avail = _mem_available_gib()
    if avail is not None and avail < min_avail_gib:
        raise SystemExit(
            f"ERROR [mem_guard:{name}]: only {avail:.1f} GiB RAM available (< {min_avail_gib:.0f} GiB minimum). "
            "Wait for other jobs to finish before running a heavy tool."
        )

    # 3. Acquire non-blocking single-heavy-job flock (kernel releases automatically on exit/crash).
    #    Direct child subprocesses of an already-locked parent inherit the parent's lock.
    owner_env = os.environ.get("MXM_HEAVY_LOCK_OWNER", "")
    inherited = owner_env.isdigit() and _has_ancestor_pid(int(owner_env))
    global _LOCK_FD
    if _LOCK_FD is None and not inherited and os.environ.get("MXM_SKIP_HEAVY_LOCK") != "1":
        import fcntl
        fd = os.open(str(_LOCK_PATH), os.O_CREAT | os.O_RDWR, 0o666)
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            try:
                holder = os.pread(fd, 256, 0).decode(errors="replace").strip()
            except OSError:
                holder = "unknown"
            os.close(fd)
            raise SystemExit(
                f"ERROR [mem_guard:{name}]: another heavy job is already running ({holder}). "
                "Only one heavy job may run at a time."
            )
        os.ftruncate(fd, 0)
        os.pwrite(fd, f"pid={os.getpid()} job={name}\n".encode(), 0)
        os.environ["MXM_HEAVY_LOCK_OWNER"] = str(os.getpid())
        _LOCK_FD = fd

    # 4. If still uncapped by cgroup (e.g. inside sandbox without D-Bus), apply RLIMIT_AS backstop.
    cap = _cgroup_memory_max_gib()
    if cap is None or cap > max_gib + 0.5:
        soft, hard = resource.getrlimit(resource.RLIMIT_AS)
        limit = int((max_gib + 4) * (1024 ** 3))
        if hard == resource.RLIM_INFINITY or hard > limit:
            target = limit if hard == resource.RLIM_INFINITY else min(limit, hard)
            try:
                resource.setrlimit(resource.RLIMIT_AS, (target, hard))
            except (OSError, ValueError):
                pass
