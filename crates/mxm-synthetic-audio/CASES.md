# Case files

`synthetic-audio cases <out> <files or folders>… [--tier T] [--only TEXT] [--jobs N]` makes every
case a case file describes, each with everything the generator knows written beside it. Nothing in
a case is measured by a pitch tool: the truth is what the sound was made from.

## The file

```json
{
  "list": "held-notes",
  "about": "free text",
  "defaults": { "key": "C major", "lines": [{ "profile": "voice", "notes": [{ "pitch": "A3", "length": 1.0 }] }] },
  "cases": [
    { "name": "plain" },
    { "name": "sharp", "sweep": { "lines.0.notes.0.offset_c": [20, 40] } },
    { "name": "pair", "variants": { "a": { "rate": 48000 }, "b": { "rate": 44100 } } }
  ]
}
```

- Each case is laid over `defaults` (objects merge key by key; anything else is replaced).
- `variants` makes one case per patch, named `<name>-<key>`. `sweep` makes one per value, axis by
  axis: an object `{"<path>": [values]}`, or a list `[{"path", "label", "values"}]`. A path is
  dotted keys and array indices; `*` stands for every item (`lines.0.notes.*.gap`). Its case is
  named `<name>-<label><value>` (`-` written `m`, `.` written `p`; a list, an object or null by its
  place among the values, from 1).
- `rates`: copies rendered at each further rate, never resampled (`-44k`, `-96k`).
- `tiers`: the tiers a case belongs to (`["smoke", "edge"]`; `edge` when none), chosen with `--tier`.
- `key`: `"C major"`, `"G minor"`, `"A dorian"`, `"F# pentatonic"`, `"chromatic"`, … or a list of
  pitch classes; written to the listing as a mask (bit 0 is C). `range`: low, middle or high (read
  from the notes when absent). `judge`: a hint for scorers (`notes`, `curve`), passed through.
