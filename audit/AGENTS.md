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
  <takes.tsv> <root> <run>`). Writes `audit.json` (which gates `page/page.py`, including scalar
  progress MAE metrics for `--base` comparison) and `audit.md`, optionally calls
  `../sheets/sheets.py zoom --ref-on/--cand-on` on the top N faults (`--zooms`), and evaluates
  instrument-specific `owner_notes.tsv` regression checks (`--notes`, optional `--notes-scope <prefix>`
  to isolate one instrument's rows; kinds `band`, `attack_burst`, `punch`, `buzz`, `nasal`,
  `brightness`, `bass_hollow`, `decay_window`; supports `agg=worst|median` and `min_fail=N`).
  Universal detectors also include `SECONDARY_DECAY` (two-stage muted decay 140–400 ms) and
  `BASS_HOLLOW` (40–220 Hz excess over 220–1600 Hz on `f0 < 320 Hz`). Supports `--law` (and `--law-corpus
  <wav_dir|tsv>` with `--law-cache <json>`, including headerless multi-pickup `takes.tsv` stratified
  as `<pickup> <layer>`) to judge timbre, tonal brightness tilt (`TONE_BRIGHTNESS`, gated to
  `f0 < 550 Hz`), and attack against the median (±spread, floored at `2 dB`) of uncut neighbour
  takes within `±3.5` semitones (matching the same string on `<string>-<fret>.wav` fretboard
  corpora when `>=3` same-string neighbours exist, so high-fret wound takes never distort low-fret
  plain takes); groups velocity contrast within each `<pickup>` prefix; escalates
  register-wide excess `>=+5 dB` on `>=2/3` of takes in sub-`0.72*f0` bands (cabinet boom under high
  notes) to `BLOCK`.
- `ab_strip.py`: builds 3 short (~12 s) blinded 48 kHz WAV strips (`strip_register_ab.wav`,
  `strip_velocity.wav`, `strip_attack_zoom.wav`) plus `critic_prompt.txt` and a hidden
  `blind_key.json` for an independent audio-capable multimodal critic pass.
- `play_smoke.py`: Tier-2 real-play smoke check on rendered plugin presets (`scale.wav`,
  `vel_ramp.wav`, `chord.wav`, `release.wav` or single WAV): clipping, DC, runaway/stuck tail,
  flat velocity timbre, dark default filter, register level jumps, weak damper release.
- `vet_corpus.py`: corpus hygiene, Huber outlier weighting, smooth `(note, dynamic)` Gaussian-kernel
  law curves, and medoid A/B selector for inconsistent human-recorded datasets. Checks same-pitch
  peers across strings before quarantining an outlier so reproducible instrument body/wolf modes
  (e.g. a top mode draining the same pitch on every string) are kept for Stage-1 identification.
  Scans any WAV folder or TSV manifest (stratifying multi-pickup headerless `takes.tsv` by
  `<pickup> <layer>`) and writes `corpus_vet.md` (`LOOK:`), `corpus_vet.json`,
  `vetted_manifest.tsv` (CLEAN takes + Huber weights, directly consumable by `audit.py --law-corpus`),
  and `medoid_takes.tsv` (cleanest law-representative A/B listening picks).
- `test_audit.py`: synthetic ground-truth unit tests (never recordings) proving every detector,
  mixed sample rates, hiss/rumble masking, cut-take handling, pluck-notch immunity, stiffness
  tracking, pre-release press-thump detection (and its anchor on the release, not a fret graze),
  neighbour-law mode, multi-pickup stratification & velocity contrast, `--notes-scope`,
  peak-normalized float headroom vs. clipping, `f0 >= 550 Hz` brightness guard, fretboard
  per-string neighbour isolation, `min_fail`,
  `vet_corpus.py`, `ab_strip.py`, and `play_smoke.py`.

## Local Contracts

- **Python 3 with NumPy only** (Pillow only via `../sheets/sheets.py` when `--zooms` is requested);
  cross-platform (Linux, Windows, macOS), zero external build step.
- **Sample-rate independent**: every WAV is decoded and analyzed at its own rate; `<20 Hz` is
  stripped before alignment or measurement.
- **Recording-artifact immunity**: cut takes (`anchor <= 2 ms`) skip single-take attack/impact
  checks and are excluded from `--law` pools; ambient noise floor uses both pre-onset and non-faded
  late slices (survives digitally faded tails) and masks sub-`0.72*f0` room rumble in `ring`/`tail`
  (and sub-`0.5*f0` room hum in `MISSING_LINE`) regardless of level; `EXTRA_RESONANCE`/`MISSING_LINE`
  skips normal integer harmonics over pluck-point comb notches unless the peak protrudes `>10 dB`
  above its own `n-1/n+1` neighbours; `estimate_partials_and_B` uses non-overlapping harmonic
  windows + Theil-Sen slope over partials `2..10` so string stiffness/notches never leak into
  off-harmonic buzz; `pre_release_thump_db` anchors on the first `2-20 kHz` step (`>=8 dB` in 2 ms)
  that reaches within `20 dB` of the window's `2-20 kHz` peak, to catch finger-press lead-in even when it
  pulls the broadband anchor earlier, and never to take a fret graze during the press (far under the
  release) or a click-free attack's later pitch-period bursts for the release; `CLIPPING` flags
  rail-clipped/flat-topped candidates or over-0-dBFS renders against takes with headroom (`<0.85`),
  without false-blocking unclipped float renders level-matched to 0-dBFS peak-normalized corpora;
  `brightness_db` is omitted for `f0 >= 550 Hz` so high notes are never divided by sub-f0 noise.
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
