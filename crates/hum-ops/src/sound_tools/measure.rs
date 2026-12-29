//! `measure`: hearing in numbers.

use super::args::Args;
use super::listen::{properties, Listen, ARGS};
use super::{cut, from_file, names, without};
use crate::deed::render::{only_solo, render_song, sound_of};
use crate::measure::parts::{alone, cable_alone, muted_before, reaches, sections, sources_of, voices, Section, Voice};
use crate::measure::repeats::{bars, count, longest};
use crate::measure::{held_too_long, words, Question, Report, BANDS, OCTAVES};
use crate::toolbox::{Effect, Reply, Tool};
use crate::Workspace;
use hum_link::Point;
use hum_song::MachineId;
use sample_ops::{edit, Sound};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Columns of a picture over time.
const COLUMNS: usize = 64;
/// Loudness units for each mark of such a picture.
const STEP: f64 = 3.0;
/// Machines that are rendered one by one in a call.
const MACHINES: usize = 40;
/// Peaks that stand less than this over the loudness are squashed flat, in dB.
const SQUASHED: f64 = 5.5;
/// What comes back from a room or an echo so far under the whole song might as well not be there, in dB.
const UNHEARD: f64 = 24.0;
/// A silence worth a word, in seconds.
const SILENCE: f64 = 0.5;

pub(super) fn tool() -> Tool {
    let mut properties = properties();
    let all = properties.as_object_mut().expect("it was written as an object");
    all.insert("each".into(), json!({"type": "string", "enum": ["none", "machine", "section"], "default": "none",
        "description": "machine: every machine by itself too, which takes a render for each. section: the balance of every section too"}));
    all.insert("file".into(), json!({"type": "string", "description": "Listen to this file that render has written instead of rendering again, which takes a moment only: \"mix.wav\" in the renders of the song. from and to still name a part of the song"}));
    all.insert("machines".into(), json!({"type": "array", "items": {"type": "string"}, "description": "With each: machine, only these"}));
    all.insert("within".into(), json!({"type": "number", "minimum": 1, "description": "With each: machine, seconds after which no further machine is begun (one always is), for a client that does not wait longer; the answer names those that are left, and the same call again goes on with them"}));
    all.insert("without".into(), json!({"type": "array", "items": {"type": "string"}, "description": "Parameters to hear the same sound without: it is rendered again with each at 0 or Off, and the answer says how much new sound (distortion, noise) they add. [\"Desk.Colour On\", \"Drums.Grit\"]"}));
    Tool {
        name: "measure",
        title: "Listen in numbers",
        description: "Render the song, a pattern or one machine without playing it, and say what would be heard: loudness (LUFS), peaks, clipping, \
                      the balance of the frequencies, stereo, loudness over time and by section, silences, and warnings in words that say what \
                      to do. Use it after every larger change, since you cannot hear. With \"each\": \"machine\" it also listens to every machine \
                      alone: how loud, which frequencies and notes, when it plays, how many of its bars differ, and which two are in each \
                      other's way: do this before you call a mix done. With \"without\" it says what a drive or a colour adds. A whole song takes long: render it once, then ask for its parts \
                      with \"file\". Nothing is changed or written.\n\
                      Good to know: a finished loud track has -14 to -8 LUFS and a true peak below -1 dB; bass is the loudest band in dance music; \
                      correlation below 120 Hz should be near 1; tilt -1.3 to -1.7 dB per octave (loud bass music -1.0 to -1.4), sides 10 to 20 %. PLR is the true \
                      peak minus the loudness. guide topic=mixing has the numbers for each style.\n\
                      Example: {\"what\": \"song\", \"from\": \"bar 17\", \"to\": \"bar 33\", \"each\": \"machine\"}"
            .to_owned(),
        schema: json!({"type": "object", "additionalProperties": false, "properties": properties}),
        effect: Effect::Reads,
        idempotent: true,
        run,
    }
}

