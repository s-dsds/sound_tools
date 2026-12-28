//! `sample_find`: the samples of the song, and sound files on disk.

use super::args::Args;
use super::read::one_line;
use super::cut;
use crate::measure::{note_name, words};
use crate::pool::{fence, read_file};
use crate::toolbox::{Effect, Reply, Tool};
use crate::Workspace;
use sample_kit::slice::guess_bpm_of;
use sample_ops::{measure, Channels};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

const AUDIO: [&str; 10] = ["wav", "wave", "bwf", "aif", "aiff", "aifc", "flac", "mp3", "ogg", "oga"];
/// Entries of folders that are looked at, and how deep: somebody may name a whole disk.
const MOST: usize = 100_000;
const DEEPEST: usize = 12;
/// Files that are opened to learn how long they are, when that decides whether they are shown.
const OPENED: usize = 400;
/// Longer than this it is a loop or a phrase, not a hit.
const HIT: f64 = 1.2;
const LARGEST: u64 = 400_000_000;

pub(super) fn tool() -> Tool {
    Tool {
        name: "sample_find",
        title: "Find samples",
        description: "List the samples of the song, and search the user's sample folders for sound files by words in their path. Files come with \
                      their length and, where they can be told, tempo as a loop and pitch. Use sample_load with a path from the answer to bring \
                      one into the song. No sounds come with Hum: if there are no files, make samples by rendering a machine (render with \
                      to_sample).\nExample: {\"query\": \"break 170\", \"kind\": \"loop\"}"
            .to_owned(),
        schema: json!({"type": "object", "additionalProperties": false, "properties": {
            "query": {"type": "string", "description": "Words that must all be in the path or name"},
            "folder": {"type": "string", "description": "Only below this folder"},
            "kind": {"type": "string", "enum": ["any", "loop", "hit"], "default": "any", "description": "hit: up to 1.2 seconds; loop: longer"},
            "limit": {"type": "integer", "minimum": 1, "maximum": 200, "default": 30},
            "from": {"type": "integer", "minimum": 1, "default": 1, "description": "Go on with this one, to see more than the limit"}}}),
        effect: Effect::Reads,
        idempotent: true,
        run,
    }
}

struct Search {
    files: Vec<PathBuf>,
    seen: usize,
}

