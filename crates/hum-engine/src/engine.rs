//! The engine as the rest of the program sees it.

use crate::card::{self, Card};
use crate::editors::Windows;
use crate::finder::{Finder, Plugins};
use crate::orders::{Order, Played, Said};
use crate::playback::Playback;
use crate::pool::Pool;
use crate::rack::{How, Rack, MAX_FRAMES};
use crate::world::World;
use crate::{render, wiring};
use hum_editors::Key;
use hum_graph::{NoteTap, Tap, TapPoint};
use hum_link::*;
use hum_song::{CableId, MachineId, ParamTarget, PatternId, SampleId, Song};
use hum_tape::Reading;
use plugin_host::{EventKind, NoteAddress};
use sample_kit::sample::{Peaks, SampleData};
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

/// Ids of notes played by hand. The sequencer stays below.
const FIRST_LIVE_NOTE: i32 = 1 << 30;
/// Note cables that are listened to at one time. The graph has room for 64 listeners of all kinds.
const SEEN: usize = 16;
/// To have what was sent arrive.
const MOST_BLOCKS: usize = 64;

/// Plays a song. Everything here belongs to one thread, the main one; the sound is made by its [`Playback`].
///
/// As long as no sound card is open the engine has the playback itself. The song then stands still, unless somebody
/// takes frames with [`pull`](Self::pull), and what is changed arrives all the same.
///
/// The song is played at the rate of the sound card. If that is another one than so far, the plugins are loaded once
/// more, with all that they hold; their windows close.
pub struct Engine {
    how: How,
    world: World,
    rack: Rack,
    /// Here while no sound card has it.
    playback: Option<Playback>,
    card: Option<Card>,
    /// The song was told to play, so it must not be moved on to have orders carried out.
    started: bool,
    /// What the last order to play, stop or go elsewhere leads to, as long as the audio thread has not come to it.
    soon: Option<(u64, Place)>,
    /// Where the song waits while a pattern plays by itself.
    song_beat: f64,
    watches: [Option<(Point, Tap)>; 4],
    /// The one that was asked for last stands last.
    seen: Vec<(CableId, NoteTap)>,
    /// Notes held by hand: instrument and key, and the machine, key and id they went out with.
    held: HashMap<(u8, u8), (MachineId, NoteAddress)>,
    notes: i32,
}

/// Where the song is.
#[derive(Clone, Copy)]
struct Place {
    playing: bool,
    beat: f64,
    pattern: Option<(PatternId, f64)>,
}

impl Engine {
    pub fn new(plugins: Plugins, sample_rate: u32) -> Self {
        let how = How { sample_rate: sample_rate.into(), reading: Reading::Live };
        let (rack, playback) = Rack::new(how, None);
        Self {
            how,
            world: World {
                windows: Windows::on(plugins.display.clone()),
                finder: Finder::new(plugins),
                pool: Pool::default(),
                news: Vec::new(),
            },
            rack,
            playback: Some(playback),
            card: None,
            started: false,
            soon: None,
            song_beat: 0.0,
            watches: [None, None, None, None],
            seen: Vec::new(),
            held: HashMap::new(),
            notes: 0,
        }
    }

    /// The folder that the song's file is in: names of samples that are not absolute count from there. Best said before
    /// the song is; said later, files that were not found before are looked for again.
    pub fn set_song_folder(&mut self, folder: Option<&Path>) {
        if self.world.pool.set_folder(folder) {
            self.rack.find_sounds(&mut self.world);
            self.settle();
        }
    }

    /// The next frames, taken by hand as a sound card would take them. False if a sound card has the song.
    pub fn pull(&mut self, left: &mut [f32], right: &mut [f32]) -> bool {
        let Some(playback) = &mut self.playback else { return false };
        playback.process(left, right);
        self.rack.tend(&mut self.world);
        true
    }

