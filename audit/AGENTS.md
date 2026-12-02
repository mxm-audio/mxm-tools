# AGENTS.md — audit

Parent: [`../AGENTS.md`](../AGENTS.md)

## Purpose

The shared audio audit, blinded A/B critic strip builder, and real-play smoke check for every MXM
instrument (TWF drums, TWF synth, realtime physical models, offline simulations). Exists so
recurring faults (weak attack/HF burst, flat velocity contrast, off-harmonic buzz/rattle,
nasal/sitar balance, register breakdown, swell/decay errors) are caught automatically in seconds
before an A/B listening page reaches the owner (2026-12-02).

## Ownership

- `audit.py`: universal single-take and set-level auditor (`<sheets.tsv> <out_dir>` or `--takes
  <takes.tsv> <root> <run>`). Writes `audit.json` (which gates `page/page.py`) and `audit.md`,
  optionally calls `../sheets/sheets.py zoom` on the top N faults (`--zooms`), and evaluates
  instrument-specific `owner_notes.tsv` regression checks (`--notes`).
- `ab_strip.py`: builds 3 short (~12 s) blinded 48 kHz WAV strips (`strip_register_ab.wav`,
  `strip_velocity.wav`, `strip_attack_zoom.wav`) plus `critic_prompt.txt` and a hidden
  `blind_key.json` for an independent audio-capable multimodal critic pass.
- `play_smoke.py`: Tier-2 real-play smoke check on rendered plugin presets (`scale.wav`,
  `vel_ramp.wav`, `chord.wav`, `release.wav` or single WAV): clipping, DC, runaway/stuck tail,
  flat velocity timbre, dark default filter, register level jumps, weak damper release.
- `test_audit.py`: synthetic ground-truth unit tests (never recordings) proving every detector,
  mixed sample rates, hiss masking, `ab_strip.py`, and `play_smoke.py`.

## Local Contracts

- **Python 3 with NumPy only** (Pillow only via `../sheets/sheets.py` when `--zooms` is requested);
  cross-platform (Linux, Windows, macOS), zero external build step.
- **Sample-rate independent**: every WAV is decoded and analyzed at its own rate; `<20 Hz` is
  stripped before alignment or measurement.
- **No recordings or local paths committed**: `test_audit.py` uses purely synthetic ground truth.
- **The Iron Rule**: whenever the owner reports an audible fault that `audit.py` did not flag as
  `WARN` or `BLOCK` on that run, add or calibrate the detector here (with a synthetic test in
  `test_audit.py`) and add a row to the instrument's `owner_notes.tsv` before modifying the model.
- **Every `audit.md` and fault zoom is printed as `LOOK: <absolute path>`** so the workspace's
  `look_before_reporting.py` hook holds the turn until read.

## Work Guidance

- Always iterate on a Tier-1 canary subset (6-10 takes across low/mid/high and soft/loud) until
  `audit.py` clears `BLOCK` faults before rendering a full 40-70 take set.
- Never feed `blind_key.json` to the audio critic; corroborate any critic finding against
  `audit.json` before acting on it.

## Verification

```bash
python3 -m unittest discover -s tools/mxm-tools/audit -v
```

## Child DOX Index

None.