fn run(ws: &mut Workspace, arguments: &Value) -> Result<Reply, String> {
    let args = Args::new(arguments, &["query", "folder", "kind", "limit", "from"])?;
    let query = args.text("query")?.unwrap_or("").to_lowercase();
    let query: Vec<&str> = query.split_whitespace().collect();
    let kind = args.word("kind", &["any", "loop", "hit"])?.unwrap_or("any");
    let limit = args.whole("limit", 1, 200)?.unwrap_or(30) as usize;
    let from = args.whole("from", 1, i64::MAX / 2)?.unwrap_or(1) as usize;
    let matches = |name: &str| query.iter().all(|word| name.to_lowercase().contains(word));

    let song = ws.song();
    let mut lines = Vec::new();
    if from == 1 && !args.has("folder") {
        let ours: Vec<String> = song.samples.iter().filter(|sample| matches(&sample.name)).map(|sample| format!("  {}", one_line(song, sample))).collect();
        match (ours.len(), song.samples.len()) {
            (_, 0) => lines.push("The song has no samples yet.".to_owned()),
            (0, all) => lines.push(format!("None of the song's {all} samples match.")),
            (some, all) => lines.push(format!("In the song, {some} of {all} samples:")),
        }
        lines.extend(ours);
    }

    let places = &ws.places;
    let mut folders = places.samples.clone();
    if let Some(folder) = args.text("folder")?.filter(|folder| !folder.is_empty()) {
        folders = vec![inside(&places.samples, folder)?];
        if places.fenced && !fence::may_read(ws, &folders[0]) {
            return Err("What is hidden in the sample folders is not searched for assistants.".to_owned());
        }
    }
    if folders.is_empty() {
        lines.push("No sample folders are set, so there are no files to search; the user can add folders in the settings.".to_owned());
        return Ok(cut(lines.join("\n"), "give a \"query\""));
    }
    let mut search = Search { files: Vec::new(), seen: 0 };
    for folder in &folders {
        search.walk(folder, 0);
    }
    let base = |path: &Path| {
        let short = folders.iter().find_map(|folder| path.strip_prefix(folder).ok()).filter(|_| folders.len() == 1);
        short.unwrap_or(path).display().to_string()
    };
    let mut found: Vec<PathBuf> = search.files.into_iter().filter(|path| matches(&base(path))).collect();
    if ws.places.fenced {
        // A link leads anywhere, and its length alone says something of what is there.
        found.retain(|path| !path.is_symlink() || fence::may_read(ws, path));
    }
    let mut opened = 0;
    let mut skipped = false;
    if kind != "any" {
        found.retain(|path| {
            opened += 1;
            skipped |= opened > OPENED;
            opened <= OPENED && seconds_of(path).is_some_and(|seconds| (seconds > HIT) == (kind == "loop"))
        });
    }
    let shown = found.iter().skip(from - 1).take(limit);
    let last = (from - 1 + limit).min(found.len());
    if found.is_empty() {
        lines.push(format!("No sound files match in {}.", folders.iter().map(|folder| folder.display().to_string()).collect::<Vec<_>>().join(", ")));
    } else {
        let below = if folders.len() == 1 { format!(" below {}", folders[0].display()) } else { String::new() };
        lines.push(format!("Files {} to {last} of {}{below}:", from.min(found.len()), found.len()));
    }
    lines.extend(shown.map(|path| format!("  {}  {}", base(path), about(path))));
    if last < found.len() {
        lines.push(format!("More: call again with \"from\": {}, or with a narrower \"query\".", last + 1));
    }
    if skipped {
        lines.push(format!("Only the first {OPENED} files were opened to learn their length; a \"query\" or \"folder\" narrows it."));
    }
    if search.seen >= MOST {
        lines.push(format!("The search stopped after {MOST} entries; name a \"folder\"."));
    }
    Ok(cut(lines.join("\n"), "ask for less with \"limit\" and go on with \"from\""))
}

/// A folder that lies in one of the sample folders, or is one.
fn inside(places: &[PathBuf], folder: &str) -> Result<PathBuf, String> {
    let candidates = places.iter().map(|place| place.join(folder)).filter_map(|path| path.canonicalize().ok()).filter(|path| path.is_dir());
    let allowed = |path: &PathBuf| places.iter().filter_map(|place| place.canonicalize().ok()).any(|place| path.starts_with(place));
    let mut candidates = candidates.filter(allowed);
    candidates.next().ok_or_else(|| {
        let places: Vec<String> = places.iter().map(|place| place.display().to_string()).collect();
        format!("There is no folder \"{}\" in the sample folders ({}).", super::args::short(folder), places.join(", "))
    })
}

impl Search {
    /// In the order of the names. Links to folders are not followed: they may go round.
    fn walk(&mut self, folder: &Path, depth: usize) {
        let Ok(entries) = fs::read_dir(folder) else { return };
        let mut entries: Vec<_> = entries.flatten().take(MOST).collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            self.seen += 1;
            if self.seen >= MOST {
                return;
            }
            let path = entry.path();
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            match entry.file_type() {
                Ok(kind) if kind.is_dir() && depth < DEEPEST => self.walk(&path, depth + 1),
                Ok(kind) if !kind.is_dir() && is_audio(&path) && path.is_file() => self.files.push(path),
                _ => {}
            }
        }
    }
}

fn is_audio(path: &Path) -> bool {
    path.extension().and_then(|extension| extension.to_str()).is_some_and(|extension| AUDIO.contains(&extension.to_lowercase().as_str()))
}

