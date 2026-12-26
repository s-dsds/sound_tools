//! Music to judge Upright, Offbeat, Wacka, Roots, Dubwise and the kits of Pads by: six tracks, a tour through
//! the articulations of each instrument, and on demand every factory preset and comparisons for the ear.
//!
//! ```text
//! cargo run --release -p string-engine --example string-demo -- [tracks] [tours] [--presets]
//!     [drums FOLDER] [clips FOLDER --before FOLDER] [--mp3] [--only TEXT] [--take KEY] [--out FOLDER] [--stems] [--check] [--tab] [key=value ...]
//! ```
//!
//! Without words: tracks and tours, to target/demo/strings/. `--check` measures the tracks (balance,
//! bass against drums, notes against chords), `--tab` prints what the hands do; neither writes files.
//! `--only` takes several parts of names with a comma between them, `--take` leaves only one take of the presets,
//! and `key=value` turns something in them first. `drums` is the drummer alone: every track's drums, and every
//! ready-made kit of Pads, its sounds and then four bars, all without a limiter. `clips` are comparisons: the
//! same music in several sounds, equally loud, their order in the name of the file; `--before` is where the
//! presets of the first round are (`offbeat/02-roots-skank.wav`...). `--mp3` asks ffmpeg for an MP3 beside
//! every WAV.

mod band;
mod check;
mod clips;
mod desk;
mod drums;
mod presets;
mod score;
mod sound;
#[path = "../player-print/tab.rs"]
mod tab;
mod tour;
mod tracks;

use sound::{db, loudness, peak, write_wav, Sound, RATE};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use tracks::Track;

/// Others want to use the machine, too.
const THREADS: usize = 3;

/// `work` for every number below `n`, on some threads; the results in order.
fn parallel<T: Send>(n: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let done = Mutex::new((0..n).map(|_| None).collect::<Vec<Option<T>>>());
    std::thread::scope(|scope| {
        for _ in 0..THREADS.min(n) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= n {
                    break;
                }
                let result = work(i);
                done.lock().unwrap()[i] = Some(result);
            });
        }
    });
    done.into_inner().unwrap().into_iter().flatten().collect()
}

struct Options {
    tracks: bool,
    tours: bool,
    presets: bool,
    /// Where the drums alone go.
    drums: Option<PathBuf>,
    /// Where the comparisons go, and where the presets of the first round are.
    clips: Option<PathBuf>,
    before: PathBuf,
    mp3: bool,
    only: String,
    take: Option<String>,
    sets: Vec<(String, f32)>,
    out: PathBuf,
    stems: bool,
    check: bool,
    tab: bool,
}

fn options() -> Result<Options, String> {
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/demo/strings");
    let (tracks, tours, presets, stems, check, tab) = (false, false, false, false, false, false);
    let before = out.join("presets");
    let mut o = Options { tracks, tours, presets, drums: None, clips: None, before, mp3: false, only: String::new(), take: None, sets: Vec::new(), out, stems, check, tab };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs something after it"));
        match arg.trim_start_matches("--") {
            "tracks" => o.tracks = true,
            "tours" => o.tours = true,
            "presets" => o.presets = true,
            "drums" => o.drums = Some(value()?.into()),
            "clips" => o.clips = Some(value()?.into()),
            "before" => o.before = value()?.into(),
            "mp3" => o.mp3 = true,
            "only" => o.only = value()?.to_lowercase(),
            "take" => o.take = Some(value()?),
            "out" => o.out = value()?.into(),
            "stems" => o.stems = true,
            "check" => o.check = true,
            "tab" => o.tab = true,
            set if set.contains('=') => {
                let (key, v) = set.split_once('=').unwrap_or_default();
                o.sets.push((key.into(), v.parse().map_err(|_| format!("{v:?} is no number"))?));
            }
            _ => return Err(format!("{arg:?} means nothing here: see the top of the example")),
        }
    }
    if !(o.tracks || o.tours || o.presets || o.drums.is_some() || o.clips.is_some()) {
        (o.tracks, o.tours) = (true, true);
    }
    Ok(o)
}

