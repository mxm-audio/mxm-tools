"""Corpus hygiene, outlier weighting, smooth law curves, and medoid A/B selection.

Human-recorded sample libraries scatter +/-10 dB from take to take (pluck angle, fret, player
inconsistency) and often contain cut takes, room rumble, or freak pulls. Fitting or A/B judging
against raw takes chases player noise instead of the instrument.

`vet_corpus.py` scans any raw WAV folder or TSV manifest once and produces:
  - `corpus_vet.md`       human/agent report (printed as LOOK: <path>)
  - `corpus_vet.json`     per-take metrics, robust outlier z-scores, Huber weights, smooth law curves
  - `vetted_manifest.tsv` CLEAN takes with Huber weights (directly usable by `audit.py --law-corpus`
                          or weighted optimizers)
  - `medoid_takes.tsv`    cleanest law-representative takes across the range for A/B listening pages

Usage:
    python vet_corpus.py <wav_dir_or_tsv> <out_dir> [--semitones 3.5] [--outlier-z 2.5]
                         [--medoid-step 3] [--title NAME]

Pure Python 3 + NumPy (reuses audit.py primitives; cross-platform, zero external packages).
"""

from __future__ import annotations

import argparse
import csv
import json
import math
import sys
from pathlib import Path

_MXM_TOOLS = Path(__file__).resolve().parent.parent
if str(_MXM_TOOLS) not in sys.path:
    sys.path.insert(0, str(_MXM_TOOLS))
from mem_guard import guard_env, guard_heavy  # noqa: E402

guard_env()

import numpy as np  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parent))
import audit  # noqa: E402


_NOTE_NAMES = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"]
_OUTLIER_METRICS = (
    ("brightness_db", "brightness"),
    ("punch_db", "punch"),
    ("burst_5_12k_re_ring_db", "5-12k burst"),
    ("nasal_db", "nasality"),
    ("loudness_a_db", "loudness"),
)
_LAW_CURVE_METRICS = (
    "loudness_a_db",
    "punch_db",
    "burst_2_5k_re_ring_db",
    "burst_5_12k_re_ring_db",
    "brightness_db",
    "nasal_db",
    "decay_low_db",
    "decay_high_db",
)


def _row_sort_key(row: str) -> tuple[str, int, str]:
    gv = audit.split_row_group_and_velocity(row)
    if gv is not None:
        return (gv[0], gv[1][0], gv[1][1])
    return ("", 999, row)


def midi_to_note(midi: float) -> str:
    m = int(round(midi))
    return f"{_NOTE_NAMES[m % 12]}{m // 12 - 1}"


def discover_corpus_items(corpus_path: Path) -> list[dict]:
    """Discover (row, col, midi, f0, reference) entries from a WAV directory or TSV manifest."""
    corpus_path = corpus_path.resolve()
    items: list[dict] = []
    if corpus_path.is_dir():
        for p in sorted(corpus_path.glob("*.wav")):
            meta = audit.parse_corpus_wav_meta(p)
            if meta is None:
                continue
            row, midi = meta
            f0 = 440.0 * (2.0 ** ((midi - 69.0) / 12.0))
            items.append({
                "row": row,
                "col": midi_to_note(midi),
                "midi": round(midi, 2),
                "f0": round(f0, 3),
                "reference": str(p),
            })
    elif corpus_path.is_file():
        with open(corpus_path, encoding="utf-8", newline="") as f:
            reader = csv.DictReader(f, delimiter="\t")
            if reader.fieldnames and "reference" in reader.fieldnames:
                for r in reader:
                    ref = (r.get("reference") or "").strip()
                    row = (r.get("row") or "").strip().lower()
                    col = (r.get("col") or "").strip()
                    if not ref or not row:
                        continue
                    p = (corpus_path.parent / ref).resolve() if not Path(ref).is_absolute() else Path(ref).resolve()
                    f0_s = (r.get("f0") or "").strip()
                    f0 = float(f0_s) if f0_s else None
                    midi = (69.0 + 12.0 * math.log2(f0 / 440.0)) if (f0 and f0 > 0) else audit.note_to_midi(col)
                    if midi is None:
                        continue
                    if f0 is None:
                        f0 = 440.0 * (2.0 ** ((midi - 69.0) / 12.0))
                    items.append({
                        "row": row,
                        "col": col or midi_to_note(midi),
                        "midi": round(midi, 2),
                        "f0": round(f0, 3),
                        "reference": str(p),
                    })
            else:
                # Headerless takes.tsv: name  note  strength  path  [vel  cents  string  fret  pickup  round]
                for line in corpus_path.read_text(encoding="utf-8").splitlines():
                    if not line.strip() or line.lstrip().startswith("#"):
                        continue
                    parts = line.split("\t")
                    if len(parts) < 4:
                        continue
                    _, note, strength, path_s = parts[:4]
                    midi = audit.note_to_midi(note)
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
                    p = (corpus_path.parent / path_s).resolve() if not Path(path_s).is_absolute() else Path(path_s).resolve()
                    f0 = 440.0 * (2.0 ** ((midi - 69.0 + cents / 100.0) / 12.0))
                    items.append({
                        "row": row,
                        "col": note.strip(),
                        "midi": round(midi, 2),
                        "f0": round(f0, 3),
                        "reference": str(p),
                    })
    return items