/// From the head of a WAV file, or by reading any other one.
fn seconds_of(path: &Path) -> Option<f64> {
    if let Some(seconds) = wav_seconds(path) {
        return Some(seconds);
    }
    let small = fs::metadata(path).is_ok_and(|about| about.len() < LARGEST);
    small.then(|| read_file(path).ok()).flatten().map(|sound| sound.duration())
}

/// The bytes of sound over the bytes in a second, both of which are in the head of the file.
fn wav_seconds(path: &Path) -> Option<f64> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = fs::File::open(path).ok()?;
    let mut head = [0u8; 12];
    file.read_exact(&mut head).ok()?;
    if &head[..4] != b"RIFF" || &head[8..] != b"WAVE" {
        return None;
    }
    let mut each_second = None;
    for _ in 0..64 {
        let mut head = [0u8; 8];
        file.read_exact(&mut head).ok()?;
        let long = u32::from_le_bytes([head[4], head[5], head[6], head[7]]);
        let mut read = 0;
        match &head[..4] {
            b"fmt " if long >= 16 => {
                let mut format = [0u8; 16];
                file.read_exact(&mut format).ok()?;
                read = 16;
                each_second = Some(u32::from_le_bytes([format[8], format[9], format[10], format[11]])).filter(|bytes| *bytes > 0);
            }
            b"data" => {
                let here = file.stream_position().ok()?;
                let there = file.metadata().ok()?.len().saturating_sub(here);
                return each_second.map(|bytes| (u64::from(long).min(there)) as f64 / f64::from(bytes));
            }
            _ => {}
        }
        file.seek(SeekFrom::Current(i64::from(long) + i64::from(long & 1) - read)).ok()?;
    }
    None
}

/// `2.91 s  165.0 BPM as a loop`, `0.35 s  F-3`.
fn about(path: &Path) -> String {
    let Some(seconds) = seconds_of(path) else { return "cannot be read".to_owned() };
    let mut words = words::time(seconds);
    let name = path.file_stem().map(|name| name.to_string_lossy().to_lowercase()).unwrap_or_default();
    if let Some(bpm) = tempo_in(&name) {
        words += &format!("  {bpm} beats per minute by its name");
    } else if let Some(bpm) = guess_bpm_of(seconds).filter(|_| seconds > HIT) {
        words += &format!("  {bpm:.1} beats per minute if it is a loop");
    }
    if seconds < 12.0 {
        if let Ok(sound) = read_file(path) {
            if let Some(pitch) = measure::root_note(&sound, sound.all(), Channels::ALL).filter(|pitch| pitch.sure > 0.7) {
                words += &format!("  sounds {}", note_name(pitch.hz));
            }
        }
    }
    words
}

/// A number from 60 to 220 with "bpm" at it, or standing alone in the name.
fn tempo_in(name: &str) -> Option<u32> {
    let parts: Vec<&str> = name.split(|c: char| !c.is_ascii_alphanumeric()).collect();
    let near = |number: &str| number.parse::<u32>().ok().filter(|bpm| (60..=220).contains(bpm));
    let with_word = parts.iter().zip(parts.iter().skip(1).chain([&""])).find_map(|(part, next)| {
        let number = part.strip_suffix("bpm").or_else(|| part.strip_prefix("bpm")).unwrap_or(part);
        near(number).filter(|_| number != *part || *next == "bpm")
    });
    let alone = parts.iter().filter(|part| part.len() == 3).find_map(|part| near(part));
    with_word.or(alone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tempo_is_read_from_a_name() {
        assert_eq!(tempo_in("break_165bpm_02"), Some(165));
        assert_eq!(tempo_in("think 97 bpm"), Some(97));
        assert_eq!(tempo_in("loop-172-dry"), Some(172));
        assert_eq!((tempo_in("kick 01"), tempo_in("take 90"), tempo_in("999bpm"), tempo_in("")), (None, None, None, None));
    }
}
