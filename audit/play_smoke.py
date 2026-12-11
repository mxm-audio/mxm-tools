#!/usr/bin/env python3
"""Tier-2 Real-Play Smoke Audit for rendered plugin presets.

Catches bugs that single-note offline comparisons miss (lessons from double bass, piano, and
physical strings): clipping, runaway/stuck tails, unintended active low-pass filters on Init,
flat velocity response (volume-only scaling), and sudden register jumps.

Expects a folder (or manifest) containing 4 short renders from the actual plugin preset:
  - scale.wav    : 4 notes low -> high (e.g. E2, D3, B3, E4 at vel 90, 1.0 s apart)
  - vel_ramp.wav : 3 hits on one mid note at vel 30, 80, 127 (1.0 s apart)
  - chord.wav    : 4-note chord held 1.0 s, then released, 1.5 s tail
  - release.wav  : 1 note held 0.4 s, key-up, 1.2 s tail (checks damper & clean silence)
  - steps.wav    : optional, a chromatic run, one key a semitone above the last every 0.6 s across
                   the instrument's low strings (each open string and its first fret): neighbouring
                   keys must not step in level (an open string 14 dB under its first fret, the
                   strings' realtime pickups, the owner 2026-12-06: "all notes below F2 are wrong")

Or pass `--wav <single.wav>` for a quick single-clip hygiene + brightness + tail check.

Usage:
  python3 -E -P play_smoke.py <dir_or_wav> [--out audit_smoke.json] [--no-fail]
"""

from __future__ import annotations

import argparse
import json
import math
import sys
from pathlib import Path

_MXM_TOOLS = Path(__file__).resolve().parent.parent
if str(_MXM_TOOLS) not in sys.path:
    sys.path.insert(0, str(_MXM_TOOLS))
from mem_guard import guard_env  # noqa: E402

guard_env()

import numpy as np  # noqa: E402

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from audit import bandpass_fft, db, db_pow, read_wav, short_rms, strip_sub_audio  # noqa: E402


def segment_hits(x: np.ndarray, fs: int, min_gap_s: float = 0.35, win_s: float = 0.010,
                 look_s: float = 0.040) -> list[int]:
    """Detect distinct note onsets in a smoke sequence (separated by at least min_gap_s)."""
    win = max(1, int(win_s * fs))
    hop = max(1, int(0.002 * fs))
    # Silence laid before the sequence, so a note starting at its first sample is found (a render
    # starts on its first note; without it the first look_s could never be compared, 2026-12-07).
    lead = int(look_s * fs) + win
    env = short_rms(np.concatenate([np.zeros(lead), x]), win, hop)
    pk = float(env.max()) if len(env) else 0.0
    if pk <= 1e-6:
        return []
    # Rising edge where the window's RMS jumps 2.5x over the previous look_s's minimum and
    # exceeds 3% of peak
    gap = int(min_gap_s / (hop / fs))
    look = max(1, int(look_s / (hop / fs)))
    hits: list[int] = []
    i = look
    while i < len(env):
        if env[i] >= 0.03 * pk and env[i] >= 2.5 * float(np.min(env[i - look:i]) + 1e-9):
            hits.append(max(0, i * hop - lead))
            i += gap
        else:
            i += 1
    return hits


def check_hygiene(name: str, x: np.ndarray, fs: int) -> list[dict]:
    findings = []
    if not np.all(np.isfinite(x)):
        return [{"code": "NON_FINITE", "severity": "BLOCK", "msg": f"{name}: NaN or Inf samples"}]
    pk = float(np.max(np.abs(x))) if len(x) else 0.0
    if pk < 1e-5:
        return [{"code": "SILENCE", "severity": "BLOCK", "msg": f"{name}: silent output (peak {db(pk):.1f} dBFS)"}]
    dc = abs(float(np.mean(x)))
    if dc > 0.02 * pk and dc > 0.005:
        findings.append({"code": "DC_OFFSET", "severity": "WARN", "msg": f"{name}: DC offset {dc:.4f}"})
    n_clip = int(np.sum(np.abs(x) >= 0.995))
    if n_clip >= 4:
        findings.append({"code": "CLIPPING", "severity": "BLOCK",
                         "msg": f"{name}: clips ({n_clip} samples >= -0.04 dBFS, peak {db(pk):+.2f} dBFS)"})
    elif pk > 0.95:
        findings.append({"code": "LOW_HEADROOM", "severity": "WARN",
                         "msg": f"{name}: peak {db(pk):+.2f} dBFS leaves <0.5 dB headroom"})
    # Tail runaway / stuck noise floor (last 0.15 s vs peak)
    if len(x) > int(0.5 * fs):
        tail_rms = float(np.sqrt(np.mean(x[-int(0.15 * fs):] ** 2)))
        tail_rel = float(db(tail_rms) - db(pk))
        if tail_rel > -25.0:
            findings.append({"code": "RUNAWAY_OR_STUCK_TAIL", "severity": "BLOCK",
                             "msg": f"{name}: tail stays at {tail_rel:.1f} dB re peak (stuck resonance or runaway)"})
    return findings


