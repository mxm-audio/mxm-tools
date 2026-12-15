#!/usr/bin/env python3
"""Shared MXM audio audit & hard pre-page gate.

Replaces scattered one-off probes across TWF drums, TWF synth, realtime physical models, and
offline simulations with one fast (~0.2-0.5 s/take), cross-platform Python + NumPy analyser.

Universal detectors (distilled from recurring faults across Oct-Dec 2026):
  1. HYGIENE & ALIGNMENT : sample-rate independent WAV loading, <20 Hz strip, clipping/DC/end-click,
                           transient-anchored onset + separate PRE_ONSET_LEAK check.
  2. ATTACK_PUNCH/HF_BURST: 0-60 ms >2 kHz & >5 kHz burst (re ring & re low peak), <2 kHz punch,
                           and HF-vs-LF arrival synchrony (LATE_HF_ATTACK).
  3. BAND_TIME_MAP       : 6 auditory bands x 5 time phases, take-hiss masked, pooled globally and
                           per register (catches body/cabinet imbalance & missing highs).
  4. BUZZ_TEXTURE        : on-partial vs off-harmonic split in 1-5 & 5-12 kHz (catches fret rattle,
                           buzz, white-noise wash, sterile attack), nasality (h3-8 vs h1-2,
                           NASAL_SITAR), and both-ways extra/missing lines (attack & ring).
  5. ENVELOPE_SHAPE      : swell ("chiuv" / whirling) detector, early drop (15-200 ms), ring decay.
  6. VELOCITY_CONTRAST   : cross-layer delta (loud - soft) vs takes (NO_VELOCITY_CONTRAST) and
                           mid-layer buzz leakage (LAYER_LEAKAGE).
  7. REGISTER_BREAKDOWN  : per-register (low/mid/high) systematic bias rollup + pitch on partials 2-6.
  8. OWNER_NOTES & BASE  : permanent regression checks from owner_notes.tsv and --base diffs.

Usage:
  python3 -E -P audit.py <sheets.tsv> <out_dir> [options]
  python3 -E -P audit.py --takes <takes.tsv> <root> <run> [options]
  python3 -E -P audit.py --selftest

Options:
  --base <dir_or_audit.json>  Compare against a previous run's audit.json
  --notes <owner_notes.tsv>   Evaluate permanent owner-note regression checks
  --law                       Compare against local neighbour-take law (median & IQR within ±N semitones,
                              cut takes excluded) instead of a single noisy/outlier take
  --law-semitones <F>         Half-width in semitones for --law grouping (default 3.5)
  --law-corpus <path_or_glob> Optional extra reference WAVs/manifest for --law (cached in --law-cache)
  --law-cache <json_path>     Cache path for --law-corpus features
  --yard <dir_or_audit.json>  The same sheets audited with a second real instrument as the candidate: judge
                              per key against it (judge_by_yard; the owner, 2026-12-15)
  --zooms [N]                 Auto-zoom top N faults via sheets.py (default 3 when passed)
  --title <text>              Title for audit.md
  --no-fail                   Always exit 0 even when BLOCK faults exist (default exits 2 on BLOCK)
"""

from __future__ import annotations

import argparse
import csv
import glob
import json
import math
import os
import re
import subprocess
import sys
from pathlib import Path

_MXM_TOOLS = Path(__file__).resolve().parent.parent
if str(_MXM_TOOLS) not in sys.path:
    sys.path.insert(0, str(_MXM_TOOLS))
from mem_guard import guard_env, guard_heavy  # noqa: E402

guard_env()

import numpy as np  # noqa: E402

# -------------------------------------------------------------------------------------------------
# Constants (every threshold is named here and verified by test_audit.py + historical backtest)
# -------------------------------------------------------------------------------------------------

SUB_AUDIO_HZ = (10.0, 20.0)

# 6 auditory bands (Hz) covering body/cabinet, warmth/box, nasal mids, buzz/presence, click, air.
BANDS = [
    ("sub_body",   "Sub/Body (40-220 Hz)",       40.0,   220.0),
    ("warmth",     "Warmth (220-600 Hz)",       220.0,   600.0),
    ("nasal_mid",  "Nasal/Mid (600-1600 Hz)",   600.0,  1600.0),
    ("presence",   "Presence (1.6-4.5 kHz)",   1600.0,  4500.0),
    ("brilliance", "Brilliance (4.5-12 kHz)",  4500.0, 12000.0),
    ("air",        "Air (12-20 kHz)",         12000.0, 20000.0),
]

# 5 time phases (seconds from transient anchor).
PHASES = [
    ("impact", "0-15 ms",    0.000, 0.015),
    ("attack", "15-60 ms",   0.015, 0.060),
    ("early",  "60-250 ms",  0.060, 0.250),
    ("ring",   "0.25-1.5 s", 0.250, 1.500),
    ("tail",   "1.5-3.0 s",  1.500, 3.000),
]

# Audibility & gate thresholds (dB / ms / cents / ratio).
FLOOR_REL_DB = -45.0          # Ignore bands >45 dB below the take's peak in that phase
HISS_MARGIN_DB = 6.0          # Reference band within 6 dB of its end-floor counts as hiss
LAW_MIN_HIQR_DB = 2.0         # Floor on neighbour-law spread so tight/floor-clamped pools stay fair
BAND_WARN_DB = 6.0
BAND_BLOCK_DB = 11.0
REG_BAND_WARN_DB = 5.0        # Systematic register-wide bias is noticeable sooner than one note
REG_BAND_BLOCK_DB = 9.0
REG_SUBF0_BLOCK_DB = 5.0      # Excess energy in a band below 0.72*f0 (cabinet boom under high notes)
BRIGHT_REG_WARN_DB = 4.5      # Systematic register brightness tilt (1.6-12 kHz re 40-600 Hz, 20-250 ms)
BRIGHT_REG_BLOCK_DB = 6.0
BRIGHT_TAKE_WARN_DB = 9.0     # Single-take brightness tilt vs neighbour law
BRIGHT_TAKE_BLOCK_DB = 15.0

ATTACK_BURST_WARN_DB = 8.0    # 2-5 or 5-12 kHz attack burst deficit/excess
ATTACK_BURST_BLOCK_DB = 14.0
PUNCH_WARN_DB = 5.0           # <2 kHz peak-to-ring ratio ("weak attack / lacks punch")
PUNCH_BLOCK_DB = 9.0
LATE_HF_WARN_MS = 5.0         # HF attack arriving later than LF relative to take
LATE_HF_BLOCK_MS = 10.0
PRE_ONSET_WARN_DB = 10.0      # Pre-onset leak relative to take (above -45 dB re peak)
PRE_ONSET_BLOCK_DB = 18.0

BUZZ_WARN_DB = 8.0            # Off-harmonic HF excess over take (above -42 dB re peak)
BUZZ_BLOCK_DB = 13.0
BUZZ_FLOOR_DB = -42.0
STERILE_WARN_DB = -12.0       # Off-harmonic attack noise missing when take has >-38 dB
STERILE_REF_MIN_DB = -38.0
NASAL_WARN_DB = 6.0           # (h3..h8 / h1..h2) excess over take ("sitar / nasal")
NASAL_BLOCK_DB = 10.0

EXTRA_LINE_OVER_DB = 14.0     # Peak over local spectral median to count as a tonal line
EXTRA_LINE_DIFF_WARN_DB = 12.0
EXTRA_LINE_DIFF_BLOCK_DB = 18.0
EXTRA_LINE_AUDIBLE_DB = 35.0  # Within 35 dB of loudest A-weighted line

SWELL_WARN_DB = 4.0           # Envelope rising after attack where take falls ("chiuv"/whirling)
SWELL_BLOCK_DB = 7.0
EARLY_DROP_WARN_DB = 6.0      # 15 ms -> 200 ms drop error (missing punch fall or slow HF fade)
EARLY_DROP_BLOCK_DB = 11.0
RING_DECAY_WARN_DB = 6.0      # Level drift at 1.2 s / decay mismatch
RING_DECAY_BLOCK_DB = 11.0

VEL_MIN_REF_DB = 4.0          # Only judge velocity contrast when takes actually shift >=4 dB
VEL_WARN_MISS_DB = 5.0        # Missing >=5 dB of the takes' pp->ff brightening
VEL_BLOCK_MISS_DB = 8.0       # Or delivering <35% when takes shift >=6 dB
LAYER_LEAK_WARN_DB = 8.0      # Buzz/HF excess already showing up at mf when takes save it for ff
LAYER_LEAK_BLOCK_DB = 13.0

PITCH_WARN_CENTS = 8.0
PITCH_BLOCK_CENTS = 15.0

DYNAMICS_ORDER = [
    "ppp", "pp", "p", "soft", "mp", "med", "medium", "mf", "f", "loud", "ff", "fff",
]

# -------------------------------------------------------------------------------------------------
# WAV I/O & signal utilities (sample-rate independent)
# -------------------------------------------------------------------------------------------------