fn main() {
    if let Err(e) = options().and_then(|o| run(&o)) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn report(file: &str, sound: &Sound) -> String {
    let seconds = sound[0].len() as f64 / RATE;
    format!("{file:<40} {seconds:5.1} s  {:6.1} LUFS  peak {:5.1} dBFS", loudness(sound), db(peak(sound)))
}

/// A WAV, and an MP3 beside it if that is wanted.
fn write(o: &Options, file: &Path, sound: &Sound) -> Result<(), String> {
    write_wav(file, sound)?;
    if o.mp3 {
        let mut ffmpeg = std::process::Command::new("ffmpeg");
        ffmpeg.args(["-nostdin", "-v", "error", "-y", "-i"]).arg(file).args(["-codec:a", "libmp3lame", "-q:a", "2"]);
        let done = ffmpeg.arg(file.with_extension("mp3")).status().map_err(|e| format!("ffmpeg: {e}"))?;
        if !done.success() {
            return Err(format!("ffmpeg made no MP3 of {}", file.display()));
        }
    }
    Ok(())
}

fn run(o: &Options) -> Result<(), String> {
    let wanted = |name: &str| o.only.split(',').any(|part| name.to_lowercase().contains(part));
    if o.tracks {
        let all: Vec<Track> = Track::all()?.into_iter().filter(|t| wanted(t.name)).collect();
        if o.tab {
            all.iter().for_each(check::print_tab);
        } else {
            make_tracks(o, &all)?;
        }
    }
    if let Some(folder) = &o.drums {
        println!("\ndrums alone; the crest is of the loudest side, over the whole file");
        for (name, sound) in drums::tour::all(&Track::all()?, wanted)? {
            let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
            let crest = db(peak(&sound)) - db(rms(&sound[0]).max(rms(&sound[1])));
            write(o, &folder.join(format!("{name}.wav")), &sound)?;
            println!("{}  crest {crest:4.1} dB", report(&format!("{name}.wav"), &sound));
        }
    }
    if let Some(folder) = &o.clips {
        let jobs: Vec<_> = clips::all(&o.before).into_iter().filter(|j| wanted(&j.name)).collect();
        println!("\ncomparisons");
        for clip in parallel(jobs.len(), |i| jobs[i].run()) {
            let clip = clip?;
            write(o, &folder.join(format!("{}.wav", clip.name)), &clip.sound)?;
            println!("{}", report(&clip.name, &clip.sound));
            clip.list.iter().for_each(|(second, name, loud)| println!("  {second:5.1} s  {name:<22} {loud:6.1} LUFS"));
        }
    }
    if o.tours {
        let all: Vec<_> = tour::all()?.into_iter().filter(|t| wanted(&format!("tour-{}", t.kind.key()))).collect();
        if o.tab {
            for t in &all {
                let beats = t.seconds() * t.bpm() / 60.0;
                let hands = t.part().hands(0.0, sound::frames(t.seconds()));
                println!("\n{}, {}\n{}", t.kind.name(), t.preset(), tab::write(t.kind, &hands, t.bpm(), beats));
            }
            return Ok(());
        }
        let rendered = parallel(all.len(), |i| all[i].render());
        for (t, (sound, loud)) in all.iter().zip(&rendered) {
            let name = format!("tour-{}.wav", t.kind.key());
            if !o.check {
                write(o, &o.out.join(&name), sound)?;
            }
            println!("\n{}\n  on the preset {}", report(&name, sound), t.preset());
            for ((seconds, title, hint), loud) in t.list().iter().zip(loud) {
                println!("  {seconds:5.1} s  {title:<22} {loud:6.1} LUFS  {hint}");
            }
        }
    }
    if o.presets {
        let all: Vec<_> = presets::list(o.take.as_deref()).into_iter().filter(|(_, p)| wanted(&format!("{}/{}", p.kind.key(), p.name))).collect();
        println!("\npresets: seconds and loudness as written, then tempo and the loudness the preset has by itself");
        let lines = parallel(all.len(), |i| {
            let (n, p) = all[i];
            let (sound, bpm, own) = presets::render_one(&o.sets.iter().fold(p.clone(), |p, (key, v)| p.with(key, *v)))?;
            let take = p.kind.takes()[usize::from(p.take)].key;
            let name = format!("presets/{}/{take}/{n:02}-{}.wav", p.kind.key(), presets::slug(&p.name));
            write_wav(&o.out.join(&name), &sound)?;
            Ok::<_, String>(format!("{}  {bpm:4.0} bpm  own {own:6.1}", report(&name, &sound)))
        });
        for line in lines {
            println!("{}", line?);
        }
    }
    Ok(())
}

fn make_tracks(o: &Options, all: &[Track]) -> Result<(), String> {
    // Every player of every track is a job of its own.
    let players = |(t, track): (usize, &Track)| (0..=track.parts.len()).map(move |p| (t, p));
    let jobs: Vec<(usize, usize)> = all.iter().enumerate().flat_map(players).collect();
    let mut strips = parallel(jobs.len(), |j| all[jobs[j].0].strip(jobs[j].1)).into_iter();
    let grouped: Vec<Vec<_>> = all.iter().map(|t| strips.by_ref().take(t.parts.len() + 1).collect()).collect();
    let grouped = Mutex::new(grouped.into_iter().map(Some).collect::<Vec<_>>());
    let mixed = parallel(all.len(), |t| {
        let strips = grouped.lock().unwrap()[t].take().unwrap_or_default();
        all[t].mixed(strips)
    });
    for (track, m) in all.iter().zip(&mixed) {
        let name = format!("{}.wav", track.name);
        println!("\n{}  limiter {:.1} dB, over 2 dB for {:.1} % of the time\n  {}", report(&name, &m.mix), m.limited.most, 100.0 * m.limited.often, track.about);
        if o.check {
            check::print(track, m);
            continue;
        }
        write(o, &o.out.join(&name), &m.mix)?;
        let back = m.back.as_ref().map(|b| ("effect", b));
        for (label, stem) in m.strips.iter().map(|s| (s.label, &s.sound)).chain(back).filter(|_| o.stems) {
            // Half as loud, as nothing holds their peaks.
            let half = stem.each_ref().map(|s| s.iter().map(|x| 0.5 * x).collect());
            write_wav(&o.out.join(format!("stems/{}/{}.wav", track.name, presets::slug(label))), &half)?;
        }
        let sections: Vec<String> = track.sections.iter().map(|s| format!("{:.1} {}", track.seconds_at(s.0), s.1)).collect();
        println!("  seconds: {}", sections.join(", "));
    }
    Ok(())
}