fn run(ws: &mut Workspace, arguments: &Value) -> Result<Reply, String> {
    let args = Args::new(arguments, &[&ARGS[..], &["each", "machines", "within", "file", "without"]].concat())?;
    let each = args.word("each", &["none", "machine", "section"])?.unwrap_or("none");
    let until = args.number_in("within", 1.0, 1e6)?.map(|seconds| Instant::now() + Duration::from_secs_f64(seconds));
    ws.capture_quietly();
    if let Some(file) = args.text("file")?.filter(|file| !file.is_empty()) {
        if args.has("without") {
            return Err("\"without\" compares two renders: leave \"file\" out, and name a few bars with \"from\" and \"to\".".to_owned());
        }
        if each == "machine" || args.has("machines") {
            return Err("A file holds the sum of all machines: leave \"file\" out to hear them one by one.".to_owned());
        }
        return match from_file::open(ws, &args, file)? {
            from_file::Heard::Song(listen, sound) => Ok(answer(ws, &listen, sound, each, &[], None, Vec::new())?),
            from_file::Heard::Alone(text) => Ok(Reply::text(text)),
        };
    }
    let listen = Listen::parse(ws.song(), &args, 3.0)?;
    let only = args.list("machines").unwrap_or_default();
    let only = only.iter().map(|name| {
        let name = name.as_str().ok_or("\"machines\" is a list of names.")?;
        names::machine(&listen.song, name).map(|machine| machine.id)
    });
    let only = only.collect::<Result<Vec<_>, String>>()?;

    let without = args.list("without").map(|targets| without::Without::parse(ws, &listen.song, &targets)).transpose()?;
    let sound = listen.sound(ws)?;
    let compared = without.map(|without| without.compare(ws, &listen, &sound)).transpose()?.unwrap_or_default();
    answer(ws, &listen, sound, if only.is_empty() { each } else { "machine" }, &only, until, compared)
}

/// All that there is to say about a sound.
fn answer(
    ws: &mut Workspace, listen: &Listen, sound: Sound, each: &str, only: &[MachineId], until: Option<Instant>, compared: Vec<String>,
) -> Result<Reply, String> {
    let report = Report::of(&sound);
    let mut lines = overview(listen, &report);
    lines.extend(compared);
    let mut warnings = warnings(listen, &report);
    warnings.extend(listen.lost_words());
    if !listen.is_pattern() && !report.is_silent() {
        warnings.extend(held_too_long(ws, &listen.song, (listen.from, listen.to), |_| true));
    }
    if !listen.is_pattern() {
        lines.extend(by_section(listen, &report, &sound, each == "section", &mut warnings));
    }
    drop(sound);
    if each == "machine" {
        lines.extend(by_machine(ws, listen, &report, only, until, &mut warnings)?);
    } else if listen.point != Point::Master {
        lines.push(format!("partials  {}", report.partials(5)));
    }
    if warnings.is_empty() {
        lines.push("warnings  none".to_owned());
    } else {
        lines.push("warnings".to_owned());
        lines.extend(warnings.iter().map(|warning| format!("  - {warning}")));
    }
    Ok(cut(lines.join("\n"), "measure a shorter part, or only some \"machines\""))
}

fn overview(listen: &Listen, report: &Report) -> Vec<String> {
    let mut lines = vec![listen.title()];
    lines.extend(listen.note.clone().into_iter().chain(listen.way_there()));
    if report.is_silent() {
        return lines;
    }
    lines.extend([report.loudness_line(), report.balance_line()]);
    lines.extend(report.tilt_line());
    lines.push(report.stereo_line());
    let (chart, column) = over_time(listen, report);
    let top = report.loudness.short_term().or(report.loudness.momentary());
    lines.push(format!("over time |{chart}| {column}, a step is {STEP:.0} dB, a full block {} LUFS or more", words::lufs(top)));
    let silences = report.grid.silences(SILENCE).into_iter().filter(|(from, _)| *from < listen.seconds() - 0.05);
    let silences: Vec<String> =
        silences.map(|(from, to)| format!("{} from {}", words::time(to.min(listen.seconds()) - from), listen.place(from))).collect();
    lines.push(match silences.len() {
        0 => format!("silence   none longer than {SILENCE} s"),
        count @ 9.. => format!("silence   {}, and {} more", silences[..8].join(", "), count - 8),
        _ => format!("silence   {}", silences.join(", ")),
    });
    lines
}

