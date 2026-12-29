//! What `measure` and `render` are asked to listen to.

use super::args::{short, Args};
use super::units::{bar, beat, beat_after, key, place};
use super::names;
use crate::deed::render::{at_tempo, heard, only_solo, point_name, render_song, sound_of, span};
use crate::measure::parts::{alone, reaches};
use crate::measure::words::time;
use crate::{RenderWhat, Workspace};
use hum_link::{Point, RunUp};
use hum_song::{MachineId, Note, NoteCell, PatternId, Place, Song, TrackSpec, MAX_ROWS};
use sample_ops::Sound;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::sync::Arc;

/// Longest render, in seconds.
const LONGEST: f64 = 1200.0;

/// A stretch of the song, or a pattern alone, as heard at one point.
pub(super) struct Listen {
    pub song: Arc<Song>,
    pub what: RenderWhat,
    pub point: Point,
    /// Beats: of the song, or of the pattern.
    pub from: f64,
    pub to: f64,
    /// Seconds more, for what rings on.
    pub tail: f64,
    /// It ends where the song or the pattern ends.
    pub to_end: bool,
    /// Something to know about how the arguments were taken.
    pub note: Option<String>,
    /// The keys that are played by hand: the machine they are for, and in the song a pattern made for them.
    pub keys: Option<(MachineId, Vec<u8>)>,
    /// How the song gets to `from`, and the beat at which it was begun for that, once it was heard.
    pub run_up: RunUp,
    pub began: Cell<Option<f64>>,
    /// Outputs that sounded without a cable meanwhile, with their peaks.
    pub lost: RefCell<Vec<(MachineId, u16, f32)>>,
}

/// The arguments that say what to listen to.
pub(super) const ARGS: [&str; 8] = ["what", "from", "to", "at", "tail", "notes", "beats", "run_up"];
/// Rows in a beat of the pattern that is made for notes given by hand.
const LPB: u8 = 8;

pub(super) fn properties() -> Value {
    let place = "a beat from 0, \"bar 17\", \"bar 17 beat 3\", \"1:30\" (minutes and seconds), a marker, or \"Beat A:16\" (a pattern and a row: where it first plays)";
    json!({
        "what": {"type": "string", "default": "song", "description": "\"song\", the name of a pattern (played alone, once), or a machine"},
        "from": {"type": ["string", "number"], "description": format!("Start in the song: {place}")},
        "to": {"type": ["string", "number"], "description": "End, written the same way"},
        "at": {"type": "string", "description": "Listen here and not at the master: \"Bass\", \"Drums:Kick\" (an output) or \"Drums -> Room\" (a cable)"},
        "run_up": {"type": "string", "enum": ["short", "whole", "none"], "default": "short", "description": "With from: what is played before it, unheard, so that held notes, echoes and rooms are there. short: some 8 to 30 seconds; whole: from the song's start, the same samples as in a render of all of it, slow; none: it begins in silence"},
        "tail": {"type": "number", "minimum": 0, "maximum": 60, "description": "Seconds more at the end, for echoes and rooms"},
        "notes": {"type": "array", "items": {"type": ["string", "integer"]}, "description": "Play only these keys at once on the machine that \"what\" names, whatever the patterns say: [\"C-4\", \"D#4\", \"G-4\"]"},
        "beats": {"type": "number", "description": "How long those notes are held (1)"}
    })
}

