//! `sample_read`: a sample in numbers, words and a picture.

use super::args::Args;
use super::steps::root_words;
use super::units::bar;
use super::{names, picture};
use crate::deed::slices::{own_beats, starts};
use crate::measure::{note_name, words, Report, Spectrum};
use crate::pool;
use crate::toolbox::{Effect, Reply, Tool};
use crate::Workspace;
use hum_song::{ClipContent, LoopMode, Sample, SampleId, Song};
use sample_ops::{measure, Channels, Sound};
use serde_json::{json, Value};

/// Slices that are listed one by one.
const LISTED: usize = 64;

pub(super) fn tool() -> Tool {
    Tool {
        name: "sample_read",
        title: "Look at a sample",
        description: "Read one sample of the song in numbers: length in seconds and in beats, level and loudness, pitch, tempo as a loop, \
                      the loop, who uses it, and every slice with its place, level and what it sounds like (low, middle, bright: which one is the \
                      kick, which the snare). The wave is drawn as text; with \"picture\": true it also comes as an image. This changes nothing. \
                      To list the samples there are, call sample_find.\nExample: {\"sample\": \"Break\"}"
            .to_owned(),
        schema: json!({"type": "object", "additionalProperties": false, "required": ["sample"], "properties": {
            "sample": {"type": "string", "description": "Name of the sample"},
            "picture": {"type": "boolean", "default": false, "description": "Also send the wave with its slices and loop as an image"}}}),
        effect: Effect::Reads,
        idempotent: true,
        run,
    }
}

fn run(ws: &mut Workspace, arguments: &Value) -> Result<Reply, String> {
    let args = Args::new(arguments, &["sample", "picture"])?;
    let id = names::sample(ws.song(), args.need_text("sample", "the name of a sample; sample_find lists them")?)?.id;
    let text = describe(ws, id, true)?;
    let image = match args.flag("picture")? {
        Some(true) => {
            let (sample, sound) = pool::open(ws, id)?;
            Some(picture::wave(&sound, &sample)?)
        }
        _ => None,
    };
    Ok(Reply { text, image })
}

fn seconds(sample: &Sample, frame: u64) -> f64 {
    frame as f64 / f64::from(sample.rate.max(1))
}

/// `Break  2.91 s  8 beats at 165.0  stereo 48000 Hz  16 slices`.
pub(super) fn one_line(song: &Song, sample: &Sample) -> String {
    let long = seconds(sample, sample.frames);
    let mut line = format!("\"{}\"  {}  {} beats here", sample.name, words::time(long), round(long * song.tempo() / 60.0));
    line += &format!("  {} {} Hz", if sample.channels == 1 { "mono" } else { "stereo" }, sample.rate);
    if !sample.slices.is_empty() {
        line += &format!("  {} slices", sample.slices.len() + 1);
    }
    if sample.looping.is_some() {
        line += "  loops";
    }
    line
}

/// To a hundredth, without zeros at the end.
fn round(value: f64) -> String {
    format!("{}", (value * 100.0).round() / 100.0)
}

/// All about a sample. `wave` draws it too.
pub(super) fn describe(ws: &mut Workspace, id: SampleId, wave: bool) -> Result<String, String> {
    let (sample, sound) = pool::open(ws, id)?;
    let song = ws.song().clone();
    let report = Report::of(&sound);
    let long = sound.duration();
    let file = std::path::Path::new(&sample.file);
    let file = ws.folder().and_then(|folder| file.strip_prefix(folder).ok()).or(file.file_name().map(std::path::Path::new)).unwrap_or(file);
    let mut lines = vec![format!(
        "sample \"{}\"  {}, {} beats at the song's {} beats per minute, file {}",
        sample.name, report.size(), round(long * song.tempo() / 60.0), round(song.tempo()), file.display()
    )];
    let peak = 20.0 * f64::from(report.peaks.sample).max(1e-7).log10();
    lines.push(format!(
        "level     peak {} dB at {}, loudness {} LUFS, clipped samples {}",
        words::db(peak), words::time(report.peaks.sample_at as f64 / sound.sample_rate), words::lufs(report.loudness.integrated()), report.peaks.clipped
    ));
    lines.push(report.balance_line());
    lines.push(pitch_line(&sample, &sound, &report));
    if long > 0.8 {
        let beats = own_beats(long, song.tempo(), bar(&song));
        lines.push(format!("as a loop {} beats, which makes it {:.1} beats per minute by itself", round(beats), beats * 60.0 / long));
    }
    if let Some(l) = sample.looping {
        let mode = if l.mode == LoopMode::PingPong { "back and forth" } else { "forward" };
        lines.push(format!("loop      {mode} from {} to {}", words::time(seconds(&sample, l.start)), words::time(seconds(&sample, l.end))));
    }
    lines.push(format!("used by   {}", uses(&song, id, ws.folder())));
    if !sample.slices.is_empty() {
        lines.extend(slice_lines(&song, &sample, &sound));
    }
    lines.extend(report.faults().iter().map(|fault| format!("warning   {fault}")));
    if wave {
        lines.push(format!("wave      from 0 to {}, a column is {}", words::time(long), words::time(long / 96.0)));
        lines.extend(words::wave(&sound.channels, 96, 3));
        if !sample.slices.is_empty() {
            lines.push(slice_marks(&sample, 96));
        }
    }
    Ok(lines.join("\n"))
}

