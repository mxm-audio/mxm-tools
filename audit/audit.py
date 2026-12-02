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
  --zooms [N]                 Auto-zoom top N faults via sheets.py (default 3 when passed)
  --title <text>              Title for audit.md
  --no-fail                   Always exit 0 even when BLOCK faults exist (default exits 2 on BLOCK)
"""

from __future__ import annotations

import argparse
import csv
import json
import math
import re
import subprocess
import sys
from pathlib import Path

import numpy as np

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
BAND_WARN_DB = 6.0
BAND_BLOCK_DB = 11.0
REG_BAND_WARN_DB = 5.0        # Systematic register-wide bias is noticeable sooner than one note
REG_BAND_BLOCK_DB = 9.0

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

def read_wav(path: str | Path) -> tuple[np.ndarray, int]:
    """Read PCM (16/24/32-bit), float (32/64-bit), or WAVE_FORMAT_EXTENSIBLE WAV -> (mono f64, fs)."""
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
    if channels > 1:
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


def find_anchor(x: np.ndarray, fs: int) -> tuple[int, int]:
    """Find (transient_anchor_sample, first_1pct_sample).

    The 1%-of-peak onset is easily tripped 10-25 ms early by a pre-release nail press or fret tick.
    The transient anchor finds the main attack rise: peak of the 2 ms RMS envelope within 0.35 s
    after the signal first reaches 5% of peak (or 1% if never reaching 5% early), then walks
    backward to the last crossing below 10% (-20 dB) of that attack peak.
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
    env = short_rms(x[s0:s1], win, hop)
    if len(env) == 0 or env.max() <= 0.0:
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