impl Listen {
    /// `usual` is the tail that is taken when none is given and it goes to the end.
    pub fn parse(song: &Arc<Song>, args: &Args, usual: f64) -> Result<Self, String> {
        let what = args.text("what")?.filter(|what| !what.is_empty()).unwrap_or("song");
        let mut point = args.text("at")?.map(|at| names::point(song, at)).transpose()?;
        if args.has("notes") {
            if args.has("run_up") {
                return Err("\"run_up\" is for a part of the song with \"from\"; \"notes\" are played by themselves.".to_owned());
            }
            return Self::by_hand(song, what, point, args);
        }
        if args.has("beats") {
            return Err("\"beats\" is the length of \"notes\", and there are none; for a part of the song give \"from\" and \"to\".".to_owned());
        }
        let (from, to) = (args.get("from"), args.get("to"));
        let mut note: Option<String> = None;
        let mut played = song.clone();
        let render = if let Ok(pattern) = names::pattern(song, what) {
            if from.or(to).is_some() {
                return Err("A pattern is rendered from its first row to its last: leave \"from\" and \"to\" out, or say \"what\": \"song\".".to_owned());
            }
            if names::machine(song, what).is_ok() {
                note = Some(format!("\"{}\" is a pattern and a machine; this is the pattern. For the machine use \"at\".", pattern.name));
            }
            // As in the song: a pattern that is made for a faster part of it is wrong at the tempo of the start.
            let tempo = song.tempo_of(pattern.id);
            if (tempo - song.tempo()).abs() > 1e-3 {
                let said = format!("played at {} beats a minute, as where it first plays in the song", crate::text::units::number(tempo, 2));
                note = Some(note.map_or(said.clone(), |note| format!("{note}\n{said}")));
                played = at_tempo(song, tempo)?;
            }
            RenderWhat::Pattern(pattern.id)
        } else {
            if !what.eq_ignore_ascii_case("song") {
                if point.is_some() {
                    return Err(format!("There is no pattern \"{}\". Listen at one place only: \"what\" and \"at\" are both given.", short(what)));
                }
                point = Some(names::point(song, what).map_err(|why| match song.patterns.is_empty() {
                    true => why,
                    false => format!("\"{}\" is neither \"song\", a pattern nor a machine. {why}", short(what)),
                })?);
            }
            let from = from.map_or(Ok(0.0), |from| beat(song, from, "from"))?;
            let to = to.map_or(Ok(song.length()), |to| beat(song, to, "to"))?;
            match args.has("from") || args.has("to") {
                true if to <= from => return Err(format!("There is nothing from {} to {}: \"to\" is later than \"from\".", place(song, from), place(song, to))),
                true => RenderWhat::Range { from, to },
                false => RenderWhat::Song,
            }
        };
        let (pattern, from, to) = span(song, &render)?;
        let to_end = pattern.is_some() || to >= song.length() - 1e-6;
        let tail = args.number_in("tail", 0.0, 60.0)?.unwrap_or(if to_end && pattern.is_none() { usual } else { 0.0 });
        let point = point.unwrap_or(Point::Master);
        let notes: Vec<String> = note.into_iter().chain(only_solo(song, point)).collect();
        let note = (!notes.is_empty()).then(|| notes.join("\n"));
        let run_up = match args.word("run_up", &["short", "whole", "none"])? {
            Some("whole") => RunUp::From(0.0),
            Some("none") => RunUp::None,
            _ => RunUp::Short,
        };
        let listen = Self { song: played, what: render, point, from, to, tail, to_end, note, keys: None, run_up, began: Cell::default(), lost: RefCell::default() };
        let long = listen.seconds() + tail;
        if long > LONGEST {
            return Err(format!("That is {} long; {} are the most in one call. Give \"from\" and \"to\".", time(long), time(LONGEST)));
        }
        Ok(listen)
    }

    /// Some keys held on one machine, in a pattern of their own that the open song never sees.
    fn by_hand(song: &Arc<Song>, what: &str, point: Option<Point>, args: &Args) -> Result<Self, String> {
        let machine = names::machine(song, what)?;
        let (id, name) = (machine.id, &machine.name);
        if machine.ports.note_in.is_empty() {
            return Err(format!("\"{name}\" takes no notes: name a machine that does as \"what\"; \"at\" can be the effect behind it."));
        }
        if args.has("from") || args.has("to") {
            return Err("\"notes\" are played by themselves: \"beats\" says for how long, \"from\" and \"to\" are not needed.".to_owned());
        }
        let point = point.unwrap_or(Point::Machine { machine: id, port: 0 });
        let keys = args.list("notes").unwrap_or_default().into_iter().map(|note| key(&note, "notes").map(|key| key.round().min(119.0) as u8));
        let mut keys = keys.collect::<Result<Vec<_>, _>>()?;
        keys.sort_unstable();
        keys.dedup();
        if keys.is_empty() || keys.len() > 16 {
            return Err("\"notes\" are 1 to 16 keys, like [\"C-4\", \"D#4\", \"G-4\"].".to_owned());
        }
        let beats = args.number_in("beats", 0.125, 256.0)?.unwrap_or(1.0);
        let end = match point {
            Point::Master => song.master_id(),
            Point::Machine { machine, .. } => machine,
            Point::Cable(cable) => song.cable(cable).map_or(id, |cable| cable.from),
        };
        if !reaches(song, id, end) {
            return Err(format!("The sound of \"{name}\" does not get to {}.", point_name(song, point)));
        }
        let mut small = if end == song.master_id() { Song::clone(song) } else { alone(song, end) };
        if let Some(machine) = small.machine_mut(id) {
            machine.muted = false;
        }
        small.clear_solo();
        let pattern = held(&mut small, id, &keys, beats)?;
        let (from, to) = (0.0, small.pattern(pattern).map_or(beats, |pattern| small.pattern_beats(pattern)));
        let tail = args.number_in("tail", 0.0, 60.0)?.unwrap_or(1.0);
        let what = RenderWhat::Pattern(pattern);
        Ok(Self { song: Arc::new(small), what, point, from, to, tail, to_end: true, note: None, keys: Some((id, keys)), run_up: RunUp::None, began: Cell::default(), lost: RefCell::default() })
    }

    pub fn sound(&self, ws: &mut Workspace) -> Result<Sound, String> {
        let song = heard(&self.song, self.point)?;
        let rendered = ws.watched(|ws, watch| render_song(ws, song, &self.what, self.point, self.tail, None, self.run_up, watch))?;
        self.began.set(Some(rendered.began));
        self.lost.replace(rendered.leads_nowhere.clone());
        sound_of(rendered)
    }

