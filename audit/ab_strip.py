#!/usr/bin/env python3
"""Build compact, blinded A/B diagnostic WAV strips for an audio-capable critic (or human quick-check).

Generates up to 3 short (~10-15 s) 48 kHz mono WAV strips from any sheets.tsv manifest:
  1. strip_register_ab.wav : Low, Mid, High representative notes, interleaved Clip A -> Clip B
                             (loudness-matched, sub-20 Hz stripped, transient-anchored).
  2. strip_velocity.wav    : pp -> mf -> ff velocity ladder for Clip A, then Clip B (when >=2 layers).
  3. strip_attack_zoom.wav : First 150 ms of Low + Mid notes (normal + >1.5 kHz boosted) Clip A -> Clip B.

Also writes:
  - blind_key.json : maps {"A": "reference"|"candidate", "B": ...} (kept hidden from the critic!)
  - critic_prompt.txt : ready-to-use blinded listening rubric referencing only the WAV paths.

Usage:
  python3 -E -P ab_strip.py <sheets.tsv> <out_dir> [--seed N] [--no-blind]
"""

from __future__ import annotations

import argparse
import json
import math
import random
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
from audit import (  # noqa: E402
    bandpass_fft,
    find_anchor,
    load_sheets_manifest,
    loudness_a_db,
    parse_velocity_rank,
    read_wav,
    strip_sub_audio,
)

OUT_FS = 48000


def resample_linear(x: np.ndarray, fs_in: int, fs_out: int) -> np.ndarray:
    """Anti-aliased FFT resample from fs_in to fs_out."""
    if fs_in == fs_out or len(x) == 0:
        return x.copy()
    n_out = max(1, int(round(len(x) * fs_out / fs_in)))
    # FFT-domain resampling (exact band-limited for our diagnostic strips)
    spec = np.fft.rfft(x)
    n_spec_out = n_out // 2 + 1
    out_spec = np.zeros(n_spec_out, dtype=np.complex128)
    m = min(len(spec), n_spec_out)
    out_spec[:m] = spec[:m]
    return np.fft.irfft(out_spec, n_out) * (n_out / len(x))


def write_wav16(path: Path, x: np.ndarray, fs: int = OUT_FS):
    pk = float(np.max(np.abs(x))) if len(x) else 0.0
    if pk > 0.92:
        x = x * (0.92 / pk)
    y = np.clip(np.round(x * 32767.0), -32768, 32767).astype("<i2").tobytes()
    head = b"RIFF" + (36 + len(y)).to_bytes(4, "little") + b"WAVEfmt "
    head += (16).to_bytes(4, "little") + (1).to_bytes(2, "little") + (1).to_bytes(2, "little")
    head += fs.to_bytes(4, "little") + (fs * 2).to_bytes(4, "little")
    head += (2).to_bytes(2, "little") + (16).to_bytes(2, "little") + b"data" + len(y).to_bytes(4, "little")
    path.write_bytes(head + y)


