//! What `sample_edit` can do to a sound, one step at a time.

use super::args::Args;
use super::units::{db, key, Clock};
use super::{effects, names};
use crate::deed::through::through;
use crate::measure::words;
use crate::{pool, Workspace};
use sample_ops::level::{self, Curve, GainPoint, Over};
use sample_ops::rate::{self, Dither, Edges};
use sample_ops::stretch::{self, Material};
use sample_ops::{clicks, edit, find, from_db, repair, slices, Channels, Loop, LoopKind, Sound};
use serde_json::Value;
use std::ops::Range;

/// Longest sound a step may make, in frames: ten minutes and more at any usual rate.
const LONGEST: usize = 60_000_000;
const RUN: sample_ops::Progress<'static> = &|_| true;

/// An operation, the arguments it takes besides `op`, and a line about it for the description.
pub(super) const OPS: &[(&str, &[&str], &str)] = &[
    ("copy", &[], "no change: with \"as\" it makes a copy"),
    ("gain", &["db", "over", "range", "slice"], "db; over: clip (flat, the old trackers' distortion; default), soft, none"),
    ("normalise", &["db", "lufs", "over", "range", "slice"], "peak to db (default -1), or loudness to lufs"),
    ("envelope", &["points", "range", "slice"], "points: [[time, db], ...]: a drawn volume"),
    ("fade_in", &["length", "curve", "range", "slice"], "length (default: all of it), curve: linear, equal_power, smooth, exponential, logarithmic"),
    ("fade_out", &["length", "curve", "range", "slice"], "the same at the end"),
    ("reverse", &["range", "slice"], "turn it around"),
    ("trim", &["db", "margin"], "cut off silence at both ends, quieter than db (default -60)"),
    ("crop", &["range", "slice"], "keep only this part"),
    ("delete", &["range", "slice"], "take this part out"),
    ("silence", &["range", "slice"], "make this part silent"),
    ("insert_silence", &["at", "length"], "push what follows back"),
    ("repeat", &["times", "range", "slice"], "play this part again, times in all, before what follows: a stutter"),
    ("mix", &["with", "at", "db"], "add another sample at a place"),
    ("append", &["with"], "put another sample behind"),
    ("slice", &["hits", "count", "beats", "at", "range"], "set the slices: hits: 0 to 1 (how sensitive), count: equal parts, beats: length of each (0.25 is a sixteenth), or at: [times]"),
    ("unslice", &[], "forget the slices"),
    ("loop", &["range", "slice", "find", "mode", "crossfade", "off"], "loop a part; find: true moves its end to where it closes best; mode: forward, pingpong; crossfade: length; off: true removes it"),
    ("pitch", &["semitones", "keep_length", "material", "range", "slice"], "like a record at another speed, or with keep_length: true at the same length"),
    ("stretch", &["to", "percent", "material", "cycle", "fade", "range", "slice"], "another length at the same pitch: to: \"8 beats\", or percent; material: music, voice, drums, or old (repeats pieces of cycle ms, 20 to 60, as the first samplers did; fade ms between them)"),
    ("resample", &["rate"], "another sample rate in Hz; low ones lose the highs"),
    ("bits", &["bits", "dither", "range", "slice"], "coarser steps, 2 to 24; dither: none (default, gritty), triangular, shaped"),
    ("declick", &["sensitivity", "range"], "find clicks and redraw them; 0 to 1 (0.5)"),
    ("repair", &["range"], "redraw this very short part from what is around it"),
    ("smooth", &["width", "range", "slice"], "take the edge off; width in ms (0.1)"),
    ("dc", &[], "bring the wave back to the middle"),
    ("invert", &["range", "slice"], "upside down"),
    ("mono", &["from"], "from: mix (default), left, right"),
    ("stereo", &[], "the same on both sides"),
    ("swap", &["range"], "left and right change places"),
    ("root", &["key"], "the key at which it plays as it is, for example \"F-3\""),
    ("apply_machine", &["machine", "plugin", "sound", "params", "chain", "tail", "range", "slice"], "send it through an effect and keep the result: machine: one of the song, as it is set there; or plugin: any effect plugin by its name (machine_types lists them), which does not get into the song, with sound: one of its presets, and params: {name: value}. chain: several in a row, [{machine or plugin, sound, params}, ...]. tail: what rings on after the end, for an echo or a reverb: \"keep\", or seconds; cut without it"),
];

