//! `synthetic-audio`: renders the synthetic test sets and their ground truth.

use mxm_synthetic_audio::Result;
use mxm_synthetic_audio::json::Json;
use mxm_synthetic_audio::sets::{self, Context};
use mxm_synthetic_audio::truth::{self, Take};
use std::path::{Path, PathBuf};

/// Every set, in the order they are rendered, with its instruments. They keep the brief's
/// numbers (1, 2 and 4 to 8; set 9 is `REVERB`); its set 3, hum, is not made.
const SETS: &[(&str, &[&str])] = &[
    ("legato", &sets::legato::INSTRUMENTS),
    ("wide-vibrato", &sets::vibrato::INSTRUMENTS),
    ("weak-fundamental", &sets::weak::INSTRUMENTS),
    ("dynamics", &sets::dynamics::INSTRUMENTS),
    ("re-entry", &sets::reentry::INSTRUMENTS),
    ("soft-attack", &sets::soft::INSTRUMENTS),
    ("repeated", &sets::repeated::INSTRUMENTS),
];

/// The files that also get a copy rendered at 44.1 kHz, `(set, instrument, nn)`: a fixed few of
/// the sets, so which ones doesn't depend on what one run renders.
const COPIED: &[(&str, &str, usize)] = &[
    ("legato", "cello", 1),
    ("legato", "voice", 2),
    ("wide-vibrato", "soprano", 1),
    ("weak-fundamental", "bassoon", 1),
    ("dynamics", "clarinet", 1),
    ("soft-attack", "horn", 1),
];

/// Set 9: files of sets 1, 4 and 5 again in a room, the instruments rotated:
/// `(set, instrument, nn, RT60 s, also at 44.1 kHz)`.
const REVERB: &[(&str, &str, usize, f64, bool)] = &[
    ("legato", "cello", 1, 0.5, true),
    ("weak-fundamental", "bassoon", 1, 0.5, false),
    ("dynamics", "clarinet", 1, 0.5, false),
    ("legato", "voice", 2, 3.0, false),
    ("dynamics", "voice", 1, 3.0, true),
];

fn build(set: &str, ctx: &Context, instrument: &str) -> Result<Vec<Take>> {
    Ok(match set {
        "legato" => sets::legato::files(ctx, instrument),
        "wide-vibrato" => sets::vibrato::files(ctx, instrument),
        "weak-fundamental" => sets::weak::files(ctx, instrument),
        "dynamics" => sets::dynamics::files(ctx, instrument),
        "re-entry" => sets::reentry::files(ctx, instrument),
        "soft-attack" => sets::soft::files(ctx, instrument),
        "repeated" => sets::repeated::files(ctx, instrument),
        other => return Err(format!("no set {other:?}").into()),
    })
}

fn param(take: &Take, key: &str) -> Option<Json> {
    match &take.params {
        Json::Obj(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()),
        _ => None,
    }
}

/// Lays a take out, finishes it as its set asks (a room, its level, a noise floor) and writes it;
/// returns its listing line.
fn finish(root: &Path, mut take: Take, room: Option<f64>) -> Result<String> {
    let mut laid = take.lay_out();
    if let Some(rt60) = room {
        let (wet, params) =
            mxm_synthetic_audio::reverb::apply(&laid.audio, rt60, take.rate, take.seed);
        laid.audio = wet;
        take.params.push("room", params);
    }
    if take.set == "dynamics" {
        sets::dynamics::finish_levels(&mut take, &mut laid);
    } else {
        let gain = sets::normalise(&mut laid.audio, -3.0);
        take.params.push("normalised_gain_db", gain);
        if let Some(Json::Num(floor)) = param(&take, "noise_floor_dbfs") {
            let mut rng = mxm_synthetic_audio::dsp::Rng::stream(take.seed, "noise floor");
            let level = mxm_synthetic_audio::dsp::db_to_gain(floor);
            for v in laid.audio.iter_mut() {
                *v += level * rng.normal();
            }
        }
    }
    truth::write(root, &take, &laid, mxm_synthetic_audio::GENERATOR)?;
    let seconds = laid.audio.len() as f64 / take.rate;
    if !(20.0..=90.0).contains(&seconds) {
        eprintln!(
            "warning: {} is {seconds:.1} s, outside 20 to 90",
            take.slug()
        );
    }
    Ok(format!(
        "{}	{}	{}	{:.1} s	{} Hz	{} notes",
        take.slug(),
        take.set,
        take.instrument,
        seconds,
        take.rate,
        laid.notes.len()
    ))
}