def estimate_end_hiss_bands(x: np.ndarray, anchor: int, fs: int) -> dict[str, float]:
    """Estimate recording noise floor per band from quiet non-silent tail slices (ignores digital fade-out)."""
    dur = (len(x) - anchor) / fs
    if dur < 0.6:
        return {key: -120.0 for key, _, _, _ in BANDS}
    start = max(0.3, dur * 0.45)
    t = start
    slices = []
    while t + 0.2 <= dur:
        bp = band_powers_in_window(x, anchor, fs, t, t + 0.2)
        if bp is not None:
            tot = sum(v for v in bp.values() if math.isfinite(v))
            # Skip digitally faded/silent slices (<-95 dBFS) so end fades don't hide steady room hiss
            if db_pow(tot) > -95.0:
                slices.append(bp)
        t += 0.15
    if not slices:
        return {key: -120.0 for key, _, _, _ in BANDS}
    out = {}
    for key, _, _, _ in BANDS:
        vals = [s[key] for s in slices if math.isfinite(s[key])]
        if not vals:
            out[key] = -120.0
        else:
            out[key] = float(db_pow(np.median(vals)))
    return out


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
        # Search +/-3.5% (wide enough for stiff strings & slight mistuning)
        lo = target * 0.965
        hi = target * (1.035 + 0.002 * n * n)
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
    # Fit (hz / n)^2 = f0^2 * (1 + B * n^2) using partials 1..8
    fit_pts = [p for p in found if p[0] <= 8]
    if len(fit_pts) >= 3:
        ns = np.array([p[0] for p in fit_pts], dtype=np.float64)
        ys = np.array([(p[1] / p[0]) ** 2 for p in fit_pts], dtype=np.float64)
        # Simple linear regression ys = c0 + c1 * n^2
        x_var = ns * ns
        A = np.vstack([np.ones_like(x_var), x_var]).T
        coef, *_ = np.linalg.lstsq(A, ys, rcond=None)
        if coef[0] > 0:
            B = float(np.clip(coef[1] / coef[0], 0.0, 0.02))
            # f0 is the 1st partial frequency: sqrt(c0 * (1 + B))
            f0_fit = float(math.sqrt(coef[0] * (1.0 + B)))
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
    on_mask = np.zeros(len(f), dtype=bool)
    n_max = int(hi / max(f0, 20.0)) + 2
    df_win = max(12.0, 2.5 * fs / max(len(seg), 1))
    for n in range(1, min(n_max, 250)):
        fn = n * f0 * math.sqrt((1.0 + B * n * n) / (1.0 + B))
        if fn > hi + 50.0:
            break
        if fn < f_lo - 50.0:
            continue
        hw = max(df_win, 0.016 * fn)
        on_mask |= np.abs(f - fn) <= hw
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
) -> list[dict]:
    """Both-ways tonal peak comparison over [t0, t1] in [f_lo, f_hi]."""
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
    out = []
    for who, mine, f_m, aw_m, other, f_o in (
        ("model", spec_c, fc, aw_c, spec_r, fr),
        ("take", spec_r, fr, aw_r, spec_c, fc),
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
        "ring_drop_db": ring_drop,
        "r0_db": r0_lvl,
        "r1_db": r1_lvl,
    }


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
    if float(np.max(np.abs(xc_raw))) >= 0.999:
        n_clip = int(np.sum(np.abs(xc_raw) >= 0.999))
        if n_clip >= 4:
            add("CLIPPING", "BLOCK", f"Candidate clips ({n_clip} samples >= -0.01 dBFS)", n_clip=n_clip)

    xr = strip_sub_audio(xr_raw, fsr)
    xc = strip_sub_audio(xc_raw, fsc)

    ar, ar_1pct = find_anchor(xr, fsr)
    ac, ac_1pct = find_anchor(xc, fsc)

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
    if pre_c is not None and pre_c > -36.0:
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

    # --- 2. Attack Punch, HF Burst (0-60 ms), & Arrival Synchrony ---
    is_short = dur_r < 0.35
    ring_w = (0.06, min(0.25, dur_r - 0.01)) if is_short else (0.20, min(1.00, dur_r - 0.02, dur_c - 0.02))

    def attack_stats(x: np.ndarray, a: int, fs: int) -> dict[str, float]:
        seg = x[a:min(len(x), a + int(1.1 * fs))]
        if len(seg) < int(0.06 * fs):
            return {}
        w2 = max(1, int(0.002 * fs))
        h = max(1, int(0.0005 * fs))
        w5 = max(1, int(0.005 * fs))
        n60 = min(len(seg), int(0.060 * fs))
        n25 = min(len(seg), int(0.025 * fs))
        bp_low = bandpass_fft(seg, fs, 60.0, 1600.0)
        bp_25 = bandpass_fft(seg, fs, 2000.0, 5000.0)
        bp_512 = bandpass_fft(seg, fs, 5000.0, 12000.0)
        # Ring reference RMS (broadband over ring window)
        r0, r1 = int(ring_w[0] * fs), min(len(seg), int(ring_w[1] * fs))
        ring_rms = float(np.sqrt(np.mean(seg[r0:r1] ** 2))) if r1 > r0 + 16 else float(np.sqrt(np.mean(seg ** 2)))
        low_pk_60 = float(np.max(short_rms(bp_low[:n60], w5, h)))
        # Punch (<1.6 kHz peak in 0-30 ms over ring RMS)
        n30 = min(len(seg), int(0.030 * fs))
        punch_db = float(db(np.max(short_rms(bp_low[:n30], w5, h))) - db(ring_rms))
        # HF burst peaks (2 ms RMS in 0-25 ms) & 0-60 ms RMS, re ring RMS & re low attack peak
        b25_pk = float(np.max(short_rms(bp_25[:n25], w2, h)))
        b512_pk = float(np.max(short_rms(bp_512[:n25], w2, h)))
        b25_60 = float(np.sqrt(np.mean(bp_25[:n60] ** 2)))
        b512_60 = float(np.sqrt(np.mean(bp_512[:n60] ** 2)))
        # Arrival time (ms to 50% of 0-40 ms peak envelope) for LF vs HF (2-10 kHz)
        n40 = min(len(seg), int(0.040 * fs))
        bp_hf = bandpass_fft(seg[:n40], fs, 2000.0, 10000.0)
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

    atk_r = attack_stats(xr, ar, fsr)
    atk_c = attack_stats(xc_m, ac, fsc)
    if atk_r and atk_c:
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
        if lag_diff >= LATE_HF_WARN_MS and max(atk_r["burst_2_5k_re_ring_db"], atk_c["burst_2_5k_re_ring_db"]) > -35.0:
            sev = "BLOCK" if lag_diff >= LATE_HF_BLOCK_MS else "WARN"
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

    # --- 3. 6-Band x 5-Phase Matrix (take-hiss masked, anchored to WHOLE take peak) ---
    hiss_r = estimate_end_hiss_bands(xr, ar, fsr)
    # Whole-take loudness reference: peak band power across the early phases (0..0.25 s).
    # Using whole-take peak (not a quiet tail phase's own peak!) prevents inaudible room hiss
    # in 1.5-3.0 s or sub-f0 mains hum from generating bogus -120 dB deficits.
    take_ref_bp = band_powers_in_window(xr, ar, fsr, 0.0, min(0.30, dur_r))
    take_peak_db = float(db_pow(max((v for v in take_ref_bp.values() if math.isfinite(v)), default=1e-12))) if take_ref_bp else lr
    aud_floor_db = take_peak_db + FLOOR_REL_DB

    band_time: dict[str, dict[str, float | None]] = {}
    band_time_hiss: dict[str, dict[str, bool]] = {}
    worst_bt = (0.0, None)
    for pkey, plabel, t0, t1 in PHASES:
        bpr = band_powers_in_window(xr, ar, fsr, t0, t1)
        bpc = band_powers_in_window(xc_m, ac, fsc, t0, t1)
        if bpr is None or bpc is None:
            continue
        band_time[pkey] = {}
        band_time_hiss[pkey] = {}
        for bkey, blabel, flo, fhi in BANDS:
            pr, pc = bpr[bkey], bpc[bkey]
            if not (math.isfinite(pr) and math.isfinite(pc)):
                band_time[pkey][bkey] = None
                band_time_hiss[pkey][bkey] = False
                continue
            dr, dc = float(db_pow(pr)), float(db_pow(pc))
            is_hiss = dr <= hiss_r[bkey] + HISS_MARGIN_DB
            # Sub-f0 band in late ring/tail (e.g. 40-220 Hz on A5 = 880 Hz) is room hum unless loud
            sub_f0_late = (f0 is not None and fhi <= 0.65 * f0 and pkey in ("ring", "tail") and dr < take_peak_db - 28.0)
            band_time_hiss[pkey][bkey] = is_hiss or sub_f0_late
            # Both below audibility floor -> inaudible, skip
            if max(dr, dc) < aud_floor_db:
                band_time[pkey][bkey] = None
                continue
            # Clamp both at the audibility floor so numerical zero never creates -150 dB noise
            dr_c = max(dr, aud_floor_db)
            dc_c = max(dc, aud_floor_db)
            diff = dc_c - dr_c
            # If take is down in recording hiss/hum, never penalize candidate being quieter!
            if (is_hiss or sub_f0_late) and diff < 0.0:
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
    B_use = 0.0
    if f0 is not None and f0 > 0:
        f0_r, B_r, parts_r = estimate_partials_and_B(xr, ar, fsr, f0)
        f0_c, B_c, parts_c = estimate_partials_and_B(xc_m, ac, fsc, f0)
        f0_use, B_use = f0_r, B_r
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

        # On-partial vs off-harmonic split (buzz/rattle/wash/sterile)
        ref_pk_db = float(db(np.max(np.abs(xr[ar:min(len(xr), ar + int(0.5 * fsr))]))))
        for wname, t0, t1 in (("attack", 0.010, 0.120), ("ring", 0.120, 0.850)):
            for bname, flo, fhi in (("1-5k", 1000.0, 5000.0), ("5-12k", 5000.0, 12000.0)):
                sr = on_off_harmonic_split(xr, ar, fsr, f0_use, B_use, t0, t1, flo, fhi)
                sc = on_off_harmonic_split(xc_m, ac, fsc, f0_use, B_use, t0, t1, flo, fhi)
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

    # --- Both-ways Extra / Missing Tonal Lines (attack AND ring) ---
    extra_attack = find_extra_lines(xr, ar, fsr, xc_m, ac, fsc, 0.01, 0.20, 200.0, 8000.0, f0_use)
    extra_ring = find_extra_lines(xr, ar, fsr, xc_m, ac, fsc, 0.20, min(1.20, dur_r - 0.02, dur_c - 0.02), 40.0, 8000.0, f0_use)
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

    # --- Per-take brightness index (for cross-velocity contrast) ---
    def bright_index(x: np.ndarray, a: int, fs: int) -> float | None:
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
        "pre_onset_db": [round(pre_r, 1) if pre_r is not None else None,
                         round(pre_c, 1) if pre_c is not None else None],
        "attack": {"ref": {k: round(v, 2) for k, v in atk_r.items()}, "cand": {k: round(v, 2) for k, v in atk_c.items()}},
        "band_time": band_time,
        "pitch": pitch_info,
        "nasal": nasal_info,
        "buzz": buzz_info,
        "brightness_db": {"ref": round(br_r, 2) if br_r is not None else None,
                          "cand": round(br_c, 2) if br_c is not None else None},
        "verdict": verdict,
        "findings": findings,
    }