    /// Keys pressed or let go in the plugins' windows for which these had no use, since the last call: for playing notes
    /// on the computer's keyboard while such a window is in front.
    pub fn editor_keys(&mut self) -> Vec<(MachineId, Key)> {
        std::mem::take(&mut self.world.windows.keys)
    }

    /// How many frames later than the song's place its sound comes out: plugins may need some time, and all others wait
    /// for them. A render has this taken off already.
    pub fn latency(&self) -> u32 {
        self.rack.latency(Point::Master)
    }

    /// Hands the playback out, to be called by an audio thread. None if it is out already. Meanwhile the engine counts
    /// as running: everything arrives as the blocks go by.
    pub fn hand_out(&mut self) -> Option<Playback> {
        self.playback.take()
    }

    /// Takes the playback back that was handed out by this same engine, once the audio thread is done with it.
    pub fn take_back(&mut self, playback: Playback) {
        self.playback = Some(playback);
        self.settle();
    }

    /// Has the machines take what was sent to them while nobody plays the song: a few blocks that nobody hears.
    fn settle(&mut self) {
        let Some(playback) = self.playback.as_mut().filter(|_| !self.started) else {
            self.rack.tend(&mut self.world);
            return;
        };
        let (left, right) = (&mut [0.0; MAX_FRAMES], &mut [0.0; MAX_FRAMES]);
        // Mostly it takes three. More if something waits for sound that is late.
        for _ in 0..MOST_BLOCKS {
            playback.process(left, right);
            self.rack.tend(&mut self.world);
            if self.rack.is_settled() {
                break;
            }
        }
    }

    fn place(&self) -> Place {
        if let Some((_, place)) = self.soon.filter(|(order, _)| !self.rack.is_shown(*order)) {
            return place;
        }
        let dial = self.rack.dial();
        Place { playing: dial.playing.load(Relaxed), beat: dial.beat(), pattern: dial.audition() }
    }

    fn release(&mut self, played: Played, machine: MachineId, note: NoteAddress) {
        self.rack.order(Order::Note { machine, note, velocity: None, played });
    }

    /// Closes the sound card. The song waits where it is.
    fn close_card(&mut self) {
        if let Some(playback) = self.card.take().and_then(Card::close) {
            self.take_back(playback);
        }
    }

    /// Notices that the card has stopped by itself.
    fn watch_card(&mut self) {
        let Some(why) = self.card.as_ref().and_then(Card::failure) else { return };
        self.close_card();
        if why == audio_io::Error::CallbackPanicked {
            // Nobody knows in what state it was left.
            self.start_over(self.how.sample_rate);
        }
        self.stop();
        self.world.news.push(Happened::Message(format!("the sound card has stopped: {why}")));
    }

    /// Puts all that plays together anew, for another sample rate. The song goes on where it was.
    fn start_over(&mut self, sample_rate: f64) {
        let place = self.place();
        let mut kept = self.rack.song().map(|song| ((**song).clone(), song.clone()));
        if let Some((kept, _)) = &mut kept {
            self.rack.capture(kept);
        }
        self.how.sample_rate = sample_rate;
        let (rack, playback) = Rack::new(self.how, None);
        let old = std::mem::replace(&mut self.rack, rack);
        if let Some(playback) = self.playback.replace(playback) {
            old.dismantle(playback, &mut self.world);
        }
        self.held.clear();
        self.seen.clear();
        if let Some((kept, song)) = kept {
            self.rack.follow_kept(kept, song, &mut self.world);
        }
        for watch in &mut self.watches {
            let Some((point, _)) = watch.take() else { continue };
            let place = tap_point(self.rack.song(), point);
            *watch = self.rack.remote().tap(place, sample_rate as usize).map(|tap| (point, tap));
        }
        (self.started, self.soon) = (false, None);
        self.seek(if place.pattern.is_some() { self.song_beat } else { place.beat });
        match place.pattern {
            Some((pattern, row)) if place.playing => self.play(Play::Pattern { pattern, from_row: row as u32, looped: true }),
            _ if place.playing => self.play(Play::Song { from: place.beat }),
            _ => {}
        }
    }

