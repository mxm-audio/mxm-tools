#!/usr/bin/env python3
"""Canonical MXM A/B listening page with hard pre-page audit gate and one-click fault tagger.

Promoted from mxm-twf-synth/tools/page.py into tools/mxm-tools/page/ so every product
(TWF drums, TWF synth, realtime physical strings, offline guitar3d) shares one page.

Contract (workspace AGENTS.md):
  - Pressing a take or a sound plays that sound alone from its start (no Play button).
  - Every take plays at one loudness (A-weighted over its first second), quietest peak at -1 dBFS,
    models at their take's gain, sub-20 Hz stripped.
  - Four pictures per take/model via mxm-drum-machine's ab_plot.py (when present in workspace).
  - Hard pre-page gate: if <root>/<newest_run>/audit.json has verdict == BLOCK, refuses to build
    unless `--allow-faults "<reason>"` is passed (and shows that reason + known faults on the page).

Usage:
  python3 -E -P page.py <manifest.tsv> <root> <run> [<run2>...] [--allow-faults "reason"]
"""

from __future__ import annotations

import gc
import json
import os
import shutil
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
MXM_TOOLS = HERE.parent
if str(MXM_TOOLS) not in sys.path:
    sys.path.insert(0, str(MXM_TOOLS))
from mem_guard import guard_env, guard_heavy  # noqa: E402

guard_env()

import numpy as np  # noqa: E402
from PIL import Image, ImageDraw  # noqa: E402

sys.path.insert(0, str(MXM_TOOLS / "audit"))
from audit import read_wav, strip_sub_audio, a_weighted, find_anchor  # noqa: E402

# Optional 4-view plotter from sibling workspace checkout (never a hard dependency standalone)
os.environ["AB_PLOT_SPAN_S"] = "10"
_AB_PLOT_DIR = MXM_TOOLS.parents[1] / "instruments" / "mxm-drum-machine" / "crates" / "mxm-drum-machine-dsp" / "tools"
if _AB_PLOT_DIR.exists():
    sys.path.insert(0, str(_AB_PLOT_DIR))
    import ab_plot  # noqa: E402
else:
    ab_plot = None

LEAD_S = 0.010
VIEWS = {"onset": "ONSET", "cycles": "CYCLES", "whole": "WHOLE NOTE", "spectrogram": "SPECTROGRAM"}


def onset(x: np.ndarray, rate: int | None = None) -> int:
    if rate is not None:
        anchor, _ = find_anchor(x, rate)
        return anchor
    a = np.abs(x)
    pk = float(a.max()) if len(a) else 0.0
    return int(np.argmax(a >= 0.01 * pk)) if pk > 0 else 0


def pictures(ident: int, title: str, f0: float | None, take: Path, model: Path, out: Path, fonts: dict):
    if ab_plot is None:
        return
    out.mkdir(parents=True, exist_ok=True)
    m = ab_plot.read_wav(model)
    t = ab_plot.read_wav(take)
    m["onset"] = find_anchor(m["x"], m["rate"])[0]
    t["onset"] = find_anchor(t["x"], t["rate"])[0]
    ab_plot.render(
        {"id": ident, "label": "", "machine": "", "voice": ""},
        f0,
        m,
        t,
        out,
        fonts,
    )
    for view, name in VIEWS.items():
        path = out / f"{ident:03d}-{view}.png"
        img = Image.open(path).convert("RGB")
        draw = ImageDraw.Draw(img)
        draw.rectangle([0, 0, ab_plot.WIDTH, ab_plot.TOP - 1], fill="white")
        draw.text((ab_plot.LEFT, 6), f"{title}  ·  {name}", fill=ab_plot.TEXT, font=fonts["title"])
        img.save(path, optimize=True)


def write16(path: Path, x: np.ndarray, rate: int):
    y = np.clip(np.round(x * 32767.0), -32768, 32767).astype("<i2").tobytes()
    head = b"RIFF" + (36 + len(y)).to_bytes(4, "little") + b"WAVEfmt "
    head += (16).to_bytes(4, "little") + (1).to_bytes(2, "little") + (1).to_bytes(2, "little")
    head += rate.to_bytes(4, "little") + (rate * 2).to_bytes(4, "little")
    head += (2).to_bytes(2, "little") + (16).to_bytes(2, "little") + b"data" + len(y).to_bytes(4, "little")
    path.write_bytes(head + y)


def loudness(x: np.ndarray, rate: int) -> float:
    a = onset(x, rate)
    seg = x[a : a + int(rate)]
    if len(seg) < 16:
        seg = x[: int(rate)]
    aw = a_weighted(seg, rate)
    return float(10.0 * np.log10(np.mean(aw * aw) + 1e-30))