def _empty_result(row: str, col: str, f0: float | None, register: str | None, findings: list[dict]) -> dict:
    return {
        "row": row,
        "col": col,
        "label": f"{col} {row}".strip(),
        "register": register_of(f0, register),
        "verdict": "BLOCK",
        "findings": findings,
        "band_time": {},
        "attack": {},
        "pitch": {},
        "nasal": {},
        "buzz": {},
        "brightness_db": {},
    }


# -------------------------------------------------------------------------------------------------
# Set-level detectors: Velocity contrast + Register breakdown + Owner notes
# -------------------------------------------------------------------------------------------------

def analyse_velocity_contrast(takes: list[dict]) -> list[dict]:
    """Set-level cross-velocity timbre contrast (pp -> mf -> ff) and mid-layer leakage."""
    by_note: dict[str, list[dict]] = {}
    for t in takes:
        if t["row"] and t["col"] and parse_velocity_rank(t["row"]) is not None:
            by_note.setdefault(t["col"], []).append(t)
    deltas_ref, deltas_cand = [], []
    burst_ref, burst_cand = [], []
    leak_mf_excess = []
    for col, items in by_note.items():
        items = sorted(items, key=lambda x: parse_velocity_rank(x["row"]))
        if len(items) < 2:
            continue
        soft, loud = items[0], items[-1]
        bs_r, bl_r = soft.get("brightness_db", {}).get("ref"), loud.get("brightness_db", {}).get("ref")
        bs_c, bl_c = soft.get("brightness_db", {}).get("cand"), loud.get("brightness_db", {}).get("cand")
        if None not in (bs_r, bl_r, bs_c, bl_c):
            deltas_ref.append(bl_r - bs_r)
            deltas_cand.append(bl_c - bs_c)
        ar_s = soft.get("attack", {}).get("ref", {}).get("burst_5_12k_re_ring_db")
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
                        sev = "BLOCK" if abs(med) >= REG_BAND_BLOCK_DB else "WARN"
                        dir_w = "too loud" if med > 0 else "too weak"
                        findings.append({
                            "code": "REGISTER_BREAKDOWN",
                            "severity": sev,
                            "register": reg,
                            "msg": f"[{reg}] {blabel} systematically {dir_w} ({med:+.1f} dB median, {same_sign}/{len(vals)} takes) in {plabel}",
                            "band": bkey,
                            "phase": pkey,
                            "diff_db": round(med, 1),
                        })

        # Roll up attack punch, 5-12k burst, nasality, and buzz per register
        def med_of(fn):
            vs = [fn(t) for t in items]
            vs = [v for v in vs if v is not None and math.isfinite(v)]
            return round(float(np.median(vs)), 1) if vs else None

        reg_stats[reg] = {
            "count": len(items),
            "blocks": sum(1 for t in items if t["verdict"] == "BLOCK"),
            "warns": sum(1 for t in items if t["verdict"] == "WARN"),
            "punch_diff_db": med_of(lambda t: (
                t["attack"]["cand"]["punch_db"] - t["attack"]["ref"]["punch_db"]
                if t.get("attack", {}).get("cand") and t.get("attack", {}).get("ref") else None
            )),
            "burst_5_12k_diff_db": med_of(lambda t: (
                t["attack"]["cand"]["burst_5_12k_re_ring_db"] - t["attack"]["ref"]["burst_5_12k_re_ring_db"]
                if t.get("attack", {}).get("cand") and t.get("attack", {}).get("ref") else None
            )),
            "nasal_diff_db": med_of(lambda t: t.get("nasal", {}).get("diff_db")),
            "buzz_attack_1_5k_db": med_of(lambda t: t.get("buzz", {}).get("attack_1-5k_off_diff_db")),
            "buzz_ring_1_5k_db": med_of(lambda t: t.get("buzz", {}).get("ring_1-5k_off_diff_db")),
            "band_time_median": bt_med,
        }
    # Keep top 12 register findings sorted by |diff_db|
    findings.sort(key=lambda f: (0 if f["severity"] == "BLOCK" else 1, -abs(f.get("diff_db", 0.0))))
    return reg_stats, findings[:12]