/// Does one step and says what it did.
pub(super) fn step(ws: &mut Workspace, sound: &mut Sound, op: &str, args: &Args) -> Result<String, String> {
    let clock = clock(ws, sound);
    let range = range(args, &clock)?;
    let part = part_words(args, &range, &clock);
    let over = match args.word("over", &["clip", "soft", "none"])? {
        Some("soft") => Over::Soft,
        Some("none") => Over::Leave,
        _ => Over::Clip,
    };
    Ok(match op {
        "copy" => "as it was".to_owned(),
        "gain" => {
            let by = db(args.get("db").ok_or("\"db\" is missing: how much louder, like 12 or \"400%\".")?, "db")?;
            level::gain(sound, range.clone(), Channels::ALL, by, over);
            format!("gain {by:+.1} dB{part}{}", flat(sound, range))
        }
        "normalise" => {
            let by = match args.get("lufs") {
                Some(lufs) => level::normalise_loudness(sound, range.clone(), Channels::ALL, db(lufs, "lufs")?, over, RUN).map_err(|e| e.to_string())?,
                None => {
                    let to = args.get("db").map_or(Ok(-1.0), |to| db(to, "db"))?;
                    level::normalise_peak(sound, range.clone(), Channels::ALL, to)
                }
            };
            format!("normalised{part}, {by:+.1} dB{}", flat(sound, range))
        }
        "envelope" => {
            let points = args.list("points").ok_or("\"points\" is missing: [[time, db], ...], like [[0, 0], [\"1 beat\", -20]].")?;
            let point = |point: &Value| match point.as_array().map(Vec::as_slice) {
                Some([at, level]) => Ok(GainPoint { frame: clock.frames_in(at, "points")?, gain: from_db(db(level, "points")?), curve: Curve::Smooth }),
                _ => Err(format!("Each of the \"points\" is [time, db], not {}.", super::args::shown(point))),
            };
            let points = points.iter().map(point).collect::<Result<Vec<_>, _>>()?;
            level::envelope(sound, range, Channels::ALL, &points);
            format!("volume drawn through {} points{part}", points.len())
        }
        "fade_in" | "fade_out" => {
            let long = args.get("length").map_or(Ok(range.len()), |length| clock.frames_in(length, "length"))?.min(range.len());
            let curve = match args.word("curve", &["linear", "equal_power", "smooth", "exponential", "logarithmic"])? {
                Some("equal_power") => Curve::EqualPower,
                Some("smooth") => Curve::Smooth,
                Some("exponential") => Curve::Exponential,
                Some("logarithmic") => Curve::Logarithmic,
                _ => Curve::Linear,
            };
            let seconds = words::time(long as f64 / clock.rate);
            if op == "fade_in" {
                level::fade_in(sound, range.start..range.start + long, Channels::ALL, curve);
                format!("faded in over {seconds}{part}")
            } else {
                level::fade_out(sound, range.end - long..range.end, Channels::ALL, curve);
                format!("faded out over {seconds}{part}")
            }
        }
        "reverse" => {
            let whole = range == sound.all();
            // Inside a sample the slices stay where they are, so that slice 5 is still slice 5, only backwards.
            let marks = sound.marks.clone();
            edit::reverse(sound, range, Channels::ALL);
            if whole { turn_slices(sound) } else { sound.marks = marks }
            format!("reversed{part}")
        }
        "trim" => {
            let to = args.get("db").map_or(Ok(-60.0), |to| db(to, "db"))?;
            let margin = args.get("margin").map_or(Ok(0), |margin| clock.frames_in(margin, "margin"))?;
            match edit::trim_silence(sound, to, margin) {
                Some(kept) => format!("trimmed {} at the start and {} at the end", words::time(kept.start as f64 / clock.rate), words::time((clock.frames - kept.end) as f64 / clock.rate)),
                None => return Err(format!("All of it is quieter than {to} dB; give a lower \"db\".")),
            }
        }
        "crop" => {
            need_part(args, op)?;
            edit::crop(sound, range);
            format!("kept only{part}")
        }
        "delete" => {
            need_part(args, op)?;
            if range == sound.all() {
                return Err("That is all of the sound. To take the sample out of the song use op \"remove\".".to_owned());
            }
            edit::delete(sound, range);
            format!("deleted{part}")
        }
        "silence" => {
            need_part(args, op)?;
            level::silence(sound, range, Channels::ALL);
            format!("silenced{part}")
        }
        "insert_silence" => {
            let at = args.get("at").map_or(Ok(0), |at| clock.frames_in(at, "at"))?;
            let long = clock.frames_in(args.get("length").ok_or("\"length\" is missing: how much silence, like \"1 beat\".")?, "length")?;
            fits(sound.frames().saturating_add(long))?;
            edit::insert_silence(sound, at, long);
            format!("{} of silence put in at {}", words::time(long as f64 / clock.rate), words::time(at as f64 / clock.rate))
        }
        "repeat" => {
            let times = args.whole("times", 2, 512)?.ok_or("\"times\" is missing: how often it is heard in all, 2 or more.")? as usize;
            fits(sound.frames().saturating_add(range.len().saturating_mul(times - 1)))?;
            let mut piece = edit::copy(sound, range.clone());
            piece.marks = Default::default();
            let all = piece.channels.iter().map(|channel| channel.repeat(times - 1)).collect();
            edit::insert(sound, range.end, &Sound::new(all, piece.sample_rate));
            format!("{times} times{part}")
        }
        "mix" | "append" => {
            let name = args.need_text("with", "the name of the other sample")?;
            let other = names::sample(ws.song(), name)?.id;
            let (other, mut piece) = pool::open(ws, other)?;
            piece.marks = Default::default();
            let end = sound.frames();
            let at = args.get("at").map_or(Ok(if op == "append" { end } else { 0 }), |at| clock.frames_in(at, "at"))?;
            fits(at.saturating_add((piece.duration() * sound.sample_rate) as usize))?;
            if piece.channels.len() > 1 {
                edit::to_stereo(sound);
            }
            if op == "append" {
                edit::insert(sound, end, &piece);
                return Ok(format!("\"{}\" put behind it", other.name));
            }
            let by = args.get("db").map_or(Ok(0.0), |by| db(by, "db"))?;
            edit::mix(sound, at, &piece, by);
            format!("\"{}\" mixed in at {}, {by:+.1} dB", other.name, words::time(at as f64 / clock.rate))
        }
        "slice" => slice(sound, range, args, &clock, ws)?,
        "unslice" => {
            sound.marks.markers.clear();
            "slices forgotten".to_owned()
        }
        "loop" => set_loop(sound, range, args, &clock)?,
        "pitch" => {
            let by = args.number_in("semitones", -48.0, 48.0)?.ok_or("\"semitones\" is missing: 3 is a minor third up.")?;
            if args.flag("keep_length")? == Some(true) {
                // It is stretched first and then played faster.
                fits_on_the_way(range.len(), range.len() as f64 * 2f64.powf(by / 12.0))?;
                stretch::shift_pitch(sound, range, by, material(args)?, RUN).map_err(|e| e.to_string())?;
                format!("pitch {by:+} semitones{part}, as long as before")
            } else {
                let long = (range.len() as f64 / 2f64.powf(by / 12.0)) as usize;
                fits_or_shrinks(sound, (sound.frames() - range.len()).saturating_add(long))?;
                let long = rate::change_pitch(sound, range, by, Edges::Silence, RUN).map_err(|e| e.to_string())?;
                format!("pitch {by:+} semitones{part}, now {}", words::time(long as f64 / clock.rate))
            }
        }
        "stretch" => {
            let long = match (args.get("to"), args.number_in("percent", 1.0, 10_000.0)?) {
                (Some(to), _) => clock.frames_in(to, "to")?,
                (None, Some(percent)) => (range.len() as f64 * percent / 100.0).round() as usize,
                (None, None) => return Err("Say how long: \"to\" (like \"8 beats\") or \"percent\" (200 is twice as long).".to_owned()),
            };
            if long == 0 {
                return Err("Nothing would be left of it.".to_owned());
            }
            fits(sound.frames().saturating_add(long))?;
            let how = 100.0 * long as f64 / range.len().max(1) as f64;
            if args.text("material")?.is_some_and(|word| word.eq_ignore_ascii_case("old")) {
                let ms = |name: &str, usual: f64| args.number_in(name, 0.0, 2000.0).map(|ms| (ms.unwrap_or(usual) * clock.rate / 1000.0).round() as usize);
                let (cycle, fade) = (ms("cycle", 40.0)?, ms("fade", 2.0)?);
                stretch::stretch_cyclic(sound, range, long, cycle, fade);
            } else {
                stretch::stretch(sound, range, long, material(args)?, RUN).map_err(|e| e.to_string())?;
            }
            format!("stretched to {} ({how:.0} %){part}", words::time(long as f64 / clock.rate))
        }
        "resample" => {
            let to = args.number_in("rate", 500.0, 192_000.0)?.ok_or("\"rate\" is missing: Hz, like 22050.")?.round();
            fits((sound.frames() as f64 * to / clock.rate) as usize)?;
            rate::resample(sound, to, Edges::Silence, RUN).map_err(|e| e.to_string())?;
            format!("resampled to {to} Hz")
        }
        "bits" => {
            let bits = args.whole("bits", 2, 24)?.ok_or("\"bits\" is missing: 12 or 8 as in the old samplers.")? as u32;
            let dither = match args.word("dither", &["none", "triangular", "shaped"])? {
                Some("triangular") => Dither::Triangular,
                Some("shaped") => Dither::Shaped,
                _ => Dither::None,
            };
            rate::reduce_bits(sound, range, Channels::ALL, bits, dither);
            format!("in {bits} bits{part}")
        }
        "declick" => {
            let sensitivity = args.number_in("sensitivity", 0.0, 1.0)?.unwrap_or(0.5);
            let found = clicks::find_clicks(sound, range, Channels::ALL, sensitivity, (0.002 * clock.rate) as usize, RUN).map_err(|e| e.to_string())?;
            clicks::repair_clicks(sound, &found);
            format!("{} clicks repaired", found.len())
        }
        "repair" => {
            need_part(args, op)?;
            if range.len() as f64 > 0.05 * clock.rate {
                return Err("A repair redraws a few milliseconds, up to 50; for more, use silence, delete or mix.".to_owned());
            }
            repair::repair(sound, range, Channels::ALL);
            format!("redrawn{part}")
        }
        "smooth" => {
            let width = args.number_in("width", 0.0, 100.0)?.unwrap_or(0.1);
            repair::smooth(sound, range, Channels::ALL, ((width * clock.rate / 1000.0).round() as usize).max(2));
            format!("smoothed over {width} ms{part}")
        }
        "dc" => format!("offset of {:.2} % taken out", 100.0 * level::remove_dc(sound, range, Channels::ALL)),
        "invert" => {
            level::invert(sound, range, Channels::ALL);
            format!("turned upside down{part}")
        }
        "mono" => {
            let (from, how) = match args.word("from", &["mix", "left", "right"])? {
                Some("left") => ("the left side", edit::Mono::Left),
                Some("right") => ("the right side", edit::Mono::Right),
                _ => ("both sides", edit::Mono::Mix),
            };
            edit::to_mono(sound, how);
            format!("mono from {from}")
        }
        "stereo" => {
            edit::to_stereo(sound);
            "stereo".to_owned()
        }
        "swap" => {
            edit::swap_channels(sound, range);
            format!("left and right swapped{part}")
        }
        "root" => {
            let root = key(args.get("key").ok_or("\"key\" is missing: like \"F-3\".")?, "key")?;
            sound.marks.root = root;
            format!("plays as it is on {}", root_words(root))
        }
        "apply_machine" => {
            let (chain, tail) = (effects::chain(ws, args)?, effects::tail(args)?);
            let engine_rate = f64::from(ws.link().status().sample_rate);
            fits_on_the_way(range.len(), range.len() as f64 * engine_rate / clock.rate)?;
            let (wet, names) = ws.watched(|ws, watch| through(ws, sound, range, &chain, tail, watch))?;
            fits_or_shrinks(sound, wet.frames())?;
            *sound = wet;
            format!("through {names}{part}")
        }
        _ => return Err(format!("\"{op}\" is not a step.")),
    })
}