def prep_clip(path: str, dur_s: float, lead_s: float = 0.008) -> tuple[np.ndarray, float]:
    """Load, strip <20 Hz, resample to OUT_FS, anchor, cut [anchor-lead : anchor+dur], fade out."""
    x, fs = read_wav(path)
    x = strip_sub_audio(x, fs)
    x = resample_linear(x, fs, OUT_FS)
    a, _ = find_anchor(x, OUT_FS)
    loud = loudness_a_db(x, a, OUT_FS, min(1.0, dur_s))
    s0 = max(0, a - int(lead_s * OUT_FS))
    n = int((dur_s + lead_s) * OUT_FS)
    seg = x[s0:s0 + n]
    if len(seg) < n:
        seg = np.pad(seg, (0, n - len(seg)))
    # Smooth 20 ms fade-out and 2 ms fade-in to avoid splicing clicks
    fi = min(int(0.002 * OUT_FS), len(seg) // 4)
    fo = min(int(0.025 * OUT_FS), len(seg) // 4)
    if fi > 1:
        seg[:fi] *= np.linspace(0.0, 1.0, fi)
    if fo > 1:
        seg[-fo:] *= np.linspace(1.0, 0.0, fo)
    return seg, loud


def match_pair(ref_path: str, cand_path: str, dur_s: float) -> tuple[np.ndarray, np.ndarray]:
    """Return (ref, cand) loudness-matched at -18 dBFS A-weighted RMS."""
    xr, lr = prep_clip(ref_path, dur_s)
    xc, lc = prep_clip(cand_path, dur_s)
    target = -20.0
    xr = xr * (10.0 ** ((target - lr) / 20.0))
    xc = xc * (10.0 ** ((target - lc) / 20.0))
    pk = max(float(np.max(np.abs(xr))), float(np.max(np.abs(xc))), 1e-6)
    if pk > 0.85:
        xr *= 0.85 / pk
        xc *= 0.85 / pk
    return xr, xc


def silence(sec: float) -> np.ndarray:
    return np.zeros(int(sec * OUT_FS), dtype=np.float64)


def marker_pip(freq: float = 1000.0, dur_s: float = 0.04) -> np.ndarray:
    t = np.arange(int(dur_s * OUT_FS)) / OUT_FS
    w = np.hanning(len(t))
    return 0.08 * w * np.sin(2.0 * np.pi * freq * t)


def pick_representatives(entries: list[dict]) -> tuple[list[dict], list[dict], list[dict]]:
    """Choose (register_3, velocity_ladder, attack_2) entries cleanly from any manifest."""
    # Prefer middle dynamic layer for register comparison
    def row_pref(e):
        r = parse_velocity_rank(e["row"])
        if r is None:
            return (0, e["row"])
        # Prefer mf/med/medium (rank ~5-7) over extremes
        return (abs(r[0] - 6), r[0])

    by_col: dict[str, list[dict]] = {}
    for e in entries:
        by_col.setdefault(e["col"], []).append(e)

    # Sort columns by f0 (if present) or manifest order
    cols = list(by_col.keys())
    if all(by_col[c][0]["f0"] for c in cols):
        cols.sort(key=lambda c: by_col[c][0]["f0"])

    # 3 register representatives (low, mid, high)
    if len(cols) >= 3:
        picks = [cols[0], cols[len(cols) // 2], cols[-1]]
    else:
        picks = cols
    reg_entries = [sorted(by_col[c], key=row_pref)[0] for c in picks]

    # Velocity ladder: pick the middle-register note that has the most recognized velocity layers
    vel_best: list[dict] = []
    mid_order = sorted(cols, key=lambda c: abs(cols.index(c) - len(cols) // 2))
    for c in mid_order:
        dyn = [e for e in by_col[c] if parse_velocity_rank(e["row"]) is not None]
        dyn.sort(key=lambda e: parse_velocity_rank(e["row"]))
        if len(dyn) >= 2:
            vel_best = [dyn[0], dyn[len(dyn) // 2], dyn[-1]] if len(dyn) >= 3 else [dyn[0], dyn[-1]]
            break

    # Attack zoom: prefer loudest layer (ff/loud) on low and mid note
    def loud_pref(e):
        r = parse_velocity_rank(e["row"])
        return -(r[0] if r is not None else 0)

    atk_cols = [cols[0], cols[len(cols) // 2]] if len(cols) >= 2 else cols[:1]
    atk_entries = [sorted(by_col[c], key=loud_pref)[0] for c in atk_cols]
    return reg_entries, vel_best, atk_entries


def build_strips(manifest: Path, out_dir: Path, seed: int | None = None, blind: bool = True) -> dict:
    entries = load_sheets_manifest(manifest)
    if not entries:
        raise ValueError(f"{manifest}: no reference/candidate pairs")
    out_dir.mkdir(parents=True, exist_ok=True)

    rng = random.Random(seed)
    swap = rng.choice([True, False]) if blind else False
    key = {"A": "candidate" if swap else "reference", "B": "reference" if swap else "candidate"}

    def ab(ref_w: np.ndarray, cand_w: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
        return (cand_w, ref_w) if swap else (ref_w, cand_w)

    reg_entries, vel_entries, atk_entries = pick_representatives(entries)
    written: dict[str, str] = {}
    timeline = {}

    # 1. Register A/B strip: Low, Mid, High (Clip A -> 0.25s -> Clip B -> 0.55s)
    chunks = []
    reg_desc = []
    for i, e in enumerate(reg_entries):
        xr, xc = match_pair(e["reference"], e["candidate"], 1.7)
        a_w, b_w = ab(xr, xc)
        if i > 0:
            chunks += [marker_pip(880.0), silence(0.25)]
        chunks += [a_w, silence(0.25), b_w, silence(0.55)]
        reg_desc.append(f"Pair {i + 1}: {e['col']} ({e['row']})")
    p_reg = out_dir / "strip_register_ab.wav"
    write_wav16(p_reg, np.concatenate(chunks))
    written["register_ab"] = str(p_reg.resolve())
    timeline["register_ab"] = reg_desc

    # 2. Velocity ladder strip: Clip A (pp -> mf -> ff), pip, Clip B (pp -> mf -> ff)
    if len(vel_entries) >= 2:
        a_ladder, b_ladder = [], []
        for e in vel_entries:
            xr, xc = match_pair(e["reference"], e["candidate"], 1.0)
            a_w, b_w = ab(xr, xc)
            a_ladder += [a_w, silence(0.18)]
            b_ladder += [b_w, silence(0.18)]
        p_vel = out_dir / "strip_velocity.wav"
        write_wav16(p_vel, np.concatenate(a_ladder + [silence(0.35), marker_pip(1200.0), silence(0.35)] + b_ladder))
        written["velocity"] = str(p_vel.resolve())
        timeline["velocity"] = [f"{vel_entries[0]['col']}: " + " -> ".join(e["row"] for e in vel_entries)]

    # 3. Forensic attack zoom (first 160 ms, normal then >1.5 kHz boosted, Clip A -> Clip B)
    atk_chunks = []
    atk_desc = []
    for i, e in enumerate(atk_entries):
        xr, xc = match_pair(e["reference"], e["candidate"], 0.16)
        a_w, b_w = ab(xr, xc)
        a_hp = bandpass_fft(a_w, OUT_FS, 1500.0, 14000.0) * 3.0
        b_hp = bandpass_fft(b_w, OUT_FS, 1500.0, 14000.0) * 3.0
        if i > 0:
            atk_chunks += [marker_pip(880.0), silence(0.25)]
        atk_chunks += [
            a_w, silence(0.18), b_w, silence(0.30),
            a_hp, silence(0.18), b_hp, silence(0.45),
        ]
        atk_desc.append(f"Attack {i + 1} ({e['col']} {e['row']}): full A->B, then >1.5 kHz A->B")
    p_atk = out_dir / "strip_attack_zoom.wav"
    write_wav16(p_atk, np.concatenate(atk_chunks))
    written["attack_zoom"] = str(p_atk.resolve())
    timeline["attack_zoom"] = atk_desc

    # Save blind key separately (NEVER hand blind_key.json to the critic!)
    (out_dir / "blind_key.json").write_text(json.dumps({"key": key, "timeline": timeline}, indent=2), encoding="utf-8")

    prompt = "\n".join([
        "You are a blinded audio critic comparing two instrument sources: Clip A and Clip B.",
        "One is a real recording and one is a synthesized/physical model (you are NOT told which is which).",
        "",
        "Listen carefully to these WAV files:",
        *[f"- {k}: {v}  ({'; '.join(timeline[k])})" for k, v in written.items()],
        "",
        "Answer concisely:",
        "1. Which sounds more like a real physical instrument (Clip A or Clip B), and how obvious is the difference?",
        "2. Compare ATTACK & PUNCH (is either softer, duller, lacking high-frequency click, or too sharp)?",
        "3. Compare BUZZ / RATTLE / ARTIFACTS (metallic buzz, fret rattle, sitar/nasal resonance, electric-piano/synth sterility, noise wash)?",
        "4. Compare VELOCITY CONTRAST (if strip_velocity is present: do soft->medium->loud change timbre naturally in both)?",
        "5. Compare DECAY & REGISTER BALANCE (low vs mid vs high: body warmth, hollowness, decay length)?",
    ])
    (out_dir / "critic_prompt.txt").write_text(prompt + "\n", encoding="utf-8")
    return {"written": written, "key": key, "timeline": timeline}


def main(argv: list[str] | None = None):
    ap = argparse.ArgumentParser(description="Build blinded A/B diagnostic WAV strips")
    ap.add_argument("manifest", type=Path)
    ap.add_argument("out_dir", type=Path)
    ap.add_argument("--seed", type=int, default=None)
    ap.add_argument("--no-blind", action="store_true")
    args = ap.parse_args(argv)
    res = build_strips(args.manifest, args.out_dir, seed=args.seed, blind=not args.no_blind)
    for k, p in res["written"].items():
        print(f"STRIP {k}: {p}")
    print(f"PROMPT: {(args.out_dir / 'critic_prompt.txt').resolve()}")
    print(f"KEY: {(args.out_dir / 'blind_key.json').resolve()} (keep hidden from critic)")


if __name__ == "__main__":
    main()