def analyse_corpus_take(item: dict) -> dict:
    """Measure hygiene flags and acoustic features for one raw reference take."""
    ref_path = item["reference"]
    f0 = item["f0"]
    rec: dict = {
        "row": item["row"],
        "col": item["col"],
        "midi": item["midi"],
        "f0": f0,
        "register": audit.register_of(f0),
        "reference": ref_path,
        "name": Path(ref_path).name,
        "status": "CLEAN",
        "reasons": [],
        "body_mode_notes": [],
        "weight": 1.0,
        "outlier_score": 0.0,
        "max_z": 0.0,
        "worst_metric": None,
        "metrics": {},
    }
    try:
        xr_raw, fs = audit.read_wav(ref_path)
    except Exception as exc:
        rec["status"] = "UNREADABLE"
        rec["reasons"].append(str(exc))
        rec["weight"] = 0.0
        return rec

    if len(xr_raw) < 128 or not np.all(np.isfinite(xr_raw)):
        rec["status"] = "SILENT"
        rec["reasons"].append("empty or non-finite")
        rec["weight"] = 0.0
        return rec

    pk_raw = float(np.max(np.abs(xr_raw)))
    if pk_raw < 1e-5:
        rec["status"] = "SILENT"
        rec["reasons"].append("silent")
        rec["weight"] = 0.0
        return rec

    n_clip = int(np.sum(np.abs(xr_raw) >= 0.999))
    if n_clip >= 4:
        rec["status"] = "CLIPPED"
        rec["reasons"].append(f"clips ({n_clip} samples)")
        rec["weight"] = 0.0

    xr = audit.strip_sub_audio(xr_raw, fs)
    ar, _ = audit.find_anchor(xr, fs)
    dur_s = (len(xr) - ar) / fs
    anchor_ms = ar / fs * 1000.0
    take_cut = audit.is_take_cut(xr_raw, ar, fs)
    if take_cut and rec["status"] == "CLEAN":
        rec["status"] = "CUT"
        rec["reasons"].append(f"cut at onset (anchor {anchor_ms:.2f} ms)")
        rec["weight"] = 0.0

    lr = audit.loudness_a_db(xr, ar, fs, min(1.0, max(0.15, dur_s)))
    atk = audit.attack_metrics(xr, ar, fs)
    bp_early = audit.band_powers_in_window(xr, ar, fs, 0.0, min(0.30, dur_s))
    take_peak_db = float(audit.db_pow(max((v for v in bp_early.values() if math.isfinite(v)), default=1e-12))) if bp_early else lr
    aud_floor_db = take_peak_db + audit.FLOOR_REL_DB

    # Sub-f0 room rumble check in ring (0.25-1.5 s)
    rumble_rel_db = None
    if f0 > 0 and dur_s >= 0.4:
        f_cut = 0.72 * f0
        if f_cut > 45.0:
            sp = audit.sub_f0_power_share(xr, ar, fs, 0.25, min(1.5, dur_s - 0.02), 30.0, max(f_cut + 20.0, 220.0), f_cut)
            # Measure absolute sub-f0 power over [30, min(f_cut, 220)] Hz
            bp_sub = audit.bandpass_fft(xr[ar + int(0.25 * fs):ar + int(min(1.5, dur_s - 0.02) * fs)], fs, 30.0, min(f_cut, 220.0))
            if len(bp_sub) > 32:
                rumble_rel_db = round(float(audit.db_pow(np.mean(bp_sub ** 2)) - take_peak_db), 1)
                if rumble_rel_db > -26.0:
                    rec["reasons"].append(f"sub-f0 room rumble ({rumble_rel_db:.0f} dB re peak)")

    # Brightness index (1.6-12 kHz re 40-600 Hz, 20-250 ms); undefined once f0 >= 550 Hz (no fundamental in 40-600 Hz)
    bp_br = None if f0 >= 550.0 else audit.band_powers_in_window(xr, ar, fs, 0.02, min(0.25, dur_s - 0.01))
    br_val = None
    if bp_br is not None:
        lo_p = sum(bp_br[k] for k in ("sub_body", "warmth") if math.isfinite(bp_br[k]))
        hi_p = sum(bp_br[k] for k in ("presence", "brilliance") if math.isfinite(bp_br[k]))
        if lo_p > 0 and hi_p > 0:
            br_val = round(float(10.0 * math.log10(hi_p / lo_p)), 2)

    # Nasality (h3..h8 re h1..h2) & pitch check
    nasal_val = None
    cents_off = None
    if f0 > 0:
        f0_est, _, parts = audit.estimate_partials_and_B(xr, ar, fs, f0)
        if f0_est > 0:
            cents_off = round(float(1200.0 * math.log2(f0_est / f0)), 1)
        pmap = {n: 10.0 ** (lv / 10.0) for n, _, lv in parts}
        low_p = sum(pmap.get(n, 0.0) for n in (1, 2))
        mid_p = sum(pmap.get(n, 0.0) for n in range(3, 9))
        if low_p > 0 and mid_p > 0:
            nasal_val = round(float(10.0 * math.log10(mid_p / low_p)), 2)

    # Envelope ring decays (0.25 -> 1.2 s)
    env_lo = audit.band_envelope_metrics(xr, ar, fs, 60.0, 600.0, aud_floor_db)
    env_hi = audit.band_envelope_metrics(xr, ar, fs, 2000.0, 8000.0, aud_floor_db)
    dec_lo = round(env_lo["ring_drop_db"], 2) if (env_lo and math.isfinite(env_lo["ring_drop_db"])) else None
    dec_hi = round(env_hi["ring_drop_db"], 2) if (env_hi and math.isfinite(env_hi["ring_drop_db"])) else None

    rec["fs"] = fs
    rec["dur_s"] = round(dur_s, 2)
    rec["anchor_ms"] = round(anchor_ms, 2)
    rec["take_cut"] = take_cut
    rec["rumble_rel_db"] = rumble_rel_db
    rec["cents_off"] = cents_off
    rec["metrics"] = {
        "loudness_a_db": round(lr, 2),
        "punch_db": round(atk["punch_db"], 2) if "punch_db" in atk else None,
        "burst_2_5k_re_ring_db": round(atk["burst_2_5k_re_ring_db"], 2) if "burst_2_5k_re_ring_db" in atk else None,
        "burst_5_12k_re_ring_db": round(atk["burst_5_12k_re_ring_db"], 2) if "burst_5_12k_re_ring_db" in atk else None,
        "brightness_db": br_val,
        "nasal_db": nasal_val,
        "decay_low_db": dec_lo,
        "decay_high_db": dec_hi,
    }
    return rec