pub(super) fn clock(ws: &Workspace, sound: &Sound) -> Clock {
    let blank = crate::deed::render::new_sample("");
    Clock::new(ws.song(), &pool::record(&blank, sound))
}

pub(super) fn root_words(root: f64) -> String {
    let (key, cents) = (root.round(), ((root - root.round()) * 100.0).round());
    let name = hum_song::Note::Key(key.clamp(0.0, 119.0) as u8);
    if cents == 0.0 { name.to_string() } else { format!("{name} {cents:+} cents") }
}

fn fits(frames: usize) -> Result<(), String> {
    if frames > LONGEST { Err("That would make a sound of more than twenty minutes.".to_owned()) } else { Ok(()) }
}

/// A sound that is too long already may still be worked on, as long as it does not grow.
fn fits_or_shrinks(sound: &Sound, frames: usize) -> Result<(), String> {
    if frames > sound.frames() { fits(frames) } else { Ok(()) }
}

/// For a step that works on a longer sound than it leaves. Up to twice the length is no danger to anybody who has the
/// memory for the part itself.
fn fits_on_the_way(part: usize, frames: f64) -> Result<(), String> {
    if frames <= 2.0 * part as f64 || frames <= LONGEST as f64 {
        return Ok(());
    }
    Err("That would make a sound of more than twenty minutes on the way. Do it with a shorter \"range\".".to_owned())
}