def cut(x: np.ndarray, rate: int) -> np.ndarray:
    i = max(0, onset(x, rate) - int(LEAD_S * rate))
    return x[i:]


def top_listener(cmp_path: Path):
    if not cmp_path.exists():
        return None, []
    c = json.loads(cmp_path.read_text(encoding="utf-8"))
    audible_f = [f for f in c["findings"] if f["units"] >= 1.0]
    five = [f for f in audible_f if f["units"] >= 5.0]
    best = sorted(audible_f, key=lambda f: -f["score"])[:3]
    out = []
    for f in best:
        where = []
        if f.get("window_ms"):
            where.append("{:.0f}–{:.0f} ms".format(*f["window_ms"]))
        if f.get("band_hz"):
            where.append("{:.0f}–{:.0f} Hz".format(*f["band_hz"]))
        out.append({
            "what": f.get("phrase") or f["label"],
            "where": ", ".join(where),
            "from": f["reference"],
            "to": f["candidate"],
            "unit": f["unit"],
            "x": round(f["units"], 1),
        })
    return len(five), out


def header(manifest: Path, root: Path, runs: list[str]):
    if "meatbass" in manifest.name:
        return (
            "Double bass: take and model",
            f"mxm-twf · W4 · Meatbass pizzicato · runs {', '.join(runs)}",
            "Every Meatbass pizzicato take (soft vl1 to hard vl4) beside the models built from it.",
        )
    if "salamander" in manifest.name or root.name == "piano":
        n = sum(1 for l in manifest.read_text(encoding="utf-8").splitlines() if l and not l.startswith("#"))
        some = (
            "Every take" if manifest.name == "salamander.tsv"
            else "One take" if n == 1
            else "One take of every note" if "subset" in manifest.name
            else f"{n} takes"
        )
        return (
            "Piano: take and model",
            f"mxm-twf · W5 · Salamander Grand Piano V3 · runs {', '.join(runs)}",
            f"{some} of Salamander Grand Piano V3 (soft v4, middle v10, loud v16) beside the models built from it.",
        )
    return (None, None, None)


def load_audits(root: Path, runs: list[str]) -> dict[str, dict]:
    audits = {}
    for r in runs:
        p = root / r / "audit.json"
        if p.exists():
            audits[r] = json.loads(p.read_text(encoding="utf-8"))
    return audits


def parse_args(argv: list[str]):
    allow_faults = None
    out_dir = None
    pos = []
    i = 0
    while i < len(argv):
        if argv[i] == "--allow-faults":
            if i + 1 >= len(argv) or not argv[i + 1].strip():
                sys.exit("page.py: --allow-faults requires a non-empty reason")
            allow_faults = argv[i + 1].strip()
            i += 2
        elif argv[i] == "--out":
            out_dir = Path(argv[i + 1])
            i += 2
        else:
            pos.append(argv[i])
            i += 1
    if len(pos) < 3:
        sys.exit("Usage: page.py <manifest.tsv> <root> <run> [<run2>...] [--allow-faults <reason>] [--out <dir>]")
    return Path(pos[0]), Path(pos[1]), pos[2:], allow_faults, out_dir