def score_outliers_and_weights(records: list[dict], semitones: float = 3.5, outlier_z: float = 2.5) -> None:
    """Score each intact take against its +-semitones same-dynamic neighbours and assign Huber weights."""
    by_row: dict[str, list[dict]] = {}
    for r in records:
        if r["status"] == "CLEAN":
            by_row.setdefault(r["row"], []).append(r)

    for row, pool in by_row.items():
        for rec in pool:
            midi = rec["midi"]
            # Same-pitch peers (e.g. same note played on other strings / round-robins):
            # if multiple strings at the exact same pitch share a punch/loudness/timbre jump,
            # that is an instrument resonance (e.g. body/wolf mode), NOT a freak human pull!
            same_pitch = [p for p in pool if p is not rec and abs(p["midi"] - midi) <= 0.5]
            # Neighbours at *other* pitches within +-semitones (fall back to +-7 st if sparse)
            others = [p for p in pool if p is not rec and 0.5 < abs(p["midi"] - midi) <= semitones]
            if len(others) < 3:
                others = [p for p in pool if p is not rec and 0.5 < abs(p["midi"] - midi) <= max(semitones, 7.0)]
            if len(others) < 2:
                continue

            zs: list[tuple[float, str, float, float]] = []
            for key, label in _OUTLIER_METRICS:
                val = rec["metrics"].get(key)
                if val is None:
                    continue
                nvals = [p["metrics"].get(key) for p in others if p["metrics"].get(key) is not None]
                if len(nvals) < 2:
                    continue
                arr = np.asarray(nvals, dtype=np.float64)
                med = float(np.median(arr))
                q1, q3 = np.percentile(arr, [25.0, 75.0])
                # Robust scale (IQR -> sigma) floored at 2.5 dB so tight pools don't over-flag
                sigma = max(2.5, 0.7413 * float(q3 - q1))
                diff = val - med
                z = diff / sigma

                # Body-mode protection: if other takes at the exact same pitch ALSO shift strongly
                # in the same direction (>=1.5 sigma from neighbouring pitches), judge this take
                # against its same-pitch peers instead of quarantining the body-mode pitch!
                if abs(z) >= outlier_z and same_pitch:
                    sp_vals = [p["metrics"].get(key) for p in same_pitch if p["metrics"].get(key) is not None]
                    if sp_vals:
                        sp_med = float(np.median(sp_vals))
                        sp_diff = sp_med - med
                        same_dir = (diff > 0 and sp_diff > 0) or (diff < 0 and sp_diff < 0)
                        if same_dir and abs(sp_diff) >= 1.5 * sigma:
                            # Measure deviation relative to same-pitch peers (allowing a generous 1.2x floor
                            # for open-string vs fretted coupling differences at a body mode)
                            peer_scale = max(sigma, 4.0)
                            z_peer = (val - sp_med) / peer_scale
                            if abs(z_peer) < outlier_z:
                                rec["body_mode_notes"].append(
                                    f"{label} {diff:+.1f} dB reproducible across {len(sp_vals) + 1} takes at {rec['col']}"
                                )
                                z = z_peer
                                diff = val - sp_med
                zs.append((z, label, diff, sigma))

            if not zs:
                continue
            rms_z = float(math.sqrt(sum(z * z for z, _, _, _ in zs) / len(zs)))
            worst_z, worst_lbl, worst_diff, _ = max(zs, key=lambda x: abs(x[0]))
            abs_max = abs(worst_z)
            rec["outlier_score"] = round(rms_z, 2)
            rec["max_z"] = round(abs_max, 2)
            rec["worst_metric"] = f"{worst_lbl} ({worst_diff:+.1f} dB, {worst_z:+.1f}σ)"

            if abs_max >= outlier_z:
                rec["status"] = "OUTLIER"
                rec["reasons"].append(f"outlier {rec['worst_metric']}")
                rec["weight"] = round(max(0.0, min(0.25, (1.5 / abs_max) ** 2)), 3) if abs_max < outlier_z + 1.5 else 0.0
            else:
                # Smooth Huber weight inside clean band
                rec["weight"] = 1.0 if abs_max <= 1.5 else round((1.5 / abs_max) ** 2, 3)


