# NOTES — crates/mxm-synthetic-audio

The measurements and reasoning behind [AGENTS.md](AGENTS.md)'s rules.

## Harmonic levels

Set 4's levels are read as the power within a quarter of f0 of each harmonic
(`measure::harmonic_levels`): a single DFT bin read a jittering additive partial up to 5 dB low (a
bassoon's H5 and H7, asked 40 dB under the loudest, read 45).

## Checking a render

An independent check, outside the crate: a harmonic-sum f0 at 10 ms frames over a 40 ms window,
searched within 100 cents of the truth, every third voiced frame. The additive files of the render
of 2026-10-19: median 0.02 to 0.10 cent, 99 % within 0.2 to 4 cents (dynamics' quiet notes and
glides excepted, where the window smears); wide vibrato median 1.1 to 1.6 cents (the window
smoothing ±150 cents at 7 Hz); the room copies diverge by design, the last note ringing under the
next (rt30's 95 % at the search's edge). The even-level vibrato control measured within 0.2 dB
between its turns; the asymmetric notes 90 % of the difference asked, which is the readback's
average over ±45° of each turn. The pitch editor's first survey of the sets, the same day, found
three analysis faults the real recordings had only hinted at.

## Case files and truth v2 (2026-11-21)

The sets are hard-coded, a file of many notes, scored only by their notes; the cases the
correction tools now need are many more, narrower and swept across their edges. So cases come
from case files (`CASES.md`), and each is written with everything the generator knows: the f0
every millisecond split into the parts it was composed from, the period marks, voicing, events and
stems. Nothing in it names a tool: a scorer composes what it expects from the parts, and
`rerender` makes the case on that f0, every stream the same.

- **The additive engine's sets stay as they were.** Its new features (forced relative levels, a
  half-integer series, roughness, a stretched envelope, more harmonics, the parts apart) draw
  from streams of their own after a plain line's. The wide-vibrato set rendered on Linux matched
  the Windows render within 3e-8 (float rounding of the two maths libraries).
- **Period doubling two ways**: `sub_db`, a series at the half-integer multiples (spectral), and
  `every_other_period_db`, every second period weaker in time (switched at the period marks over a
  twentieth of a period). Measured on the renders: every other period 3 dB weaker puts the
  half-integer series 18 dB under the loudest harmonic, 20 dB weaker 4 dB under; period lengths
  alternating ±2 % put it about 32 dB under.
- **A legato note at the same pitch is one note acoustically**: a case that means two puts
  something between them (a gap, a dip). The first lists' merges of repeated pitches were the
  lists' fault, not the scorer's.
- **Rendering is quick**: 356 short cases (about 12 minutes of audio, truth and stems) in 4 s
  on 16 threads.
- **A merge with nothing kept nothing** (fixed the same day): a note without a source of its own
  took `line.merged(null)`, which replaced the line's source with null, so every line-level source
  setting was lost in the first renders; checking a case's truth showed its formant columns empty.
  Null in a patch now leaves the value (`a_lines_source_reaches_its_notes`).
- **Voices measured, not guessed**: `formants` is a cascade of resonators with real bandwidths
  (Klatt 1980), whose narrow peaks a vibrato sweeps harmonics across; `harmonics_db` gives the
  levels outright, `follow_db_per_100c` moves each with the pitch's deviation, and `roughness` from
  the 1st harmonic scatters them. A recorded voice's harmonic levels and their slopes with its
  vibrato, read from a harmonic analysis, are rendered back within 0.1 dB and 0.1 dB per 100 c
  with no scatter; a scatter depth of 0.5 over 30 ms spreads them 10–14 dB.

## The voice engine (2026-11-21)

A glottal pulse (KLGLOTT88) made four times over and decimated, aspiration that follows the glottal
opening, five resonators in cascade and the lips (`voice.rs`), so a vowel can move inside a note
and every period is its own; each period's closure is its mark. Checked: the closures fall a
period apart and the waveform repeats there (`the_closures_are_a_period_apart`); /i/'s second
formant lifts the harmonic near 2.3 kHz ten times over /u/'s (`a_vowels_formants_shape_its_harmonics`);
a case's diphthong glides its truth's formants and re-renders bit for bit
(`a_voice_line_sings_its_vowels`). Drawn on contact sheets, /a/, /i/ and /u/ at A2, A3 and E4
put their energy where their formants are, a long open phase strengthens the fundamental and
aspiration fills between the harmonics as it rises. Its limit: above the fifth formant (about
5 kHz) almost nothing sounds, darker than a singer; a higher-pole correction is the next step.