def brightness_db(seg: np.ndarray, fs: int) -> float | None:
    if len(seg) < int(0.05 * fs):
        return None
    # Tapered to zero at its cut (its last 40 %) and over its first 2 ms: a note cut while it
    # sounds is a step, whose leakage stood 10 dB over a flageolet's real 1.6-10 kHz (the
    # strings' harmonics, 2026-12-07). Not a Hann window: that would weigh the attack out.
    n = len(seg)
    taper = np.ones(n)
    k_in, k_out = max(1, int(0.002 * fs)), max(1, int(0.4 * n))
    taper[:k_in] = 0.5 - 0.5 * np.cos(np.pi * np.arange(k_in) / k_in)
    taper[n - k_out:] = 0.5 + 0.5 * np.cos(np.pi * np.arange(1, k_out + 1) / k_out)
    seg = seg * taper
    lo = bandpass_fft(seg, fs, 60.0, 600.0)
    hi = bandpass_fft(seg, fs, 1600.0, 10000.0)
    p_lo, p_hi = float(np.mean(lo ** 2)), float(np.mean(hi ** 2))
    if p_lo <= 1e-20 or p_hi <= 1e-20:
        return None
    return float(db_pow(p_hi) - db_pow(p_lo))


# A semitone between neighbouring keys moves a real instrument's level a few dB at most (a body
# mode under one of them); a step past these is a fault, as an open string's 14 dB under its first
# fret was (the strings' realtime pickups, 2026-12-06).
STEP_WARN_DB = 6.0
STEP_BLOCK_DB = 9.0
# A run's onsets are found on a window longer than its lowest key's period: a picked low string at
# a pickup is a spike a period (D2's 13.6 ms), and a 10 ms window between two spikes dips 15 dB,
# its next window counted a new key (2026-12-07). 40 ms holds E1's period with room.
STEP_WIN_S = 0.040


def check_steps(x: np.ndarray, fs: int) -> list[dict]:
    """steps.wav: the level of each key's first 150 ms against its neighbour's."""
    hits = segment_hits(x, fs, min_gap_s=0.4, win_s=STEP_WIN_S, look_s=2 * STEP_WIN_S)
    if len(hits) < 2:
        return []
    n = int(0.15 * fs)
    lvls = [float(db(np.sqrt(np.mean(x[h:h + n] ** 2)))) for h in hits]
    steps = [(abs(b - a), i, a, b) for i, (a, b) in enumerate(zip(lvls, lvls[1:]))]
    worst, i, a, b = max(steps)
    if worst <= STEP_WARN_DB:
        return []
    return [{
        "code": "KEY_LEVEL_STEP",
        "severity": "BLOCK" if worst > STEP_BLOCK_DB else "WARN",
        "msg": f"steps.wav: key {i + 1} to {i + 2} of the run steps {b - a:+.1f} dB ({a:.1f} to {b:.1f} dBFS); "
               f"{sum(1 for s in steps if s[0] > STEP_WARN_DB)} of {len(steps)} neighbours over {STEP_WARN_DB:.0f} dB",
    }]


# release.wav's key goes up 0.4 s after its note starts. Whatever the instrument's release, the
# sound after a key-up is never louder than the note held before it: a string ringing along
# through the body that a held note filled sounded 8-15 dB over it once the note was damped
# (the strings' nylon guitar at Open strings 100 %, 2026-12-07).
KEY_UP_S = 0.4
SWELL_WARN_DB = 3.0
SWELL_BLOCK_DB = 6.0