def fit_smooth_law_curves(records: list[dict], semitones: float = 3.5) -> dict[str, dict]:
    """Fit smooth Huber-weighted Gaussian-kernel law curves (and natural human IQR) per dynamic row."""
    curves: dict[str, dict] = {}
    by_row: dict[str, list[dict]] = {}
    for r in records:
        if r["status"] == "CLEAN" and r["weight"] > 0:
            by_row.setdefault(r["row"], []).append(r)

    bw = max(2.0, semitones)
    for row, pool in sorted(by_row.items(), key=lambda kv: _row_sort_key(kv[0])):
        midis = sorted({int(round(r["midi"])) for r in pool})
        if not midis:
            continue
        m_min, m_max = min(midis), max(midis)
        grid = list(range(m_min, m_max + 1))
        row_curve: dict = {"midi_range": [m_min, m_max], "clean_takes": len(pool), "notes": {}}
        for m in grid:
            entry: dict = {"note": midi_to_note(m)}
            for key in _LAW_CURVE_METRICS:
                pts = [
                    (r["midi"], r["metrics"][key], r["weight"])
                    for r in pool
                    if r["metrics"].get(key) is not None and abs(r["midi"] - m) <= bw * 2.2
                ]
                if not pts:
                    entry[key] = None
                    continue
                dists = np.array([p[0] - m for p in pts], dtype=np.float64)
                vals = np.array([p[1] for p in pts], dtype=np.float64)
                ws = np.array([p[2] for p in pts], dtype=np.float64) * np.exp(-0.5 * (dists / bw) ** 2)
                wsum = float(np.sum(ws))
                if wsum <= 1e-12:
                    entry[key] = None
                    continue
                # Weighted median + unweighted local IQR (within +-bw)
                order = np.argsort(vals)
                cdf = np.cumsum(ws[order]) / wsum
                w_med = float(vals[order[int(np.searchsorted(cdf, 0.5))]])
                near_vals = vals[np.abs(dists) <= bw]
                if len(near_vals) >= 3:
                    q1, q3 = np.percentile(near_vals, [25.0, 75.0])
                    hiqr = round(0.5 * float(q3 - q1), 2)
                else:
                    hiqr = None
                entry[key] = {"law": round(w_med, 2), "hiqr": hiqr, "n": int(len(near_vals))}
            row_curve["notes"][str(m)] = entry
        curves[row] = row_curve
    return curves