    /// A warning for each output whose sound went nowhere, though another one of its machine has a cable.
    pub fn lost_words(&self) -> Vec<String> {
        let words = |(machine, port, peak): &(MachineId, u16, f32)| {
            let name = point_name(&self.song, Point::Machine { machine: *machine, port: *port });
            format!(
                "{name} sounds (peak {:.0} dB) and is not heard: no cable leads from this output, though others of the machine have one. \
                 Give it one (cable_set), or send that sound to an output that has",
                20.0 * peak.max(1e-6).log10()
            )
        };
        self.lost.borrow().iter().map(words).collect()
    }

    /// What was done to get to a start in the middle of the song, once it was heard.
    pub fn way_there(&self) -> Option<String> {
        let began = self.began.get().filter(|_| !self.is_pattern() && self.from > 0.0)?;
        let start = place(&self.song, self.from);
        if began >= self.from {
            let missing = "notes that began before it, echoes and rooms are missing";
            return Some(format!("run-up    none: begun in silence at {start}, so {missing}"));
        }
        let (since, before) = (place(&self.song, began), time(self.song.seconds_between(began, self.from)));
        let more = match began > 0.0 {
            true => "; good to some tenths of a dB, for LFOs and chance in the instruments stand elsewhere than in the whole song. \
                     run_up=whole has them right too",
            false => ": as in a render of the whole song",
        };
        Some(format!("run-up    played from {since} on, {before} before {start}, unheard, with held notes, echoes and rooms{more}"))
    }

    pub fn is_pattern(&self) -> bool {
        matches!(self.what, RenderWhat::Pattern(_))
    }

    /// Without the tail.
    pub fn seconds(&self) -> f64 {
        self.at(self.to)
    }

    /// Seconds after the start at a beat.
    pub fn at(&self, beat: f64) -> f64 {
        match self.is_pattern() {
            true => (beat - self.from) * 60.0 / self.song.tempo().max(1.0),
            false => self.song.seconds_between(self.from, beat),
        }
    }

    /// Where in the music a time after the start is.
    pub fn place(&self, seconds: f64) -> String {
        let RenderWhat::Pattern(id) = self.what else {
            let beat = beat_after(&self.song, self.from, seconds);
            return if beat > self.to + 1e-3 { format!("{} after the end", time(seconds - self.seconds())) } else { place(&self.song, beat) };
        };
        let rows = self.song.pattern(id).map_or(4.0, |pattern| f64::from(self.song.lpb_of(pattern)));
        format!("row {:.0}", (seconds * self.song.tempo() / 60.0 * rows + 1e-6).floor())
    }

    /// The times of the bar lines, with the start and the end.
    pub fn lines(&self) -> Vec<f64> {
        let bar = bar(&self.song);
        let first = (self.from / bar).floor() + 1.0;
        let inner = (0..).map(|k| (first + f64::from(k)) * bar).take_while(|beat| *beat < self.to - 1e-6);
        std::iter::once(self.from).chain(inner).chain([self.to]).map(|beat| self.at(beat)).collect()
    }

    /// `Song "First Light", bar 1 to bar 65, at Bass`.
    pub fn title(&self) -> String {
        let mut title = match self.what {
            _ if self.keys.is_some() => {
                let (machine, keys) = self.keys.as_ref().map(|(machine, keys)| (*machine, &keys[..])).unwrap_or((self.song.master_id(), &[]));
                let keys: Vec<String> = keys.iter().map(|key| Note::Key(*key).to_string()).collect();
                format!("{} playing {}", self.song.machine(machine).map_or("?", |machine| &machine.name), keys.join(" "))
            }
            RenderWhat::Pattern(id) => {
                let name = self.song.pattern(id).map(|pattern| pattern.name.clone()).unwrap_or_default();
                format!("Pattern \"{}\", {} beats", short(&name), self.to - self.from)
            }
            _ => format!("Song \"{}\", {} to {}", short(&self.song.title), place(&self.song, self.from), place(&self.song, self.to)),
        };
        if self.point != Point::Master {
            title += &format!(", at {}", point_name(&self.song, self.point));
        }
        title += &format!(", {}", time(self.seconds()));
        if self.tail > 0.0 {
            title += &format!(" and {} of tail", time(self.tail));
        }
        title
    }
}

/// A pattern that holds the keys for some beats and lets go of them on its last row.
fn held(song: &mut Song, machine: MachineId, keys: &[u8], beats: f64) -> Result<PatternId, String> {
    let there = song.instruments.iter().find(|instrument| instrument.machine == machine).map(|instrument| instrument.number);
    let instrument = match there {
        Some(number) => number,
        None => song.add_instrument(machine, None, "")?,
    };
    let last = ((beats * f64::from(LPB)).round() as u32).clamp(1, MAX_ROWS - 1);
    let pattern = song.add_pattern("notes by hand", last + 1, &[TrackSpec::notes("notes", instrument, keys.len())])?;
    song.edit_pattern(pattern, |pattern| {
        pattern.lpb = LPB;
        for (column, key) in keys.iter().enumerate() {
            pattern.set_note(Place { track: 0, column, row: 0 }, NoteCell { note: Note::Key(*key), ..NoteCell::default() })?;
            pattern.set_note(Place { track: 0, column, row: last }, NoteCell { note: Note::Off, ..NoteCell::default() })?;
        }
        Ok(())
    })?;
    Ok(pattern)
}