fn pitch_line(sample: &Sample, sound: &Sound, report: &Report) -> String {
    let root = root_words(f64::from(sample.root) + f64::from(sample.cents) / 100.0);
    match measure::root_note(sound, sound.all(), Channels::ALL) {
        Some(pitch) => format!("pitch     sounds {} ({:.1} Hz); played on {root} it sounds as it is", note_name(pitch.hz), pitch.hz),
        None => format!("pitch     no single one; strongest: {}; played on {root} it sounds as it is", report.partials(3)),
    }
}

fn uses(song: &Song, id: SampleId, folder: Option<&std::path::Path>) -> String {
    let lanes = song.lanes.iter().filter_map(|lane| {
        let clips = lane.clips.iter().filter(|clip| matches!(&clip.content, ClipContent::Audio(audio) if audio.sample == id)).count();
        (clips > 0).then(|| format!("{clips} clips on lane \"{}\"", lane.name))
    });
    let mut uses: Vec<String> = lanes.collect();
    uses.extend(super::instrument::players(song, id, folder));
    if uses.is_empty() { "nothing yet".to_owned() } else { words::list(&uses) }
}

fn slice_lines(song: &Song, sample: &Sample, sound: &Sound) -> Vec<String> {
    // The song may be older than the file, or written by somebody who guessed: a mark may lie behind the end.
    let long = sample.frames.min(sound.frames() as u64);
    let starts: Vec<u64> = starts(sample).into_iter().map(|start| start.min(long)).collect();
    let beats = own_beats(sound.duration(), song.tempo(), bar(song));
    let mut lines = vec![format!("slices    {}; \"beat\" counts in the sample's own {} beats", starts.len(), round(beats))];
    let ends = starts.iter().skip(1).copied().chain([long]);
    for ((&start, end), number) in starts.iter().zip(ends).zip(1..).take(LISTED) {
        let piece: Vec<Vec<f32>> = sound.channels.iter().map(|channel| channel[start as usize..end as usize].to_vec()).collect();
        let peak = piece.iter().flatten().fold(0.0f32, |peak, v| peak.max(v.abs()));
        let at = start as f64 / sample.frames.max(1) as f64 * beats;
        lines.push(format!(
            "  {number:>3}  at {:<8}  beat {:<6}  long {:<8}  peak {:>6} dB  {}",
            words::time(seconds(sample, start)), round(at), words::time(seconds(sample, end - start)),
            words::db(20.0 * f64::from(peak).max(1e-7).log10()), character(&piece, sound.sample_rate)
        ));
    }
    if starts.len() > LISTED {
        lines.push(format!("  and {} more", starts.len() - LISTED));
    }
    lines
}

/// What a hit sounds like, in words that help to tell the drums of a break apart.
fn character(piece: &[Vec<f32>], rate: f64) -> &'static str {
    let bands = Spectrum::of(piece, rate).bands();
    let low = bands[0].max(bands[1]);
    let middle = bands[2];
    let high = bands[3].max(bands[4]);
    match () {
        () if low.max(middle).max(high) < -55.0 => "next to silent",
        () if low > high + 12.0 && low > middle + 4.0 => "low (a kick, or a bass note)",
        () if high > low + 12.0 && high > middle + 8.0 => "bright (a hat or cymbal)",
        () if high > low - 6.0 && middle > low - 14.0 => "middle and bright (a snare or clap)",
        () => "low and bright at once (a kick with something on it)",
    }
}

/// A line under the wave with a mark where each slice begins.
fn slice_marks(sample: &Sample, columns: u64) -> String {
    let mut line = vec![' '; columns as usize];
    for (start, number) in starts(sample).into_iter().zip(1u32..) {
        let column = (start.min(sample.frames) * columns / sample.frames.max(1)) as usize;
        if let Some(mark) = line.get_mut(column) {
            *mark = char::from_digit(number % 10, 10).unwrap_or('|');
        }
    }
    line.into_iter().collect::<String>().trim_end().to_owned()
}