/// Loudness in at most [`COLUMNS`] steps of whole bars or rows, and how long a step is.
fn over_time(listen: &Listen, report: &Report) -> (String, String) {
    let bars = listen.lines();
    let (lines, column) = if bars.len() > 9 {
        let each = (bars.len() - 1).div_ceil(COLUMNS).next_power_of_two();
        let mut lines: Vec<f64> = bars.iter().copied().step_by(each).collect();
        lines.extend(bars.last().filter(|_| (bars.len() - 1) % each != 0));
        (lines, if each == 1 { "a mark is a bar".to_owned() } else { format!("a mark is {each} bars") })
    } else {
        let beats = listen.to - listen.from;
        let each = [0.25, 0.5, 1.0, 2.0, 4.0].into_iter().find(|each| beats / each <= COLUMNS as f64).unwrap_or(8.0);
        let count = (beats / each).ceil() as u32;
        let lines = (0..=count).map(|k| listen.at((listen.from + f64::from(k) * each).min(listen.to))).collect();
        (lines, if each == 0.25 { "a mark is a quarter of a beat".to_owned() } else { format!("a mark is {each} beats") })
    };
    let top = report.loudness.short_term().or(report.loudness.momentary()).unwrap_or(0.0);
    let levels: Vec<Option<f64>> = lines.windows(2).map(|line| Some(report.loudness.plain(line[0], line[1]))).collect();
    (words::chart(&levels, top, STEP), column)
}

/// What is wrong with the whole.
fn warnings(listen: &Listen, report: &Report) -> Vec<String> {
    if report.is_silent() {
        return vec![why_silent(listen)];
    }
    // Between machines there is room above full scale; what leaves the master has none.
    let mut found: Vec<String> = report.too_loud(&|seconds| listen.place(seconds)).filter(|_| listen.point == Point::Master).into_iter().collect();
    found.extend(report.faults());
    if listen.to_end && !listen.is_pattern() && listen.tail > 0.0 {
        found.extend(report.cut_off());
    }
    if listen.point != Point::Master {
        found.extend(report.only_for_large_speakers());
        return found;
    }
    if report.seconds > 10.0 {
        found.extend(report.balance_words());
    }
    if !listen.is_pattern() {
        found.extend(same_again(listen, None, 16));
    }
    if let Some(crest) = report.crest().filter(|crest| *crest < SQUASHED && report.seconds > 3.0) {
        found.push(format!("squashed: the peaks stand only {crest:.1} dB over the loudness; less drive or limiting lets it breathe"));
    }
    found
}

/// Silence has a reason that can be named more often than not.
fn why_silent(listen: &Listen) -> String {
    let song = &listen.song;
    if let Point::Machine { machine, .. } = listen.point {
        let name = song.machine(machine).map(|machine| machine.name.clone()).unwrap_or_default();
        let numbers: Vec<u8> = song.instruments.iter().filter(|instrument| instrument.machine == machine).map(|instrument| instrument.number).collect();
        let played = song.patterns.iter().any(|pattern| numbers.iter().any(|number| pattern.names_instrument(*number)));
        let fed = song.cables_into(machine).next().is_some();
        if let Some(muted) = muted_before(song, machine).filter(|_| numbers.is_empty()) {
            return format!("nothing is heard at all: what goes into \"{name}\" is muted: {}", words::list(&muted));
        }
        return match (fed, numbers.is_empty(), played) {
            (false, true, _) => format!("nothing is heard at all: \"{name}\" has no instrument number, so no pattern can play it"),
            (false, false, false) => format!("nothing is heard at all: no pattern plays instrument {} (\"{name}\")", numbers[0]),
            _ => format!("nothing is heard at all: \"{name}\" is fed but gives no sound; look at its parameters and its notes"),
        };
    }
    if let Some(why) = only_solo(song, listen.point) {
        return format!("nothing is heard at all: {why}");
    }
    let master = song.master_id();
    let reaching = voices(song, None).into_iter().filter(|voice| voice.source && !voice.muted && reaches(song, voice.machine, master)).count();
    match reaching {
        0 => "nothing is heard at all: no machine that makes sound has a cable to the master, or all are muted".to_owned(),
        _ => "nothing is heard at all: look whether the patterns have notes, and tracks their instrument numbers".to_owned(),
    }
}