def evaluate_owner_notes(notes_path: Path, takes: list[dict]) -> list[dict]:
    """Evaluate permanent owner-note regression checks (generalized from drum_notes.tsv).

    TSV columns: id  take_match  kind  params  expect  limit  failed_run  passed_run  owner_words
    Supported kinds:
      band         lo=HZ,hi=HZ,t0=S,t1=S   (cand - ref band dB)
      attack_burst band=2-5k|5-12k         (cand - ref attack burst dB)
      punch        -                       (cand - ref <1.6kHz peak/ring dB)
      buzz         window=attack|ring,band=1-5k|5-12k
      nasal        -                       (cand - ref h3-8/h1-2 dB)
      vel_bright   -                       (set-level ref - cand pp->ff brightening miss)
    expect: over (val <= +limit), under (val >= -limit), both (|val| <= limit)
    """
    results = []
    for raw in notes_path.read_text(encoding="utf-8").splitlines():
        if not raw.strip() or raw.lstrip().startswith("#"):
            continue
        cols = raw.split("\t")
        if len(cols) < 6:
            continue
        nid, match_pat, kind, params_s, expect, limit_s = cols[:6]
        owner_words = cols[8] if len(cols) > 8 else ""
        limit = float(limit_s)
        params = dict(kv.split("=", 1) for kv in params_s.split(",") if "=" in kv)

        matched = [t for t in takes if match_pat == "*" or re.search(match_pat, t["label"], re.I)]
        if not matched:
            results.append({"id": nid, "status": "SKIP", "msg": f"No take matching '{match_pat}'", "words": owner_words})
            continue

        vals = []
        for t in matched:
            v = None
            if kind == "band":
                xr, fsr = read_wav(t["reference"])
                xc, fsc = read_wav(t["candidate"])
                xr, xc = strip_sub_audio(xr, fsr), strip_sub_audio(xc, fsc)
                ar, _ = find_anchor(xr, fsr)
                ac, _ = find_anchor(xc, fsc)
                gain = 10.0 ** ((loudness_a_db(xr, ar, fsr) - loudness_a_db(xc, ac, fsc)) / 20.0)
                xc = xc * gain
                t0, t1 = float(params["t0"]), float(params["t1"])
                lo, hi = float(params["lo"]), float(params["hi"])
                sr = bandpass_fft(xr[ar + int(t0 * fsr):ar + int(t1 * fsr)], fsr, lo, hi)
                sc = bandpass_fft(xc[ac + int(t0 * fsc):ac + int(t1 * fsc)], fsc, lo, hi)
                if len(sr) > 16 and len(sc) > 16:
                    v = float(db_pow(np.mean(sc ** 2)) - db_pow(np.mean(sr ** 2)))
            elif kind == "attack_burst":
                b = params.get("band", "5-12k")
                k = "burst_2_5k_re_ring_db" if b == "2-5k" else "burst_5_12k_re_ring_db"
                if t.get("attack", {}).get("cand") and t.get("attack", {}).get("ref"):
                    v = t["attack"]["cand"][k] - t["attack"]["ref"][k]
            elif kind == "punch":
                if t.get("attack", {}).get("cand") and t.get("attack", {}).get("ref"):
                    v = t["attack"]["cand"]["punch_db"] - t["attack"]["ref"]["punch_db"]
            elif kind == "buzz":
                k = f"{params.get('window', 'attack')}_{params.get('band', '1-5k')}_off_diff_db"
                v = t.get("buzz", {}).get(k)
            elif kind == "nasal":
                v = t.get("nasal", {}).get("diff_db")
            if v is not None and math.isfinite(v):
                vals.append((t["label"], v))

        if not vals:
            results.append({"id": nid, "status": "SKIP", "msg": "Not measurable", "words": owner_words})
            continue

        if expect == "over":
            worst_lbl, worst_v = max(vals, key=lambda x: x[1])
            ok = worst_v <= limit
        elif expect == "under":
            worst_lbl, worst_v = min(vals, key=lambda x: x[1])
            ok = worst_v >= -limit
        else:
            worst_lbl, worst_v = max(vals, key=lambda x: abs(x[1]))
            ok = abs(worst_v) <= limit

        results.append({
            "id": nid,
            "status": "PASS" if ok else "FAIL",
            "worst_take": worst_lbl,
            "value": round(worst_v, 1),
            "expect": f"{expect} {limit:g}",
            "words": owner_words,
        })
    return results