    /// Tells the program what the audio thread said.
    fn hear(&mut self) {
        while let Some(said) = self.rack.hear() {
            self.world.news.push(match said {
                Said::Note { played: Played { instrument, key }, velocity: Some(velocity), beat } => {
                    Happened::NotePlayed { instrument, key, velocity, beat }
                }
                Said::Note { played: Played { instrument, key }, velocity: None, beat } => {
                    Happened::NoteReleased { instrument, key, beat }
                }
            });
        }
    }
}

fn tap_point(song: Option<&Arc<Song>>, point: Point) -> TapPoint {
    match point {
        Point::Master => {
            let master = song.map_or(MachineId(0), |song| song.master_id());
            TapPoint::Output { node: wiring::node(master), port: 0 }
        }
        Point::Machine { machine, port } => TapPoint::Output { node: wiring::node(machine), port },
        Point::Cable(cable) => TapPoint::Cable(wiring::key(cable)),
    }
}

impl Link for Engine {
    fn as_any(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn set_song(&mut self, song: &Arc<Song>) {
        self.rack.follow(song, &mut self.world);
        self.settle();
    }

    fn capture(&mut self, song: &mut Song) {
        self.settle();
        self.rack.capture(song);
    }

    fn plugins(&self) -> Vec<PluginChoice> {
        self.world.finder.choices()
    }

    fn rescan(&mut self) -> Result<usize> {
        let (count, wrong) = self.world.finder.search();
        self.world.news.extend(wrong.into_iter().map(Happened::Message));
        self.rack.retry(&mut self.world);
        self.settle();
        Ok(count)
    }

    fn template(&mut self, format: &str, id: &str) -> Result<Template> {
        self.world.finder.template(format, id)
    }

    fn param_text(&mut self, target: ParamTarget, plain: f64) -> Option<String> {
        self.rack.plugin(target.machine)?.param_text(target.param, plain)
    }

    fn sounds(&mut self, machine: MachineId) -> Vec<(String, String)> {
        let sounds = self.rack.plugin(machine).map_or(&[][..], |plugin| plugin.sounds());
        sounds.iter().map(|sound| (sound.group.clone(), sound.name.clone())).collect()
    }

    fn load_sound(&mut self, machine: MachineId, index: usize) -> Result<()> {
        self.rack.load_sound(machine, index)?;
        self.settle();
        Ok(())
    }

    fn has_editor(&self, machine: MachineId) -> bool {
        self.rack.plugin(machine).is_some_and(|plugin| plugin.has_embedded_editor())
    }

    fn open_editor(&mut self, machine: MachineId) -> Result<()> {
        let song = self.rack.song().cloned();
        let name = song.as_ref().and_then(|song| song.machine(machine)).map_or("", |machine| &machine.name);
        let plugin = self.rack.plugin_mut(machine).ok_or("this machine is no plugin that runs")?;
        self.world.windows.open(machine, name, plugin)
    }

    fn close_editor(&mut self, machine: MachineId) {
        if let Some(plugin) = self.rack.plugin_mut(machine) {
            self.world.windows.close(machine, plugin);
        }
    }

    fn status(&self) -> Status {
        let Place { playing, beat, pattern } = self.place();
        let stats = self.card.as_ref().map(Card::stats).unwrap_or_default();
        Status {
            running: self.playback.is_none(),
            playing,
            beat,
            tempo: self.rack.dial().tempo(),
            pattern,
            sample_rate: self.how.sample_rate as u32,
            load: stats.load.average,
            underruns: u32::try_from(stats.underruns).unwrap_or(u32::MAX),
            recording: None,
        }
    }

    fn play(&mut self, what: Play) {
        self.settle();
        let place = self.place();
        let song = self.rack.song().cloned();
        let soon = match what {
            Play::Song { from } => (self.rack.play_song(from), Place { playing: true, beat: from.max(0.0), pattern: None }),
            Play::Pattern { pattern, from_row, looped } => {
                let Some((song, found)) = song.as_ref().and_then(|song| Some((song, song.pattern(pattern)?))) else { return };
                let row = f64::from(from_row % found.rows.max(1));
                let beat = row / f64::from(song.lpb_of(found).max(1));
                if place.pattern.is_none() {
                    self.song_beat = place.beat;
                }
                let order = self.rack.play_pattern(pattern, from_row, looped);
                (order, Place { playing: true, beat, pattern: Some((pattern, row)), ..place })
            }
        };
        self.soon = Some(soon);
        self.started = true;
    }

    fn stop(&mut self) {
        let place = self.place();
        self.started = false;
        let order = self.rack.order(Order::Stop);
        let beat = if place.pattern.is_some() { self.song_beat } else { place.beat };
        self.soon = Some((order, Place { playing: false, beat, pattern: None }));
        self.settle();
    }

    fn seek(&mut self, beat: f64) {
        let place = self.place();
        let order = self.rack.seek(beat);
        if place.pattern.is_none() {
            self.soon = Some((order, Place { beat: beat.max(0.0), ..place }));
        } else {
            // The pattern is not disturbed.
            self.song_beat = beat.max(0.0);
        }
        self.settle();
    }

    fn note_on(&mut self, instrument: u8, key: u8, velocity: f32) {
        self.note_off(instrument, key);
        let song = self.rack.song().cloned();
        let Some(played) = song.as_ref().and_then(|song| song.instrument(instrument)) else { return };
        let sounding = i16::from(key) + i16::from(played.transpose);
        if !(0..=127).contains(&sounding) {
            return;
        }
        let machine = played.machine;
        self.notes = (self.notes + 1) % (1 << 20);
        let note = NoteAddress { id: FIRST_LIVE_NOTE + self.notes, ..NoteAddress::key(sounding) };
        self.held.insert((instrument, key), (machine, note));
        let velocity = Some(f64::from(velocity.clamp(0.0, 1.0)));
        self.rack.order(Order::Note { machine, note, velocity, played: Played { instrument, key } });
    }

    fn note_off(&mut self, instrument: u8, key: u8) {
        if let Some((machine, note)) = self.held.remove(&(instrument, key)) {
            self.release(Played { instrument, key }, machine, note);
        }
    }

    fn hush(&mut self) {
        // Let go first: a note that was struck a moment ago may only get to its machine after this.
        for ((instrument, key), (machine, note)) in std::mem::take(&mut self.held) {
            self.release(Played { instrument, key }, machine, note);
        }
        self.rack.order(Order::Hush);
    }

    fn follow(&mut self, _instrument: u8) {}

    fn set_param(&mut self, target: ParamTarget, plain: f64) {
        self.rack.set(target, plain);
        self.settle();
    }

    fn param_now(&self, target: ParamTarget) -> Option<f64> {
        self.rack.value(target)
    }

    fn level(&mut self, point: Point) -> (f32, f32) {
        let place = tap_point(self.rack.song(), point);
        let remote = self.rack.remote();
        let peak = match place {
            TapPoint::Cable(cable) => remote.cable_peak(cable),
            TapPoint::Output { node, port } => remote.output_peak(node, port),
        };
        peak.map_or((0.0, 0.0), |[left, right]| (left, right))
    }

    fn watch(&mut self, slot: usize, point: Option<Point>) {
        let place = point.map(|point| (point, tap_point(self.rack.song(), point)));
        let Some(watch) = self.watches.get_mut(slot) else { return };
        if watch.as_ref().map(|(point, _)| *point) != point {
            *watch = place.and_then(|(point, place)| Some((point, self.rack.remote().tap(place, self.how.sample_rate as usize)?)));
        }
    }

    fn scope(&mut self, slot: usize, out: &mut Vec<[f32; 2]>) {
        let Some(Some((_, tap))) = self.watches.get_mut(slot) else { return };
        let start = out.len();
        out.resize(start + tap.available(), [0.0; 2]);
        let got = tap.read(&mut out[start..]);
        out.truncate(start + got);
    }

    fn notes_seen(&mut self, cable: CableId, out: &mut Vec<NoteSeen>) {
        let tap = match self.seen.iter().position(|(seen, _)| *seen == cable) {
            Some(at) => self.seen.remove(at).1,
            None => {
                self.seen.drain(..(self.seen.len() + 1).saturating_sub(SEEN));
                let Some(tap) = self.rack.remote().tap_notes(wiring::key(cable), 1024) else { return };
                tap
            }
        };
        self.seen.push((cable, tap));
        let beat = self.rack.dial().beat();
        let Some((_, tap)) = self.seen.last_mut() else { return };
        while let Some(passed) = tap.read() {
            let (note, velocity) = match passed.kind {
                EventKind::NoteOn { note, velocity } => (note, velocity as f32),
                EventKind::NoteOff { note, .. } => (note, 0.0),
                _ => continue,
            };
            out.extend(u8::try_from(note.key).ok().map(|key| NoteSeen { key, velocity, beat }));
        }
    }

    fn happened(&mut self, out: &mut Vec<Happened>) {
        self.watch_card();
        self.rack.tend(&mut self.world);
        self.hear();
        out.append(&mut self.world.news);
    }

    fn sound(&mut self, sample: SampleId) -> Option<Arc<SampleData>> {
        let song = self.rack.song()?.clone();
        self.world.pool.data(song.sample(sample)?).ok()
    }

    fn peaks(&mut self, sample: SampleId) -> Option<Arc<Peaks>> {
        let song = self.rack.song()?.clone();
        self.world.pool.peaks(song.sample(sample)?)
    }

    fn audition(&mut self, _sound: Arc<SampleData>, _frames: Range<usize>, _looped: bool) {}

    fn audition_stop(&mut self) {}

    fn render(&mut self, what: &Render, progress: &mut dyn FnMut(f32) -> bool) -> Result<Rendered> {
        render::render(what, &mut self.world, progress)
    }

    fn record_start(&mut self, _point: Point, _file: &Path) -> Result<()> {
        Err("Hum cannot record yet".to_owned())
    }

    fn record_stop(&mut self) -> Result<Recorded> {
        Err("nothing is being recorded".to_owned())
    }

    fn outputs(&self) -> Vec<(String, String)> {
        card::devices()
    }

    fn open_output(&mut self, device: &str, sample_rate: u32, period_frames: u32) -> Result<()> {
        // First, for it may be the same one, which plays for one at a time.
        self.close_card();
        if self.playback.is_none() {
            return Err("something else than a sound card plays the song".to_owned());
        }
        if device.is_empty() {
            self.stop();
            return Ok(());
        }
        let mut card = match Card::open(device, sample_rate, period_frames) {
            Ok(card) => card,
            Err(why) => {
                self.stop();
                return Err(why);
            }
        };
        let rate = f64::from(card.negotiated().sample_rate);
        if rate != self.how.sample_rate {
            self.start_over(rate);
        }
        if let Some(playback) = self.playback.take() {
            card.play(playback);
        }
        self.card = Some(card);
        Ok(())
    }

    fn sources(&self) -> Vec<Source> {
        Vec::new()
    }

    fn connect_source(&mut self, _id: u32, _on: bool) {}
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.close_card();
        if let Some(playback) = self.playback.take() {
            let rack = std::mem::replace(&mut self.rack, Rack::new(self.how, None).0);
            rack.dismantle(playback, &mut self.world);
        }
    }
}