/// Bars that go round for too long, for the machines that are named or for all.
fn same_again(listen: &Listen, machines: Option<&[MachineId]>, long: usize) -> Option<String> {
    let bars = bars(&listen.song, None, listen.from, listen.to, machines);
    let found = longest(&bars).filter(|found| found.to - found.from >= long && found.period <= 4)?;
    let what = if found.period == 1 { "the same bar".to_owned() } else { format!("the same {} bars", found.period) };
    let from = listen.lines().get(found.from).map(|seconds| listen.place(*seconds)).unwrap_or_default();
    Some(format!("{what} over and over for {} bars from {from}: change something every 4 or 8 bars, if only a hat, a filter or a gap", found.to - found.from))
}

fn by_section(listen: &Listen, report: &Report, sound: &Sound, full: bool, warnings: &mut Vec<String>) -> Vec<String> {
    let found = sections(&listen.song, listen.from, listen.to);
    if report.is_silent() || (found.len() < 2 && !full) {
        return Vec::new();
    }
    let part = |section: &Section| report.loudness.part(listen.at(section.from), listen.at(section.to));
    let loudness: Vec<Option<f64>> = found.iter().map(|section| part(section).integrated()).collect();
    let mut lines = vec!["sections".to_owned()];
    let mut before: Option<f64> = None;
    for (section, loud) in found.iter().zip(&loudness) {
        let bars = (section.to - section.from) / super::units::bar(&listen.song);
        let step = before.zip(*loud).map(|(before, now)| format!(" ({:+.1})", now - before)).unwrap_or_default();
        let place = listen.place(listen.at(section.from));
        lines.push(format!("  {place:<8} {:>5} bars  {:>6} LUFS{step:<8}  {}", (bars * 10.0).round() / 10.0, words::lufs(*loud), section.name));
        if full {
            let rate = sound.sample_rate;
            let frames = (listen.at(section.from) * rate) as usize..(listen.at(section.to) * rate) as usize;
            let report = Report::of(&edit::copy(sound, frames));
            lines.push(format!("           {}", report.balance_line()));
            lines.extend(report.tilt_line().map(|line| format!("           {line}")));
            lines.push(format!("           {}", report.stereo_line()));
        }
        before = loud.or(before);
    }
    let heard: Vec<f64> = loudness.into_iter().flatten().collect();
    let (low, high) = heard.iter().fold((f64::MAX, f64::MIN), |(low, high), loud| (low.min(*loud), high.max(*loud)));
    if heard.len() >= 4 && high - low < 1.5 && listen.seconds() > 45.0 {
        warnings.push(format!("all {} sections are within {:.1} dB: take machines out for a break, or a section will not feel like an arrival", heard.len(), high - low));
    }
    lines
}

/// One machine, listened to alone.
struct Heard {
    voice: Voice,
    report: Arc<Report>,
    /// As it goes into the mix: with the gain of its cable.
    loudness: Option<f64>,
}

/// The gain that is still to be counted to what was heard of a machine, in dB.
fn still(voice: &Voice) -> f64 {
    voice.gain.filter(|_| voice.drawn.is_none()).unwrap_or(0.0)
}