def check_key_up(x: np.ndarray, fs: int, onset: int) -> list[dict]:
    """release.wav: the loudest 40 ms in the 0.4 s after the key-up against the held note's last 100 ms."""
    up = onset + int(KEY_UP_S * fs)
    held = x[up - int(0.1 * fs):up]
    after = x[up + int(0.02 * fs):up + int(0.4 * fs)]
    w = int(0.040 * fs)
    if len(held) < w or len(after) < w:
        return []
    before = float(db(np.sqrt(np.mean(held ** 2))))
    loudest = float(db(float(short_rms(after, w, max(1, w // 4)).max())))
    rise = loudest - before
    if rise <= SWELL_WARN_DB:
        return []
    return [{
        "code": "KEY_UP_SWELL",
        "severity": "BLOCK" if rise > SWELL_BLOCK_DB else "WARN",
        "msg": f"release.wav: {rise:+.1f} dB louder after the key-up than the held note ({before:.1f} to "
               f"{loudest:.1f} dBFS): something the note filled rings on undamped",
    }]


def audit_smoke(target: Path) -> dict:
    findings: list[dict] = []
    checked: list[str] = []

    if target.is_file():
        x, fs = read_wav(target)
        checked.append(target.name)
        findings += check_hygiene(target.name, x, fs)
    else:
        for fname in ("scale.wav", "vel_ramp.wav", "chord.wav", "release.wav", "steps.wav"):
            p = target / fname
            if not p.exists():
                continue
            checked.append(fname)
            x, fs = read_wav(p)
            findings += check_hygiene(fname, x, fs)
            xc = strip_sub_audio(x, fs)

            if fname == "vel_ramp.wav":
                hits = segment_hits(xc, fs)
                if len(hits) >= 2:
                    n25 = int(0.25 * fs)
                    # The loudest hit is the one 2.0 s after the first (the file's layout): a
                    # key-up that swells is found as a hit too, and was taken for it (2026-12-07).
                    loud = min(hits[1:], key=lambda h: abs(h - hits[0] - 2 * fs))
                    if abs(loud - hits[0] - 2 * fs) > int(0.2 * fs):
                        loud = hits[-1]
                    b_soft = brightness_db(xc[hits[0]:hits[0] + n25], fs)
                    b_loud = brightness_db(xc[loud:loud + n25], fs)
                    if b_soft is not None and b_loud is not None:
                        delta = b_loud - b_soft
                        if delta < 2.0:
                            findings.append({
                                "code": "FLAT_VELOCITY_TIMBRE",
                                "severity": "BLOCK" if delta < 0.8 else "WARN",
                                "msg": f"vel_ramp.wav: loud vs soft brightness shifts only {delta:+.1f} dB (volume-only velocity?)",
                            })
                        if b_loud < -35.0:
                            findings.append({
                                "code": "DARK_DEFAULT_FILTER",
                                "severity": "WARN",
                                "msg": f"vel_ramp.wav: loudest hit is very dark ({b_loud:.1f} dB 1.6-10k re lows — filter left on?)",
                            })

            elif fname == "scale.wav":
                hits = segment_hits(xc, fs)
                if len(hits) >= 3:
                    n30 = int(0.30 * fs)
                    lvls = [float(db(np.sqrt(np.mean(xc[h:h + n30] ** 2)))) for h in hits]
                    span = max(lvls) - min(lvls)
                    if span > 14.0:
                        findings.append({
                            "code": "REGISTER_LEVEL_JUMP",
                            "severity": "BLOCK" if span > 20.0 else "WARN",
                            "msg": f"scale.wav: {span:.1f} dB level spread across notes ({min(lvls):.1f} to {max(lvls):.1f} dBFS)",
                        })

            elif fname == "steps.wav":
                findings += check_steps(xc, fs)

            elif fname == "release.wav":
                hits = segment_hits(xc, fs)
                if hits:
                    h0 = hits[0]
                    findings += check_key_up(xc, fs, h0)
                    # Check that sound decays meaningfully by the end of the release tail
                    if len(xc) - h0 > int(1.0 * fs):
                        early = float(db(np.sqrt(np.mean(xc[h0:h0 + int(0.2 * fs)] ** 2))))
                        late = float(db(np.sqrt(np.mean(xc[-int(0.2 * fs):] ** 2))))
                        if early - late < 18.0:
                            findings.append({
                                "code": "WEAK_RELEASE_DAMPER",
                                "severity": "WARN",
                                "msg": f"release.wav: drops only {early - late:.1f} dB from attack to tail end (missing damper?)",
                            })

    verdict = "BLOCK" if any(f["severity"] == "BLOCK" for f in findings) else ("WARN" if findings else "PASS")
    return {"verdict": verdict, "checked": checked, "findings": findings}


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Tier-2 real-play smoke audit")
    ap.add_argument("target", type=Path, help="Folder of smoke WAVs (scale, vel_ramp, chord, release) or single WAV")
    ap.add_argument("--out", type=Path, help="Optional JSON output path")
    ap.add_argument("--no-fail", action="store_true")
    args = ap.parse_args(argv)
    res = audit_smoke(args.target)
    if args.out:
        args.out.write_text(json.dumps(res, indent=2), encoding="utf-8")
    print(f"SMOKE {args.target.name}: {res['verdict']} (checked: {', '.join(res['checked']) or 'none'})")
    for f in res["findings"]:
        print(f"  [{f['severity']}] {f['code']}: {f['msg']}")
    return 2 if (res["verdict"] == "BLOCK" and not args.no_fail) else 0


if __name__ == "__main__":
    sys.exit(main())