fn need_part(args: &Args, op: &str) -> Result<(), String> {
    if args.has("range") || args.has("slice") {
        return Ok(());
    }
    Err(format!("\"{op}\" needs a part: \"range\", like [0.5, 1.2] or [\"slice 3\", \"end\"], or \"slice\", like 3."))
}

/// The frames that `range` or `slice` name; all of them without either.
fn range(args: &Args, clock: &Clock) -> Result<Range<usize>, String> {
    if let Some(slices) = args.list("slice") {
        let number = |value: &Value| {
            let number = value.as_u64().or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()));
            number.map(|number| number as usize).ok_or_else(|| format!("\"slice\" is a number, or [first, last], not {}.", super::args::shown(value)))
        };
        return match &slices[..] {
            [one] => clock.slice(number(one)?),
            [first, last] => {
                let (first, last) = (clock.slice(number(first)?)?, clock.slice(number(last)?)?);
                if last.start < first.start { Err("The first slice comes after the last one.".to_owned()) } else { Ok(first.start..last.end) }
            }
            _ => Err("\"slice\" is one number, or [first, last].".to_owned()),
        };
    }
    let Some(ends) = args.list("range") else { return Ok(0..clock.frames) };
    let [from, to] = &ends[..] else { return Err("\"range\" is [from, to], like [0.5, 1.2] in seconds or [\"1 beat\", \"end\"].".to_owned()) };
    let (from, to) = (clock.frames_in(from, "range")?, clock.frames_in(to, "range")?.min(clock.frames));
    if from >= to {
        let long = words::time(clock.frames as f64 / clock.rate);
        return Err(format!("There is nothing in that range; the sample is {long} long, and \"from\" comes before \"to\"."));
    }
    Ok(from..to)
}