fn by_machine(
    ws: &mut Workspace,
    listen: &Listen,
    mix: &Report,
    only: &[MachineId],
    until: Option<Instant>,
    warnings: &mut Vec<String>,
) -> Result<Vec<String>, String> {
    let cut = if only.is_empty() { listen.song.silenced_by_solo() } else { Default::default() };
    let mut song = hum_song::Song::clone(&listen.song);
    match only.is_empty() {
        // As they are in the mix.
        true => song.solo_to_mutes(),
        // Whoever names a machine wants to hear it.
        false => song.clear_solo(),
    }
    let song = Arc::new(song);
    let span = (!listen.is_pattern()).then_some((listen.from, listen.to));
    let mut wanted: Vec<Voice> = voices(&song, span).into_iter().filter(|voice| only.is_empty() || only.contains(&voice.machine)).collect();
    let muted: Vec<String> = wanted.iter().filter(|voice| voice.muted && only.is_empty()).map(|voice| voice.name.clone()).collect();
    wanted.retain(|voice| !voice.muted || !only.is_empty());
    let unheard: Vec<String> = wanted.iter().filter(|voice| cut.contains(&voice.machine)).map(|voice| voice.name.clone()).collect();
    wanted.retain(|voice| !cut.contains(&voice.machine));
    let left_out = wanted.len().saturating_sub(MACHINES);
    wanted.truncate(MACHINES);
    let pattern = if let crate::RenderWhat::Pattern(id) = listen.what { Some(id) } else { None };
    let mut heard = Vec::new();
    let mut later: Vec<String> = Vec::new();
    let mut fresh = false;
    for voice in wanted {
        // A gain that is drawn is in the sound, so it is listened to behind the cable.
        let mut small = voice.drawn.map_or_else(|| alone(&song, voice.machine), |cable| cable_alone(&song, cable));
        if let Some(machine) = small.machine_mut(voice.machine) {
            machine.muted = false;
        }
        let point = voice.drawn.map_or(Point::Machine { machine: voice.machine, port: voice.port }, Point::Cable);
        // Its length is that of the whole song, also if its own last clip is earlier.
        let what = match listen.is_pattern() {
            true => listen.what.clone(),
            false => crate::RenderWhat::Range { from: listen.from, to: listen.to },
        };
        let question = Question::new(&small, point, pattern, (listen.from, listen.to, listen.tail)).after(listen.run_up);
        let report = match ws.memory.recall(&question) {
            Some(report) => report,
            // One is always done, or a song that takes long as a whole would never get to its machines.
            None if fresh && until.is_some_and(|until| Instant::now() >= until) => {
                later.push(voice.name);
                continue;
            }
            None => {
                let small = Arc::new(small);
                let sound = ws.watched(|ws, watch| render_song(ws, small, &what, point, listen.tail, None, listen.run_up, watch));
                let sound = sound_of(sound?)?;
                let report = Arc::new(Report::of(&sound));
                ws.memory.keep(question, report.clone());
                fresh = true;
                report
            }
        };
        let loudness = report.loudness.integrated().map(|loudness| loudness + still(&voice));
        heard.push(Heard { voice, report, loudness });
    }

    let mut lines = vec!["machines  alone, loudness with the gain of the cable; full block: its own loudest".to_owned()];
    let width = heard.iter().map(|one| one.voice.name.chars().count()).max().unwrap_or(0).min(24);
    for one in &heard {
        let name = &one.voice.name;
        if one.report.is_silent() {
            let muted = muted_before(&song, one.voice.machine).map_or(String::new(), |muted| format!(": {} muted", words::list(&muted)));
            lines.push(format!("  {name:<width$}  silent{muted}"));
            continue;
        }
        let peak = one.report.peaks.true_peak_db() + still(&one.voice);
        let feeding = sources_of(&song, one.voice.machine);
        let (written, different) = count(&bars(&song, pattern, listen.from, listen.to, Some(&feeding)));
        let (chart, _) = over_time(listen, &one.report);
        let mut line = format!("  {name:<width$}  {:>6} LUFS  peak {:>6} dB", words::lufs(one.loudness), words::db(peak));
        line += &format!("  mostly {:<8}  {different} different bar{} of {written}", BANDS[one.report.main_band()].0, if different == 1 { "" } else { "s" });
        lines.push(format!("{line}  |{chart}|"));
        lines.push(format!("  {:<width$}  {}", "", one.report.partials(4)));
    }
    if !muted.is_empty() {
        lines.push(format!("  muted: {}", muted.join(", ")));
    }
    if !unheard.is_empty() {
        lines.push(format!("  not heard, for others are solo: {}", unheard.join(", ")));
    }
    if !later.is_empty() {
        lines.push(format!("  not yet: {}. The time was up; the same call again goes on with them", later.join(", ")));
    }
    if left_out > 0 {
        lines.push(format!("  {left_out} more machines were left out: name them in \"machines\""));
    }
    warnings.extend(machine_warnings(listen, mix, &heard));
    Ok(lines)
}