def select_medoid_takes(records: list[dict], step_semitones: int = 3) -> list[dict]:
    """Pick the cleanest, most law-representative take per pitch bin (preferring shared notes across dynamics)."""
    clean = [r for r in records if r["status"] == "CLEAN"]
    if not clean:
        return []
    rows = sorted({r["row"] for r in clean}, key=_row_sort_key)
    all_midis = sorted({int(round(r["midi"])) for r in clean})
    m_min, m_max = min(all_midis), max(all_midis)
    step = max(1, int(step_semitones))

    def penalty(r: dict) -> float:
        p = float(r["outlier_score"]) + 0.5 * float(r["max_z"])
        if r.get("rumble_rel_db") is not None and r["rumble_rel_db"] > -26.0:
            p += 1.0 + 0.1 * (r["rumble_rel_db"] + 26.0)
        if r.get("anchor_ms", 0.0) < 8.0:
            p += 0.5
        return p

    # Choose one anchor pitch per bin that has the best combined score across all dynamics present
    chosen_midis: list[int] = []
    for b_start in range(m_min, m_max + 1, step):
        b_end = b_start + step - 1
        cands = [m for m in all_midis if b_start <= m <= b_end]
        if not cands:
            continue
        best_m = None
        best_key = None
        for m in cands:
            present = []
            for row in rows:
                rm = [r for r in clean if r["row"] == row and int(round(r["midi"])) == m]
                if rm:
                    present.append(min(rm, key=penalty))
            if not present:
                continue
            # Prefer notes where MORE dynamics are cleanly available, then lowest mean penalty
            key = (-len(present), float(np.mean([penalty(r) for r in present])))
            if best_key is None or key < best_key:
                best_key = key
                best_m = m
        if best_m is not None:
            chosen_midis.append(best_m)

    selected: list[dict] = []
    for m in chosen_midis:
        for row in rows:
            rm = [r for r in clean if r["row"] == row and int(round(r["midi"])) == m]
            if rm:
                selected.append(min(rm, key=penalty))
    return selected


