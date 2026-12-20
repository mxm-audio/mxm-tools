# AGENTS.md — page

Parent: [`../AGENTS.md`](../AGENTS.md)

## Purpose

The canonical MXM A/B listening page (`page.py` and `page.html`), promoted from
`instruments/mxm-twf-synth/tools/` into `tools/mxm-tools/` (2026-12-02) so every product shares
one listening bench, one hard pre-page audit gate, and one quick fault-tagging workflow.

## Ownership

- `page.py`: builds `<root>/page/` (`index.html`, `page-data.js`, loudness-matched 16-bit WAVs,
  and the four `ab_plot.py` pictures when `mxm-drum-machine` is present in the workspace).
- `page.html`: the listening bench UI (instant play-from-start on click, keyboard shortcuts,
  audit verdict banner & cell badges, and one-click owner fault tagger copying structured feedback
  for the agent / `owner_notes.tsv`).
- `test_page.py`: synthetic unit tests verifying the pre-page `BLOCK` gate, `--allow-faults`
  override banner, `PASS` publishing, and a page with no reference.

## Local Contracts

- **Playback contract** (the owner, 2026-11-13 & 2026-11-20): pressing a take or a sound plays
  that sound alone from its start (no Play button); every take and model is cropped and plot-aligned
  on `audit.find_anchor` (`LEAD_S` pre-roll, ignoring pre-pluck rustles that trip 1%-of-peak) and
  matched to one A-weighted loudness over `[anchor, anchor + 1 s]` with sub-20 Hz stripped. A take of several
  notes (a scale) is built with `--whole`, matched over all of it: else its first note alone sets every note's level.
- **A two-channel take or render plays as a pair** (two microphones): one onset, one gain and one
  loudness, the mean of the sides' powers, for both sides; the pictures draw their mix (`picture_input`: ab_plot's own
  reader takes a pair for one channel, an octave low), and its badge is the worse of its sides' audits.
- **Hard pre-page gate**: when `<root>/<newest_run>/audit.json` has `verdict == "BLOCK"`, `page.py`
  refuses to publish (exits 2) unless `--allow-faults "<reason>"` is given, in which case the
  reason and known faults are shown in a banner at the top of `page.html`. An audit judged per key against a second real
  instrument (`audit.py --yard`) gates by the keys the page plays (`judged_here`): a key that blocks can stay off the page.
- **The sounds carry their own names**: where the take is not a recording (a full note beside its loop,
  a plain object beside its scenes), `names` in `page-data.js` says what each is (`take` and each run);
  the default is "Recording". `page.py` takes them, with the page's `title`, `eyebrow` and `lede`, and
  a `legend` of `[name, what]` pairs shown under the lede (a line on each sound), from an optional
  `<root>/page.json`.
- **A sound with nothing to compare it to plays alone** (the owner, 2026-12-20, of an abstract
  instrument's Init beside its factory sounds: "They have nothing to do with each other"): a
  manifest row's path is `-`, the page has no take, and each run's sound is drawn and played by
  itself; with several runs the first sets the loudness.
- **Backwards compatibility**: `instruments/mxm-twf-synth/tools/page.py` forwards here so all
  existing scripts keep working unchanged.

## Work Guidance

- Extend this template rather than inventing a new HTML layout (workspace `AGENTS.md`).

## Verification

```bash
python3 -m unittest discover -s tools/mxm-tools/page -v
```

## Child DOX Index

None.
