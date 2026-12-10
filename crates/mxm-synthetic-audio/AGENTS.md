# AGENTS.md — crates/mxm-synthetic-audio

Parent: [`../../AGENTS.md`](../../AGENTS.md)

# Purpose

Synthetic recordings with exact pitch ground truth, for newDAWn's pitch editor: its analysis is
scored against them (newDAWn's pitch editor's brief, 2026-10-19). Eight sets, numbered as the
brief numbers them: legato (1), wide-vibrato (2), weak-fundamental (4), dynamics (5), re-entry
(6), soft-attack (7), repeated (8) and reverb copies of files of 1, 4 and 5 (9); the brief's set
3, hum, is not made. Each file has its notes, its f0 every 10 ms and a sidecar naming every
note's case and parameters. And **cases from case files** ([CASES.md](CASES.md), from
2026-11-21), each case with everything the generator knows written beside it (truth v2: the f0 at
1 ms split into its parts, period marks, voicing, events, stems) and made again on any f0 asked
for. Two engines, both made from their f0: additive synthesis (every set, and case files) and the
voice engine (case files). **It ships nothing into a plugin.** The measurements behind its rules
are in [NOTES.md](NOTES.md).

# Ownership

| Path | Scope |
|---|---|
| `src/additive.rs` | The additive engine: instrument profiles and the renderer |
| `src/voice.rs` | The voice engine: a KLGLOTT88 glottal pulse made period by period, aspiration, a five-formant cascade and the lips; Peterson and Barney's vowels by voice |
| `src/measure.rs` | A rendered note's harmonic levels, which set 4 measures back into its sidecar |
| `src/dsp.rs`, `src/reverb.rs` | Seeded noise, filters, convolution; set 9's room |
| `src/truth.rs`, `src/json.rs` | Cases, files, the URMP-format truth and the sidecar; JSON read and written |
| `src/cases.rs`, `CASES.md` | Case files: their format, expanded into cases (variants, sweeps, rates, tiers), lines built from their notes and the f0's parts, the mix, truth v2, the listing, the re-render |
| `src/sets/` | One module per set: what each case plays |
| `src/bin/synthetic-audio.rs` | `render`, `cases`, `rerender`; which files get a 44.1 kHz copy (`COPIED`) and set 9's rows (`REVERB`) |

# Local Contracts

- **Output**: `render <newdawn>/examples/audio` writes `synthetic/<slug>.wav` (mono, 32-bit float,
  peak at most -1 dBFS) and `annotations/<slug>/` (`Notes_1_…`, `F0s_1_…`, `<slug>.case.json`),
  slugs `synth-<set>-<instrument>-<nn>`, a 44.1 kHz copy `-44k`, a room copy `-rt05|30`, and a
  `synthetic/listing.tsv`. All of it is local, git-ignored in newDAWn, and **never committed
  without the owner's say**.
- **"The sets render additive and voice cases only; renders already on disk stay as they are"**
  (the owner, 2026-12-10). Every set's case is additive, its `voice` an additive profile; a run
  keeps an earlier run's listing rows for the files it doesn't make.
- **Case files belong to whoever renders them, never here** (2026-11-21): this repository is
  public, and a list names its owner's settings and reasons. Here are only the generator and its
  format, written from public research, with no consumer's names. `cases <out>` writes under the
  folder it is given; the output stays local and uncommitted, as the sets' does.
- **The generator encodes no corrector's law**: truth v2 gives the f0's parts (intended note,
  offset, drift, vibrato, jitter, transition), and `rerender` makes a case again on whatever f0 a
  scorer composes from them, every random stream the same (`own` gives the case bit for bit).
- **No pitch tool in the chain.** Nothing shifts, stretches or corrects pitch. Only gain, linear
  filters (set 6's bleed, set 9's room) and added noise touch rendered audio.
- **The annotation holds the pitch that sounds** (newDAWn's pitch editor, 2026-10-19): the f0 a
  tone is made from (`additive::render` integrates `k · f0(t)`; the voice engine makes each
  period from it), so truth is exact by construction.
- **Everything is seeded.** A file's seed is FNV-1a of its slug without suffixes, every random draw
  a named stream of it (`dsp::Rng::stream`), so a part added never moves another's stream and a
  44.1 kHz copy plays the same cases.
- **The 44.1 kHz copies are rendered at 44.1 kHz**, never resampled; which files get one is fixed
  by `COPIED` and `REVERB` in the binary, by set, instrument and number.
- **A set's parameters are named for what they set** (`h1_under_h2_db`, `dip_db`, …), and what was
  achieved is measured beside them (`measured_…`), so an error can be traced to a parameter.
- **A case file may go past the sets' limits, on purpose and said so**: a level over full scale
  (`level.over_full_scale`), clipping after the stems (the clean mix kept), short one-case files.
  The sets keep theirs (peak at most -1 dBFS, 20 to 90 s).
- **Changing the additive engine leaves the sets as they were**: new features draw from streams of
  their own after a plain line's (a wide-vibrato render on Linux matched the set to 3e-8).

# Work Guidance

- Nothing needs installing: the sets and case files render wherever the crate builds.

# Verification

```bash
cargo test -p mxm-synthetic-audio
cargo clippy -p mxm-synthetic-audio --all-targets -- -D warnings
cargo run --release -p mxm-synthetic-audio -- render <newdawn>/examples/audio [--sets a,b] [--instruments a,b]
cargo run --release -p mxm-synthetic-audio -- cases <out> <case files or folders> [--tier T] [--only TEXT]
```

`cases::tests` hold truth v2 to its word: the f0 is the sum of its parts, the period marks fall a
period apart, a re-render on its own f0 is the case bit for bit, the stems sum to the mix.

A render checks itself: a file over -1 dBFS fails, one outside 20 to 90 s warns. After a change
to an engine, check a file against its truth with an independent tracker and look at its
spectrogram (NOTES, *Checking a render*).

# Child DOX Index

None.