/// Renders the sets named (all when none) into `root`, newDAWn's `examples/audio`.
fn render(root: &Path, only_sets: &[String], only_instruments: &[String]) -> Result<()> {
    let mut listing = Vec::new();
    for &(set, instruments) in SETS {
        if !only_sets.is_empty() && !only_sets.iter().any(|s| s == set) {
            continue;
        }
        for &instrument in instruments {
            if !only_instruments.is_empty() && !only_instruments.iter().any(|s| s == instrument) {
                continue;
            }
            let takes = build(set, &Context { rate: 48_000.0 }, instrument)?;
            let copies: Vec<usize> = takes
                .iter()
                .map(|t| t.nn)
                .filter(|&nn| COPIED.contains(&(set, instrument, nn)))
                .collect();
            for take in takes {
                let line = finish(root, take, None)?;
                println!("{line}");
                listing.push(line);
            }
            if !copies.is_empty() {
                let takes = build(set, &Context { rate: 44_100.0 }, instrument)?;
                for mut take in takes.into_iter().filter(|t| copies.contains(&t.nn)) {
                    take.suffix = "-44k".into();
                    take.params.push(
                        "copy_of",
                        format!("synth-{}-{}-{:02}", take.set, take.instrument, take.nn),
                    );
                    take.params.push("rendered_at_44100", true);
                    let line = finish(root, take, None)?;
                    println!("{line}");
                    listing.push(line);
                }
            }
        }
    }
    if only_sets.is_empty() || only_sets.iter().any(|s| s == "reverb") {
        for &(set, instrument, nn, rt60, also_44k) in REVERB {
            if !only_instruments.is_empty() && !only_instruments.iter().any(|s| s == instrument) {
                continue;
            }
            let rates: &[f64] = if also_44k {
                &[48_000.0, 44_100.0]
            } else {
                &[48_000.0]
            };
            for &rate in rates {
                let takes = build(set, &Context { rate }, instrument)?;
                let mut take = takes
                    .into_iter()
                    .find(|t| t.nn == nn)
                    .ok_or("no such file")?;
                take.suffix = format!(
                    "-rt{:02}{}",
                    (rt60 * 10.0).round() as u32,
                    if rate == 44_100.0 { "-44k" } else { "" }
                );
                take.params
                    .push("dry_copy_of", format!("synth-{set}-{instrument}-{nn:02}"));
                let line = finish(root, take, Some(rt60))?;
                println!("{line}");
                listing.push(line);
            }
        }
    }
    let path = root.join("synthetic").join("listing.tsv");
    let mut text = String::from("slug\tset\tinstrument\tlength\trate\tnotes\n");
    if let Ok(old) = std::fs::read_to_string(&path) {
        let new_slugs: Vec<&str> = listing
            .iter()
            .filter_map(|l| l.split('\t').next())
            .collect();
        for line in old.lines().skip(1) {
            if !new_slugs.contains(&line.split('\t').next().unwrap_or("")) {
                text.push_str(line);
                text.push('\n');
            }
        }
    }
    for line in &listing {
        text.push_str(line);
        text.push('\n');
    }
    std::fs::write(path, text)?;
    Ok(())
}

/// The case files named: files as they are, folders' `*.json` in name order.
fn case_files(paths: &[String]) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for p in paths {
        let path = PathBuf::from(p);
        if path.is_dir() {
            let mut found: Vec<PathBuf> = std::fs::read_dir(&path)?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "json"))
                .collect();
            found.sort();
            files.extend(found);
        } else {
            files.push(path);
        }
    }
    Ok(files)
}

/// `cases <out> <files or folders>… [--tier T] [--only TEXT] [--jobs N]`: every case of the files
/// (of one tier; whose slug holds TEXT) made and written under `out`, with `out/listing.tsv`.
fn render_cases(args: &[String]) -> Result<()> {
    use mxm_synthetic_audio::cases;
    let out = PathBuf::from(args.first().ok_or("cases <out> <case files>…")?);
    let mut paths = Vec::new();
    let (mut tier, mut only, mut jobs) = (None, None, None);
    let mut rest = args[1..].iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--tier" => tier = rest.next().cloned(),
            "--only" => only = rest.next().cloned(),
            "--jobs" => jobs = rest.next().map(|j| j.parse::<usize>()).transpose()?,
            _ => paths.push(arg.clone()),
        }
    }
    let mut all = Vec::new();
    for file in case_files(&paths)? {
        all.extend(cases::load(&file)?);
    }
    let chosen: Vec<cases::Expanded> = all
        .into_iter()
        .filter(|c| tier.as_ref().is_none_or(|t| c.tiers.contains(t)))
        .filter(|c| only.as_ref().is_none_or(|o| c.slug().contains(o.as_str())))
        .collect();
    if chosen.is_empty() {
        return Err("no case to make".into());
    }
    std::fs::create_dir_all(&out)?;
    let jobs = jobs
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(4, |n| n.get()))
        .max(1);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results: Vec<std::result::Result<String, String>> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..jobs)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(case) = chosen.get(i) else { break };
                        let line = cases::make(case, None, false, None)
                            .and_then(|made| {
                                cases::write(&out, case, &made, mxm_synthetic_audio::GENERATOR)
                            })
                            .map_err(|e| format!("{}: {e}", case.slug()));
                        done.push((i, line));
                    }
                    done
                })
            })
            .collect();
        let mut all: Vec<(usize, std::result::Result<String, String>)> = workers
            .into_iter()
            .flat_map(|w| w.join().expect("a worker panicked"))
            .collect();
        all.sort_by_key(|(i, _)| *i);
        all.into_iter().map(|(_, r)| r).collect()
    });
    let mut lines = Vec::new();
    let mut failed = 0;
    for r in results {
        match r {
            Ok(line) => {
                println!("{line}");
                lines.push(line);
            }
            Err(e) => {
                eprintln!("error: {e}");
                failed += 1;
            }
        }
    }
    cases::write_listing(&out, &lines)?;
    eprintln!("{} cases made, {failed} failed", lines.len());
    if failed > 0 {
        return Err(format!("{failed} cases failed").into());
    }
    Ok(())
}