fn part_words(args: &Args, range: &Range<usize>, clock: &Clock) -> String {
    match args.list("slice").as_deref() {
        Some([one]) => format!(" in slice {}", one.to_string().trim_matches('"')),
        Some([first, last]) => format!(" in slices {} to {}", first.to_string().trim_matches('"'), last.to_string().trim_matches('"')),
        _ if range.len() == clock.frames => String::new(),
        _ => format!(" from {} to {}", words::time(range.start as f64 / clock.rate), words::time(range.end as f64 / clock.rate)),
    }
}

/// How much of the sound is flat at full scale now: the measure of the old way to distort.
fn flat(sound: &Sound, range: Range<usize>) -> String {
    let view = sound.view(range, Channels::ALL);
    let (all, full) = view.iter().flat_map(|c| c.iter()).fold((0usize, 0usize), |(all, full), v| (all + 1, full + usize::from(v.abs() >= 0.9999)));
    let share = 100.0 * full as f64 / all.max(1) as f64;
    if share < 0.05 { String::new() } else { format!(", {share:.0} % of it now flat at full scale") }
}

/// A whole sample that was turned around keeps its slices as pieces: their old ends are their starts now.
fn turn_slices(sound: &mut Sound) {
    let frames = sound.frames();
    sound.marks.markers.retain(|marker| marker.frame > 0 && marker.frame < frames);
}