def read_wav(path: str | Path, mix: bool = True) -> tuple[np.ndarray, int]:
    """Read PCM (16/24/32-bit), float (32/64-bit), or WAVE_FORMAT_EXTENSIBLE WAV -> (mono f64, fs).

    `mix=False` keeps the channels apart: (frames, channels)."""
    data = Path(path).read_bytes()
    if len(data) < 12 or data[:4] != b"RIFF" or data[8:12] != b"WAVE":
        raise ValueError(f"{path}: not a WAV file")
    i, fmt, raw = 12, None, None
    while i + 8 <= len(data):
        cid = data[i:i + 4]
        size = int.from_bytes(data[i + 4:i + 8], "little")
        body = data[i + 8:i + 8 + size]
        if cid == b"fmt ":
            fmt = body
        elif cid == b"data":
            raw = body
        i += 8 + size + (size & 1)
    if fmt is None or raw is None:
        raise ValueError(f"{path}: missing fmt or data chunk")
    tag = int.from_bytes(fmt[0:2], "little")
    channels = int.from_bytes(fmt[2:4], "little")
    rate = int.from_bytes(fmt[4:8], "little")
    bits = int.from_bytes(fmt[14:16], "little")
    if tag == 0xFFFE and len(fmt) >= 26:
        tag = int.from_bytes(fmt[24:26], "little")
    width = bits // 8
    if channels <= 0 or width <= 0:
        raise ValueError(f"{path}: invalid channels={channels} bits={bits}")
    usable = (len(raw) // (width * channels)) * (width * channels)
    raw = raw[:usable]
    if tag == 3:
        x = np.frombuffer(raw, dtype="<f4" if width == 4 else "<f8").astype(np.float64)
    elif tag == 1 and width == 2:
        x = np.frombuffer(raw, dtype="<i2").astype(np.float64) / 32768.0
    elif tag == 1 and width == 3:
        b = np.frombuffer(raw, dtype=np.uint8).reshape(-1, 3).astype(np.int32)
        v = b[:, 0] | (b[:, 1] << 8) | (b[:, 2] << 16)
        x = np.where(v >= (1 << 23), v - (1 << 24), v).astype(np.float64) / float(1 << 23)
    elif tag == 1 and width == 4:
        x = np.frombuffer(raw, dtype="<i4").astype(np.float64) / 2147483648.0
    else:
        raise ValueError(f"{path}: unsupported WAV tag={tag} bits={bits}")
    if not mix:
        x = x.reshape(-1, channels)
    elif channels > 1:
        x = x.reshape(-1, channels).mean(axis=1)
    return x, rate


def db(v: float | np.ndarray) -> float | np.ndarray:
    return 20.0 * np.log10(np.maximum(v, 1e-15))


def db_pow(p: float | np.ndarray) -> float | np.ndarray:
    return 10.0 * np.log10(np.maximum(p, 1e-30))


def a_weight_db(f: np.ndarray) -> np.ndarray:
    f2 = np.maximum(np.asarray(f, dtype=np.float64), 1.0) ** 2
    ra = (12194.0 ** 2 * f2 ** 2) / (
        (f2 + 20.6 ** 2) * np.sqrt((f2 + 107.7 ** 2) * (f2 + 737.9 ** 2)) * (f2 + 12194.0 ** 2)
    )
    return 20.0 * np.log10(np.maximum(ra, 1e-30)) + 2.0


def strip_sub_audio(x: np.ndarray, fs: int) -> np.ndarray:
    """Zero-phase raised-cosine high-pass over SUB_AUDIO_HZ (10-20 Hz)."""
    n = len(x)
    if n < 16:
        return x.copy()
    nfft = 1 << int(math.ceil(math.log2(n)))
    spec = np.fft.rfft(x, nfft)
    f = np.fft.rfftfreq(nfft, 1.0 / fs)
    lo, hi = SUB_AUDIO_HZ
    w = 0.5 - 0.5 * np.cos(np.pi * np.clip((f - lo) / (hi - lo), 0.0, 1.0))
    return np.fft.irfft(spec * w, nfft)[:n]


def a_weighted(x: np.ndarray, fs: int) -> np.ndarray:
    n = len(x)
    if n < 16:
        return x.copy()
    nfft = 1 << int(math.ceil(math.log2(n)))
    spec = np.fft.rfft(x, nfft)
    f = np.fft.rfftfreq(nfft, 1.0 / fs)
    gain = 10.0 ** (a_weight_db(f) / 20.0)
    gain[0] = 0.0
    return np.fft.irfft(spec * gain, nfft)[:n]


def bandpass_fft(x: np.ndarray, fs: int, lo: float, hi: float) -> np.ndarray:
    """Smooth zero-phase FFT bandpass (cosine skirts of 10% of each edge)."""
    n = len(x)
    if n < 16 or lo >= 0.49 * fs:
        return np.zeros(n, dtype=np.float64)
    hi = min(hi, 0.49 * fs)
    if hi <= lo:
        return np.zeros(n, dtype=np.float64)
    nfft = 1 << int(math.ceil(math.log2(n)))
    spec = np.fft.rfft(x, nfft)
    f = np.fft.rfftfreq(nfft, 1.0 / fs)
    elo = max(5.0, 0.12 * lo)
    ehi = max(20.0, 0.10 * hi)
    w_lo = 0.5 - 0.5 * np.cos(np.pi * np.clip((f - (lo - elo)) / (2.0 * elo), 0.0, 1.0))
    w_hi = 0.5 + 0.5 * np.cos(np.pi * np.clip((f - (hi - ehi)) / (2.0 * ehi), 0.0, 1.0))
    return np.fft.irfft(spec * (w_lo * w_hi), nfft)[:n]


def short_rms(x: np.ndarray, win: int, hop: int) -> np.ndarray:
    """Fast boxcar RMS envelope via cumulative sum."""
    if len(x) < win:
        return np.array([float(np.sqrt(np.mean(x ** 2))) if len(x) else 0.0])
    cs = np.concatenate(([0.0], np.cumsum(x * x)))
    idx = np.arange(0, len(x) - win + 1, hop)
    return np.sqrt(np.maximum((cs[idx + win] - cs[idx]) / win, 0.0))


def _analytic_env(seg: np.ndarray) -> np.ndarray:
    """Hilbert analytic envelope |x + j*H{x}| via FFT (zero-crossing immune for low f0)."""
    n = len(seg)
    if n < 16:
        return np.abs(seg)
    nfft = 1 << int(math.ceil(math.log2(n)))
    spec = np.fft.fft(seg, nfft)
    h = np.zeros(nfft, dtype=np.float64)
    h[0] = 1.0
    if nfft % 2 == 0:
        h[nfft // 2] = 1.0
        h[1:nfft // 2] = 2.0
    else:
        h[1:(nfft + 1) // 2] = 2.0
    return np.abs(np.fft.ifft(spec * h))[:n]


def find_anchor(x: np.ndarray, fs: int) -> tuple[int, int]:
    """Find (transient_anchor_sample, first_1pct_sample).

    The 1%-of-peak onset is easily tripped 10-25 ms early by a pre-release nail press or fret tick.
    The transient anchor finds the main attack rise: peak of the 2 ms RMS of the Hilbert analytic
    envelope (so low-f0 bass zero-crossings never dip below threshold and trap the walk-back late)
    within 0.25 s after the signal first reaches 15% of peak, then walks backward to the last
    crossing below 10% (-20 dB) of that attack peak.
    """
    a = np.abs(x)
    peak = float(a.max()) if len(a) else 0.0
    if peak <= 0.0:
        return 0, 0
    first_1pct = int(np.argmax(a >= 0.01 * peak))
    first_15pct = int(np.argmax(a >= 0.15 * peak))
    win = max(1, int(0.002 * fs))
    hop = max(1, int(0.00025 * fs))
    # Search around the main rise (up to 0.25 s after first 15% crossing)
    s0 = max(0, first_15pct - int(0.05 * fs))
    s1 = min(len(x), first_15pct + int(0.25 * fs))
    env = short_rms(_analytic_env(x[s0:s1]), win, hop)
    if len(env) == 0 or env.max() <= 0.0:
        return first_1pct, first_1pct
    # Gate out Hilbert's acausal 1/(pi*t) pre-ringing before the signal itself has ever risen
    cum_peak = np.maximum.accumulate(np.abs(x[s0:s1]))
    raw_pk = float(cum_peak[-1]) if len(cum_peak) else 0.0
    if raw_pk > 0.0:
        idx_end = np.arange(0, len(cum_peak) - win + 1, hop) + win - 1
        env = np.where(cum_peak[idx_end] >= 0.04 * raw_pk, env, 0.0)
    if env.max() <= 0.0:
        return first_1pct, first_1pct
    pk_idx = int(np.argmax(env))
    pk_val = float(env[pk_idx])
    # Walk back to the last frame below 10% of the attack peak (the true release edge)
    thresh = 0.10 * pk_val
    below = np.flatnonzero(env[:pk_idx + 1] < thresh)
    if len(below):
        anchor_frame = int(below[-1]) + 1
    else:
        anchor_frame = 0
    anchor = s0 + anchor_frame * hop
    # Refine within [-2 ms, +2 ms] to first sample >= 5% of local attack peak
    r0 = max(0, anchor - int(0.002 * fs))
    r1 = min(len(x), anchor + int(0.003 * fs))
    loc = np.abs(x[r0:r1])
    if len(loc) and loc.max() > 0:
        hit = np.flatnonzero(loc >= 0.05 * max(float(loc.max()), pk_val))
        if len(hit):
            anchor = r0 + int(hit[0])
    return anchor, first_1pct


def loudness_a_db(x: np.ndarray, anchor: int, fs: int, span_s: float = 1.0) -> float:
    """A-weighted RMS level (dB) over [0, span_s] from anchor (matches page.py)."""
    seg = x[anchor:anchor + int(span_s * fs)]
    if len(seg) < 16:
        return -120.0
    aw = a_weighted(seg, fs)
    return float(db_pow(np.mean(aw * aw)))


def parse_velocity_rank(label: str) -> tuple[int, str] | None:
    """Order recognized dynamic/velocity labels soft -> loud; None for non-velocity rows (e.g. pickups)."""
    s = label.strip().lower()
    if s in DYNAMICS_ORDER:
        return (DYNAMICS_ORDER.index(s), s)
    m = re.match(r"^v[a-z]*(\d+)$", s)
    if m:
        return (100 + int(m.group(1)), s)
    m = re.match(r"^(\d+)$", s)
    if m:
        return (200 + int(m.group(1)), s)
    return None


def split_row_group_and_velocity(label: str) -> tuple[str, tuple[int, str]] | None:
    """Split a row label into (group_prefix, velocity_rank) for velocity contrast & ordering.

    Supports plain dynamics ('pp', 'mf', 'ff') -> ('', rank) and stratified multi-pickup/articulation
    labels ('bridge mp', 'bridge-middle mf', 'neck ff') -> ('bridge', rank).
    """
    rank = parse_velocity_rank(label)
    if rank is not None:
        return "", rank
    toks = label.strip().split()
    if len(toks) >= 2:
        tail_rank = parse_velocity_rank(toks[-1])
        if tail_rank is not None:
            return " ".join(toks[:-1]).lower(), tail_rank
    return None


def register_of(f0: float | None, explicit: str | None = None) -> str:
    if explicit:
        return explicit.strip()
    if f0 is None or f0 <= 0:
        return "unpitched"
    if f0 < 150.0:
        return "low (<150 Hz)"
    if f0 < 400.0:
        return "mid (150-400 Hz)"
    return "high (>=400 Hz)"


# -------------------------------------------------------------------------------------------------
# Spectral & harmonic helpers
# -------------------------------------------------------------------------------------------------

def band_powers_in_window(
    x: np.ndarray, anchor: int, fs: int, t0: float, t1: float
) -> dict[str, float] | None:
    """Mean power (linear) per auditory band over [t0, t1] s from anchor."""
    a = anchor + int(t0 * fs)
    b = anchor + int(t1 * fs)
    if a < 0 or b > len(x) or (b - a) < 32:
        return None
    seg = x[a:b]
    w = np.hanning(len(seg))
    w_pow = float(np.sum(w * w))
    nfft = 1 << max(int(math.ceil(math.log2(len(seg)))) + 1, 10)
    spec = np.abs(np.fft.rfft(seg * w, nfft)) ** 2
    # Parseval scaling: power density per bin so sum(spec_scaled) == mean(seg^2)
    # Using exact window energy normalization (consistent across window lengths!).
    scale = 2.0 / (nfft * w_pow)
    f = np.fft.rfftfreq(nfft, 1.0 / fs)
    nyq = 0.48 * fs
    out = {}
    for key, _, lo, hi in BANDS:
        if lo >= nyq:
            out[key] = float("nan")
            continue
        sel = (f >= lo) & (f < min(hi, nyq))
        if not sel.any():
            out[key] = float("nan")
            continue
        out[key] = float(np.sum(spec[sel]) * scale)
    return out


def band_power_slice(
    x: np.ndarray, anchor: int, fs: int, t0: float, t1: float, lo: float, hi: float
) -> float | None:
    """Windowed mean power (linear) in [lo, hi) Hz over [t0, t1] s from anchor.

    Uses a Hann window when t0 > 2 ms so loud low fundamentals cut mid-cycle cannot leak
    into quiet high-frequency decay bands (e.g. 4.5-12 kHz). For onset windows (t0 <= 2 ms),
    tapers only the right edge so the initial attack transient keeps full weight.
    """
    a = anchor + int(t0 * fs)
    b = anchor + int(t1 * fs)
    if a < 0 or b > len(x) or (b - a) < 16:
        return None
    nyq = 0.48 * fs
    if lo >= nyq or hi <= lo:
        return None
    seg = x[a:b]
    n = len(seg)
    if t0 > 0.002:
        w = np.hanning(n)
    else:
        w = np.ones(n, dtype=np.float64)
        ntap = max(2, n // 4)
        w[-ntap:] = 0.5 * (1.0 + np.cos(np.linspace(0.0, np.pi, ntap)))
    w_pow = float(np.sum(w * w))
    if w_pow <= 0.0:
        return None
    nfft = 1 << max(int(math.ceil(math.log2(n))) + 1, 10)
    spec = np.abs(np.fft.rfft(seg * w, nfft)) ** 2
    f = np.fft.rfftfreq(nfft, 1.0 / fs)
    sel = (f >= lo) & (f < min(hi, nyq))
    if not sel.any():
        return None
    return float(np.sum(spec[sel]) * (2.0 / (nfft * w_pow)))


def double_attack_score(x: np.ndarray, anchor: int, fs: int, f0: float | None = None) -> dict:
    """Measure isolated aperiodic 4-18 kHz secondary attack spikes at 18-60 ms post-anchor.

    Returns {score_db, t_ms, rel_pk_db}: prominence of the strongest brief HF rebound within
    12 dB of the initial 0-10 ms attack peak, discounted by any periodic string-kink repeat one
    fundamental period (T0) later so clean electric pickup waveforms never false-fire.
    """
    i0 = max(0, anchor - int(0.010 * fs))
    i1 = min(len(x), anchor + int(0.105 * fs))
    if i1 - i0 < int(0.045 * fs):
        return {"score_db": 0.0, "t_ms": -1, "rel_pk_db": -99.0}
    bp = bandpass_fft(x[i0:i1], fs, 4000.0, 18000.0)
    off = anchor - i0
    win = max(1, int(0.002 * fs))
    hop = max(1, int(0.001 * fs))
    n_fr = min(85, max(0, (len(bp) - off - win) // hop))
    if n_fr < 30:
        return {"score_db": 0.0, "t_ms": -1, "rel_pk_db": -99.0}
    env = np.array(
        [db(np.sqrt(np.mean(bp[off + k * hop : off + k * hop + win] ** 2))) for k in range(n_fr)],
        dtype=np.float64,
    )
    atk_pk = float(np.max(env[:10]))
    t0_ms = int(round(1000.0 / f0)) if (f0 and f0 > 30.0) else 0
    best_score, best_t, best_rel = 0.0, -1, -99.0
    for k in range(18, min(60, n_fr - 3)):
        pre = float(np.min(env[max(5, k - 8) : k - 1]))
        post = float(np.min(env[k + 2 : min(n_fr, k + 10)]))
        prom = min(env[k] - pre, env[k] - post)
        if 3 <= t0_ms <= 25 and k + t0_ms + 1 < n_fr:
            next_cyc = float(np.max(env[k + t0_ms - 1 : k + t0_ms + 2]))
            aperiodic = env[k] - next_cyc
        else:
            aperiodic = prom
        score = max(0.0, min(prom, aperiodic))
        rel = env[k] - atk_pk
        if rel >= -12.0 and score > best_score:
            best_score, best_t, best_rel = float(score), int(k), float(rel)
    return {"score_db": best_score, "t_ms": best_t, "rel_pk_db": best_rel}


def is_take_cut(x_raw: np.ndarray, anchor: int, fs: int) -> bool:
    """True when a recording starts mid-waveform (cut right at the pluck/hit, <=2 ms pre-roll)."""
    if len(x_raw) < 16:
        return False
    return anchor <= int(0.002 * fs)


def estimate_noise_floor_bands(x: np.ndarray, anchor: int, fs: int) -> dict[str, float]:
    """Estimate ambient room/mic floor per band from pre-onset silence AND non-faded late slices.

    Digitally faded tails (e.g. Iowa guitar) drop below -95 dBFS at the file end, which hid steady
    room rumble/hiss in earlier versions. Checking both pre-onset (>=50 ms before anchor) and the
    15th percentile of non-faded (>-90 dBFS) 150 ms slices after 0.3 s recovers the true floor.
    """
    slices: list[dict[str, float]] = []
    # 1. Pre-onset room floor (when >= 50 ms of pre-roll exists)
    if anchor >= int(0.050 * fs):
        pre_t0 = max(0.0, (anchor / fs) - 0.25)
        pre_t1 = (anchor / fs) - 0.015
        if pre_t1 - pre_t0 >= 0.03:
            bp = band_powers_in_window(x, 0, fs, pre_t0, pre_t1)
            if bp is not None:
                tot = sum(v for v in bp.values() if math.isfinite(v))
                if db_pow(tot) > -95.0:
                    slices.append(bp)
    # 2. Quietest non-faded 150 ms slices anywhere after 0.3 s from anchor
    dur = (len(x) - anchor) / fs
    late_slices: list[dict[str, float]] = []
    if dur >= 0.5:
        t = 0.30
        while t + 0.15 <= dur:
            bp = band_powers_in_window(x, anchor, fs, t, t + 0.15)
            if bp is not None:
                tot = sum(v for v in bp.values() if math.isfinite(v))
                if db_pow(tot) > -90.0:
                    late_slices.append(bp)
            t += 0.12
    out = {}
    for key, _, _, _ in BANDS:
        cands = []
        if slices and math.isfinite(slices[0][key]):
            cands.append(float(db_pow(slices[0][key])))
        lvals = [s[key] for s in late_slices if math.isfinite(s[key])]
        if lvals:
            cands.append(float(db_pow(np.percentile(lvals, 15))))
        out[key] = max(cands) if cands else -120.0
    return out


def sub_f0_power_share(
    x: np.ndarray, anchor: int, fs: int, t0: float, t1: float, lo: float, hi: float, f_cut: float
) -> tuple[float, float] | None:
    """Return (sub_f0_fraction, above_cut_power) inside [lo, hi] split at f_cut."""
    a = anchor + int(t0 * fs)
    b = anchor + int(t1 * fs)
    if a < 0 or b > len(x) or (b - a) < 32:
        return None
    seg = x[a:b]
    w = np.hanning(len(seg))
    w_pow = float(np.sum(w * w))
    nfft = 1 << max(int(math.ceil(math.log2(len(seg)))) + 1, 10)
    spec = np.abs(np.fft.rfft(seg * w, nfft)) ** 2
    scale = 2.0 / (nfft * w_pow)
    f = np.fft.rfftfreq(nfft, 1.0 / fs)
    sel_all = (f >= lo) & (f < min(hi, 0.48 * fs))
    sel_sub = (f >= lo) & (f < min(f_cut, hi, 0.48 * fs))
    sel_hi = (f >= max(lo, f_cut)) & (f < min(hi, 0.48 * fs))
    p_all = float(np.sum(spec[sel_all]) * scale)
    if p_all <= 1e-30:
        return None
    p_sub = float(np.sum(spec[sel_sub]) * scale)
    p_hi = float(np.sum(spec[sel_hi]) * scale)
    return p_sub / p_all, p_hi


def estimate_partials_and_B(
    x: np.ndarray, anchor: int, fs: int, f0_nom: float
) -> tuple[float, float, list[tuple[int, float, float]]]:
    """Measure partials 1..12 over 0.08-0.9 s -> (f0_fit, B_fit, [(n, hz, amp_db), ...])."""
    a = anchor + int(0.08 * fs)
    b = min(len(x), anchor + int(0.90 * fs))
    if b - a < int(0.15 * fs):
        a = anchor
        b = min(len(x), anchor + int(0.5 * fs))
    seg = x[a:b]
    if len(seg) < 64:
        return f0_nom, 0.0, []
    w = np.hanning(len(seg))
    nfft = 1 << max(int(math.ceil(math.log2(len(seg)))) + 2, 16)
    spec = np.abs(np.fft.rfft(seg * w, nfft)) * (2.0 / np.sum(w))
    f = np.fft.rfftfreq(nfft, 1.0 / fs)
    df = f[1] - f[0]
    found = []
    for n in range(1, 13):
        target = n * f0_nom
        if target >= 0.45 * fs:
            break
        # Never overlap neighbouring harmonics n-1 / n+1 (prevents pluck notches grabbing n+1 and blowing up B)
        lo = max(target * 0.965, (n - 0.35) * f0_nom)
        hi = min(target * (1.035 + 0.0005 * n * n), (n + 0.35) * f0_nom)
        sel = (f >= lo) & (f <= min(hi, 0.46 * fs))
        if not sel.any():
            continue
        idxs = np.flatnonzero(sel)
        k = int(idxs[int(np.argmax(spec[idxs]))])
        # Parabolic interpolation in dB
        if 0 < k < len(spec) - 1 and spec[k] > 0:
            p0, p1, p2 = db(spec[k - 1]), db(spec[k]), db(spec[k + 1])
            denom = p0 - 2.0 * p1 + p2
            delta = 0.5 * (p0 - p2) / denom if abs(denom) > 1e-12 else 0.0
            hz = float(f[k] + np.clip(delta, -0.5, 0.5) * df)
        else:
            hz = float(f[k])
        # Check prominence over local median
        span = max(8, int(max(15.0, 0.25 * f0_nom) / df))
        med = float(np.median(spec[max(0, k - span):min(len(spec), k + span + 1)]))
        if db(spec[k]) - db(med) >= 8.0:
            found.append((n, hz, float(db(spec[k]))))
    if len(found) < 2:
        return f0_nom, 0.0, found
    # Robust Theil-Sen fit of (hz / n)^2 = c0 + c1 * n^2 on partials 2..10 (immune to n=1 body pull & notched partials)
    fit_pts = [p for p in found if 2 <= p[0] <= 10]
    if len(fit_pts) >= 3:
        ns = np.array([p[0] for p in fit_pts], dtype=np.float64)
        ys = np.array([(p[1] / p[0]) ** 2 for p in fit_pts], dtype=np.float64)
        slopes = []
        for i in range(len(ns)):
            for j in range(i + 1, len(ns)):
                dn2 = ns[j] * ns[j] - ns[i] * ns[i]
                if dn2 > 0:
                    slopes.append((ys[j] - ys[i]) / dn2)
        c1 = max(0.0, float(np.median(slopes))) if slopes else 0.0
        c0 = float(np.median(ys - c1 * ns * ns))
        if c0 > 0:
            B = float(np.clip(c1 / c0, 0.0, 0.015))
            f0_fit = float(math.sqrt(c0 * (1.0 + B)))
            return f0_fit, B, found
    # Fallback: median of hz / n over partials 2..6
    p26 = [p[1] / p[0] for p in found if 2 <= p[0] <= 6]
    f0_fit = float(np.median(p26)) if p26 else found[0][1] / found[0][0]
    return f0_fit, 0.0, found


def on_off_harmonic_split(
    x: np.ndarray,
    anchor: int,
    fs: int,
    f0: float,
    B: float,
    t0: float,
    t1: float,
    f_lo: float,
    f_hi: float,
) -> tuple[float, float] | None:
    """Split power in [f_lo, f_hi] over [t0, t1] into (on_partial_db, off_harmonic_db)."""
    a = anchor + int(t0 * fs)
    b = anchor + int(t1 * fs)
    if b > len(x) or (b - a) < 64 or f_lo >= 0.48 * fs:
        return None
    seg = x[a:b]
    w = np.hanning(len(seg))
    w_pow = float(np.sum(w * w))
    nfft = 1 << max(int(math.ceil(math.log2(len(seg)))) + 1, 12)
    spec = np.abs(np.fft.rfft(seg * w, nfft)) ** 2
    scale = 2.0 / (nfft * w_pow)
    f = np.fft.rfftfreq(nfft, 1.0 / fs)
    hi = min(f_hi, 0.48 * fs)
    in_band = (f >= f_lo) & (f < hi)
    if not in_band.any():
        return None
    # Mark bins near stretched harmonic series n * f0 * sqrt((1 + B*n^2)/(1 + B))
    # Also snap each harmonic center to the strongest local narrowband peak within ±3% so slight
    # stiffness (B) estimation error on clean high partials never leaks into off-harmonic buzz.
    on_mask = np.zeros(len(f), dtype=bool)
    n_max = int(hi / max(f0, 20.0)) + 2
    df = f[1] - f[0]
    df_win = max(14.0, 2.5 * fs / max(len(seg), 1))
    for n in range(1, min(n_max, 250)):
        fn = n * f0 * math.sqrt((1.0 + B * n * n) / (1.0 + B))
        if fn > hi + 50.0:
            break
        if fn < f_lo - 50.0:
            continue
        # Snap to narrow tonal peak within ±3% if prominent (>12 dB over local median)
        s_lo = max(1, int((fn * 0.97) / df))
        s_hi = min(len(spec) - 1, int((fn * 1.03) / df) + 1)
        center = fn
        if s_hi > s_lo + 2:
            k_pk = s_lo + int(np.argmax(spec[s_lo:s_hi]))
            med = float(np.median(spec[s_lo:s_hi])) + 1e-30
            if db_pow(spec[k_pk]) - db_pow(med) >= 12.0:
                center = float(f[k_pk])
        hw = max(df_win, 0.018 * center)
        on_mask |= np.abs(f - center) <= hw
    on_p = float(np.sum(spec[in_band & on_mask]) * scale)
    off_p = float(np.sum(spec[in_band & (~on_mask)]) * scale)
    return float(db_pow(on_p)), float(db_pow(off_p))


def find_extra_lines(
    xr: np.ndarray,
    ar: int,
    fsr: int,
    xc: np.ndarray,
    ac: int,
    fsc: int,
    t0: float,
    t1: float,
    f_lo: float,
    f_hi: float,
    f0: float | None,
    B_ref: float = 0.0,
    B_cand: float = 0.0,
) -> list[dict]:
    """Both-ways tonal peak comparison over [t0, t1] in [f_lo, f_hi].

    For pitched notes, skips integer harmonics where the take sits in a pluck-point comb notch
    (take dips >=10 dB below its own neighbours n-1/n+1 while the candidate does NOT stick out
    above its own neighbours), so normal player pluck-point variation never reads as EXTRA_RESONANCE.
    """
    ra, rb = ar + int(t0 * fsr), ar + int(t1 * fsr)
    ca, cb = ac + int(t0 * fsc), ac + int(t1 * fsc)
    if rb > len(xr) or cb > len(xc) or (rb - ra) < 128 or (cb - ca) < 128:
        return []
    sr_seg, sc_seg = xr[ra:rb], xc[ca:cb]
    wr, wc = np.hanning(len(sr_seg)), np.hanning(len(sc_seg))
    nr = 1 << max(int(math.ceil(math.log2(len(sr_seg)))) + 1, 13)
    nc = 1 << max(int(math.ceil(math.log2(len(sc_seg)))) + 1, 13)
    spec_r = db(np.abs(np.fft.rfft(sr_seg * wr, nr)) * (2.0 / np.sum(wr)))
    spec_c = db(np.abs(np.fft.rfft(sc_seg * wc, nc)) * (2.0 / np.sum(wc)))
    fr = np.fft.rfftfreq(nr, 1.0 / fsr)
    fc = np.fft.rfftfreq(nc, 1.0 / fsc)
    hi = min(f_hi, 0.45 * fsr, 0.45 * fsc)
    aw_r = a_weight_db(fr)
    aw_c = a_weight_db(fc)
    sel_r = (fr >= f_lo) & (fr <= hi)
    sel_c = (fc >= f_lo) & (fc <= hi)
    if not sel_r.any() or not sel_c.any():
        return []
    loudest = max(float(np.max(spec_r[sel_r] + aw_r[sel_r])), float(np.max(spec_c[sel_c] + aw_c[sel_c])))

    def peak_at(spec: np.ndarray, df: float, hz_target: float) -> float | None:
        if hz_target <= 20.0 or hz_target >= hi:
            return None
        tol = max(6.0, 0.02 * hz_target)
        lo_i = max(0, int((hz_target - tol) / df))
        hi_i = min(len(spec), int((hz_target + tol) / df) + 1)
        return float(np.max(spec[lo_i:hi_i])) if hi_i > lo_i else None

    def is_harmonic_pluck_notch(who: str, hz: float, mine_lvl: float, mine_spec: np.ndarray, df_m: float, B_mine: float) -> bool:
        """Skip integer harmonics where the difference is pluck-point comb variation, not an extra line.

        EXTRA_RESONANCE / MISSING_LINE targets off-harmonic tonal lines (cowbell, wolf tone, aliasing)
        or a runaway harmonic sticking >10 dB above its own n-1/n+1 neighbours. Normal integer harmonics
        over the other signal's pluck-point comb notch (or fundamental drained by a body mode) belong to
        BAND_BALANCE / NASAL_SITAR, not EXTRA_RESONANCE.
        """
        if not f0 or f0 <= 0:
            return False
        n_est = max(1, int(round(hz / f0)))
        best_n = None
        for n in (n_est - 1, n_est, n_est + 1):
            if n < 1:
                continue
            fn = n * f0 * math.sqrt((1.0 + B_mine * n * n) / (1.0 + B_mine))
            if abs(hz - fn) <= max(10.0, 0.028 * fn):
                best_n = n
                break
        if best_n is None:
            return False
        if best_n == 1:
            return True
        m_nbrs = []
        for k in (best_n - 1, best_n + 1):
            if k < 1:
                continue
            fk = k * f0 * math.sqrt((1.0 + B_mine * k * k) / (1.0 + B_mine))
            pm = peak_at(mine_spec, df_m, fk)
            if pm is not None:
                m_nbrs.append(pm)
        if not m_nbrs:
            return True
        # Only flag an integer harmonic if it sticks out >10 dB above its OWN neighbours (runaway resonance)
        return (mine_lvl - max(m_nbrs)) <= 10.0

    out = []
    for who, mine, f_m, aw_m, B_m, other, f_o in (
        ("model", spec_c, fc, aw_c, B_cand, spec_r, fr),
        ("take", spec_r, fr, aw_r, B_ref, spec_c, fc),
    ):
        df_m = f_m[1] - f_m[0]
        df_o = f_o[1] - f_o[0]
        peaks = np.nonzero(
            (mine[1:-1] > mine[:-2])
            & (mine[1:-1] >= mine[2:])
            & (f_m[1:-1] >= f_lo)
            & (f_m[1:-1] <= hi)
            & (mine[1:-1] + aw_m[1:-1] >= loudest - EXTRA_LINE_AUDIBLE_DB)
        )[0] + 1
        found = []
        for p in peaks:
            hz = float(f_m[p])
            # Room hum/rumble below 0.5*f0 in a recording is never a missing musical line
            if who == "take" and f0 and f0 > 0 and hz < 0.5 * f0:
                continue
            span = max(6, int(max(30.0, hz * 0.08) / df_m))
            med = float(np.median(mine[max(0, p - span):min(len(mine), p + span + 1)]))
            if mine[p] - med < EXTRA_LINE_OVER_DB:
                continue
            tol = max(5.0, 0.012 * hz)
            o_lo = max(0, int((hz - tol) / df_o))
            o_hi = min(len(other), int((hz + tol) / df_o) + 1)
            if o_hi <= o_lo:
                continue
            theirs = float(np.max(other[o_lo:o_hi]))
            diff = float(mine[p] - theirs)
            if diff >= EXTRA_LINE_DIFF_WARN_DB:
                if is_harmonic_pluck_notch(who, hz, float(mine[p]), mine, df_m, B_m):
                    continue
                rel = float(mine[p] + aw_m[p] - loudest)
                found.append({
                    "who": who,
                    "hz": round(hz, 1),
                    "ratio": round(hz / f0, 2) if f0 else None,
                    "diff_db": round(diff, 1),
                    "rel_db": round(rel, 1),
                    "score": diff * max(0.0, 1.0 + rel / EXTRA_LINE_AUDIBLE_DB),
                })
        found.sort(key=lambda d: -d["score"])
        # Deduplicate peaks within 2% of each other
        dedup = []
        for item in found:
            if all(abs(item["hz"] - prev["hz"]) > max(8.0, 0.02 * item["hz"]) for prev in dedup):
                dedup.append(item)
            if len(dedup) >= 3:
                break
        out.extend(dedup)
    return out


def band_envelope_metrics(
    x: np.ndarray, anchor: int, fs: int, lo: float, hi: float, floor_db: float = -120.0
) -> dict[str, float] | None:
    """Envelope swell, early drop (15->200 ms), and ring drop (0.25 vs 1.2 s) clamped at floor_db."""
    dur = (len(x) - anchor) / fs
    if dur < 0.25 or lo >= 0.48 * fs:
        return None
    seg = x[anchor:anchor + int(min(dur, 2.0) * fs)]
    bp = bandpass_fft(seg, fs, lo, hi)
    win = max(1, int(0.025 * fs))
    hop = max(1, int(0.005 * fs))
    env = np.maximum(db(short_rms(bp, win, hop)), floor_db)
    times = np.arange(len(env)) * (hop / fs) + 0.0125  # window center
    if len(env) < 10:
        return None

    def at(t0: float, t1: float) -> float:
        sel = (times >= t0) & (times <= t1)
        return float(np.median(env[sel])) if sel.any() else float("nan")

    # Early level (15-40 ms) vs 160-240 ms
    e_start = at(0.015, 0.040)
    e_200 = at(0.160, 0.240)
    early_drop = float(e_start - e_200) if (math.isfinite(e_start) and math.isfinite(e_200)) else float("nan")

    # Swell: lasting rise after the 15 ms attack edge (compare 15-75 ms vs later 90-850 ms peak).
    k = max(1, int(0.030 / (hop / fs)))
    if len(env) > k + 4:
        sm = np.convolve(env, np.ones(k) / k, mode="valid")
        t_sm = times[:len(sm)] + 0.5 * (k - 1) * (hop / fs)
        m_early = (t_sm >= 0.015) & (t_sm <= 0.075)
        m_later = (t_sm >= 0.090) & (t_sm <= min(0.850, dur - 0.05))
        if m_early.any() and m_later.any():
            swell = float(np.max(sm[m_later]) - np.min(sm[m_early]))
        else:
            swell = 0.0
    else:
        swell = 0.0

    # Mid-window secondary decay: 140-200 ms vs 320-420 ms (catches two-stage palm-muted decay)
    mid_drop, m0_lvl, m1_lvl = float("nan"), float("nan"), float("nan")
    if dur >= 0.42:
        m0_lvl = at(0.140, 0.200)
        m1_lvl = at(0.320, 0.420)
        if math.isfinite(m0_lvl) and math.isfinite(m1_lvl):
            mid_drop = float(m0_lvl - m1_lvl)

    # Ring decay: 0.25-0.35 s vs 1.0-1.3 s (when file is long enough)
    ring_drop, r0_lvl, r1_lvl = float("nan"), float("nan"), float("nan")
    if dur >= 1.25:
        r0_lvl = at(0.25, 0.35)
        r1_lvl = at(1.00, 1.30)
        if math.isfinite(r0_lvl) and math.isfinite(r1_lvl):
            ring_drop = float(r0_lvl - r1_lvl)
    return {
        "e_start_db": e_start,
        "early_drop_db": early_drop,
        "swell_db": swell,
        "mid_drop_db": mid_drop,
        "m0_db": m0_lvl,
        "m1_db": m1_lvl,
        "ring_drop_db": ring_drop,
        "r0_db": r0_lvl,
        "r1_db": r1_lvl,
    }


def attack_metrics(
    x: np.ndarray, a: int, fs: int, ring_w: tuple[float, float] | None = None
) -> dict[str, float]:
    """Attack punch (<1.6 kHz peak/ring), 2-5k & 5-12k burst re ring/low, and HF-LF arrival lag."""
    dur = (len(x) - a) / fs
    if ring_w is None:
        is_short = dur < 0.35
        ring_w = (0.06, min(0.25, dur - 0.01)) if is_short else (0.20, min(1.00, dur - 0.02))
    seg_len = min(len(x) - a, int(1.1 * fs))
    if seg_len < int(0.06 * fs):
        return {}
    # Pad before `a` and after `a + seg_len` and taper ONLY the outer padding edges so
    # `bandpass_fft` never sees a step discontinuity at `x[a]` (which otherwise leaks
    # -15..-20 dB of fake 2-12 kHz energy when a low-f0 wave is nonzero at `a`).
    pad_pre = min(a, int(0.030 * fs))
    pad_post = min(len(x) - (a + seg_len), int(0.030 * fs))
    raw_pad = x[a - pad_pre:a + seg_len + pad_post].astype(np.float64, copy=True)
    # If `a` is near sample 0 with little real pre-roll, prepend zeros + gentle taper before `a`
    # only on the padded region; if `pad_pre >= 2 ms`, cosine-taper the outermost half of `pad_pre`.
    t_pre = min(pad_pre // 2, int(0.015 * fs))
    if t_pre > 1:
        raw_pad[:t_pre] *= 0.5 * (1.0 - np.cos(np.pi * np.arange(t_pre) / t_pre))
    elif pad_pre == 0:
        # Cut right at sample 0: subtract nothing, just zero-pad on the left so FFT wrap doesn't collide
        pass
    t_post = min(max(pad_post, int(0.010 * fs)), len(raw_pad) // 4)
    if t_post > 1:
        raw_pad[-t_post:] *= 0.5 * (1.0 + np.cos(np.pi * np.arange(t_post) / t_post))
    seg = x[a:a + seg_len]
    w2 = max(1, int(0.002 * fs))
    h = max(1, int(0.0005 * fs))
    w5 = max(1, int(0.005 * fs))
    n60 = min(len(seg), int(0.060 * fs))
    n25 = min(len(seg), int(0.025 * fs))
    sl = slice(pad_pre, pad_pre + seg_len)
    bp_low = bandpass_fft(raw_pad, fs, 60.0, 1600.0)[sl]
    bp_25 = bandpass_fft(raw_pad, fs, 2000.0, 5000.0)[sl]
    bp_512 = bandpass_fft(raw_pad, fs, 5000.0, 12000.0)[sl]
    r0, r1 = int(ring_w[0] * fs), min(len(seg), int(ring_w[1] * fs))
    ring_rms = float(np.sqrt(np.mean(seg[r0:r1] ** 2))) if r1 > r0 + 16 else float(np.sqrt(np.mean(seg ** 2)))
    low_pk_60 = float(np.max(short_rms(bp_low[:n60], w5, h)))
    n30 = min(len(seg), int(0.030 * fs))
    punch_db = float(db(np.max(short_rms(bp_low[:n30], w5, h))) - db(ring_rms))
    b25_pk = float(np.max(short_rms(bp_25[:n25], w2, h)))
    b512_pk = float(np.max(short_rms(bp_512[:n25], w2, h)))
    b25_60 = float(np.sqrt(np.mean(bp_25[:n60] ** 2)))
    b512_60 = float(np.sqrt(np.mean(bp_512[:n60] ** 2)))
    n40 = min(len(seg), int(0.040 * fs))
    bp_hf = bandpass_fft(raw_pad, fs, 2000.0, 10000.0)[pad_pre:pad_pre + n40]
    env_lf = short_rms(bp_low[:n40], w2, h)
    env_hf = short_rms(bp_hf, w2, h)
    t_lf = (int(np.argmax(env_lf >= 0.5 * env_lf.max())) * h / fs * 1000.0) if env_lf.max() > 0 else 0.0
    t_hf = (int(np.argmax(env_hf >= 0.5 * env_hf.max())) * h / fs * 1000.0) if env_hf.max() > 0 else 0.0
    return {
        "punch_db": punch_db,
        "burst_2_5k_re_ring_db": float(db(b25_pk) - db(ring_rms)),
        "burst_5_12k_re_ring_db": float(db(b512_pk) - db(ring_rms)),
        "burst_2_5k_re_low_db": float(db(b25_60) - db(low_pk_60)),
        "burst_5_12k_re_low_db": float(db(b512_60) - db(low_pk_60)),
        "hf_lag_ms": float(t_hf - t_lf),
        "hf_present": float(db(b512_pk) - db(low_pk_60)),
    }


def pre_release_thump_db(x: np.ndarray, anchor: int, fs: int) -> tuple[float, float] | None:
    """Measure broadband level 15..2 ms before the 2-20 kHz release step (dB re 0..5 ms post-step peak).

    Catches finger-press / pre-release thumps that precede the HF release even when find_anchor lands on
    the press or on the release. Returns (pre_bb_re_post_db, step_re_anchor_ms) or None if no sharp
    >=8 dB HF release step exists or pre-roll before the step is <15 ms.
    """
    s0 = max(0, anchor - int(0.045 * fs))
    s1 = min(len(x), anchor + int(0.060 * fs))
    seg = x[s0:s1]
    if len(seg) < int(0.025 * fs):
        return None
    w = max(1, int(0.001 * fs))
    h = max(1, int(0.0005 * fs))
    hp = bandpass_fft(seg, fs, 2000.0, min(20000.0, 0.46 * fs))
    eh = db(short_rms(hp, w, h))
    eb = db(short_rms(seg, w, h))
    if len(eh) < 40:
        return None
    anc_i = int(round((anchor - s0) / h))
    lo_i = max(4, anc_i - int(round(0.025 / (h / fs))))
    hi_i = min(len(eh) - int(round(0.006 / (h / fs))), anc_i + int(round(0.035 / (h / fs))))
    if hi_i <= lo_i:
        return None
    d = eh[lo_i:hi_i] - eh[lo_i - 4:hi_i - 4]  # 2 ms rise in dB
    # The release: the first 2 ms rise of 8 dB or more that lifts 2-20 kHz to within 20 dB of the window's peak
    # within 2 ms. A fret graze or tick during the press rises as steeply, or more, but stays far under it (a model's
    # ff press grazes, 55-60 dB under its note and 26-31 under its release's 2-20 kHz, were taken for the release and
    # the press for a thump, 2026-12-03); a click-free attack's later pitch-period bursts rise as steeply too.
    n2 = int(round(0.002 / (h / fs)))
    hf_top = float(np.max(eh[lo_i:min(len(eh), hi_i + n2)]))
    reach = np.array([np.max(eh[k:min(len(eh), k + n2 + 1)]) for k in range(lo_i, hi_i)])
    ok = np.flatnonzero((d >= 8.0) & (reach >= hf_top - 20.0))
    if len(ok) == 0:
        return None
    i = lo_i + int(ok[0])
    n_pre0 = i - int(round(0.015 / (h / fs)))
    n_pre1 = i - int(round(0.002 / (h / fs)))
    n_post1 = min(len(eb), i + int(round(0.005 / (h / fs))) + 1)
    if n_pre0 < 0 or n_pre1 <= n_pre0 or n_post1 <= i:
        return None
    if float(np.max(eh[i:n_post1])) < float(np.max(eb)) - 72.0:
        return None
    pre_bb = float(db_pow(np.mean(10.0 ** (eb[n_pre0:n_pre1] / 10.0))))
    post_bb = float(np.max(eb[i:n_post1]))
    step_ms = (s0 + i * h - anchor) / fs * 1000.0
    return pre_bb - post_bb, step_ms


# -------------------------------------------------------------------------------------------------
# Single-take analysis
# -------------------------------------------------------------------------------------------------

def audit_pair(
    ref_path: str,
    cand_path: str,
    f0: float | None = None,
    row: str = "",
    col: str = "",
    register: str | None = None,
) -> dict:
    """Run all single-take detectors on one (reference, candidate) WAV pair."""
    xr_raw, fsr = read_wav(ref_path)
    xc_raw, fsc = read_wav(cand_path)

    findings: list[dict] = []

    def add(code: str, sev: str, msg: str, **meta):
        findings.append({"code": code, "severity": sev, "msg": msg, **meta})

    # --- 1. Hygiene ---
    if not np.all(np.isfinite(xc_raw)):
        add("NON_FINITE", "BLOCK", "Candidate contains NaN or Inf samples")
        return _empty_result(row, col, f0, register, findings)
    if len(xc_raw) < 64 or float(np.max(np.abs(xc_raw))) < 1e-7:
        add("SILENCE", "BLOCK", "Candidate is silent")
        return _empty_result(row, col, f0, register, findings)
    cand_peak = float(np.max(np.abs(xc_raw)))
    if cand_peak >= 0.999:
        ref_peak = float(np.max(np.abs(xr_raw))) if len(xr_raw) else 0.0
        n_clip = int(np.sum(np.abs(xc_raw) >= 0.999))
        # A float simulation render level-matched to a peak-normalized (0 dBFS) take can legitimately
        # peak above 1.0 when its attack crest factor exceeds the take's; flag CLIPPING when rail-clipped
        # near +-1.0, flat-topped at its peak, or exceeding 0 dBFS against a reference with headroom.
        rail_at_one = cand_peak <= 1.005 and n_clip >= 4
        at_peak = xc_raw[np.abs(xc_raw) >= cand_peak * 0.999]
        flat_at_peak = len(at_peak) >= 4 and int(np.sum(np.abs(np.diff(at_peak)) < 1e-6)) >= 2
        unnormalized_overshoot = cand_peak > 1.005 and ref_peak < 0.85 and n_clip >= 4
        if rail_at_one or flat_at_peak or unnormalized_overshoot:
            add("CLIPPING", "BLOCK", f"Candidate clips ({n_clip} samples >= -0.01 dBFS)", n_clip=n_clip)

    xr = strip_sub_audio(xr_raw, fsr)
    xc = strip_sub_audio(xc_raw, fsc)

    ar, ar_1pct = find_anchor(xr, fsr)
    ac, ac_1pct = find_anchor(xc, fsc)
    take_cut = is_take_cut(xr_raw, ar, fsr)

    # Loudness matching (A-weighted over first 1.0 s, or file duration for short hits)
    dur_r = (len(xr) - ar) / fsr
    dur_c = (len(xc) - ac) / fsc
    span_loud = min(1.0, max(0.15, min(dur_r, dur_c)))
    lr = loudness_a_db(xr, ar, fsr, span_loud)
    lc = loudness_a_db(xc, ac, fsc, span_loud)
    level_offset_db = lc - lr
    # Normalize candidate onto reference's A-weighted loudness so timbral checks are level-invariant
    gain = 10.0 ** ((lr - lc) / 20.0)
    xc_m = xc * gain

    # Tail-end click check (candidate ending abruptly while still loud)
    if len(xc_m) > int(0.05 * fsc) and len(xr) > int(0.05 * fsr):
        ref_end = float(db(np.sqrt(np.mean(xr[-int(0.005 * fsr):] ** 2)))) - float(db(np.max(np.abs(xr))))
        cand_end = float(db(np.sqrt(np.mean(xc_m[-int(0.005 * fsc):] ** 2)))) - float(db(np.max(np.abs(xc_m))))
        if cand_end > -42.0 and ref_end < -55.0 and abs(dur_c - dur_r) < 0.5:
            add("END_CLICK", "WARN", f"Candidate ends abruptly at {cand_end:.0f} dB re peak (take at {ref_end:.0f} dB)")

    # --- Pre-onset leakage (-30 to -3 ms before transient anchor) ---
    def pre_onset_rel(x: np.ndarray, a: int, fs: int) -> float | None:
        p0 = max(0, a - int(0.030 * fs))
        p1 = max(0, a - int(0.003 * fs))
        atk = x[a:min(len(x), a + int(0.050 * fs))]
        pk = float(np.max(np.abs(atk))) if len(atk) else 1e-12
        if p1 - p0 < int(0.005 * fs):
            return None
        return float(db(np.sqrt(np.mean(x[p0:p1] ** 2))) - db(pk))

    pre_r = pre_onset_rel(xr, ar, fsr)
    pre_c = pre_onset_rel(xc_m, ac, fsc)
    pre_flagged = False
    if not take_cut and pre_c is not None and pre_c > -36.0:
        if pre_r is not None:
            pre_diff = pre_c - pre_r
            if pre_diff >= PRE_ONSET_WARN_DB:
                sev = "BLOCK" if pre_diff >= PRE_ONSET_BLOCK_DB and pre_c > -28.0 else "WARN"
                add(
                    "PRE_ONSET_LEAK",
                    sev,
                    f"Pre-onset noise/tick {pre_diff:+.1f} dB over take (-30..-3 ms: {pre_c:.0f} vs {pre_r:.0f} dB re peak)",
                    diff_db=round(pre_diff, 1),
                    t0=-0.03,
                    t1=0.02,
                    f_lo=100.0,
                    f_hi=10000.0,
                )
                pre_flagged = True
        elif pre_c > -26.0:
            # Reference file was trimmed tight at onset (no pre-roll): only flag loud pre-onset ticks
            sev = "BLOCK" if pre_c > -18.0 else "WARN"
            add(
                "PRE_ONSET_LEAK",
                sev,
                f"Audible pre-onset sound before transient anchor (-30..-3 ms: {pre_c:.0f} dB re peak)",
                diff_db=round(pre_c + 26.0, 1),
                t0=-0.03,
                t1=0.02,
                f_lo=100.0,
                f_hi=10000.0,
            )
            pre_flagged = True

    # Pre-release thump check anchored on the steepest 2-20 kHz release step (catches finger-press lead-in
    # that fools find_anchor; requires pre_bb < -2 dB so late-HF attacks aren't double-counted)
    pr_c = pre_release_thump_db(xc_m, ac, fsc)
    pr_r = None if take_cut else pre_release_thump_db(xr, ar, fsr)
    if not pre_flagged and pr_c is not None and -18.0 < pr_c[0] < -2.0:
        if pr_r is not None:
            pr_diff = pr_c[0] - pr_r[0]
            if pr_diff >= 8.0:
                sev = "BLOCK" if (pr_c[0] > -12.0 and pr_diff >= 12.0) else "WARN"
                add(
                    "PRE_ONSET_LEAK",
                    sev,
                    f"Pre-release thump before 2-20 kHz step: {pr_c[0]:.1f} vs take {pr_r[0]:.1f} dB re release peak ({pr_diff:+.1f} dB)",
                    diff_db=round(pr_diff, 1),
                    t0=-0.025,
                    t1=0.02,
                    f_lo=40.0,
                    f_hi=10000.0,
                )
        elif pr_c[0] > -16.0:
            sev = "BLOCK" if pr_c[0] > -12.0 else "WARN"
            add(
                "PRE_ONSET_LEAK",
                sev,
                f"Pre-release thump before 2-20 kHz step: {pr_c[0]:.1f} dB re release peak (expected <-20 dB)",
                diff_db=round(pr_c[0] + 20.0, 1),
                t0=-0.025,
                t1=0.02,
                f_lo=40.0,
                f_hi=10000.0,
            )

    # --- Secondary / double attack click check (18-60 ms post-anchor, 4-18 kHz) ---
    da_r = double_attack_score(xr, ar, fsr, f0)
    da_c = double_attack_score(xc_m, ac, fsc, f0)
    da_diff = da_c["score_db"] - da_r["score_db"]
    double_attack_info = {
        "cand_db": round(da_c["score_db"], 1),
        "ref_db": round(da_r["score_db"], 1),
        "diff_db": round(da_diff, 1),
        "t_ms": da_c["t_ms"],
        "rel_pk_db": round(da_c["rel_pk_db"], 1),
    }
    if not take_cut and da_c["score_db"] >= 10.0 and da_diff >= 6.0 and da_c["rel_pk_db"] >= -10.0:
        sev = "BLOCK" if (da_c["score_db"] >= 14.0 and da_diff >= 8.0 and da_c["rel_pk_db"] >= -7.0) else "WARN"
        add(
            "DOUBLE_ATTACK",
            sev,
            f"Secondary 4-18 kHz attack spike at {da_c['t_ms']} ms: {da_c['score_db']:.1f} dB prominent ({da_c['rel_pk_db']:+.1f} dB re attack, {da_diff:+.1f} dB over take)",
            diff_db=round(da_diff, 1),
            t0=0.0,
            t1=0.06,
            f_lo=2000.0,
            f_hi=18000.0,
        )

    # --- 2. Attack Punch, HF Burst (0-60 ms), & Arrival Synchrony ---
    is_short = dur_r < 0.35
    ring_w = (0.06, min(0.25, dur_r - 0.01)) if is_short else (0.20, min(1.00, dur_r - 0.02, dur_c - 0.02))

    atk_r = attack_metrics(xr, ar, fsr, ring_w)
    atk_c = attack_metrics(xc_m, ac, fsc, ring_w)
    if atk_r and atk_c and not take_cut:
        punch_diff = atk_c["punch_db"] - atk_r["punch_db"]
        if abs(punch_diff) >= PUNCH_WARN_DB:
            sev = "BLOCK" if abs(punch_diff) >= PUNCH_BLOCK_DB else "WARN"
            word = "Attack punch too weak" if punch_diff < 0 else "Attack peak too hot over ring"
            add(
                "ATTACK_PUNCH",
                sev,
                f"{word}: <1.6 kHz peak/ring {punch_diff:+.1f} dB (model {atk_c['punch_db']:+.1f} vs take {atk_r['punch_db']:+.1f} dB)",
                diff_db=round(punch_diff, 1),
                t0=0.0,
                t1=0.08,
                f_lo=40.0,
                f_hi=2000.0,
            )
        for key, label, f_lo, f_hi in (
            ("burst_2_5k_re_ring_db", "2-5 kHz", 2000.0, 5000.0),
            ("burst_5_12k_re_ring_db", "5-12 kHz", 5000.0, 12000.0),
        ):
            # Only flag if at least one side has audible energy here (>-38 dB re ring)
            if max(atk_r[key], atk_c[key]) < -38.0:
                continue
            diff = atk_c[key] - atk_r[key]
            if abs(diff) >= ATTACK_BURST_WARN_DB:
                sev = "BLOCK" if abs(diff) >= ATTACK_BURST_BLOCK_DB else "WARN"
                word = f"Missing {label} attack click/burst" if diff < 0 else f"Excess {label} attack burst/click"
                add(
                    "HF_BURST",
                    sev,
                    f"{word}: {diff:+.1f} dB (0-25 ms re ring: model {atk_c[key]:+.1f} vs take {atk_r[key]:+.1f} dB)",
                    band=label,
                    diff_db=round(diff, 1),
                    t0=0.0,
                    t1=0.06,
                    f_lo=f_lo,
                    f_hi=f_hi,
                )
        lag_diff = atk_c["hf_lag_ms"] - atk_r["hf_lag_ms"]
        # Candidate HF is only "late" if the candidate ITSELF lags >= LATE_HF_WARN_MS behind its own LF
        if (
            atk_c["hf_lag_ms"] >= LATE_HF_WARN_MS
            and lag_diff >= LATE_HF_WARN_MS
            and max(atk_r["burst_2_5k_re_ring_db"], atk_c["burst_2_5k_re_ring_db"]) > -35.0
        ):
            sev = "BLOCK" if (atk_c["hf_lag_ms"] >= LATE_HF_BLOCK_MS and lag_diff >= LATE_HF_BLOCK_MS) else "WARN"
            add(
                "LATE_HF_ATTACK",
                sev,
                f"High frequencies (2-10 kHz) arrive {lag_diff:+.1f} ms later than lows (model {atk_c['hf_lag_ms']:+.1f} vs take {atk_r['hf_lag_ms']:+.1f} ms)",
                diff_ms=round(lag_diff, 1),
                t0=0.0,
                t1=0.04,
                f_lo=100.0,
                f_hi=10000.0,
            )

    # --- 3. 6-Band x 5-Phase Matrix (take-hiss & sub-f0 room-rumble masked) ---
    hiss_r = estimate_noise_floor_bands(xr, ar, fsr)
    take_ref_bp = band_powers_in_window(xr, ar, fsr, 0.0, min(0.30, dur_r))
    take_peak_db = float(db_pow(max((v for v in take_ref_bp.values() if math.isfinite(v)), default=1e-12))) if take_ref_bp else lr
    aud_floor_db = take_peak_db + FLOOR_REL_DB

    band_time: dict[str, dict[str, float | None]] = {}
    band_time_ref: dict[str, dict[str, float | None]] = {}
    band_time_cand: dict[str, dict[str, float | None]] = {}
    band_time_hiss: dict[str, dict[str, bool]] = {}
    worst_bt = (0.0, None)
    for pkey, plabel, t0, t1 in PHASES:
        bpr = band_powers_in_window(xr, ar, fsr, t0, t1)
        bpc = band_powers_in_window(xc_m, ac, fsc, t0, t1)
        if bpr is None or bpc is None:
            continue
        band_time[pkey] = {}
        band_time_ref[pkey] = {}
        band_time_cand[pkey] = {}
        band_time_hiss[pkey] = {}
        for bkey, blabel, flo, fhi in BANDS:
            pr, pc = bpr[bkey], bpc[bkey]
            if not (math.isfinite(pr) and math.isfinite(pc)):
                band_time[pkey][bkey] = None
                band_time_ref[pkey][bkey] = None
                band_time_cand[pkey][bkey] = None
                band_time_hiss[pkey][bkey] = False
                continue
            dr, dc = float(db_pow(pr)), float(db_pow(pc))
            # If the recording was cut mid-waveform at sample 0, skip 0-15 ms impact cells
            if take_cut and pkey == "impact":
                band_time[pkey][bkey] = None
                band_time_ref[pkey][bkey] = None
                band_time_cand[pkey][bkey] = round(max(dc, aud_floor_db) - take_peak_db, 2)
                band_time_hiss[pkey][bkey] = False
                continue
            is_hiss = dr <= hiss_r[bkey] + HISS_MARGIN_DB
            # Sub-f0 room rumble masking in ring/tail (whatever the rumble's level!):
            # 1) Entire band strictly below 0.72*f0 -> pure non-harmonic rumble/hum.
            # 2) Band straddling 0.72*f0 (e.g. Sub/Body 40-220 Hz on Eb3=154 Hz or C4=258 Hz):
            #    compare only the harmonic portion [0.72*f0, fhi] when >55% of take power is sub-f0!
            sub_f0_rumble = False
            if f0 is not None and f0 > 0 and pkey in ("ring", "tail"):
                f_cut = 0.72 * f0
                if fhi <= f_cut:
                    sub_f0_rumble = True
                elif flo < f_cut < fhi:
                    split_r = sub_f0_power_share(xr, ar, fsr, t0, t1, flo, fhi, f_cut)
                    split_c = sub_f0_power_share(xc_m, ac, fsc, t0, t1, flo, fhi, f_cut)
                    if split_r is not None and split_r[0] >= 0.55:
                        dr = float(db_pow(split_r[1]))
                        if split_c is not None:
                            dc = float(db_pow(split_c[1]))
                        if dr < aud_floor_db:
                            sub_f0_rumble = True
            band_time_hiss[pkey][bkey] = is_hiss or sub_f0_rumble
            # Both below audibility floor -> inaudible, skip
            if max(dr, dc) < aud_floor_db:
                band_time[pkey][bkey] = None
                band_time_ref[pkey][bkey] = None
                band_time_cand[pkey][bkey] = None
                continue
            dr_c = max(dr, aud_floor_db)
            dc_c = max(dc, aud_floor_db)
            band_time_ref[pkey][bkey] = None if (is_hiss or sub_f0_rumble) else round(dr_c - take_peak_db, 2)
            band_time_cand[pkey][bkey] = round(dc_c - take_peak_db, 2)
            diff = dc_c - dr_c
            # If take is down in recording hiss or sub-f0 room rumble, never penalize candidate deficit!
            if (is_hiss or sub_f0_rumble) and diff < 0.0:
                band_time[pkey][bkey] = 0.0
                continue
            band_time[pkey][bkey] = round(diff, 2)
            # Track worst audible cell (skip 12-20 kHz air for single-note BLOCK unless extreme)
            eff = abs(diff) if bkey != "air" else abs(diff) * 0.5
            if eff > worst_bt[0]:
                worst_bt = (eff, (bkey, blabel, pkey, plabel, diff, flo, fhi, t0, t1))

    if worst_bt[1] is not None:
        _, (bkey, blabel, pkey, plabel, diff, flo, fhi, t0, t1) = worst_bt
        if abs(diff) >= BAND_WARN_DB:
            sev = "BLOCK" if abs(diff) >= BAND_BLOCK_DB and bkey != "air" else "WARN"
            dir_w = "too loud" if diff > 0 else "too weak"
            add(
                "BAND_BALANCE",
                sev,
                f"{blabel} {dir_w} by {diff:+.1f} dB in {plabel}",
                band=bkey,
                phase=pkey,
                diff_db=round(diff, 1),
                t0=t0,
                t1=t1,
                f_lo=flo,
                f_hi=fhi,
            )

    # --- 4. Buzz / Off-Harmonic Texture, Nasality ("sitar"), & Pitch ---
    pitch_info: dict[str, float | None] = {"f0_nom": f0, "f0_ref": None, "f0_cand": None, "cents": None, "B_ref": None}
    nasal_info: dict[str, float | None] = {"ref_db": None, "cand_db": None, "diff_db": None}
    buzz_info: dict[str, float | None] = {}
    f0_use = f0
    B_r_use = 0.0
    B_c_use = 0.0
    if f0 is not None and f0 > 0:
        f0_r, B_r, parts_r = estimate_partials_and_B(xr, ar, fsr, f0)
        f0_c, B_c, parts_c = estimate_partials_and_B(xc_m, ac, fsc, f0)
        f0_use, B_r_use, B_c_use = f0_r, B_r, B_c
        # Compare pitch on partials 2..6 (ear's pitch, immune to body-mode pull on f0)
        rmap = {n: hz for n, hz, _ in parts_r}
        cmap = {n: hz for n, hz, _ in parts_c}
        c26 = [1200.0 * math.log2(cmap[n] / rmap[n]) for n in range(2, 7) if n in rmap and n in cmap]
        if c26:
            cents_err = float(np.median(c26))
        elif f0_r > 0 and f0_c > 0:
            cents_err = 1200.0 * math.log2(f0_c / f0_r)
        else:
            cents_err = 0.0
        f0_pull = (1200.0 * math.log2(cmap[1] / rmap[1])) if (1 in rmap and 1 in cmap) else None
        pitch_info = {
            "f0_nom": round(f0, 2),
            "f0_ref": round(f0_r, 2),
            "f0_cand": round(f0_c, 2),
            "cents": round(cents_err, 1),
            "f0_pull_cents": round(f0_pull, 1) if f0_pull is not None else None,
            "B_ref": round(B_r, 6),
        }
        if abs(cents_err) >= PITCH_WARN_CENTS:
            sev = "BLOCK" if abs(cents_err) >= PITCH_BLOCK_CENTS else "WARN"
            add(
                "PITCH_ERROR",
                sev,
                f"Partials 2-6 off pitch by {cents_err:+.1f} cents (model {f0_c:.1f} vs take {f0_r:.1f} Hz)",
                cents=round(cents_err, 1),
                t0=0.05,
                t1=0.6,
                f_lo=max(30.0, 0.5 * f0),
                f_hi=min(6000.0, 8.0 * f0),
            )

        # Nasality: harmonics 3..8 power minus harmonics 1..2 power over 0.05-0.6 s
        def nasal_db(parts: list[tuple[int, float, float]]) -> float | None:
            pmap = {n: 10.0 ** (lv / 10.0) for n, _, lv in parts}
            low = sum(pmap.get(n, 0.0) for n in (1, 2))
            mid = sum(pmap.get(n, 0.0) for n in range(3, 9))
            if low <= 0 or mid <= 0:
                return None
            return float(10.0 * math.log10(mid / low))

        nr_db, nc_db = nasal_db(parts_r), nasal_db(parts_c)
        if nr_db is not None and nc_db is not None:
            ndiff = nc_db - nr_db
            nasal_info = {"ref_db": round(nr_db, 1), "cand_db": round(nc_db, 1), "diff_db": round(ndiff, 1)}
            if ndiff >= NASAL_WARN_DB:
                sev = "BLOCK" if ndiff >= NASAL_BLOCK_DB else "WARN"
                add(
                    "NASAL_SITAR",
                    sev,
                    f"Nasal/sitar balance: harmonics 3-8 vs 1-2 is {ndiff:+.1f} dB over take (model {nc_db:+.1f} vs take {nr_db:+.1f} dB)",
                    diff_db=round(ndiff, 1),
                    t0=0.05,
                    t1=0.6,
                    f_lo=max(40.0, 0.8 * f0),
                    f_hi=min(8000.0, 10.0 * f0),
                )

        # On-partial vs off-harmonic split using EACH signal's OWN (f0, B) so slight stiffness
        # differences on clean high partials never leak into off-harmonic buzz!
        ref_pk_db = float(db(np.max(np.abs(xr[ar:min(len(xr), ar + int(0.5 * fsr))]))))
        for wname, t0, t1 in (("attack", 0.010, 0.120), ("ring", 0.120, 0.850)):
            for bname, flo, fhi in (("1-5k", 1000.0, 5000.0), ("5-12k", 5000.0, 12000.0)):
                sr = on_off_harmonic_split(xr, ar, fsr, f0_r, B_r, t0, t1, flo, fhi)
                sc = on_off_harmonic_split(xc_m, ac, fsc, f0_c, B_c, t0, t1, flo, fhi)
                if sr is None or sc is None:
                    continue
                on_r, off_r = sr
                on_c, off_c = sc
                off_c_rel = off_c - ref_pk_db
                off_r_rel = off_r - ref_pk_db
                off_diff = off_c - off_r
                key = f"{wname}_{bname}_off_diff_db"
                buzz_info[key] = round(off_diff, 1)
                buzz_info[f"{wname}_{bname}_off_cand_rel_db"] = round(off_c_rel, 1)
                # Excess off-harmonic energy -> buzz / rattle / wash
                if off_c_rel >= BUZZ_FLOOR_DB and off_diff >= BUZZ_WARN_DB:
                    sev = "BLOCK" if off_diff >= BUZZ_BLOCK_DB else "WARN"
                    add(
                        "UNWANTED_BUZZ",
                        sev,
                        f"Off-harmonic buzz/rattle/wash in {bname} ({int(t0*1000)}-{int(t1*1000)} ms): {off_diff:+.1f} dB over take ({off_c_rel:.0f} dB re peak)",
                        window=wname,
                        band=bname,
                        diff_db=round(off_diff, 1),
                        t0=t0,
                        t1=t1,
                        f_lo=flo,
                        f_hi=fhi,
                    )
                # Deficit of off-harmonic attack texture -> sterile / electric piano
                if wname == "attack" and bname == "1-5k" and off_r_rel >= STERILE_REF_MIN_DB and off_diff <= STERILE_WARN_DB:
                    add(
                        "STERILE_ATTACK",
                        "WARN",
                        f"Missing natural attack noise/texture in 1-5 kHz (10-120 ms): {off_diff:+.1f} dB under take (too clean/sterile)",
                        diff_db=round(off_diff, 1),
                        t0=t0,
                        t1=t1,
                        f_lo=flo,
                        f_hi=fhi,
                    )

    # --- Periodic f0-pulsed HF buzz (phase-locked waveguide corner / sawtooth buzz in 2-10 kHz, 15-150 ms) ---
    def pulsed_hf_buzz_index(x: np.ndarray, a: int, fs: int, f0_hz: float) -> float | None:
        if f0_hz < 50.0 or f0_hz > 1200.0:
            return None
        i0 = a + int(0.015 * fs)
        i1 = a + int(0.150 * fs)
        if i1 > len(x) or i1 - i0 < max(64, int(3.0 * fs / f0_hz)):
            return None
        pk = float(np.max(np.abs(x[a:min(len(x), a + int(0.40 * fs))])))
        if pk <= 1e-9:
            return None
        # Bandpass a padded window to avoid edge transients, then slice [15, 150] ms
        p0 = max(0, i0 - int(0.010 * fs))
        p1 = min(len(x), i1 + int(0.010 * fs))
        hf_pad = bandpass_fft(x[p0:p1], fs, 2000.0, min(10000.0, 0.45 * fs))
        seg = hf_pad[(i0 - p0):(i1 - p0)]
        rms = float(np.sqrt(np.mean(seg * seg)))
        if db(rms) - db(pk) < -42.0:
            return None
        env = np.abs(seg)
        mean_env = float(np.mean(env))
        if mean_env <= 1e-12:
            return None
        win = np.hanning(len(env))
        spec = np.abs(np.fft.rfft((env - mean_env) * win))
        freqs = np.fft.rfftfreq(len(env), 1.0 / fs)
        m_f0 = (freqs >= 0.88 * f0_hz) & (freqs <= 1.12 * f0_hz)
        if not np.any(m_f0):
            return None
        return float(np.sqrt(np.sum(spec[m_f0] ** 2)) / (mean_env * len(env) * 0.25 + 1e-12))

    pulsed_buzz_info: dict[str, float | None] = {"ref": None, "cand": None, "diff": None}
    if f0_use is not None and f0_use > 0.0:
        pb_r = pulsed_hf_buzz_index(xr, ar, fsr, f0_use)
        pb_c = pulsed_hf_buzz_index(xc_m, ac, fsc, f0_use)
        if pb_r is not None and pb_c is not None:
            pb_diff = pb_c - pb_r
            pulsed_buzz_info = {"ref": round(pb_r, 3), "cand": round(pb_c, 3), "diff": round(pb_diff, 3)}
            if pb_c >= 0.45 and pb_diff >= 0.20:
                sev = "BLOCK" if (pb_c >= 0.55 and pb_diff >= 0.30) else "WARN"
                add(
                    "PULSED_HF_BUZZ",
                    sev,
                    f"Periodic f0-pulsed 2-10 kHz buzz (15-150 ms): mod={pb_c:.2f} vs take {pb_r:.2f} ({pb_diff:+.2f})",
                    diff_db=round(pb_diff * 20.0, 1),
                    t0=0.015,
                    t1=0.150,
                    f_lo=2000.0,
                    f_hi=10000.0,
                )

    # --- A-weighted Spectral Median in 300-18000 Hz over 10-120 ms (mirrors mxm-listening) ---
    # Catches "woody/dull, missing metallic sound" where A-weighted energy sits near 600-850 Hz
    # instead of 1400-2000 Hz even when a brief 0-10 ms onset click masks attack-burst checks.
    def a_weighted_median_hz(x: np.ndarray, anchor: int, fs: int) -> float | None:
        i0 = anchor + int(0.010 * fs)
        i1 = min(len(x), anchor + int(0.120 * fs))
        if i1 - i0 < int(0.040 * fs):
            return None
        seg = x[i0:i1] * np.hanning(i1 - i0)
        spec = np.abs(np.fft.rfft(seg)) ** 2
        freqs = np.fft.rfftfreq(len(seg), 1.0 / fs)
        m = (freqs >= 300.0) & (freqs <= min(18000.0, 0.45 * fs))
        if not np.any(m):
            return None
        f = freqs[m]
        p = spec[m]
        f2 = f * f
        ra_num = (12194.0 ** 2) * (f2 ** 2)
        ra_den = (f2 + 20.6 ** 2) * np.sqrt((f2 + 107.7 ** 2) * (f2 + 737.9 ** 2)) * (f2 + 12194.0 ** 2)
        aw = (ra_num / (ra_den + 1e-30)) ** 2
        w = p * aw
        total = float(np.sum(w))
        if total <= 1e-24:
            return None
        cdf = np.cumsum(w) / total
        idx = int(np.searchsorted(cdf, 0.5))
        return float(f[min(idx, len(f) - 1)])

    a_median_info: dict[str, float | None] = {"ref_hz": None, "cand_hz": None, "diff_oct": None}
    am_r = a_weighted_median_hz(xr, ar, fsr)
    am_c = a_weighted_median_hz(xc_m, ac, fsc)
    if am_r is not None and am_c is not None and am_r > 0.0 and am_c > 0.0:
        am_oct = float(math.log2(am_c / am_r))
        a_median_info = {"ref_hz": round(am_r, 1), "cand_hz": round(am_c, 1), "diff_oct": round(am_oct, 3)}
        if not take_cut and am_r >= 900.0 and am_oct <= -0.45:
            sev = "BLOCK" if am_oct <= -0.75 else "WARN"
            add(
                "LOW_METALLIC_CENTROID",
                sev,
                f"A-weighted resonance (10-120 ms, 300-18k Hz) sits too low: {am_c:.0f} Hz vs take {am_r:.0f} Hz ({am_oct:+.2f} oct)",
                diff_db=round(am_oct * 12.0, 1),
                t0=0.010,
                t1=0.120,
                f_lo=300.0,
                f_hi=8000.0,
            )

    # --- Both-ways Extra / Missing Tonal Lines (attack AND ring, pluck-notch aware) ---
    extra_attack = find_extra_lines(xr, ar, fsr, xc_m, ac, fsc, 0.01, 0.20, 200.0, 8000.0, f0_use, B_r_use, B_c_use)
    extra_ring = find_extra_lines(xr, ar, fsr, xc_m, ac, fsc, 0.20, min(1.20, dur_r - 0.02, dur_c - 0.02), 40.0, 8000.0, f0_use, B_r_use, B_c_use)
    for span_name, items, t0, t1 in (("attack", extra_attack, 0.01, 0.20), ("ring", extra_ring, 0.20, 1.20)):
        if not items:
            continue
        top = max(items, key=lambda d: d["score"])
        if top["who"] == "model":
            sev = "BLOCK" if top["diff_db"] >= EXTRA_LINE_DIFF_BLOCK_DB and top["rel_db"] > -22.0 else "WARN"
            rtxt = f" ({top['ratio']:.2f}x)" if top["ratio"] else ""
            add(
                "EXTRA_RESONANCE",
                sev,
                f"Model rings extra line at {top['hz']:.0f} Hz{rtxt} in {span_name}: +{top['diff_db']:.0f} dB over take ({top['rel_db']:.0f} dB re loudest)",
                hz=top["hz"],
                diff_db=top["diff_db"],
                t0=t0,
                t1=t1,
                f_lo=max(30.0, top["hz"] * 0.5),
                f_hi=min(12000.0, top["hz"] * 2.0),
            )
        else:
            if top["diff_db"] >= EXTRA_LINE_DIFF_BLOCK_DB and top["rel_db"] > -18.0:
                rtxt = f" ({top['ratio']:.2f}x)" if top["ratio"] else ""
                add(
                    "MISSING_LINE",
                    "WARN",
                    f"Missing take line at {top['hz']:.0f} Hz{rtxt} in {span_name}: -{top['diff_db']:.0f} dB under take ({top['rel_db']:.0f} dB re loudest)",
                    hz=top["hz"],
                    diff_db=-top["diff_db"],
                    t0=t0,
                    t1=t1,
                    f_lo=max(30.0, top["hz"] * 0.5),
                    f_hi=min(12000.0, top["hz"] * 2.0),
                )

    # --- 5. Envelope Shape: Swell ("chiuv" / whirling), Early Drop, Ring Decay ---
    env_summary = {}
    for bkey, blabel, flo, fhi in (
        ("low", "60-600 Hz", 60.0, 600.0),
        ("mid", "600-2000 Hz", 600.0, 2000.0),
        ("high", "2-8 kHz", 2000.0, 8000.0),
    ):
        er = band_envelope_metrics(xr, ar, fsr, flo, fhi, aud_floor_db)
        ec = band_envelope_metrics(xc_m, ac, fsc, flo, fhi, aud_floor_db)
        if er is None or ec is None:
            continue
        env_summary[bkey] = {"ref": er, "cand": ec}
        # Skip bands that are inaudible in BOTH take and model at the start
        if max(er["e_start_db"], ec["e_start_db"]) <= aud_floor_db + 6.0:
            continue
        # Swell ("chiuv"/whirling) check
        swell_excess = ec["swell_db"] - max(0.0, er["swell_db"])
        if ec["swell_db"] >= SWELL_WARN_DB and swell_excess >= SWELL_WARN_DB and ec["e_start_db"] > aud_floor_db + 3.0:
            sev = "BLOCK" if swell_excess >= SWELL_BLOCK_DB else "WARN"
            add(
                "SWELL_CHIUV",
                sev,
                f"Envelope swells +{ec['swell_db']:.1f} dB after attack in {blabel} (take {er['swell_db']:+.1f} dB)",
                band=bkey,
                diff_db=round(swell_excess, 1),
                t0=0.0,
                t1=0.8,
                f_lo=flo,
                f_hi=fhi,
            )
        # Early drop (15 -> 200 ms) mismatch (only when band is audible at 15-40 ms)
        if max(er["e_start_db"], ec["e_start_db"]) > aud_floor_db + 10.0 and math.isfinite(er["early_drop_db"]) and math.isfinite(ec["early_drop_db"]):
            ed_diff = ec["early_drop_db"] - er["early_drop_db"]
            # If candidate is already at the silence floor at 15-40 ms, its drop=0 is NOT "decays too slowly"!
            if ec["e_start_db"] <= aud_floor_db + 4.0 and ed_diff < 0.0:
                ed_diff = 0.0
            if er["e_start_db"] <= aud_floor_db + 4.0 and ed_diff > 0.0:
                ed_diff = 0.0
            if abs(ed_diff) >= EARLY_DROP_WARN_DB:
                sev = "BLOCK" if abs(ed_diff) >= EARLY_DROP_BLOCK_DB else "WARN"
                word = "decays too slowly early (15-200 ms)" if ed_diff < 0 else "drops too fast early (15-200 ms)"
                add(
                    "EARLY_DECAY",
                    sev,
                    f"{blabel} {word}: model drops {ec['early_drop_db']:.1f} dB vs take {er['early_drop_db']:.1f} dB",
                    band=bkey,
                    diff_db=round(-ed_diff, 1),
                    t0=0.0,
                    t1=0.35,
                    f_lo=flo,
                    f_hi=fhi,
                )
        # Ring decay (0.25 -> 1.2 s) mismatch (only when band is still audible at 0.25 s; mask take hiss!)
        b_hiss_keys = ("sub_body", "warmth") if bkey == "low" else (("nasal_mid",) if bkey == "mid" else ("presence", "brilliance"))
        hiss_floor = max(hiss_r.get(k, -120.0) for k in b_hiss_keys)
        ref_r1_in_hiss = math.isfinite(er["r1_db"]) and er["r1_db"] <= max(hiss_floor + HISS_MARGIN_DB + 3.0, aud_floor_db + 4.0)
        if max(er["r0_db"], ec["r0_db"]) > aud_floor_db + 10.0 and math.isfinite(er["ring_drop_db"]) and math.isfinite(ec["ring_drop_db"]):
            rd_diff = ec["ring_drop_db"] - er["ring_drop_db"]
            if ref_r1_in_hiss and rd_diff > 0.0:
                rd_diff = 0.0
            # If candidate is already at the silence floor at 0.25 s, its drop=0 is NOT "rings too long"!
            if ec["r0_db"] <= aud_floor_db + 4.0 and rd_diff < 0.0:
                rd_diff = 0.0
            if er["r0_db"] <= aud_floor_db + 4.0 and rd_diff > 0.0:
                rd_diff = 0.0
            if abs(rd_diff) >= RING_DECAY_WARN_DB:
                sev = "BLOCK" if abs(rd_diff) >= RING_DECAY_BLOCK_DB else "WARN"
                word = "rings too long" if rd_diff < 0 else "dies too fast"
                add(
                    "WRONG_DECAY",
                    sev,
                    f"{blabel} {word} (0.25-1.2 s): model drops {ec['ring_drop_db']:.1f} dB vs take {er['ring_drop_db']:.1f} dB",
                    band=bkey,
                    diff_db=round(-rd_diff, 1),
                    t0=0.1,
                    t1=1.5,
                    f_lo=flo,
                    f_hi=fhi,
                )
        # Secondary muted decay (140-200 ms -> 320-420 ms): catches two-stage palm-mute decay missed by single-slope models
        if (
            bkey == "low"
            and math.isfinite(er.get("mid_drop_db", float("nan")))
            and math.isfinite(ec.get("mid_drop_db", float("nan")))
            and er.get("m0_db", -120.0) > aud_floor_db + 12.0
            and er["mid_drop_db"] >= 14.0
            and (dur_r < 1.25 or (math.isfinite(er["early_drop_db"]) and er["mid_drop_db"] - er["early_drop_db"] >= 8.0))
        ):
            md_diff = ec["mid_drop_db"] - er["mid_drop_db"]
            if abs(md_diff) >= 8.0:
                sev = "BLOCK" if abs(md_diff) >= 14.0 else "WARN"
                word = "misses secondary mute decay" if md_diff < 0 else "secondary mute drops too fast"
                add(
                    "SECONDARY_DECAY",
                    sev,
                    f"{blabel} {word} (140-400 ms): model drops {ec['mid_drop_db']:.1f} dB vs take {er['mid_drop_db']:.1f} dB",
                    band=bkey,
                    diff_db=round(-md_diff, 1),
                    t0=0.05,
                    t1=0.50,
                    f_lo=flo,
                    f_hi=fhi,
                )

    # --- Per-take bass-hollow balance (40-220 Hz re 220-1600 Hz over 30-600 ms, low/mid notes < 320 Hz) ---
    def bass_hollow_index(x: np.ndarray, a: int, fs: int) -> float | None:
        if f0_use is not None and f0_use >= 320.0:
            return None
        bp = band_powers_in_window(x, a, fs, 0.03, min(0.60, (len(x) - a) / fs - 0.01))
        if bp is None:
            return None
        sub = bp["sub_body"]
        mid = sum(bp[k] for k in ("warmth", "nasal_mid") if math.isfinite(bp[k]))
        if not math.isfinite(sub) or sub <= 0 or mid <= 0:
            return None
        return float(10.0 * math.log10(sub / mid))

    bh_r = bass_hollow_index(xr, ar, fsr)
    bh_c = bass_hollow_index(xc_m, ac, fsc)
    bass_hollow_info: dict[str, float | None] = {
        "ref_db": round(bh_r, 1) if bh_r is not None else None,
        "cand_db": round(bh_c, 1) if bh_c is not None else None,
        "diff_db": round(bh_c - bh_r, 1) if (bh_r is not None and bh_c is not None) else None,
    }
    if bh_r is not None and bh_c is not None:
        bh_diff = bh_c - bh_r
        if bh_diff >= 6.0:
            sev = "BLOCK" if bh_diff >= 10.0 else "WARN"
            add(
                "BASS_HOLLOW",
                sev,
                f"Bass-hollow balance (40-220 Hz re 220-1600 Hz, 30-600 ms): {bh_diff:+.1f} dB over take (model {bh_c:+.1f} vs take {bh_r:+.1f} dB)",
                diff_db=round(bh_diff, 1),
                t0=0.03,
                t1=0.60,
                f_lo=40.0,
                f_hi=1600.0,
            )

    # --- Per-take brightness index (for cross-velocity contrast & tonal tilt) ---
    # Undefined when f0 >= 550 Hz: 40-600 Hz then holds only sub-f0 noise/thump rather than the fundamental.
    def bright_index(x: np.ndarray, a: int, fs: int) -> float | None:
        if f0_use is not None and f0_use >= 550.0:
            return None
        bp = band_powers_in_window(x, a, fs, 0.02, 0.25)
        if bp is None:
            return None
        low = sum(bp[k] for k in ("sub_body", "warmth") if math.isfinite(bp[k]))
        high = sum(bp[k] for k in ("presence", "brilliance") if math.isfinite(bp[k]))
        if low <= 0 or high <= 0:
            return None
        return float(10.0 * math.log10(high / low))

    br_r = bright_index(xr, ar, fsr)
    br_c = bright_index(xc_m, ac, fsc)

    verdict = "BLOCK" if any(f["severity"] == "BLOCK" for f in findings) else (
        "WARN" if findings else "PASS"
    )
    return {
        "row": row,
        "col": col,
        "label": f"{col} {row}".strip(),
        "register": register_of(f0_use, register),
        "reference": str(ref_path),
        "candidate": str(cand_path),
        "rates": [fsr, fsc],
        "level_offset_db": round(level_offset_db, 2),
        "anchor_ms": [round(ar / fsr * 1000.0, 2), round(ac / fsc * 1000.0, 2)],
        "take_cut": take_cut,
        "pre_onset_db": [round(pre_r, 1) if pre_r is not None else None,
                         round(pre_c, 1) if pre_c is not None else None],
        "attack": {"ref": {k: round(v, 2) for k, v in atk_r.items()}, "cand": {k: round(v, 2) for k, v in atk_c.items()}},
        "band_time": band_time,
        "band_time_ref": band_time_ref,
        "band_time_cand": band_time_cand,
        "_band_time_masked": band_time_hiss,
        "pitch": pitch_info,
        "nasal": nasal_info,
        "buzz": buzz_info,
        "pulsed_buzz": pulsed_buzz_info,
        "a_median": a_median_info,
        "brightness_db": {"ref": round(br_r, 2) if br_r is not None else None,
                          "cand": round(br_c, 2) if br_c is not None else None},
        "bass_hollow_db": bass_hollow_info,
        "double_attack": double_attack_info,
        "verdict": verdict,
        "findings": findings,
    }


def _empty_result(row: str, col: str, f0: float | None, register: str | None, findings: list[dict]) -> dict:
    return {
        "row": row,
        "col": col,
        "label": f"{col} {row}".strip(),
        "register": register_of(f0, register),
        "take_cut": False,
        "verdict": "BLOCK",
        "findings": findings,
        "band_time": {},
        "band_time_ref": {},
        "band_time_cand": {},
        "attack": {},
        "pitch": {},
        "nasal": {},
        "buzz": {},
        "brightness_db": {},
    }


# -------------------------------------------------------------------------------------------------
# Neighbour-Law Mode (--law / --law-corpus): judge against nearby uncut takes' median & IQR
# -------------------------------------------------------------------------------------------------

_NOTE_SEMI = {
    "C": 0, "C#": 1, "DB": 1, "D": 2, "D#": 3, "EB": 3, "E": 4,
    "F": 5, "F#": 6, "GB": 6, "G": 7, "G#": 8, "AB": 8, "A": 9,
    "A#": 10, "BB": 10, "B": 11,
}
_DYN_TOKENS = {"ppp", "pp", "p", "mp", "mf", "f", "ff", "fff", "soft", "med", "medium", "loud", "hard"}
_LAW_CACHE_VERSION = 2


def note_to_midi(name: str) -> float | None:
    if not name:
        return None
    m = re.match(r"^\s*([A-Ga-g][#b]?)(-?\d)\s*$", name.strip())
    if not m:
        return None
    semi = _NOTE_SEMI.get(m.group(1).upper())
    if semi is None:
        return None
    return float(semi + 12 * (int(m.group(2)) + 1))


def take_midi(t: dict) -> float | None:
    f0 = t.get("pitch", {}).get("f0_nom") or t.get("pitch", {}).get("f0_ref")
    if f0 is not None and f0 > 0:
        return float(69.0 + 12.0 * math.log2(f0 / 440.0))
    return note_to_midi(t.get("col", ""))


def parse_corpus_wav_meta(path: Path) -> tuple[str, float] | None:
    """Infer (dynamic_row, midi) from a reference WAV filename (e.g. Guitar.ff.sulA.stereo.mono.Eb3.wav)."""
    tokens = [tok for tok in re.split(r"[._\-\s]+", path.stem) if tok]
    dyn = None
    midi = None
    for tok in tokens:
        tl = tok.lower()
        if dyn is None and tl in _DYN_TOKENS:
            dyn = tl
        m = note_to_midi(tok)
        if m is not None:
            midi = m  # prefer rightmost pitch token (e.g. ...mono.Eb3 over sulE)
    if dyn is None or midi is None:
        return None
    return dyn, midi


def parse_string_id(ref_path: str | Path | None) -> str | None:
    """Extract string number from a fretboard-indexed filename (e.g. '2-4.wav' or 'Bridge.2-4.wav' -> '2')."""
    if not ref_path:
        return None
    stem = Path(ref_path).stem
    tail = stem.rsplit(".", 1)[-1]
    m = re.match(r"^([1-9])-(\d{1,2})$", tail)
    return m.group(1) if m else None


def extract_ref_law_record(ref_path: str, f0: float | None, row: str, midi: float) -> dict | None:
    """Compute reference-only timbre/attack metrics for one corpus WAV; returns None if cut at onset."""
    try:
        xr, fsr = read_wav(ref_path)
    except Exception:
        return None
    if len(xr) < 128 or float(np.max(np.abs(xr))) < 1e-6:
        return None
    xr = strip_sub_audio(xr, fsr)
    ar, _ = find_anchor(xr, fsr)
    if is_take_cut(xr, ar, fsr):
        return None

    dur_r = (len(xr) - ar) / fsr
    atk_r = attack_metrics(xr, ar, fsr)
    hiss_r = estimate_noise_floor_bands(xr, ar, fsr)
    take_ref_bp = band_powers_in_window(xr, ar, fsr, 0.0, min(0.30, dur_r))
    lr = loudness_a_db(xr, ar, fsr)
    take_peak_db = float(db_pow(max((v for v in take_ref_bp.values() if math.isfinite(v)), default=1e-12))) if take_ref_bp else lr
    aud_floor_db = take_peak_db + FLOOR_REL_DB

    bt_ref: dict[str, dict[str, float | None]] = {}
    for pkey, _, t0, t1 in PHASES:
        bpr = band_powers_in_window(xr, ar, fsr, t0, t1)
        if bpr is None:
            continue
        bt_ref[pkey] = {}
        for bkey, _, flo, fhi in BANDS:
            pr = bpr[bkey]
            if not math.isfinite(pr):
                bt_ref[pkey][bkey] = None
                continue
            dr = float(db_pow(pr))
            is_hiss = dr <= hiss_r[bkey] + HISS_MARGIN_DB
            sub_f0 = False
            if f0 is not None and f0 > 0 and pkey in ("ring", "tail"):
                f_cut = 0.72 * f0
                if fhi <= f_cut:
                    sub_f0 = True
                elif flo < f_cut < fhi:
                    sp = sub_f0_power_share(xr, ar, fsr, t0, t1, flo, fhi, f_cut)
                    if sp is not None and sp[0] >= 0.55:
                        dr = float(db_pow(sp[1]))
                        if dr < aud_floor_db:
                            sub_f0 = True
            if is_hiss or sub_f0 or dr < aud_floor_db:
                bt_ref[pkey][bkey] = None
            else:
                bt_ref[pkey][bkey] = round(max(dr, aud_floor_db) - take_peak_db, 2)

    nasal_val = None
    if f0 is not None and f0 > 0:
        _, _, parts_r = estimate_partials_and_B(xr, ar, fsr, f0)
        pmap = {n: 10.0 ** (lv / 10.0) for n, _, lv in parts_r}
        low_p = sum(pmap.get(n, 0.0) for n in (1, 2))
        mid_p = sum(pmap.get(n, 0.0) for n in range(3, 9))
        if low_p > 0 and mid_p > 0:
            nasal_val = round(float(10.0 * math.log10(mid_p / low_p)), 2)

    bp_br = None if (f0 is not None and f0 >= 550.0) else band_powers_in_window(xr, ar, fsr, 0.02, 0.25)
    br_val = None
    if bp_br is not None:
        lo_p = sum(bp_br[k] for k in ("sub_body", "warmth") if math.isfinite(bp_br[k]))
        hi_p = sum(bp_br[k] for k in ("presence", "brilliance") if math.isfinite(bp_br[k]))
        if lo_p > 0 and hi_p > 0:
            br_val = round(float(10.0 * math.log10(hi_p / lo_p)), 2)

    return {
        "row": row.strip().lower(),
        "midi": round(midi, 2),
        "ref": str(Path(ref_path).resolve()),
        "punch_db": round(atk_r["punch_db"], 2) if "punch_db" in atk_r else None,
        "burst_2_5k_re_ring_db": round(atk_r["burst_2_5k_re_ring_db"], 2) if "burst_2_5k_re_ring_db" in atk_r else None,
        "burst_5_12k_re_ring_db": round(atk_r["burst_5_12k_re_ring_db"], 2) if "burst_5_12k_re_ring_db" in atk_r else None,
        "nasal_db": nasal_val,
        "brightness_db": br_val,
        "band_time_ref": bt_ref,
    }


def load_law_corpus(corpus_path: Path, cache_path: Path | None = None) -> list[dict]:
    """Load uncut reference records from a WAV directory or TSV manifest, with optional JSON cache."""
    corpus_path = corpus_path.resolve()
    items: list[tuple[str, float | None, str, float]] = []
    if corpus_path.is_dir():
        for p in sorted(corpus_path.glob("*.wav")):
            meta = parse_corpus_wav_meta(p)
            if meta is None:
                continue
            row, midi = meta
            f0 = 440.0 * (2.0 ** ((midi - 69.0) / 12.0))
            items.append((str(p), f0, row, midi))
    elif corpus_path.is_file():
        with open(corpus_path, encoding="utf-8", newline="") as f:
            reader = csv.DictReader(f, delimiter="\t")
            has_header = bool(reader.fieldnames and "reference" in reader.fieldnames and "row" in reader.fieldnames)
            if has_header:
                for r in reader:
                    ref = (r.get("reference") or "").strip()
                    row = (r.get("row") or "").strip()
                    col = (r.get("col") or "").strip()
                    if not ref or not row:
                        continue
                    p = (corpus_path.parent / ref).resolve() if not Path(ref).is_absolute() else Path(ref).resolve()
                    f0_s = (r.get("f0") or "").strip()
                    f0 = float(f0_s) if f0_s else None
                    midi = (69.0 + 12.0 * math.log2(f0 / 440.0)) if (f0 and f0 > 0) else note_to_midi(col)
                    if midi is None:
                        continue
                    if f0 is None:
                        f0 = 440.0 * (2.0 ** ((midi - 69.0) / 12.0))
                    items.append((str(p), f0, row, midi))
        if not has_header:
            # Headerless takes.tsv: name  note  strength  path  [vel  cents  string  fret  pickup  round]
            for line in corpus_path.read_text(encoding="utf-8").splitlines():
                if not line.strip() or line.lstrip().startswith("#"):
                    continue
                parts = line.split("\t")
                if len(parts) < 4:
                    continue
                _, note, strength, path_s = parts[:4]
                midi = note_to_midi(note)
                if midi is None:
                    continue
                pickup = parts[8].strip().lower() if len(parts) > 8 and parts[8].strip() else ""
                row = f"{pickup} {strength.strip().lower()}" if pickup else strength.strip().lower()
                cents = 0.0
                if len(parts) > 5 and parts[5].strip():
                    try:
                        cents = float(parts[5].strip())
                    except ValueError:
                        cents = 0.0
                f0 = 440.0 * (2.0 ** ((midi - 69.0 + cents / 100.0) / 12.0))
                p = (corpus_path.parent / path_s).resolve() if not Path(path_s).is_absolute() else Path(path_s).resolve()
                items.append((str(p), f0, row, midi))

    sig = {
        "v": _LAW_CACHE_VERSION,
        "corpus": str(corpus_path),
        "count": len(items),
        "newest_mtime": max((os.path.getmtime(p) for p, _, _, _ in items if os.path.exists(p)), default=0.0),
    }
    if cache_path is not None and cache_path.exists():
        try:
            cached = json.loads(cache_path.read_text(encoding="utf-8"))
            if cached.get("sig") == sig and isinstance(cached.get("records"), list):
                return cached["records"]
        except Exception:
            pass

    records = []
    for ref_p, f0, row, midi in items:
        rec = extract_ref_law_record(ref_p, f0, row, midi)
        if rec is not None:
            records.append(rec)

    if cache_path is not None:
        try:
            cache_path.parent.mkdir(parents=True, exist_ok=True)
            cache_path.write_text(json.dumps({"sig": sig, "records": records}), encoding="utf-8")
        except Exception:
            pass
    return records


def _med_hiqr(vals: list[float]) -> tuple[float, float] | None:
    clean = [v for v in vals if v is not None and math.isfinite(v)]
    if len(clean) < 2:
        return None
    arr = np.asarray(clean, dtype=np.float64)
    med = float(np.median(arr))
    q1, q3 = np.percentile(arr, [25.0, 75.0])
    hiqr = float(min(8.0, max(0.0, 0.5 * (q3 - q1))))
    return med, hiqr


def apply_neighbour_law(
    takes: list[dict],
    semitones: float = 3.5,
    corpus_records: list[dict] | None = None,
) -> dict:
    """Re-evaluate timbre/attack findings against the median (+/- spread) of uncut neighbour takes.

    Single-take recordings scatter +/-10 dB note-to-note (pluck angle, fret, player variation)
    and can contain outlier takes (e.g. Iowa's A2/A3/A4 ff) or cut takes. Comparing a general
    instrument model to the local neighbour law within +/-semitones removes single-take noise
    while keeping genuine model errors (dark attack, wrong brightness, wrong contrast) visible.
    """
    pool: list[dict] = []
    seen_refs: set[tuple[str, str]] = set()
    if corpus_records:
        for rec in corpus_records:
            pool.append(rec)
            seen_refs.add((rec["row"], rec.get("ref", "")))

    for t in takes:
        if t.get("take_cut"):
            continue
        midi = take_midi(t)
        row = t.get("row", "").strip().lower()
        ref_key = (row, str(Path(t["reference"]).resolve()) if t.get("reference") else "")
        if midi is None or not row or ref_key in seen_refs:
            continue
        seen_refs.add(ref_key)
        ar = t.get("attack", {}).get("ref", {})
        pool.append({
            "row": row,
            "midi": round(midi, 2),
            "ref": ref_key[1],
            "punch_db": ar.get("punch_db"),
            "burst_2_5k_re_ring_db": ar.get("burst_2_5k_re_ring_db"),
            "burst_5_12k_re_ring_db": ar.get("burst_5_12k_re_ring_db"),
            "nasal_db": t.get("nasal", {}).get("ref_db"),
            "brightness_db": t.get("brightness_db", {}).get("ref"),
            "band_time_ref": t.get("band_time_ref", {}),
        })

    applied_count = 0
    for t in takes:
        midi = take_midi(t)
        row = t.get("row", "").strip().lower()
        if midi is None or not row:
            continue
        used_st = semitones
        ref_str = parse_string_id(t.get("reference"))
        near: list[dict] = []
        if ref_str is not None:
            same_str = [r for r in pool if r["row"] == row and parse_string_id(r.get("ref")) == ref_str]
            cand_near = [r for r in same_str if abs(r["midi"] - midi) <= used_st]
            if len(cand_near) < 3 and len(same_str) >= 3:
                widen_st = max(semitones, 5.5)
                cand_w = [r for r in same_str if abs(r["midi"] - midi) <= widen_st]
                if len(cand_w) >= 3:
                    cand_near = cand_w
                    used_st = widen_st
            if len(cand_near) >= 3:
                near = cand_near
        if not near:
            near = [r for r in pool if r["row"] == row and abs(r["midi"] - midi) <= used_st]
        if len(near) < 3 and not corpus_records:
            # Sparse canary fallback: widen search window to find at least 3 neighbours
            used_st = max(semitones, 7.0)
            near = [r for r in pool if r["row"] == row and abs(r["midi"] - midi) <= used_st]
        if len(near) < 2:
            continue

        applied_count += 1
        law_ref: dict = {"n": len(near), "semitones": used_st}
        ac = t.get("attack", {}).get("cand", {})
        f0_use = t.get("pitch", {}).get("f0_ref") or t.get("pitch", {}).get("f0_nom")
        bt_masked = t.get("_band_time_masked", {})

        # Drop single-take timbre/attack findings that we are re-evaluating against the neighbour law
        replace_codes = {"ATTACK_PUNCH", "HF_BURST", "NASAL_SITAR", "BAND_BALANCE", "TONE_BRIGHTNESS"}
        new_findings = [f for f in t["findings"] if f["code"] not in replace_codes]

        def add_f(code: str, sev: str, msg: str, **extra):
            new_findings.append({"code": code, "severity": sev, "msg": msg, **extra})

        # 1. Attack punch vs neighbour law
        p_stat = _med_hiqr([r.get("punch_db") for r in near])
        if p_stat is not None:
            p_med, p_hiqr = p_stat
            law_ref["punch_db"] = round(p_med, 2)
            law_ref["punch_hiqr_db"] = round(p_hiqr, 2)
            if "punch_db" in ac:
                p_diff = ac["punch_db"] - p_med
                eff_hiqr = max(LAW_MIN_HIQR_DB, p_hiqr)
                w_thr = max(PUNCH_WARN_DB, 1.5 * eff_hiqr + 2.0)
                b_thr = max(PUNCH_BLOCK_DB, 2.0 * eff_hiqr + 4.0)
                if abs(p_diff) >= w_thr:
                    sev = "BLOCK" if abs(p_diff) >= b_thr else "WARN"
                    word = "too punchy/clicky" if p_diff > 0 else "missing attack punch"
                    add_f(
                        "ATTACK_PUNCH",
                        sev,
                        f"Attack punch (<1.6 kHz) {word}: model {ac['punch_db']:+.1f} dB vs law {p_med:+.1f} dB (n={len(near)}, ±{p_hiqr:.1f} dB, diff {p_diff:+.1f} dB)",
                        diff_db=round(p_diff, 1),
                        t0=0.0,
                        t1=0.06,
                        f_lo=60.0,
                        f_hi=1600.0,
                    )

        # 2. HF bursts (2-5k and 5-12k) vs neighbour law
        for key, label, flo, fhi in (
            ("burst_2_5k_re_ring_db", "2-5 kHz", 2000.0, 5000.0),
            ("burst_5_12k_re_ring_db", "5-12 kHz", 5000.0, 12000.0),
        ):
            b_stat = _med_hiqr([r.get(key) for r in near])
            if b_stat is None:
                continue
            b_med, b_hiqr = b_stat
            law_ref[key] = round(b_med, 2)
            if key in ac:
                b_diff = ac[key] - b_med
                eff_hiqr = max(LAW_MIN_HIQR_DB, b_hiqr)
                w_thr = max(ATTACK_BURST_WARN_DB, 1.5 * eff_hiqr + 2.0)
                b_thr = max(ATTACK_BURST_BLOCK_DB, 2.0 * eff_hiqr + 4.0)
                if abs(b_diff) >= w_thr:
                    sev = "BLOCK" if abs(b_diff) >= b_thr else "WARN"
                    word = "too harsh/bright" if b_diff > 0 else "missing attack click/snap"
                    add_f(
                        "HF_BURST",
                        sev,
                        f"Attack {label} burst {word}: model {ac[key]:+.1f} dB vs law {b_med:+.1f} dB (n={len(near)}, ±{b_hiqr:.1f} dB, diff {b_diff:+.1f} dB)",
                        band=label,
                        diff_db=round(b_diff, 1),
                        t0=0.0,
                        t1=0.04,
                        f_lo=flo,
                        f_hi=fhi,
                    )

        # 3. Nasality vs neighbour law
        n_stat = _med_hiqr([r.get("nasal_db") for r in near])
        nc_db = t.get("nasal", {}).get("cand_db")
        if n_stat is not None:
            n_med, n_hiqr = n_stat
            law_ref["nasal_db"] = round(n_med, 2)
            if nc_db is not None:
                ndiff = nc_db - n_med
                eff_hiqr = max(LAW_MIN_HIQR_DB, n_hiqr)
                w_thr = max(NASAL_WARN_DB, 1.5 * eff_hiqr + 2.0)
                b_thr = max(NASAL_BLOCK_DB, 2.0 * eff_hiqr + 4.0)
                if ndiff >= w_thr:
                    sev = "BLOCK" if ndiff >= b_thr else "WARN"
                    add_f(
                        "NASAL_SITAR",
                        sev,
                        f"Nasal/sitar balance: h3-8 vs h1-2 is {ndiff:+.1f} dB over law (model {nc_db:+.1f} vs law {n_med:+.1f} dB, n={len(near)})",
                        diff_db=round(ndiff, 1),
                        t0=0.05,
                        t1=0.6,
                        f_lo=max(40.0, 0.8 * (f0_use or 100.0)),
                        f_hi=min(8000.0, 10.0 * (f0_use or 100.0)),
                    )

        # 4. Brightness index law (for set-level velocity contrast + per-take tonal tilt)
        br_stat = _med_hiqr([r.get("brightness_db") for r in near])
        br_c = t.get("brightness_db", {}).get("cand")
        if br_stat is not None:
            br_med, br_hiqr = br_stat
            law_ref["brightness_db"] = round(br_med, 2)
            law_ref["brightness_hiqr_db"] = round(br_hiqr, 2)
            if br_c is not None:
                br_diff = br_c - br_med
                eff_hiqr = max(LAW_MIN_HIQR_DB, br_hiqr)
                w_thr = max(BRIGHT_TAKE_WARN_DB, 1.5 * eff_hiqr + 2.0)
                b_thr = max(BRIGHT_TAKE_BLOCK_DB, 2.0 * eff_hiqr + 4.0)
                if abs(br_diff) >= w_thr:
                    sev = "BLOCK" if abs(br_diff) >= b_thr else "WARN"
                    word = "brighter" if br_diff > 0 else "darker"
                    add_f(
                        "TONE_BRIGHTNESS",
                        sev,
                        f"Tone {word} than law by {br_diff:+.1f} dB (1.6-12k re 40-600 Hz, 20-250 ms: model {br_c:+.1f} vs law {br_med:+.1f} dB, n={len(near)}, ±{br_hiqr:.1f} dB)",
                        diff_db=round(br_diff, 1),
                        t0=0.02,
                        t1=0.25,
                        f_lo=40.0,
                        f_hi=12000.0,
                    )

        # 5. Band x Phase matrix vs neighbour law (updates t["band_time"] so register medians use law too)
        law_bt: dict[str, dict[str, float | None]] = {}
        bt_cand = t.get("band_time_cand", {})
        worst_bt = (0.0, None)
        for pkey, plabel, t0, t1 in PHASES:
            law_bt[pkey] = {}
            t.setdefault("band_time", {}).setdefault(pkey, {})
            for bkey, blabel, flo, fhi in BANDS:
                # Don't average neighbours across a fixed Hz band edge where f0 enters/leaves [flo, fhi]!
                # (e.g. C5=523 Hz inside 220-600 Hz must not form the law for Eb5=622 Hz above 600 Hz,
                # and A3=218 Hz sitting right on the 220 Hz edge shouldn't be judged against F#3=185 Hz.)
                if f0_use and f0_use > 0 and abs(f0_use - fhi) <= 0.05 * fhi:
                    law_bt[pkey][bkey] = None
                    continue
                if f0_use and f0_use > 0 and (fhi / 1.30 <= f0_use <= fhi * 1.30):
                    want_in = f0_use < fhi
                    band_near = [
                        r for r in near
                        if ((440.0 * (2.0 ** ((r["midi"] - 69.0) / 12.0))) < fhi) == want_in
                    ]
                else:
                    band_near = near
                stat = _med_hiqr([r.get("band_time_ref", {}).get(pkey, {}).get(bkey) for r in band_near])
                cand_v = bt_cand.get(pkey, {}).get(bkey)
                if stat is None or cand_v is None:
                    law_bt[pkey][bkey] = None
                    continue
                l_med, l_hiqr = stat
                law_bt[pkey][bkey] = round(l_med, 2)
                if l_med <= FLOOR_REL_DB + 2.0 and cand_v <= FLOOR_REL_DB + 2.0:
                    t["band_time"][pkey][bkey] = None
                    continue
                diff = cand_v - l_med
                is_masked = bool(bt_masked.get(pkey, {}).get(bkey))
                if f0_use and f0_use > 0 and pkey in ("early", "ring", "tail") and fhi <= 0.72 * f0_use:
                    is_masked = True
                if f0_use and f0_use > 0 and pkey in ("ring", "tail") and fhi <= 0.95 * f0_use:
                    is_masked = True
                if is_masked and diff < 0.0:
                    t["band_time"][pkey][bkey] = 0.0
                    continue
                t["band_time"][pkey][bkey] = round(diff, 2)
                eff_hiqr = max(LAW_MIN_HIQR_DB, l_hiqr)
                w_thr = max(BAND_WARN_DB, 1.5 * eff_hiqr + 2.0)
                b_thr = max(BAND_BLOCK_DB, 2.0 * eff_hiqr + 4.0)
                if abs(diff) >= w_thr:
                    eff = (abs(diff) - w_thr + 1.0) * (0.5 if bkey == "air" else 1.0)
                    if eff > worst_bt[0]:
                        worst_bt = (eff, (bkey, blabel, pkey, plabel, diff, l_hiqr, w_thr, b_thr, flo, fhi, t0, t1))

        if worst_bt[1] is not None:
            _, (bkey, blabel, pkey, plabel, diff, l_hiqr, w_thr, b_thr, flo, fhi, t0, t1) = worst_bt
            sev = "BLOCK" if abs(diff) >= b_thr and bkey != "air" else "WARN"
            dir_w = "too loud" if diff > 0 else "too weak"
            add_f(
                "BAND_BALANCE",
                sev,
                f"{blabel} {dir_w} by {diff:+.1f} dB vs law (n={len(near)}, ±{l_hiqr:.1f} dB) in {plabel}",
                band=bkey,
                phase=pkey,
                diff_db=round(diff, 1),
                t0=t0,
                t1=t1,
                f_lo=flo,
                f_hi=fhi,
            )

        law_ref["band_time"] = law_bt
        t["law_ref"] = law_ref
        t["findings"] = new_findings
        t["verdict"] = "BLOCK" if any(f["severity"] == "BLOCK" for f in new_findings) else (
            "WARN" if new_findings else "PASS"
        )

    return {
        "enabled": True,
        "semitones": semitones,
        "pool_size": len(pool),
        "applied_takes": applied_count,
    }


# -------------------------------------------------------------------------------------------------
# Set-level detectors: Velocity contrast + Register breakdown + Owner notes
# -------------------------------------------------------------------------------------------------

def analyse_velocity_contrast(takes: list[dict]) -> list[dict]:
    """Set-level cross-velocity timbre contrast (pp -> mf -> ff) and mid-layer leakage."""
    by_note: dict[tuple[str, str], list[tuple[tuple[int, str], dict]]] = {}
    for t in takes:
        if t["row"] and t["col"]:
            gv = split_row_group_and_velocity(t["row"])
            if gv is not None:
                group, vrank = gv
                by_note.setdefault((group, t["col"]), []).append((vrank, t))
    deltas_ref, deltas_cand = [], []
    burst_ref, burst_cand = [], []
    leak_mf_excess = []
    for (group, col), ranked in by_note.items():
        ranked.sort(key=lambda x: x[0])
        items = [x[1] for x in ranked]
        if len(items) < 2:
            continue
        soft, loud = items[0], items[-1]
        bs_r = soft.get("law_ref", {}).get("brightness_db")
        if bs_r is None:
            bs_r = soft.get("brightness_db", {}).get("ref")
        bl_r = loud.get("law_ref", {}).get("brightness_db")
        if bl_r is None:
            bl_r = loud.get("brightness_db", {}).get("ref")
        bs_c, bl_c = soft.get("brightness_db", {}).get("cand"), loud.get("brightness_db", {}).get("cand")
        if None not in (bs_r, bl_r, bs_c, bl_c):
            deltas_ref.append(bl_r - bs_r)
            deltas_cand.append(bl_c - bs_c)
        ar_s = soft.get("law_ref", {}).get("burst_5_12k_re_ring_db")
        if ar_s is None and not soft.get("take_cut"):
            ar_s = soft.get("attack", {}).get("ref", {}).get("burst_5_12k_re_ring_db")
        ar_l = loud.get("law_ref", {}).get("burst_5_12k_re_ring_db")
        if ar_l is None and not loud.get("take_cut"):
            ar_l = loud.get("attack", {}).get("ref", {}).get("burst_5_12k_re_ring_db")
        ac_s = soft.get("attack", {}).get("cand", {}).get("burst_5_12k_re_ring_db")
        ac_l = loud.get("attack", {}).get("cand", {}).get("burst_5_12k_re_ring_db")
        if None not in (ar_s, ar_l, ac_s, ac_l):
            burst_ref.append(ar_l - ar_s)
            burst_cand.append(ac_l - ac_s)
        # Mid-layer buzz leakage: if >=3 layers, check middle layer's 1-5 kHz off-harmonic excess
        if len(items) >= 3:
            mid = items[len(items) // 2]
            b_mid = mid.get("buzz", {}).get("attack_1-5k_off_diff_db")
            b_rel = mid.get("buzz", {}).get("attack_1-5k_off_cand_rel_db")
            if b_mid is not None and b_rel is not None and b_rel >= BUZZ_FLOOR_DB:
                leak_mf_excess.append((col, mid["row"], b_mid))

    out = []
    if len(deltas_ref) >= 2:
        med_r = float(np.median(deltas_ref))
        med_c = float(np.median(deltas_cand))
        miss = med_r - med_c
        if med_r >= VEL_MIN_REF_DB and miss >= VEL_WARN_MISS_DB:
            ratio = med_c / max(med_r, 0.1)
            sev = "BLOCK" if (miss >= VEL_BLOCK_MISS_DB or (med_r >= 6.0 and ratio < 0.35)) else "WARN"
            out.append({
                "code": "NO_VELOCITY_CONTRAST",
                "severity": sev,
                "msg": (
                    f"Soft-to-loud brightening too flat across {len(deltas_ref)} notes: "
                    f"model shifts {med_c:+.1f} dB vs takes {med_r:+.1f} dB (1.6-12 kHz re lows)"
                ),
                "ref_delta_db": round(med_r, 1),
                "cand_delta_db": round(med_c, 1),
            })
        elif med_c - med_r >= VEL_BLOCK_MISS_DB + 4.0:
            out.append({
                "code": "EXCESS_VELOCITY_BRIGHTENING",
                "severity": "WARN",
                "msg": (
                    f"Soft-to-loud brightening overshoots across {len(deltas_ref)} notes: "
                    f"model shifts {med_c:+.1f} dB vs takes {med_r:+.1f} dB"
                ),
                "ref_delta_db": round(med_r, 1),
                "cand_delta_db": round(med_c, 1),
            })

    if len(burst_ref) >= 2:
        br_r = float(np.median(burst_ref))
        br_c = float(np.median(burst_cand))
        miss = br_r - br_c
        if br_r >= 6.0 and miss >= 8.0:
            sev = "BLOCK" if miss >= 14.0 else "WARN"
            out.append({
                "code": "NO_VELOCITY_ATTACK_CONTRAST",
                "severity": sev,
                "msg": (
                    f"Soft-to-loud HF attack click (5-12 kHz) contrast missing: "
                    f"model shifts {br_c:+.1f} dB vs takes {br_r:+.1f} dB"
                ),
                "ref_delta_db": round(br_r, 1),
                "cand_delta_db": round(br_c, 1),
            })

    if leak_mf_excess:
        hot = [x for x in leak_mf_excess if x[2] >= LAYER_LEAK_WARN_DB]
        if len(hot) >= max(2, len(leak_mf_excess) // 3):
            worst = max(hot, key=lambda x: x[2])
            sev = "BLOCK" if worst[2] >= LAYER_LEAK_BLOCK_DB else "WARN"
            names = ", ".join(f"{c} {r} (+{d:.0f} dB)" for c, r, d in sorted(hot, key=lambda x: -x[2])[:4])
            out.append({
                "code": "LAYER_LEAKAGE",
                "severity": sev,
                "msg": f"Mid-layer buzz/harshness leaking into {len(hot)}/{len(leak_mf_excess)} notes: {names}",
            })
    return out


def analyse_registers(takes: list[dict]) -> tuple[dict, list[dict]]:
    """Aggregate Band x Phase medians and fault patterns per register (never hide in one global median)."""
    by_reg: dict[str, list[dict]] = {}
    for t in takes:
        by_reg.setdefault(t["register"], []).append(t)

    reg_stats: dict[str, dict] = {}
    findings: list[dict] = []
    for reg, items in by_reg.items():
        bt_med: dict[str, dict[str, float | None]] = {}
        for pkey, plabel, t0, t1 in PHASES:
            bt_med[pkey] = {}
            for bkey, blabel, flo, fhi in BANDS:
                vals = [t["band_time"].get(pkey, {}).get(bkey) for t in items]
                vals = [v for v in vals if v is not None and math.isfinite(v)]
                if not vals:
                    bt_med[pkey][bkey] = None
                    continue
                med = float(np.median(vals))
                bt_med[pkey][bkey] = round(med, 1)
                if len(vals) >= 2 and bkey != "air" and abs(med) >= REG_BAND_WARN_DB:
                    same_sign = sum(1 for v in vals if (v > 0) == (med > 0) and abs(v) >= REG_BAND_WARN_DB - 1.0)
                    if same_sign >= max(2, int(math.ceil(len(vals) * 0.6))):
                        f0s_reg = [
                            t.get("pitch", {}).get("f0_ref") or t.get("pitch", {}).get("f0_nom")
                            for t in items
                        ]
                        f0s_reg = [f for f in f0s_reg if f is not None and f > 0]
                        is_sub_f0_band = (
                            bool(f0s_reg)
                            and sum(1 for f in f0s_reg if fhi <= 0.72 * f) * 3 >= len(f0s_reg) * 2
                        )
                        sub_f0_excess_block = (
                            is_sub_f0_band
                            and med >= REG_SUBF0_BLOCK_DB
                            and same_sign * 3 >= len(vals) * 2
                        )
                        sev = "BLOCK" if (abs(med) >= REG_BAND_BLOCK_DB or sub_f0_excess_block) else "WARN"
                        dir_w = "too loud" if med > 0 else "too weak"
                        extra_note = " [sub-f0 cabinet/body excess]" if sub_f0_excess_block else ""
                        findings.append({
                            "code": "REGISTER_BREAKDOWN",
                            "severity": sev,
                            "register": reg,
                            "msg": f"[{reg}] {blabel} systematically {dir_w} ({med:+.1f} dB median, {same_sign}/{len(vals)} takes) in {plabel}{extra_note}",
                            "band": bkey,
                            "phase": pkey,
                            "diff_db": round(med, 1),
                        })

        # Roll up attack punch, 5-12k burst, nasality, brightness tilt, and buzz per register
        def med_of(fn):
            vs = [fn(t) for t in items]
            vs = [v for v in vs if v is not None and math.isfinite(v)]
            return round(float(np.median(vs)), 1) if vs else None

        def _atk_diff(t: dict, key: str) -> float | None:
            ac = t.get("attack", {}).get("cand", {})
            if key not in ac:
                return None
            lr_val = t.get("law_ref", {}).get(key)
            if lr_val is not None:
                return ac[key] - lr_val
            if t.get("take_cut"):
                return None
            ar = t.get("attack", {}).get("ref", {})
            return (ac[key] - ar[key]) if key in ar else None

        def _nasal_diff(t: dict) -> float | None:
            nc = t.get("nasal", {}).get("cand_db")
            ln = t.get("law_ref", {}).get("nasal_db")
            if nc is not None and ln is not None:
                return nc - ln
            return t.get("nasal", {}).get("diff_db")

        def _bright_diff(t: dict) -> float | None:
            bc = t.get("brightness_db", {}).get("cand")
            if bc is None:
                return None
            br = t.get("law_ref", {}).get("brightness_db")
            if br is None:
                br = t.get("brightness_db", {}).get("ref")
            return (bc - br) if br is not None else None

        b_diffs = [v for v in (_bright_diff(t) for t in items) if v is not None and math.isfinite(v)]
        if len(b_diffs) >= 2:
            b_med = float(np.median(b_diffs))
            if abs(b_med) >= BRIGHT_REG_WARN_DB:
                same_sign = sum(1 for v in b_diffs if (v > 0) == (b_med > 0) and abs(v) >= BRIGHT_REG_WARN_DB - 1.0)
                if same_sign >= max(2, int(math.ceil(len(b_diffs) * 0.6))):
                    sev = "BLOCK" if abs(b_med) >= BRIGHT_REG_BLOCK_DB else "WARN"
                    word = "brighter" if b_med > 0 else "darker"
                    findings.append({
                        "code": "TONE_BRIGHTNESS",
                        "severity": sev,
                        "register": reg,
                        "msg": f"[{reg}] Tone systematically {word} ({b_med:+.1f} dB median, {same_sign}/{len(b_diffs)} takes; 1.6-12 kHz re 40-600 Hz, 20-250 ms)",
                        "diff_db": round(b_med, 1),
                    })

        bh_diffs = [
            t.get("bass_hollow_db", {}).get("diff_db")
            for t in items
            if t.get("bass_hollow_db", {}).get("diff_db") is not None
        ]
        if len(bh_diffs) >= 2:
            bh_med = float(np.median(bh_diffs))
            if bh_med >= 5.0:
                same_sign = sum(1 for v in bh_diffs if v >= 4.0)
                if same_sign >= max(2, int(math.ceil(len(bh_diffs) * 0.6))):
                    sev = "BLOCK" if bh_med >= 8.0 else "WARN"
                    findings.append({
                        "code": "BASS_HOLLOW",
                        "severity": sev,
                        "register": reg,
                        "msg": f"[{reg}] Bass-hollow balance systematically excess ({bh_med:+.1f} dB median, {same_sign}/{len(bh_diffs)} takes; 40-220 Hz re 220-1600 Hz)",
                        "diff_db": round(bh_med, 1),
                    })

        reg_stats[reg] = {
            "count": len(items),
            "blocks": sum(1 for t in items if t["verdict"] == "BLOCK"),
            "warns": sum(1 for t in items if t["verdict"] == "WARN"),
            "punch_diff_db": med_of(lambda t: _atk_diff(t, "punch_db")),
            "burst_5_12k_diff_db": med_of(lambda t: _atk_diff(t, "burst_5_12k_re_ring_db")),
            "nasal_diff_db": med_of(_nasal_diff),
            "brightness_diff_db": med_of(_bright_diff),
            "buzz_attack_1_5k_db": med_of(lambda t: t.get("buzz", {}).get("attack_1-5k_off_diff_db")),
            "buzz_ring_1_5k_db": med_of(lambda t: t.get("buzz", {}).get("ring_1-5k_off_diff_db")),
            "band_time_median": bt_med,
        }
    # Keep top 12 register findings sorted by |diff_db|
    findings.sort(key=lambda f: (0 if f["severity"] == "BLOCK" else 1, -abs(f.get("diff_db", 0.0))))
    return reg_stats, findings[:12]


def evaluate_owner_notes(notes_path: Path, takes: list[dict], scope: str | None = None) -> list[dict]:
    """Evaluate permanent owner-note regression checks (generalized from drum_notes.tsv).

    TSV columns: id  take_match  kind  params  expect  limit  failed_run  passed_run  owner_words
    Supported kinds:
      band         lo=HZ,hi=HZ,t0=S,t1=S   (cand - ref band dB)
      attack_burst band=2-5k|5-12k         (cand - ref/law attack burst dB)
      punch        -                       (cand - ref/law <1.6kHz peak/ring dB)
      buzz         window=attack|ring,band=1-5k|5-12k
      nasal        -                       (cand - ref/law h3-8/h1-2 dB)
      brightness   -                       (cand - ref/law 1.6-12k re 40-600 Hz over 20-250 ms)
    Optional param: agg=worst|median (default worst), min_fail=N (default 1; fail when >=N matched takes exceed limit).
    expect: over (val <= +limit), under (val >= -limit), both (|val| <= limit)
    Optional `scope`: when set (e.g. 'strat' or 'nylon'), only evaluate rows whose id starts with
    `<scope>-` or `all-` (or has no '-'), so checks from other instruments never cross-fire.
    """
    scope_prefix = f"{scope.strip().lower()}-" if scope and scope.strip() else None
    results = []
    for raw in notes_path.read_text(encoding="utf-8").splitlines():
        if not raw.strip() or raw.lstrip().startswith("#"):
            continue
        cols = raw.split("\t")
        if len(cols) < 6:
            continue
        nid, match_pat, kind, params_s, expect, limit_s = cols[:6]
        if scope_prefix is not None:
            nid_l = nid.strip().lower()
            if "-" in nid_l and not (nid_l.startswith(scope_prefix) or nid_l.startswith("all-")):
                continue
        owner_words = cols[8] if len(cols) > 8 else ""
        limit = float(limit_s)
        params = dict(kv.split("=", 1) for kv in params_s.split(",") if "=" in kv)
        agg = params.get("agg", "worst").strip().lower()
        min_fail = max(1, int(params.get("min_fail", "1")))

        matched = [t for t in takes if match_pat == "*" or re.search(match_pat, t["label"], re.I)]
        if not matched:
            results.append({"id": nid, "status": "SKIP", "msg": f"No take matching '{match_pat}'", "words": owner_words})
            continue

        vals = []
        for t in matched:
            v = None
            law = t.get("law_ref", {})
            if kind == "band":
                t0, t1 = float(params["t0"]), float(params["t1"])
                if t.get("take_cut") and t0 < 0.015:
                    continue
                xr, fsr = read_wav(t["reference"])
                xc, fsc = read_wav(t["candidate"])
                xr, xc = strip_sub_audio(xr, fsr), strip_sub_audio(xc, fsc)
                ar, _ = find_anchor(xr, fsr)
                ac, _ = find_anchor(xc, fsc)
                gain = 10.0 ** ((loudness_a_db(xr, ar, fsr) - loudness_a_db(xc, ac, fsc)) / 20.0)
                xc = xc * gain
                lo, hi = float(params["lo"]), float(params["hi"])
                pr = band_power_slice(xr, ar, fsr, t0, t1, lo, hi)
                pc = band_power_slice(xc, ac, fsc, t0, t1, lo, hi)
                if pr is not None and pc is not None:
                    v = float(db_pow(pc) - db_pow(pr))
            elif kind == "attack_burst":
                b = params.get("band", "5-12k")
                k = "burst_2_5k_re_ring_db" if b == "2-5k" else "burst_5_12k_re_ring_db"
                ac = t.get("attack", {}).get("cand", {})
                if k in ac:
                    if law.get(k) is not None:
                        v = ac[k] - law[k]
                    elif not t.get("take_cut") and k in t.get("attack", {}).get("ref", {}):
                        v = ac[k] - t["attack"]["ref"][k]
            elif kind == "punch":
                ac = t.get("attack", {}).get("cand", {})
                if "punch_db" in ac:
                    if law.get("punch_db") is not None:
                        v = ac["punch_db"] - law["punch_db"]
                    elif not t.get("take_cut") and "punch_db" in t.get("attack", {}).get("ref", {}):
                        v = ac["punch_db"] - t["attack"]["ref"]["punch_db"]
            elif kind == "buzz":
                k = f"{params.get('window', 'attack')}_{params.get('band', '1-5k')}_off_diff_db"
                v = t.get("buzz", {}).get(k)
            elif kind == "nasal":
                nc = t.get("nasal", {}).get("cand_db")
                if nc is not None and law.get("nasal_db") is not None:
                    v = nc - law["nasal_db"]
                else:
                    v = t.get("nasal", {}).get("diff_db")
            elif kind == "brightness":
                bc = t.get("brightness_db", {}).get("cand")
                if bc is not None:
                    br = law.get("brightness_db") if law.get("brightness_db") is not None else t.get("brightness_db", {}).get("ref")
                    if br is not None:
                        v = bc - br
            elif kind == "bass_hollow":
                v = t.get("bass_hollow_db", {}).get("diff_db")
            elif kind == "double_attack":
                v = t.get("double_attack", {}).get("diff_db")
            elif kind == "pulsed_buzz":
                v = t.get("pulsed_buzz", {}).get("diff")
            elif kind == "a_median":
                v = t.get("a_median", {}).get("diff_oct")
            elif kind == "decay_window":
                lo, hi = float(params.get("lo", 60.0)), float(params.get("hi", 600.0))
                t0, t1 = float(params["t0"]), float(params["t1"])
                t2, t3 = float(params["t2"]), float(params["t3"])
                xr, fsr = read_wav(t["reference"])
                xc, fsc = read_wav(t["candidate"])
                xr, xc = strip_sub_audio(xr, fsr), strip_sub_audio(xc, fsc)
                ar, _ = find_anchor(xr, fsr)
                ac, _ = find_anchor(xc, fsc)
                def _win_drop(x, a, fs):
                    p1 = band_power_slice(x, a, fs, t0, t1, lo, hi)
                    p2 = band_power_slice(x, a, fs, t2, t3, lo, hi)
                    if p1 is None or p2 is None:
                        return None
                    return float(db_pow(p1) - db_pow(p2))
                dr, dc = _win_drop(xr, ar, fsr), _win_drop(xc, ac, fsc)
                if dr is not None and dc is not None:
                    v = dc - dr
            if v is not None and math.isfinite(v):
                vals.append((t["label"], v))

        if not vals:
            results.append({"id": nid, "status": "SKIP", "msg": "Not measurable", "words": owner_words})
            continue

        if agg == "median":
            val = float(np.median([x[1] for x in vals]))
            lbl = f"median({len(vals)})"
            if expect == "over":
                ok = val <= limit
            elif expect == "under":
                ok = val >= -limit
            else:
                ok = abs(val) <= limit
        else:
            if expect == "over":
                failing = [x for x in vals if x[1] > limit]
                worst_lbl, val = max(vals, key=lambda x: x[1])
            elif expect == "under":
                failing = [x for x in vals if x[1] < -limit]
                worst_lbl, val = min(vals, key=lambda x: x[1])
            else:
                failing = [x for x in vals if abs(x[1]) > limit]
                worst_lbl, val = max(vals, key=lambda x: abs(x[1]))
            ok = len(failing) < min_fail
            lbl = f"{len(failing)}/{len(vals)} (worst {worst_lbl})" if min_fail > 1 else worst_lbl

        results.append({
            "id": nid,
            "status": "PASS" if ok else "FAIL",
            "agg": f"min_fail={min_fail}" if (agg != "median" and min_fail > 1) else agg,
            "worst_take": lbl,
            "value": round(val, 1),
            "expect": f"{expect} {limit:g}" + (f" (min_fail={min_fail})" if min_fail > 1 and agg != "median" else ""),
            "words": owner_words,
        })
    return results


# -------------------------------------------------------------------------------------------------
# Manifest loading, zooms, reporting
# -------------------------------------------------------------------------------------------------

# -------------------------------------------------------------------------------------------------
# --yard: judged per key against a second real instrument (the owner, 2026-12-15)
# -------------------------------------------------------------------------------------------------

# A likeness detector's (warn, block), in the units its findings record: each detector's own per-take thresholds.
YARD_LIMITS = {
    "ATTACK_PUNCH": (PUNCH_WARN_DB, PUNCH_BLOCK_DB),
    "HF_BURST": (ATTACK_BURST_WARN_DB, ATTACK_BURST_BLOCK_DB),
    "LATE_HF_ATTACK": (LATE_HF_WARN_MS, LATE_HF_BLOCK_MS),
    "UNWANTED_BUZZ": (BUZZ_WARN_DB, BUZZ_BLOCK_DB),
    "STERILE_ATTACK": (-STERILE_WARN_DB, math.inf),
    "PULSED_HF_BUZZ": (4.0, 6.0),          # its diff_db is 20 x the pulse index: 0.20 and 0.30
    "NASAL_SITAR": (NASAL_WARN_DB, NASAL_BLOCK_DB),
    "LOW_METALLIC_CENTROID": (5.4, 9.0),   # its diff_db is 12 x octaves: 0.45 and 0.75
    "EXTRA_RESONANCE": (EXTRA_LINE_DIFF_WARN_DB, EXTRA_LINE_DIFF_BLOCK_DB),
    "MISSING_LINE": (EXTRA_LINE_DIFF_WARN_DB, EXTRA_LINE_DIFF_BLOCK_DB),
    "SWELL_CHIUV": (SWELL_WARN_DB, SWELL_BLOCK_DB),
    "EARLY_DECAY": (EARLY_DROP_WARN_DB, EARLY_DROP_BLOCK_DB),
    "WRONG_DECAY": (RING_DECAY_WARN_DB, RING_DECAY_BLOCK_DB),
    "SECONDARY_DECAY": (8.0, 14.0),
    "BASS_HOLLOW": (6.0, 10.0),
    "TONE_BRIGHTNESS": (BRIGHT_TAKE_WARN_DB, BRIGHT_TAKE_BLOCK_DB),
}
# Set-level findings that sum up the same likeness per register: judged again, per key and per register, with --yard.
YARD_SET_LIKENESS = {"REGISTER_BREAKDOWN", "BASS_HOLLOW", "TONE_BRIGHTNESS"}
SEV_RANK = {"PASS": 0, "WARN": 1, "BLOCK": 2}


def _grade(past: float, warn: float, block: float) -> str | None:
    return "BLOCK" if past >= block else ("WARN" if past >= warn else None)


def _size(f: dict) -> float | None:
    v = f.get("diff_db", f.get("diff_ms"))
    return abs(float(v)) if v is not None else None


def load_yard(path: Path) -> dict:
    p = path / "audit.json" if path.is_dir() else path
    return json.loads(p.read_text(encoding="utf-8"))


def judge_by_yard(takes: list[dict], yard: dict) -> tuple[dict, list[dict]]:
    """The candidate judged per key (sheet column) against a second real instrument: `yard` is the audit of the
    same sheets with that instrument's recording as the candidate, so it holds how far two real instruments
    differ on each take. One tone curve per recording (the row's first word: its room and microphones), the
    median of each band over all its takes and phases, is taken out of both band maps. Then, per key, a band
    cell or a likeness detector is the mean over the key's takes of how far it is from the takes (a take
    without that finding counting 0), less the same for the yard, and graded by the detector's own per-take
    thresholds; per register, the band cells likewise by the register thresholds. A finding of the
    candidate's own (a code outside YARD_LIMITS: clipping, a click, wrong pitch and the like) still blocks
    its take as without --yard. Each take's verdict becomes the worse of its own findings and its key's."""
    ytakes = {(t["col"], t["row"]): t for t in yard.get("takes", [])}
    missing = [t["label"] for t in takes if (t["col"], t["row"]) not in ytakes]
    if missing:
        raise SystemExit(f"audit: --yard lacks {len(missing)} take(s), e.g. {missing[0]}")
    pair = [(t, ytakes[(t["col"], t["row"])]) for t in takes]

    def group(t: dict) -> str:
        return t["row"].split()[0] if t["row"].split() else ""

    def curves(side: list[dict]) -> dict[tuple[str, str], float]:
        raw: dict[tuple[str, str], list[float]] = {}
        for t in side:
            for bands in t["band_time"].values():
                for b, v in bands.items():
                    if v is not None and b != "air" and math.isfinite(v):
                        raw.setdefault((group(t), b), []).append(v)
        return {k: float(np.median(v)) for k, v in raw.items()}

    mc, yc = curves([m for m, _ in pair]), curves([y for _, y in pair])

    def cell(t: dict, curve: dict, pkey: str, bkey: str) -> float | None:
        v = t["band_time"].get(pkey, {}).get(bkey)
        return None if v is None or not math.isfinite(v) else v - curve.get((group(t), bkey), 0.0)

    found: list[dict] = []
    key_verdict: dict[str, str] = {}
    for key in dict.fromkeys(t["col"] for t in takes):
        here = [(m, y) for m, y in pair if m["col"] == key]
        mine: list[dict] = []
        for pkey, plabel, t0, t1 in PHASES:
            for bkey, blabel, flo, fhi in BANDS:
                if bkey == "air":
                    continue
                both = [(cell(m, mc, pkey, bkey), cell(y, yc, pkey, bkey)) for m, y in here]
                both = [(abs(a), abs(b)) for a, b in both if a is not None and b is not None]
                if not both or len(both) * 2 < len(here):
                    continue
                m_, y_ = float(np.mean([a for a, _ in both])), float(np.mean([b for _, b in both]))
                sev = _grade(m_ - y_, BAND_WARN_DB, BAND_BLOCK_DB)
                if sev:
                    mine.append({
                        "code": "BAND_BALANCE", "severity": sev, "key": key, "band": bkey, "phase": pkey,
                        "msg": f"{key}: {blabel} in {plabel} {m_:.1f} dB from the takes, the other instrument {y_:.1f} ({m_ - y_:+.1f}; per key, tone curves out)",
                        "diff_db": round(m_ - y_, 1), "t0": t0, "t1": t1, "f_lo": flo, "f_hi": fhi,
                    })
        slots: dict[tuple, dict] = {}
        for i, (m, y) in enumerate(here):
            for side, t in (("mine", m), ("yard", y)):
                for f in t["findings"]:
                    size = _size(f)
                    if f["code"] not in YARD_LIMITS or size is None:
                        continue
                    s = slots.setdefault((f["code"], f.get("band"), f.get("phase"), f.get("window")),
                                         {"mine": [0.0] * len(here), "yard": [0.0] * len(here), "f": f})
                    s[side][i] = max(s[side][i], size)
        for (code, band, phase, window), s in slots.items():
            m_, y_ = float(np.mean(s["mine"])), float(np.mean(s["yard"]))
            sev = _grade(m_ - y_, *YARD_LIMITS[code])
            if sev:
                where = " ".join(str(x) for x in (band, phase, window) if x)
                mine.append({
                    "code": code, "severity": sev, "key": key,
                    "msg": f"{key}: {code}{' ' + where if where else ''} {m_:.1f} from the takes on average, the other instrument {y_:.1f} ({m_ - y_:+.1f}; per key)",
                    "diff_db": round(m_ - y_, 1),
                    **{k: s["f"][k] for k in ("band", "phase", "t0", "t1", "f_lo", "f_hi") if k in s["f"]},
                })
        key_verdict[key] = max((f["severity"] for f in mine), key=SEV_RANK.get, default="PASS")
        found += sorted(mine, key=lambda f: (-SEV_RANK[f["severity"]], -f["diff_db"]))

    for reg in dict.fromkeys(t["register"] for t in takes):
        here = [(m, y) for m, y in pair if m["register"] == reg]
        for pkey, plabel, t0, t1 in PHASES:
            for bkey, blabel, flo, fhi in BANDS:
                if bkey == "air":
                    continue
                both = [(cell(m, mc, pkey, bkey), cell(y, yc, pkey, bkey)) for m, y in here]
                both = [(abs(a), abs(b)) for a, b in both if a is not None and b is not None]
                if len(both) < 2 or len(both) * 2 < len(here):
                    continue
                # Unsigned, as per key: the yard judges each instrument as the other, so its signs cancel.
                m_, y_ = float(np.mean([a for a, _ in both])), float(np.mean([b for _, b in both]))
                sev = _grade(m_ - y_, REG_BAND_WARN_DB, REG_BAND_BLOCK_DB)
                if sev:
                    found.append({
                        "code": "REGISTER_BREAKDOWN", "severity": sev, "register": reg, "band": bkey, "phase": pkey,
                        "msg": f"[{reg}] {blabel} in {plabel} {m_:.1f} dB from the takes, the other instrument {y_:.1f} ({m_ - y_:+.1f}; tone curves out)",
                        "diff_db": round(m_ - y_, 1),
                        "keys": sorted({m["col"] for m, _ in here}),
                    })

    for t in takes:
        own = [f for f in t["findings"] if f["code"] not in YARD_LIMITS and f["code"] != "BAND_BALANCE"]
        t["verdict_per_take"] = t["verdict"]
        t["verdict"] = max([f["severity"] for f in own] + [key_verdict[t["col"]]], key=SEV_RANK.get)
    meta = {
        "enabled": True,
        "title": yard.get("title", ""),
        "keys": key_verdict,
        "curves": {f"{g} {b}": round(v, 1) for (g, b), v in sorted(mc.items())},
        "yard_curves": {f"{g} {b}": round(v, 1) for (g, b), v in sorted(yc.items())},
    }
    return meta, found


def load_sheets_manifest(path: Path) -> list[dict]:
    with open(path, encoding="utf-8", newline="") as f:
        rows = [r for r in csv.DictReader(f, delimiter="\t") if any((v or "").strip() for v in r.values())]
    base = path.resolve().parent
    out = []
    for r in rows:
        cand = (r.get("candidate") or "").strip()
        if not cand:
            continue
        ref = r["reference"].strip()
        resolve = lambda p: str((base / p).resolve()) if not Path(p).is_absolute() else p
        f0_s = (r.get("f0") or "").strip()
        out.append({
            "row": (r.get("row") or "").strip(),
            "col": (r.get("col") or "").strip(),
            "reference": resolve(ref),
            "candidate": resolve(cand),
            "f0": float(f0_s) if f0_s else None,
            "register": (r.get("register") or "").strip() or None,
        })
    return out


def load_takes_manifest(takes_tsv: Path, root: Path, run: str) -> list[dict]:
    """Compatibility loader for mxm-twf-synth's `takes.tsv <root> <run>` layout."""
    model_path = root / run / "model.json"
    f0s = {}
    if model_path.exists():
        for n in json.loads(model_path.read_text(encoding="utf-8")).get("notes", []):
            f0s[n["name"]] = float(n["f0"])
    out = []
    for line in takes_tsv.read_text(encoding="utf-8").splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        parts = line.split("\t")
        name, note, strength, path = parts[:4]
        render = root / run / "renders" / f"{name}.wav"
        if not render.exists():
            continue
        pickup = parts[8].strip().lower() if len(parts) > 8 and parts[8].strip() else ""
        row = f"{pickup} {strength.strip()}" if pickup else strength.strip()
        out.append({
            "row": row,
            "col": note,
            "reference": str(Path(path).resolve()) if Path(path).exists() else path,
            "candidate": str(render.resolve()),
            "f0": f0s.get(name),
            "register": None,
        })
    return out


def make_fault_zooms(takes: list[dict], out_dir: Path, count: int) -> list[Path]:
    """Invoke mxm-tools/sheets/sheets.py zoom on the top `count` worst faults."""
    sheets_py = Path(__file__).resolve().parents[1] / "sheets" / "sheets.py"
    if not sheets_py.exists() or count <= 0:
        return []
    ranked = []
    for t in takes:
        for f in t["findings"]:
            if "t0" not in f or "t1" not in f:
                continue
            prio = (0 if f["severity"] == "BLOCK" else 1, -abs(float(f.get("diff_db", f.get("diff_ms", f.get("cents", 0.0))))))
            ranked.append((prio, t, f))
    ranked.sort(key=lambda x: x[0])
    zoom_dir = out_dir / "fault-zooms"
    zoom_dir.mkdir(parents=True, exist_ok=True)
    paths: list[Path] = []
    seen = set()
    for _, t, f in ranked:
        key = (t["label"], f["code"])
        if key in seen:
            continue
        seen.add(key)
        slug = re.sub(r"[^A-Za-z0-9_-]+", "_", f"{len(paths)+1:02d}-{t['col']}-{t['row']}-{f['code']}").strip("_")
        out_png = zoom_dir / f"{slug}.png"
        t0 = max(0.0, float(f["t0"]))
        t1 = max(t0 + 0.02, float(f["t1"]))
        lo = max(20.0, float(f.get("f_lo", 40.0)))
        hi = min(20000.0, max(lo * 2.0, float(f.get("f_hi", 12000.0))))
        cmd = [
            sys.executable, "-E", "-P", str(sheets_py), "zoom",
            t["reference"], t["candidate"], str(out_png),
            "--from", f"{t0:g}", "--to", f"{t1:g}",
            "--lo", f"{lo:g}", "--hi", f"{hi:g}",
        ]
        anc = t.get("anchor_ms")
        if anc and len(anc) == 2 and anc[0] is not None and anc[1] is not None:
            cmd += ["--ref-on", f"{anc[0]:g}", "--cand-on", f"{anc[1]:g}"]
        f0 = t.get("pitch", {}).get("f0_ref") or t.get("pitch", {}).get("f0_nom")
        if f0:
            cmd += ["--f0", f"{f0:g}"]
        r = subprocess.run(cmd, capture_output=True, text=True)
        if r.returncode == 0 and out_png.exists():
            paths.append(out_png.resolve())
        if len(paths) >= count:
            break
    return paths


def compute_summary_metrics(takes: list[dict]) -> dict[str, float | None]:
    """Compact scalar progress metrics (MAE dB) so two BLOCKing runs can be compared at a glance."""
    bt_abs, punch_abs, burst_abs, buzz_pos = [], [], [], []
    for t in takes:
        for pkey in ("impact", "attack", "early", "ring"):
            for bkey, v in (t.get("band_time", {}).get(pkey) or {}).items():
                if bkey != "air" and v is not None and math.isfinite(v):
                    bt_abs.append(abs(v))
        ac = t.get("attack", {}).get("cand", {})
        ar = t.get("attack", {}).get("ref", {})
        lr = t.get("law_ref", {})
        for key, bucket in (("punch_db", punch_abs), ("burst_5_12k_re_ring_db", burst_abs)):
            if key not in ac:
                continue
            ref_v = lr.get(key)
            if ref_v is None and not t.get("take_cut"):
                ref_v = ar.get(key)
            if ref_v is not None and math.isfinite(ref_v):
                bucket.append(abs(ac[key] - ref_v))
        bz = t.get("buzz", {}).get("attack_1-5k_off_diff_db")
        if bz is not None and math.isfinite(bz):
            buzz_pos.append(max(0.0, bz))
    m = lambda xs: round(float(np.mean(xs)), 1) if xs else None
    return {
        "band_mae_db": m(bt_abs),
        "punch_mae_db": m(punch_abs),
        "burst_5_12k_mae_db": m(burst_abs),
        "buzz_1_5k_excess_db": m(buzz_pos),
    }


def render_markdown(report: dict, base_diff: list[str]) -> str:
    law = report.get("law") or {}
    law_note = ""
    if law.get("enabled"):
        law_note = f" *(neighbour law ±{law['semitones']:g} st, pool={law['pool_size']} uncut takes)*"
    cut_takes = sum(1 for t in report["takes"] if t.get("take_cut"))
    cut_note = f"; {cut_takes} cut takes" if cut_takes else ""
    sm = report.get("summary") or {}
    s_parts = []
    if sm.get("band_mae_db") is not None:
        s_parts.append(f"band MAE {sm['band_mae_db']:.1f} dB")
    if sm.get("punch_mae_db") is not None:
        s_parts.append(f"punch MAE {sm['punch_mae_db']:.1f} dB")
    if sm.get("burst_5_12k_mae_db") is not None:
        s_parts.append(f"5-12k burst MAE {sm['burst_5_12k_mae_db']:.1f} dB")
    if sm.get("buzz_1_5k_excess_db") is not None:
        s_parts.append(f"buzz 1-5k +{sm['buzz_1_5k_excess_db']:.1f} dB")
    lines = [
        f"# Audio Audit: {report['title']}",
        "",
        f"**Verdict: `{report['verdict']}`** — "
        f"{report['counts']['takes']} takes "
        f"({report['counts']['block_takes']} BLOCK, {report['counts']['warn_takes']} WARN, "
        f"{report['counts']['pass_takes']} PASS; "
        f"{len(report['set_findings'])} set-level findings{cut_note}).{law_note}",
    ]
    if s_parts:
        lines.append("**Progress MAE:** " + " · ".join(s_parts))
    yard = report.get("yard") or {}
    if yard.get("enabled"):
        lines.append(
            f"**Judged per key against the yard** (`{yard['title']}`; tone curves out): "
            + ", ".join(f"{k} `{v}`" for k, v in yard["keys"].items())
            + ". A take's own faults still block it; the per-take verdicts without the yard are `verdict_per_take`."
        )
    lines.append("")
    if report["set_findings"]:
        lines += ["## Set-Level & Register Findings (fix these first)", ""]
        for f in report["set_findings"]:
            lines.append(f"- **[{f['severity']}] `{f['code']}`**: {f['msg']}")
        lines.append("")

    if report["owner_notes"]:
        lines += ["## Owner Notes Regression Checks", ""]
        for n in report["owner_notes"]:
            extra = f" — *{n['words']}*" if n.get("words") else ""
            if n["status"] == "SKIP":
                lines.append(f"- `[SKIP]` `{n['id']}`: {n['msg']}{extra}")
            else:
                lines.append(
                    f"- **`[{n['status']}]` `{n['id']}`**: {n['worst_take']} = {n['value']:+.1f} "
                    f"(expect {n['expect']}){extra}"
                )
        lines.append("")

    lines += ["## Register Summary (medians, model minus take, dB)", ""]
    lines += [
        "| Register | Takes | BLOCK/WARN | Punch (<1.6k) | 5-12k Burst | Bright | Nasal (h3-8) | Buzz 1-5k (atk/ring) |",
        "|---|---:|---:|---:|---:|---:|---:|---:|",
    ]
    fmt = lambda v: "—" if v is None else f"{v:+.1f}"
    for reg, s in report["registers"].items():
        ba = fmt(s["buzz_attack_1_5k_db"])
        br = fmt(s["buzz_ring_1_5k_db"])
        lines.append(
            f"| {reg} | {s['count']} | {s['blocks']}/{s['warns']} | "
            f"{fmt(s['punch_diff_db'])} | {fmt(s['burst_5_12k_diff_db'])} | "
            f"{fmt(s.get('brightness_diff_db'))} | {fmt(s['nasal_diff_db'])} | {ba} / {br} |"
        )
    lines.append("")

    # Compact band x phase median table per register
    lines += ["### Auditory Band × Phase Medians (dB, model minus take)", ""]
    for reg, s in report["registers"].items():
        lines.append(f"**{reg}**")
        lines.append("")
        lines.append("| Band | 0-15 ms | 15-60 ms | 60-250 ms | 0.25-1.5 s | 1.5-3.0 s |")
        lines.append("|---|---:|---:|---:|---:|---:|")
        bt = s["band_time_median"]
        for bkey, blabel, _, _ in BANDS:
            vals = [fmt(bt.get(pkey, {}).get(bkey)) for pkey, _, _, _ in PHASES]
            lines.append(f"| {blabel} | " + " | ".join(vals) + " |")
        lines.append("")

    if base_diff:
        lines += ["## Changes vs Base Run", ""] + base_diff + [""]

    # Top individual findings across the set
    all_f = []
    for t in report["takes"]:
        for f in t["findings"]:
            mag = abs(float(f.get("diff_db", f.get("diff_ms", f.get("cents", 0.0)))))
            all_f.append((0 if f["severity"] == "BLOCK" else 1, -mag, t["label"], f))
    all_f.sort(key=lambda x: (x[0], x[1]))
    if all_f:
        lines += ["## Top Per-Take Findings", ""]
        for _, _, lbl, f in all_f[:25]:
            lines.append(f"- **[{f['severity']}] {lbl} `{f['code']}`**: {f['msg']}")
        lines.append("")

    lines += ["## Per-Take Verdict", ""]
    lines += ["| Take | Register | Verdict | Pitch (c) | Punch (dB) | 5-12k (dB) | Top Finding |",
              "|---|---|---|---:|---:|---:|---|"]
    for t in report["takes"]:
        pc = fmt(t.get("pitch", {}).get("cents"))
        ac, ar = t.get("attack", {}).get("cand", {}), t.get("attack", {}).get("ref", {})
        lr = t.get("law_ref", {})
        if "punch_db" in ac and lr.get("punch_db") is not None:
            pd = fmt(ac["punch_db"] - lr["punch_db"])
        elif t.get("take_cut"):
            pd = "cut"
        elif "punch_db" in ac and "punch_db" in ar:
            pd = fmt(ac["punch_db"] - ar["punch_db"])
        else:
            pd = "—"
        if "burst_5_12k_re_ring_db" in ac and lr.get("burst_5_12k_re_ring_db") is not None:
            bd = fmt(ac["burst_5_12k_re_ring_db"] - lr["burst_5_12k_re_ring_db"])
        elif t.get("take_cut"):
            bd = "cut"
        elif "burst_5_12k_re_ring_db" in ac and "burst_5_12k_re_ring_db" in ar:
            bd = fmt(ac["burst_5_12k_re_ring_db"] - ar["burst_5_12k_re_ring_db"])
        else:
            bd = "—"
        if t["findings"]:
            top = f"`{t['findings'][0]['code']}` {t['findings'][0]['msg']}"
            if t.get("take_cut"):
                top += " *(take cut at onset)*"
        elif t.get("take_cut"):
            top = "clean *(take cut at onset; law ref)*" if lr else "take cut at onset *(attack skipped)*"
        else:
            top = "clean"
        lines.append(f"| {t['label']} | {t['register']} | {t['verdict']} | {pc} | {pd} | {bd} | {top} |")
    lines.append("")
    return "\n".join(lines)


def diff_against_base(report: dict, base_path: Path) -> list[str]:
    p = base_path / "audit.json" if base_path.is_dir() else base_path
    if not p.exists():
        return []
    base = json.loads(p.read_text(encoding="utf-8"))
    lines = [
        f"Base `{base.get('title', p.parent.name)}`: verdict `{base['verdict']}` → **`{report['verdict']}`**, "
        f"BLOCK takes {base['counts']['block_takes']} → **{report['counts']['block_takes']}**, "
        f"WARN takes {base['counts']['warn_takes']} → **{report['counts']['warn_takes']}**."
    ]
    bs, rs = base.get("summary") or {}, report.get("summary") or {}
    deltas = []
    for k, lbl in (("band_mae_db", "band MAE"), ("punch_mae_db", "punch MAE"), ("burst_5_12k_mae_db", "5-12k burst MAE")):
        if bs.get(k) is not None and rs.get(k) is not None:
            deltas.append(f"{lbl} {bs[k]:.1f} → **{rs[k]:.1f} dB**")
    if deltas:
        lines.append("Metrics: " + " · ".join(deltas))
    b_map = {t["label"]: t for t in base.get("takes", [])}
    rank = {"PASS": 0, "WARN": 1, "BLOCK": 2}
    worse, better = [], []
    for t in report["takes"]:
        bt = b_map.get(t["label"])
        if not bt:
            continue
        d = rank[t["verdict"]] - rank[bt["verdict"]]
        if d > 0:
            worse.append(f"- Regressed: **{t['label']}** `{bt['verdict']}` → `{t['verdict']}`")
        elif d < 0:
            better.append(f"- Improved: **{t['label']}** `{bt['verdict']}` → `{t['verdict']}`")
    lines += worse[:10] + better[:10]
    return lines


def run_audit(
    entries: list[dict],
    out_dir: Path,
    title: str,
    base: Path | None = None,
    notes: Path | None = None,
    zooms: int = 0,
    law: bool = False,
    law_semitones: float = 3.5,
    law_corpus: Path | None = None,
    law_cache: Path | None = None,
    notes_scope: str | None = None,
    yard: dict | None = None,
) -> tuple[dict, list[Path]]:
    out_dir.mkdir(parents=True, exist_ok=True)
    takes = [
        audit_pair(e["reference"], e["candidate"], e["f0"], e["row"], e["col"], e["register"])
        for e in entries
    ]
    law_meta: dict = {"enabled": False}
    if law or law_corpus is not None:
        corpus_records = None
        if law_corpus is not None:
            cache_p = law_cache if law_cache is not None else (out_dir / ".law_cache.json")
            corpus_records = load_law_corpus(law_corpus, cache_p)
        law_meta = apply_neighbour_law(takes, semitones=law_semitones, corpus_records=corpus_records)

    vel_findings = analyse_velocity_contrast(takes)
    reg_stats, reg_findings = analyse_registers(takes)
    owner_notes = evaluate_owner_notes(notes, takes, scope=notes_scope) if notes and notes.exists() else []
    owner_note_blocks = []
    for n in owner_notes:
        if n["status"] == "FAIL":
            owner_note_blocks.append({
                "code": f"OWNER_NOTE:{n['id']}",
                "severity": "BLOCK",
                "msg": f"Owner regression check '{n['id']}' failed on {n['worst_take']} ({n['value']:+.1f}, expect {n['expect']}): {n['words']}",
            })
    yard_meta: dict = {"enabled": False}
    if yard is not None:
        # Per key against the yard; the plain register sums of the same likeness stay in the report, uncounted.
        yard_meta, yard_findings = judge_by_yard(takes, yard)
        yard_meta["plain_set_findings"] = [f for f in reg_findings if f["code"] in YARD_SET_LIKENESS]
        reg_findings = [f for f in reg_findings if f["code"] not in YARD_SET_LIKENESS] + yard_findings
    set_findings = owner_note_blocks + vel_findings + reg_findings

    # Strip internal scratch keys before serializing
    for t in takes:
        t.pop("_band_time_masked", None)

    block_takes = sum(1 for t in takes if t["verdict"] == "BLOCK")
    warn_takes = sum(1 for t in takes if t["verdict"] == "WARN")
    pass_takes = sum(1 for t in takes if t["verdict"] == "PASS")
    any_block = block_takes > 0 or any(f["severity"] == "BLOCK" for f in set_findings)
    any_warn = warn_takes > 0 or any(f["severity"] == "WARN" for f in set_findings)
    verdict = "BLOCK" if any_block else ("WARN" if any_warn else "PASS")

    report = {
        "schema": 1,
        "title": title,
        "verdict": verdict,
        "law": law_meta,
        "yard": yard_meta,
        "summary": compute_summary_metrics(takes),
        "counts": {
            "takes": len(takes),
            "block_takes": block_takes,
            "warn_takes": warn_takes,
            "pass_takes": pass_takes,
            "set_blocks": sum(1 for f in set_findings if f["severity"] == "BLOCK"),
            "set_warns": sum(1 for f in set_findings if f["severity"] == "WARN"),
        },
        "set_findings": set_findings,
        "owner_notes": owner_notes,
        "registers": reg_stats,
        "takes": takes,
    }
    base_diff = diff_against_base(report, base) if base else []
    md_text = render_markdown(report, base_diff)

    json_path = out_dir / "audit.json"
    md_path = out_dir / "audit.md"
    json_path.write_text(json.dumps(report, indent=1), encoding="utf-8")
    md_path.write_text(md_text, encoding="utf-8")

    zoom_paths = make_fault_zooms(takes, out_dir, zooms) if zooms > 0 else []
    return report, [md_path.resolve()] + zoom_paths


# -------------------------------------------------------------------------------------------------
# CLI
# -------------------------------------------------------------------------------------------------

def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Shared MXM audio audit & pre-page gate")
    ap.add_argument("positional", nargs="*", help="<sheets.tsv> <out_dir>, or with --takes: <takes.tsv> <root> <run>")
    ap.add_argument("--takes", action="store_true", help="Compatibility mode: <takes.tsv> <root> <run>")
    ap.add_argument("--base", type=Path, help="Previous run directory or audit.json")
    ap.add_argument("--notes", type=Path, help="Permanent owner_notes.tsv regression checks")
    ap.add_argument("--notes-scope", default=None, help="Only evaluate owner_notes.tsv rows with this prefix (e.g. 'nylon', 'strat')")
    ap.add_argument("--law", action="store_true", help="Judge timbre/attack against median (+/- spread) of uncut neighbour takes")
    ap.add_argument("--law-semitones", type=float, default=3.5, help="Half-width in semitones for --law (default 3.5)")
    ap.add_argument("--law-corpus", type=Path, help="External reference WAV dir or TSV for --law (implies --law)")
    ap.add_argument("--law-cache", type=Path, help="Optional JSON cache path for --law-corpus")
    ap.add_argument("--yard", type=Path, help="Audit (or its folder) of the same sheets with a second real instrument as the candidate: judge per key against it")
    ap.add_argument("--zooms", type=int, nargs="?", const=3, default=0, help="Auto-zoom top N faults via sheets.py")
    ap.add_argument("--title", default="")
    ap.add_argument("--no-fail", action="store_true", help="Exit 0 even when BLOCK faults exist")
    ap.add_argument("--selftest", action="store_true", help="Run synthetic unit self-test")
    args = ap.parse_args(argv)

    if args.selftest:
        # Delegate to test_audit.py beside this script
        r = subprocess.run([sys.executable, "-m", "unittest", "test_audit"], cwd=Path(__file__).resolve().parent)
        return r.returncode

    guard_heavy("audit", max_gib=8, allow_reexec=(argv is None))

    if args.takes:
        if len(args.positional) != 3:
            ap.error("--takes requires <takes.tsv> <root> <run>")
        takes_tsv, root, run = Path(args.positional[0]), Path(args.positional[1]), args.positional[2]
        entries = load_takes_manifest(takes_tsv, root, run)
        out_dir = root / run
        title = args.title or run
    else:
        if len(args.positional) != 2:
            ap.error("Requires <sheets.tsv> <out_dir>")
        manifest, out_dir = Path(args.positional[0]), Path(args.positional[1])
        entries = load_sheets_manifest(manifest)
        title = args.title or out_dir.name

    if not entries:
        sys.exit("audit: no reference/candidate pairs found in manifest")

    report, look_paths = run_audit(
        entries,
        out_dir,
        title,
        args.base,
        args.notes,
        args.zooms,
        law=args.law,
        law_semitones=args.law_semitones,
        law_corpus=args.law_corpus,
        law_cache=args.law_cache,
        notes_scope=args.notes_scope,
        yard=load_yard(args.yard) if args.yard else None,
    )
    sm = report.get("summary") or {}
    sm_str = ""
    if sm.get("band_mae_db") is not None or sm.get("burst_5_12k_mae_db") is not None:
        parts = []
        if sm.get("band_mae_db") is not None:
            parts.append(f"band {sm['band_mae_db']:.1f}")
        if sm.get("punch_mae_db") is not None:
            parts.append(f"punch {sm['punch_mae_db']:.1f}")
        if sm.get("burst_5_12k_mae_db") is not None:
            parts.append(f"5-12k {sm['burst_5_12k_mae_db']:.1f}")
        sm_str = " | MAE(dB): " + ", ".join(parts)
    print(f"AUDIT {report['title']}: {report['verdict']} "
          f"({report['counts']['block_takes']} BLOCK, {report['counts']['warn_takes']} WARN, "
          f"{report['counts']['pass_takes']} PASS / {report['counts']['takes']} takes){sm_str}")
    for f in report["set_findings"][:8]:
        print(f"  [{f['severity']}] {f['code']}: {f['msg']}")
    for p in look_paths:
        print(f"LOOK: {p}")

    if report["verdict"] == "BLOCK" and not args.no_fail:
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