- `lead`, `tail`: silence before and after, s (0.3). `level`: `{"peak_dbfs": -6}` (the default),
  `{"rms_dbfs": x}` (the lead's voiced RMS) or `{"gain_db": x}`; `"over_full_scale": true` lets a
  case meant to peak above −1 dBFS do so.

## Lines

`lines` holds one or more monophonic lines. The lead (`"role": "lead"`, else the first) is the one
the truth describes; the others (`"role": "bleed"` and any other role) go to the bleed stem, at
`gain_db` against the lead's level. `{"copy": 0, "transpose": -12, "cents": 8, "delay_ms": 20,
"gain_db": -20, "profile": "…"}` copies line 0's notes.

A line has a `profile` and a `source`:

- `profile`: `voice` (a mezzo's /a/), `tenor`, `soprano`, `violin`, `viola`, `cello`,
  `double-bass`, `plucked-bass`, `bassoon`, `trombone`, `clarinet`, `saxophone`, `horn`, `flute`
  (the additive engine's), `saw`, `square`, `sine`, or `flat` (every harmonic at 0 dB).
- `source`, for the line and per note:
  - `harmonics_db`: each harmonic's level given outright, from the 1st (silent past the list).
  - `h1_re_h2_db`, `h3_re_h2_db`, `relative: [{"harmonic", "to", "db"}]`: a harmonic held at a
    level against another, whatever the envelope does at that pitch.
  - `formants`: `[[centre Hz, bandwidth Hz], …]`, a cascade of resonators (Klatt 1980) in place of
    the profile's resonances, per line or per note; a harmonic the vibrato sweeps across a narrow
    one rises and falls with it. The truth's F and B columns are these.
  - `follow_db_per_100c`: each harmonic's level, from the 1st, moving this many dB per 100 c the
    pitch strays from its note (drift, vibrato, transitions), as a measured voice's do; the stray
    is held to ±300 c (`FOLLOW_REACH_C`), so a glide across a leap moves no level further.
  - `odd_db`: every odd harmonic from the 3rd weaker by this much.
  - `roughness`: `{"odd", "even", "from", "depth", "smooth_ms"}`, random amplitude modulation of
    those harmonics.
  - `sub_db`: a series at the half-integer multiples of f0, against the harmonics beside it.
  - `every_other_period_db`: period doubling in the waveform, every second period this much
    weaker, switched at the period marks over a twentieth of a period: one period is the last
    one scaled, and each switch adds a little energy far above f0 (16 f0 and up). A voice's own
    doubling is the voice engine's `every_other_pulse_db`.
  - `noise_db` (the profile's noise against the tone), `noise` (0 to 1), `brightness`,
    `inharmonicity`, `shimmer_db`, `tilt_db`, `attack_ms`, `release_ms`.

  A per-note value may be a number, `{"ramp": [from, to]}` across the note, or
  `{"points": [[s, value], …]}`.

## The voice engine

`"engine": "voice"` makes a line a voice: a glottal pulse (KLGLOTT88, Klatt and Klatt 1990) made
period by period, through five formant resonators in cascade (Klatt 1980) and the lips. Its marks
are the closures. The line takes:

- `voice`: `bass`, `baritone`, `tenor` (a man's formants), `alto`, `mezzo`, `soprano` (a woman's),
  `child`; `vowel`: `i`, `I`, `e`, `ae`, `a`, `o`, `U`, `u`, `uh`, `er` (Peterson and Barney's ten,
  1952) or the nasals `m`, `n`; `singer: true` draws F3–F5 together near 3 kHz (the singer's
  formant); `tune_f1: true` keeps F1 at or above 1.05 f0 (a soprano's formant tuning);
  `formants` gives up to five `[centre, bandwidth]` outright.
- Per note, `vowel`, and a diphthong: `vowel_to`, `vowel_at` (s into the note), `vowel_ms`.
- `source`, per line or note: `open`, the open quotient (0.3 pressed to 0.9 breathy; 0.6),
  `tilt_db` (a further tilt, dB at 3 kHz), `aspiration_db` (against the voiced flow; −35),
  `shimmer_db` (each period's level, RMS dB), `every_other_pulse_db` (every second glottal pulse
  this much weaker at the source, so the tract rings each pulse into the next period and no
  period is a scaled copy of the last; the truth marks every second closure as the doubled
  period's); `every_other_period_db` and `jitter` as for any line.

The truth's F and B columns are the formants sounded, block by block, and `hnr_db` the
aspiration's level turned round.

A voice's level follows its pitch, as a glottal source's does: at one source setting a note an
octave up sounds about 8–10 dB louder, more where a harmonic meets F1 (a bass's E2 to a soprano's
E5, 26 dB; a baritone's G2 20 dB under its G4). A case that means its notes at one level sets
`level_db` per note.

## Notes and their f0

A note: `pitch` (MIDI or a name, `Bb3`), `length` s, and `at` s or `gap` s after the one before
(legato when it starts as the one before ends). Its f0 is composed of parts, each written as a
truth track:

- the intended note and the sung `offset_c`;
- `drift`: `{"rms_c", "smooth_hz"}` (slow noise) or `{"from_c", "to_c", "over_s"}`;
- `vibrato`: `{"rate_hz", "rate_to_hz", "depth_c", "depth_to_c", "delay_ms", "rise_ms", "shape":
  "sine" | "triangle" | "square", "squareness", "asym": [up, down], "centre_c", "phase_deg"}`;
- `jitter`: `{"percent", "corr"}` a new value each period, correlated; `alternate_percent` makes
  each period alternately that much longer and shorter (diplophonia);
- the way in, `in`: `{"kind": "step"}`, `{"kind": "glide", "ms", "shape": "linear"}` from the note
  before, `{"kind": "scoop", "from_c", "ms"}`, `{"kind": "overshoot", "by_c", "ms"}`,
  `{"kind": "pause", "from_c", "at_c", "pause_ms", "ms"}`;
- `events`: `dip` and `excursion` (`at`, `depth_c`, `in_ms`, `hold_ms`, `out_ms`), `step` (`at`,
  `by_c`, `in_ms`: held to the end), `fall` (`by_c`, `ms`, at the end), `gap` (`at`, `ms`, `fill`:
  a noise to sound in it), `level` (`at`, `db`, `in_ms`, `hold_ms`, `out_ms`).

Its level: `level_db` (a number or a curve), `attack_ms` and `release_ms` (none between legato
notes), `tremolo` `{"rate_hz", "depth_db"}`.

An unpitched element is a note with `noise` instead of `pitch`: `{"band": [lo, hi], "level_db"
(against the tone), "kind": "s", "attack_ms", "release_ms"}`.

## The mix

`mix` is a list, applied in order: `hum` `{"hz", "harmonics_db", "level_db" (against the lead),
"from", "to"}`; `room` `{"rt60", "wet_db"}` (the reflected part kept as its own stem); `highpass`,
`lowpass` `{"hz", "order"}` (every stem alike). After the level: `noise_floor` `{"dbfs"}`, `dc`
`{"value", "drift_per_s"}`, then `clip` `{"drive_db", "kind": "hard" | "soft"}` (the unclipped mix
kept as `clean.wav`).

## What is written

Under `<out>/<list>/`: `<slug>.wav` (mono, 32-bit float) and a folder `<slug>/`:

- `truth.tsv`, every millisecond: `t_s`, `f0_hz` (0 where the lead isn't voiced), `note_midi`,
  `voicing` (`V`, `U:<kind>`, `S`), the f0's parts (`offset_c`, `drift_c`, `vibrato_c`, `jitter_c`,
  `transition_c`), `amp_db`, `hnr_db`, `sub_db`, `F1_hz`…`F4_hz`, `B1_hz`…`B4_hz` (the envelope's
  resonances, as moved).
- `periods.tsv`: the sample where the fundamental's phase passes each whole cycle (`period`), and
  where a doubled period starts (`doubled`), while the lead sounds.
- `events.json`: every note (`onset`, `end`, `settled` where its way in ends, its parts), every
  event inside a note, unpitched elements, bleed lines' notes and the mix.
- `stems/`: `voice`, `noise`, `bleed`, `background`, `room`, which sum to the mix (before any
  clipping).
- `case.json`: the case as made, its family and sweep axes, its seed and what was measured of it
  (gain, peak, the lead's RMS).
- `Notes_1_<slug>.txt` and `F0s_1_<slug>.txt` in URMP's format.

`<out>/listing.tsv` lists every case: slug, path, list, case, rate, key mask, range, tiers,
seconds, notes. A run adds its cases to it and keeps an earlier run's rows while their files are
there: to make a list afresh, remove its folder first.

## Again on another f0

`synthetic-audio rerender <out>/<list>/<slug>/case.json --f0 <tsv|own> [--formants kept|moved]
[--stem voice|mix] --out <wav>` makes the case again with every random stream and its level the
same, its lead on the f0 given (`t_s` and `f0_hz` columns, any step), the formants where they were
or moved by the ratio. With `own`, it is the case itself, bit for bit. The generator encodes no
corrector's rule: a scorer composes the f0 it expects from the parts and asks for it here.