fn material(args: &Args) -> Result<Material, String> {
    Ok(match args.word("material", &["music", "voice", "drums", "old"])? {
        Some("voice") => Material::Voice,
        Some("drums") => Material::Drums,
        _ => Material::Music,
    })
}

fn slice(sound: &mut Sound, range: Range<usize>, args: &Args, clock: &Clock, ws: &Workspace) -> Result<String, String> {
    let given = ["hits", "count", "beats", "at"].into_iter().filter(|name| args.has(name)).count();
    if given > 1 {
        return Err("Cut by one of \"hits\", \"count\", \"beats\" or \"at\", not by several.".to_owned());
    }
    let (cuts, how) = if let Some(count) = args.whole("count", 1, 256)? {
        (slices::at_grid(range.clone(), count as usize), "equal parts".to_owned())
    } else if let Some(beats) = args.number_in("beats", 0.01, 64.0)? {
        (slices::at_tempo(sound, range.clone(), ws.song().tempo(), beats), format!("every {beats} beats at {} beats per minute", ws.song().tempo()))
    } else if let Some(places) = args.list("at") {
        let places = places.iter().map(|place| clock.frames_in(place, "at")).collect::<Result<Vec<_>, _>>()?;
        (places, "at the places given".to_owned())
    } else {
        let sensitivity = args.number_in("hits", 0.0, 1.0)?.unwrap_or(0.5);
        let hits = slices::find_hits(sound, range.clone(), RUN).map_err(|e| e.to_string())?;
        (slices::at_hits(&hits, range.clone(), sensitivity as f32), format!("at the hits, sensitivity {sensitivity}"))
    };
    let mut cuts = cuts;
    if range.start > 0 {
        // Slices before the part that was cut stay.
        cuts.extend(clock.slices.iter().copied().filter(|cut| !range.contains(cut)));
        cuts.sort_unstable();
    }
    cuts.dedup();
    if cuts.len() > 1024 {
        return Err(format!("That would make {} slices; 1024 are the most.", cuts.len()));
    }
    slices::mark(sound, &cuts);
    let count = sound.marks.markers.iter().filter(|marker| marker.frame > 0).count() + 1;
    if count == 1 {
        return Err("That leaves the sample in one piece: raise \"hits\" towards 1, or cut by \"count\" or \"beats\".".to_owned());
    }
    Ok(format!("cut into {count} slices, {how}"))
}

fn set_loop(sound: &mut Sound, range: Range<usize>, args: &Args, clock: &Clock) -> Result<String, String> {
    if args.flag("off")? == Some(true) {
        edit::set_loop(sound, None);
        return Ok("no loop".to_owned());
    }
    let kind = match args.word("mode", &["forward", "pingpong"])? {
        Some("pingpong") => LoopKind::PingPong,
        _ => LoopKind::Forward,
    };
    let mut range = range;
    let mut words = String::new();
    if args.flag("find")? == Some(true) {
        let reach = (range.len() / 4).clamp(1, (0.25 * clock.rate) as usize);
        let best = find::loop_ends(sound, range.start, range.end, reach, 1).first().copied();
        let best = best.ok_or("No good end for a loop was found there; begin the loop a little later in the sample.")?;
        range.end = best.end;
        words = format!(", its end moved to where it closes best ({:.0} % off)", 100.0 * best.error);
    }
    if let Some(length) = args.get("crossfade") {
        let faded = find::crossfade_loop(sound, range.clone(), clock.frames_in(length, "crossfade")?);
        if faded == 0 {
            return Err("There is no sound before the loop to fade with; begin the loop later in the sample.".to_owned());
        }
        words += &format!(", faded over {}", words::time(faded as f64 / clock.rate));
    }
    edit::set_loop(sound, Some(Loop { start: range.start, end: range.end, kind }));
    let mode = if kind == LoopKind::PingPong { "back and forth" } else { "forward" };
    let (from, to) = (words::time(range.start as f64 / clock.rate), words::time(range.end as f64 / clock.rate));
    Ok(format!("loops {mode} from {from} to {to}{words}"))
}