def render_markdown(title: str, records: list[dict], curves: dict, medoids: list[dict]) -> str:
    n_tot = len(records)
    n_clean = sum(1 for r in records if r["status"] == "CLEAN")
    n_cut = sum(1 for r in records if r["status"] == "CUT")
    n_out = sum(1 for r in records if r["status"] == "OUTLIER")
    n_bad = n_tot - n_clean - n_cut - n_out
    n_rumble = sum(1 for r in records if r.get("rumble_rel_db") is not None and r["rumble_rel_db"] > -26.0)
    n_modes = sum(1 for r in records if r.get("body_mode_notes"))

    lines = [
        f"# Corpus Vetting Report: {title}",
        "",
        f"**{n_clean}/{n_tot} takes CLEAN** "
        f"({n_cut} CUT at onset, {n_out} OUTLIER pulls, {n_bad} silent/clipped; "
        f"{n_modes} kept as reproducible pitch/body modes across strings; "
        f"{n_rumble} with loud sub-f0 room rumble; {len(medoids)} medoid A/B picks).",
        "",
        "## Per-Dynamic Corpus Summary (CLEAN takes: median ± half-IQR)",
        "",
        "| Dynamic | Clean / Total | Cut | Outlier | Loudness (dBA) | Punch (dB) | 5-12k Burst (dB) | Brightness (dB) | Nasal (dB) |",
        "|---|---:|---:|---:|---:|---:|---:|---:|---:|",
    ]
    rows = sorted({r["row"] for r in records}, key=_row_sort_key)
    for row in rows:
        all_r = [r for r in records if r["row"] == row]
        cln_r = [r for r in all_r if r["status"] == "CLEAN"]
        cut_r = sum(1 for r in all_r if r["status"] == "CUT")
        out_r = sum(1 for r in all_r if r["status"] == "OUTLIER")

        def stat_str(k: str) -> str:
            vs = [r["metrics"].get(k) for r in cln_r if r["metrics"].get(k) is not None]
            if not vs:
                return "—"
            arr = np.asarray(vs, dtype=np.float64)
            med = float(np.median(arr))
            hiqr = 0.5 * float(np.percentile(arr, 75) - np.percentile(arr, 25))
            return f"{med:+.1f} ±{hiqr:.1f}"

        lines.append(
            f"| {row} | {len(cln_r)} / {len(all_r)} | {cut_r} | {out_r} | "
            f"{stat_str('loudness_a_db')} | {stat_str('punch_db')} | "
            f"{stat_str('burst_5_12k_re_ring_db')} | {stat_str('brightness_db')} | {stat_str('nasal_db')} |"
        )
    lines.append("")

    mode_takes = [r for r in records if r.get("body_mode_notes") and r["status"] == "CLEAN"]
    if mode_takes:
        mode_takes.sort(key=lambda r: (r["midi"], r["row"]))
        lines += ["## Reproducible Pitch / Body Modes Kept (agreed across strings at same pitch)", ""]
        lines += ["| Take | Notes | File |", "|---|---|---|"]
        for r in mode_takes[:30]:
            lines.append(f"| {r['col']} {r['row']} | {'; '.join(r['body_mode_notes'])} | `{r['name']}` |")
        lines.append("")

    flagged = [r for r in records if r["status"] != "CLEAN"]
    if flagged:
        flagged.sort(key=lambda r: (0 if r["status"] == "CUT" else 1, -r["max_z"], r["midi"]))
        lines += ["## Quarantined Takes (CUT / OUTLIER / CLIPPED)", ""]
        lines += ["| Take | Status | Weight | Anchor (ms) | Reason | File |", "|---|---|---:|---:|---|---|"]
        for r in flagged[:60]:
            reason = "; ".join(r["reasons"]) or r["status"]
            lines.append(
                f"| {r['col']} {r['row']} | `{r['status']}` | {r['weight']:.2f} | "
                f"{r.get('anchor_ms', 0.0):.2f} | {reason} | `{r['name']}` |"
            )
        if len(flagged) > 60:
            lines.append(f"\n*... and {len(flagged) - 60} more (see `corpus_vet.json`).*")
        lines.append("")

    if medoids:
        lines += ["## Recommended Medoid A/B Takes (cleanest law-representative subset)", ""]
        lines += ["| Note | Dynamic | Outlier Score | Max z | Punch (dB) | Brightness (dB) | File |",
                  "|---|---|---:|---:|---:|---:|---|"]
        for r in medoids:
            pu = f"{r['metrics']['punch_db']:+.1f}" if r["metrics"].get("punch_db") is not None else "—"
            br = f"{r['metrics']['brightness_db']:+.1f}" if r["metrics"].get("brightness_db") is not None else "—"
            lines.append(
                f"| {r['col']} | {r['row']} | {r['outlier_score']:.2f} | {r['max_z']:.1f}σ | {pu} | {br} | `{r['name']}` |"
            )
        lines.append("")

    return "\n".join(lines)