def main(argv: list[str] | None = None):
    guard_heavy("page", max_gib=8, allow_reexec=(argv is None))
    manifest, root, runs, allow_faults, out_override = parse_args(sys.argv[1:] if argv is None else argv)

    # --- Hard Pre-Page Audit Gate ---
    audits = load_audits(root, runs)
    newest = runs[0]
    if newest in audits and audits[newest].get("verdict") == "BLOCK":
        a = audits[newest]
        if not allow_faults:
            print(f"PAGE GATE BLOCKED for run '{newest}': audit.json has verdict BLOCK "
                  f"({a['counts']['block_takes']}/{a['counts']['takes']} takes, "
                  f"{a['counts']['set_blocks']} set-level blocks).", file=sys.stderr)
            for f in a.get("set_findings", [])[:6]:
                if f["severity"] == "BLOCK":
                    print(f"  [BLOCK] {f['code']}: {f['msg']}", file=sys.stderr)
            print("Fix the faults first, or pass --allow-faults \"<reason>\" to publish with an explicit banner.",
                  file=sys.stderr)
            sys.exit(2)
        else:
            print(f"page: publishing '{newest}' with --allow-faults: {allow_faults}", file=sys.stderr)
    elif newest not in audits:
        print(f"page: note — no {root / newest / 'audit.json'} found (run audit.py first for pre-page gating).",
              file=sys.stderr)

    out = out_override or (root / "page")
    for old in ("audio", "images"):
        shutil.rmtree(out / old, ignore_errors=True)
    (out / "audio").mkdir(parents=True, exist_ok=True)
    fonts = (
        {"title": ab_plot.font(17, True), "label": ab_plot.font(14, True), "tiny": ab_plot.font(11)}
        if ab_plot is not None else {}
    )

    f0s = {}
    for r in runs:
        model = root / r / "model.json"
        if model.exists():
            for n in json.loads(model.read_text(encoding="utf-8")).get("notes", []):
                f0s.setdefault(n["name"], n["f0"])

    # Map audit per-take verdicts by (col, row) for quick lookup
    audit_by_take: dict[str, dict[tuple[str, str], dict]] = {}
    for r, a in audits.items():
        audit_by_take[r] = {(t["col"], t["row"]): t for t in a.get("takes", [])}

    def pairs():
        for line in manifest.read_text(encoding="utf-8").splitlines():
            if not line.strip() or line.startswith("#"):
                continue
            name, note, strength, path = line.split("\t")[:4]
            renders = {r: root / r / "renders" / f"{name}.wav" for r in runs}
            renders = {r: p for r, p in renders.items() if p.exists()}
            if not renders:
                continue
            x, rx = read_wav(path)
            take_s = cut(strip_sub_audio(x, rx), rx)
            take_l = loudness(take_s, rx)
            sounds = {"take": (take_s, rx)}
            for r, p in renders.items():
                y, ry = read_wav(p)
                mod_s = cut(strip_sub_audio(y, ry), ry)
                # Match each model's anchored A-weighted loudness to its take's before peak headroom scaling,
                # so a pre-pluck rustle in a take never biases model-vs-take level on the listening page.
                mod_s = mod_s * (10.0 ** ((take_l - loudness(mod_s, ry)) / 20.0))
                sounds[r] = (mod_s, ry)
            yield name, note, strength, sounds

    gains = {}
    for name, _, _, sounds in pairs():
        peak = max(float(np.max(np.abs(s))) for s, _ in sounds.values())
        if peak <= 0:
            continue
        top_gain = 10.0 ** (-1.0 / 20.0) / peak
        take, rate = sounds["take"]
        gains[name] = (top_gain, loudness(take, rate) + 20.0 * np.log10(top_gain))
    level = min((g[1] for g in gains.values()), default=0.0)

    takes = []
    for name, note, strength, sounds in pairs():
        top_gain, loud = gains.get(name, (1.0, level))
        gain = top_gain * 10.0 ** ((level - loud) / 20.0)
        files = {}
        for k, (s, rate) in sounds.items():
            f = f"audio/{name}-{k}.wav"
            write16(out / f, s * gain, rate)
            files[k] = f
        ident = len(takes) + 1
        entry = {
            "name": name,
            "id": ident,
            "note": note,
            "strength": strength,
            "files": files,
            "duration": round(len(sounds["take"][0]) / sounds["take"][1], 2),
            "runs": {},
        }
        title = f"{note} {'medium' if strength == 'med' else strength}"
        for r in runs:
            n5, best = top_listener(root / r / "cmp" / f"{name}.json")
            run_rec: dict = {"five": n5, "top": best}
            at = audit_by_take.get(r, {}).get((note, strength))
            if at:
                run_rec["audit"] = {
                    "verdict": at["verdict"],
                    "top_code": at["findings"][0]["code"] if at["findings"] else None,
                    "findings": [{"code": f["code"], "sev": f["severity"], "msg": f["msg"]} for f in at["findings"][:5]],
                }
            entry["runs"][r] = run_rec
            if r in files and ab_plot is not None:
                pictures(
                    ident,
                    title + ("" if len(runs) == 1 else f", model {r}"),
                    f0s.get(name),
                    out / files["take"],
                    out / files[r],
                    out / "images" / r,
                    fonts,
                )
        takes.append(entry)
        gc.collect()
        print("page:", name)

    (out / "index.html").write_text((HERE / "page.html").read_text(encoding="utf-8"), encoding="utf-8")
    data: dict = {"runs": runs, "takes": takes}
    for key, value in zip(("title", "eyebrow", "lede"), header(manifest, root, runs)):
        if value:
            data[key] = value
    if newest in audits:
        a = audits[newest]
        data["audit"] = {
            "run": newest,
            "verdict": a["verdict"],
            "counts": a["counts"],
            "allow_faults": allow_faults,
            "set_findings": [{"code": f["code"], "sev": f["severity"], "msg": f["msg"]} for f in a.get("set_findings", [])[:8]],
        }
    (out / "page-data.js").write_text(
        "// Written by tools/mxm-tools/page/page.py.\nconst DATA = " + json.dumps(data, ensure_ascii=False, indent=1) + ";\n",
        encoding="utf-8",
    )


if __name__ == "__main__":
    main()