# -------------------------------------------------------------------------------------------------
# Manifest loading, zooms, reporting
# -------------------------------------------------------------------------------------------------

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
        out.append({
            "row": strength,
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
        f0 = t.get("pitch", {}).get("f0_ref") or t.get("pitch", {}).get("f0_nom")
        if f0:
            cmd += ["--f0", f"{f0:g}"]
        r = subprocess.run(cmd, capture_output=True, text=True)
        if r.returncode == 0 and out_png.exists():
            paths.append(out_png.resolve())
        if len(paths) >= count:
            break
    return paths


def render_markdown(report: dict, base_diff: list[str]) -> str:
    lines = [
        f"# Audio Audit: {report['title']}",
        "",
        f"**Verdict: `{report['verdict']}`** — "
        f"{report['counts']['takes']} takes "
        f"({report['counts']['block_takes']} BLOCK, {report['counts']['warn_takes']} WARN, "
        f"{report['counts']['pass_takes']} PASS; "
        f"{len(report['set_findings'])} set-level findings).",
        "",
    ]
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
        "| Register | Takes | BLOCK/WARN | Punch (<1.6k) | 5-12k Burst | Nasal (h3-8) | Buzz 1-5k (atk/ring) |",
        "|---|---:|---:|---:|---:|---:|---:|",
    ]
    fmt = lambda v: "—" if v is None else f"{v:+.1f}"
    for reg, s in report["registers"].items():
        ba = fmt(s["buzz_attack_1_5k_db"])
        br = fmt(s["buzz_ring_1_5k_db"])
        lines.append(
            f"| {reg} | {s['count']} | {s['blocks']}/{s['warns']} | "
            f"{fmt(s['punch_diff_db'])} | {fmt(s['burst_5_12k_diff_db'])} | "
            f"{fmt(s['nasal_diff_db'])} | {ba} / {br} |"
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
        pd = fmt(ac["punch_db"] - ar["punch_db"]) if "punch_db" in ac and "punch_db" in ar else "—"
        bd = fmt(ac["burst_5_12k_re_ring_db"] - ar["burst_5_12k_re_ring_db"]) if "burst_5_12k_re_ring_db" in ac and "burst_5_12k_re_ring_db" in ar else "—"
        top = f"`{t['findings'][0]['code']}` {t['findings'][0]['msg']}" if t["findings"] else "clean"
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
) -> tuple[dict, list[Path]]:
    out_dir.mkdir(parents=True, exist_ok=True)
    takes = [
        audit_pair(e["reference"], e["candidate"], e["f0"], e["row"], e["col"], e["register"])
        for e in entries
    ]
    vel_findings = analyse_velocity_contrast(takes)
    reg_stats, reg_findings = analyse_registers(takes)
    owner_notes = evaluate_owner_notes(notes, takes) if notes and notes.exists() else []
    owner_note_blocks = []
    for n in owner_notes:
        if n["status"] == "FAIL":
            owner_note_blocks.append({
                "code": f"OWNER_NOTE:{n['id']}",
                "severity": "BLOCK",
                "msg": f"Owner regression check '{n['id']}' failed on {n['worst_take']} ({n['value']:+.1f}, expect {n['expect']}): {n['words']}",
            })
    set_findings = owner_note_blocks + vel_findings + reg_findings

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
    ap.add_argument("--zooms", type=int, nargs="?", const=3, default=0, help="Auto-zoom top N faults via sheets.py")
    ap.add_argument("--title", default="")
    ap.add_argument("--no-fail", action="store_true", help="Exit 0 even when BLOCK faults exist")
    ap.add_argument("--selftest", action="store_true", help="Run synthetic unit self-test")
    args = ap.parse_args(argv)

    if args.selftest:
        # Delegate to test_audit.py beside this script
        r = subprocess.run([sys.executable, "-m", "unittest", "test_audit"], cwd=Path(__file__).resolve().parent)
        return r.returncode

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

    report, look_paths = run_audit(entries, out_dir, title, args.base, args.notes, args.zooms)
    print(f"AUDIT {report['title']}: {report['verdict']} "
          f"({report['counts']['block_takes']} BLOCK, {report['counts']['warn_takes']} WARN, "
          f"{report['counts']['pass_takes']} PASS / {report['counts']['takes']} takes)")
    for f in report["set_findings"][:8]:
        print(f"  [{f['severity']}] {f['code']}: {f['msg']}")
    for p in look_paths:
        print(f"LOOK: {p}")

    if report["verdict"] == "BLOCK" and not args.no_fail:
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