fn machine_warnings(listen: &Listen, mix: &Report, heard: &[Heard]) -> Vec<String> {
    let song = &listen.song;
    let mut found = Vec::new();
    for one in heard {
        let name = &one.voice.name;
        if one.report.is_silent() {
            // Who muted all that feeds it knows that.
            if muted_before(song, one.voice.machine).is_some() {
                continue;
            }
            if one.voice.gain.is_some_and(|gain| gain < -60.0) {
                found.push(format!("{name}: its cable is shut here"));
                continue;
            }
            let why = why_silent(&Listen { point: Point::Machine { machine: one.voice.machine, port: one.voice.port }, song: song.clone(), what: listen.what.clone(), note: None, keys: None, began: Cell::default(), lost: RefCell::default(), ..*listen });
            found.push(format!("{name}: {}", why.trim_start_matches("nothing is heard at all: ")));
            continue;
        }
        if one.voice.gain.is_none() || !reaches(song, one.voice.machine, song.master_id()) {
            found.push(format!("{name}: it sounds, but its sound does not reach the master: connect it"));
        }
        found.extend(one.report.faults().into_iter().map(|fault| format!("{name}: {fault}")));
        let low = one.report.main_band() < 2;
        if low {
            found.extend(one.report.only_for_large_speakers().map(|why| format!("{name}: {why}")));
        }
        if one.voice.source && !listen.is_pattern() {
            found.extend(same_again(listen, Some(&[one.voice.machine]), 32).map(|why| format!("{name}: {why}")));
        }
    }

    // How loud they are next to each other: what goes into the master, or without enough of that all sources.
    let direct = heard.iter().filter(|one| one.voice.direct).count() >= 3;
    let mut levels: Vec<(&Heard, f64)> = heard.iter().filter(|one| if direct { one.voice.direct } else { one.voice.source }).filter_map(|one| one.loudness.map(|loud| (one, loud))).collect();
    levels.sort_by(|a, b| b.1.total_cmp(&a.1));
    if let [first, rest @ ..] = &levels[..] {
        if let Some((_, middle)) = rest.get(rest.len() / 2).filter(|_| rest.len() >= 2) {
            if first.1 - middle > 9.0 {
                let by = first.1 - middle;
                found.push(format!("{}: {by:.0} dB louder than the middle of the others: turn it down, or the others up", first.0.voice.name));
            }
        }
        for (one, loud) in rest {
            // Rooms and echoes are meant to be quiet, and are looked at below.
            if one.voice.source && first.1 - loud > 20.0 {
                found.push(format!("{}: {:.0} dB below {}: hardly to be heard; turn it up or leave it out", one.voice.name, first.1 - loud, first.0.voice.name));
            }
        }
    }

    // What comes back from the effects, against all of it.
    for one in heard.iter().filter(|one| !one.voice.source && listen.point == Point::Master) {
        let under = mix.loudness.integrated().zip(one.loudness).map(|(mix, loud)| mix - loud);
        if let Some(under) = under.filter(|under| *under > UNHEARD) {
            let name = &one.voice.name;
            found.push(format!("{name}: it comes back {under:.0} dB under the song and is hardly heard: send more into it, or take it out"));
        }
    }

    let mut clashes: Vec<(f64, String)> = Vec::new();
    for (k, one) in heard.iter().enumerate() {
        for two in &heard[k + 1..] {
            let (a, b) = (&one.voice, &two.voice);
            if !a.source || !b.source || reaches(song, a.machine, b.machine) || reaches(song, b.machine, a.machine) {
                continue;
            }
            if one.loudness.zip(two.loudness).is_none_or(|(a, b)| (a - b).abs() > 10.0) {
                continue;
            }
            if let Some((band, share)) = one.report.grid.clash(&two.report.grid).filter(|(_, share)| *share > 0.5) {
                let hz = OCTAVES[band];
                let advice = if hz < 200.0 { "let one of them duck, or cut the lows of the one that needs them less" } else { "move one an octave, pan them apart, or cut that band in one" };
                clashes.push((share, format!("{} and {} fight around {hz:.0} Hz for {:.0} % of the time: {advice}", a.name, b.name, share * 100.0)));
            }
        }
    }
    clashes.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.extend(clashes.into_iter().take(4).map(|clash| clash.1));

    // Something in the mix that no machine has by itself.
    if mix.peaks.first_clip.is_some() && heard.iter().all(|one| one.report.peaks.first_clip.is_none()) && listen.point == Point::Master {
        found.push("no machine clips by itself, their sum does: turn the master down".to_owned());
    }
    found
}