/// `rerender <case.json> --f0 <tsv|own> [--formants kept|moved] [--stem voice|mix] --out <wav>`:
/// a written case made again on another f0, its streams and level the same.
fn rerender(args: &[String]) -> Result<()> {
    use mxm_synthetic_audio::cases;
    let sidecar_path = args.first().ok_or("rerender <case.json> --f0 … --out …")?;
    let sidecar = Json::parse(&std::fs::read_to_string(sidecar_path)?)?;
    let (mut f0, mut moved, mut stem, mut out) = (None, false, "mix".to_owned(), None);
    let mut rest = args[1..].iter();
    while let Some(arg) = rest.next() {
        let value = rest.next().ok_or("a value after the flag")?;
        match arg.as_str() {
            "--f0" => f0 = Some(value.clone()),
            "--formants" => moved = value == "moved",
            "--stem" => stem = value.clone(),
            "--out" => out = Some(PathBuf::from(value)),
            other => return Err(format!("unknown flag {other}").into()),
        }
    }
    let text = |key: &str| -> Result<String> {
        Ok(sidecar
            .get(key)
            .and_then(Json::as_str)
            .ok_or_else(|| format!("the sidecar has no {key}"))?
            .to_owned())
    };
    let (list, name, slug) = (text("list")?, text("case")?, text("slug")?);
    let rate = sidecar
        .get("sample_rate_hz")
        .and_then(Json::as_f64)
        .ok_or("no rate")?;
    let case = cases::Expanded {
        suffix: slug
            .strip_prefix(&format!("{list}-{name}"))
            .unwrap_or("")
            .to_owned(),
        list,
        name,
        rate,
        spec: sidecar.get("spec").cloned().ok_or("no spec")?,
        tiers: Vec::new(),
        family: String::new(),
        axes: Vec::new(),
    };
    let gain = sidecar
        .at_path("measured.gain_db")
        .and_then(Json::as_f64)
        .map(mxm_synthetic_audio::dsp::db_to_gain);
    let lead_s = sidecar.get("lead_s").and_then(Json::as_f64).unwrap_or(0.3);
    let duration = sidecar
        .get("duration_s")
        .and_then(Json::as_f64)
        .unwrap_or(60.0);
    let track = cases::f0_track(
        f0.as_deref().ok_or("--f0 <tsv|own>")?,
        rate,
        lead_s,
        (duration * rate) as usize + 1,
    )?;
    let made = cases::make(&case, track.as_deref(), moved, gain)?;
    let audio = if stem == "mix" {
        made.mix
    } else {
        made.stems
            .into_iter()
            .find(|(n, _)| *n == stem)
            .ok_or_else(|| format!("no stem {stem}"))?
            .1
    };
    let samples: Vec<f32> = audio.iter().map(|&v| v as f32).collect();
    mxm_audio_file::write(
        out.ok_or("--out <wav>")?,
        &samples,
        1,
        rate as u32,
        mxm_audio_file::Target::WavFloat32,
    )?;
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("cases") => render_cases(&args[1..])?,
        Some("rerender") => rerender(&args[1..])?,
        Some("render") => {
            // render <examples/audio> [--sets a,b] [--instruments a,b]
            let root = PathBuf::from(args.get(1).ok_or("render <examples/audio>")?);
            let mut sets = Vec::new();
            let mut instruments = Vec::new();
            let mut rest = args[2..].iter();
            while let Some(arg) = rest.next() {
                let list = rest.next().ok_or("a list after the flag")?;
                let names = list.split(',').map(str::to_owned).collect();
                match arg.as_str() {
                    "--sets" => sets = names,
                    "--instruments" => instruments = names,
                    other => return Err(format!("unknown flag {other}").into()),
                }
            }
            render(&root, &sets, &instruments)?;
        }
        _ => eprintln!("usage: synthetic-audio cases|rerender|render ..."),
    }
    Ok(())
}