def run_vet(
    corpus_path: Path,
    out_dir: Path,
    title: str = "",
    semitones: float = 3.5,
    outlier_z: float = 2.5,
    medoid_step: int = 3,
) -> tuple[dict, Path]:
    items = discover_corpus_items(corpus_path)
    if not items:
        raise ValueError(f"vet_corpus: no WAVs/entries discovered in {corpus_path}")

    out_dir.mkdir(parents=True, exist_ok=True)
    records = [analyse_corpus_take(it) for it in items]
    score_outliers_and_weights(records, semitones=semitones, outlier_z=outlier_z)
    curves = fit_smooth_law_curves(records, semitones=semitones)
    medoids = select_medoid_takes(records, step_semitones=medoid_step)

    title = title or corpus_path.resolve().name
    report = {
        "schema": 1,
        "title": title,
        "corpus": str(corpus_path.resolve()),
        "params": {"semitones": semitones, "outlier_z": outlier_z, "medoid_step": medoid_step},
        "counts": {
            "total": len(records),
            "clean": sum(1 for r in records if r["status"] == "CLEAN"),
            "cut": sum(1 for r in records if r["status"] == "CUT"),
            "outlier": sum(1 for r in records if r["status"] == "OUTLIER"),
            "body_mode_kept": sum(1 for r in records if r.get("body_mode_notes") and r["status"] == "CLEAN"),
            "medoids": len(medoids),
        },
        "law_curves": curves,
        "medoids": [{"row": r["row"], "col": r["col"], "f0": r["f0"], "reference": r["reference"]} for r in medoids],
        "takes": records,
    }

    (out_dir / "corpus_vet.json").write_text(json.dumps(report, indent=1), encoding="utf-8")
    md_path = out_dir / "corpus_vet.md"
    md_path.write_text(render_markdown(title, records, curves, medoids), encoding="utf-8")

    # Vetted manifest (CLEAN takes only, directly passable to `audit.py --law-corpus`)
    with open(out_dir / "vetted_manifest.tsv", "w", encoding="utf-8", newline="") as f:
        w = csv.writer(f, delimiter="\t")
        w.writerow(["row", "col", "f0", "reference", "weight", "outlier_score", "max_z"])
        for r in records:
            if r["status"] == "CLEAN":
                w.writerow([r["row"], r["col"], r["f0"], r["reference"], r["weight"], r["outlier_score"], r["max_z"]])

    # Medoid takes (cleanest representative A/B listening subset)
    with open(out_dir / "medoid_takes.tsv", "w", encoding="utf-8", newline="") as f:
        w = csv.writer(f, delimiter="\t")
        w.writerow(["row", "col", "f0", "reference", "outlier_score", "max_z"])
        for r in medoids:
            w.writerow([r["row"], r["col"], r["f0"], r["reference"], r["outlier_score"], r["max_z"]])

    return report, md_path.resolve()


def main(argv: list[str] | None = None) -> int:
    guard_heavy("vet_corpus", max_gib=8, allow_reexec=(argv is None))
    ap = argparse.ArgumentParser(description="Vet a human-recorded corpus: flag cut/outlier takes, extract smooth law curves & medoid A/B picks")
    ap.add_argument("corpus", type=Path, help="Directory of WAVs or TSV manifest")
    ap.add_argument("out_dir", type=Path, help="Output directory")
    ap.add_argument("--semitones", type=float, default=3.5, help="Neighbour half-width in semitones (default 3.5)")
    ap.add_argument("--outlier-z", type=float, default=2.5, help="Robust z-score threshold to quarantine outlier pulls (default 2.5)")
    ap.add_argument("--medoid-step", type=int, default=3, help="Pitch bin width (semitones) for medoid A/B picks (default 3)")
    ap.add_argument("--title", default="")
    args = ap.parse_args(argv)

    report, md_path = run_vet(
        args.corpus,
        args.out_dir,
        title=args.title,
        semitones=args.semitones,
        outlier_z=args.outlier_z,
        medoid_step=args.medoid_step,
    )
    c = report["counts"]
    print(f"VET {report['title']}: {c['clean']}/{c['total']} CLEAN "
          f"({c['cut']} CUT, {c['outlier']} OUTLIER, {c['medoids']} medoid A/B picks)")
    print(f"LOOK: {md_path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
