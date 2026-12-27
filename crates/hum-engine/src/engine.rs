//! The engine as the rest of the program sees it.

mod link;

use crate::card::{self, Card};
use crate::devices::Devices;
use crate::editors::Windows;
use crate::finder::{Finder, Plugins};
use crate::heard::heard;
use crate::orders::{Order, Played, Said};
use crate::playback::Playback;
use crate::pool::Pool;
use crate::rack::{How, Rack, MAX_FRAMES};
use crate::recorder::{self, Recorder};
use crate::voices::Voice;
use crate::world::World;
use crate::{render, wiring};
use audio_io::MidiReceiver;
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
use std::time::{Duration, Instant};

/// Ids of notes played by hand. The sequencer stays below.
const FIRST_LIVE_NOTE: i32 = 1 << 30;
/// Note cables that are listened to at one time. The graph has room for 64 listeners of all kinds.
const SEEN: usize = 48;
/// To have what was sent arrive.
const MOST_BLOCKS: usize = 64;
/// For so long the song counts as just begun: longer than any card holds back what it is given.
const BEGUN: Duration = Duration::from_millis(500);

/// Plays a song. Everything here belongs to one thread, the main one; the sound is made by its [`Playback`].
///
/// As long as no sound card is open the engine has the playback itself. The song then stands still, unless somebody
/// takes frames with [`pull`](Self::pull), and what is changed arrives all the same.
///
/// The song is played at the rate of the sound card. If that is another one than so far, the plugins are loaded once
/// more, with all that they hold; their windows close.
///
/// Until a card is opened for the first time, whoever asks for a sound waits for its file. From then on files are read in
/// the background, and [`sound`](Link::sound) and [`peaks`](Link::peaks) have nothing to give until
/// [`Happened::SampleReady`] says so.
pub struct Engine {
    how: How,
    world: World,
    rack: Rack,
    /// Here while no sound card has it.
    playback: Option<Playback>,
    card: Option<Card>,
    /// The card that is open, or why there is none.
    output: Output,
    /// The song was told to play, so it must not be moved on to have orders carried out.
    started: bool,
    /// When it was told to play or to go elsewhere last, and from which beat.
    begun: Option<(Instant, f64)>,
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
    devices: Devices,
    recording: Option<Recording>,
    marks: u64,
}

struct Recording {
    recorder: Recorder,
    point: Point,
    sample_rate: u32,
    /// Which [`Said::Mark`] belongs to it, and once it came: frame, beat and tempo.
    mark: u64,
    at: Option<(u64, Option<f64>, f64)>,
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
            output: Output::default(),
            started: false,
            begun: None,
            soon: None,
            song_beat: 0.0,
            watches: [None, None, None, None],
            seen: Vec::new(),
            held: HashMap::new(),
            notes: 0,
            devices: Devices::default(),
            recording: None,
            marks: 0,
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

    /// The program's main window by its X11 number. The plugins' windows, also those that are open already, stay above
    /// it and are minimised with it.
    pub fn set_owner(&mut self, window: Option<u32>) {
        self.world.windows.set_owner(window);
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

    /// Listens to the MIDI devices from now on, also to those that are plugged in later. Not done by itself: a program
    /// that only renders has no use for them. A device with a name in `left_out` is not heard before
    /// [`connect_source`](Link::connect_source) turns it on.
    pub fn open_midi(&mut self, left_out: &[String]) -> Result<()> {
        if let Some(receiver) = self.devices.open(left_out)? {
            self.listen(receiver);
        }
        Ok(())
    }

    /// Plays what comes out of this receiver, as [`open_midi`](Self::open_midi) does with the devices.
    pub fn listen(&mut self, receiver: MidiReceiver) {
        self.rack.order(Order::Listen(Box::new(Some(receiver))));
        self.settle();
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

    /// By how many beats the song is further than what comes out of the sound card.
    fn ahead(&self, place: &Place) -> f64 {
        let Some(card) = self.card.as_ref().filter(|_| place.playing) else { return 0.0 };
        let frames = card.negotiated().buffer_frames + self.latency();
        let ahead = f64::from(frames) / self.how.sample_rate * self.rack.dial().tempo() / 60.0;
        let begun = self.begun.filter(|(at, _)| at.elapsed() < BEGUN).map(|(_, beat)| beat);
        let song = self.rack.song().filter(|song| song.loop_on && place.pattern.is_none());
        place.beat - heard(place.beat, ahead, begun, song.map(|song| (song.loop_start, song.loop_end)))
    }

    fn release(&mut self, played: Played, machine: MachineId, note: NoteAddress) {
        self.rack.order(Order::Note { machine, note, velocity: None, played });
    }

    /// Closes the sound card. The song waits where it is.
    fn close_card(&mut self) {
        self.output = Output::default();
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
        self.output.trouble = Some(format!("it has stopped: {why}"));
        self.world.news.push(Happened::Message(format!("the sound card has stopped: {why}")));
    }

    /// Puts all that plays together anew, for another sample rate. The song goes on where it was.
    fn start_over(&mut self, sample_rate: f64) {
        let place = self.place();
        let mut kept = self.rack.song().map(|song| ((**song).clone(), song.clone()));
        if let Some((kept, _)) = &mut kept {
            self.rack.capture(kept, &mut self.world.news);
        }
        self.how.sample_rate = sample_rate;
        let (rack, playback) = Rack::new(self.how, None);
        let old = std::mem::replace(&mut self.rack, rack);
        if let Some(mut before) = self.playback.replace(playback) {
            self.playback.iter_mut().for_each(|playback| playback.take_over(&mut before));
            old.dismantle(before, &mut self.world);
        }
        if let Some(recording) = &mut self.recording {
            // Its file has one rate, and keeps what it has.
            _ = recording.recorder.finish();
            self.world.news.push(Happened::Message("the recording has ended, for the sample rate is another one now".to_owned()));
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

    /// Tells the audio thread where notes from MIDI devices go, if that has changed.
    fn route(&mut self) {
        if let Some(routes) = self.rack.song().and_then(|song| self.devices.new_routes(song)) {
            self.rack.order(Order::Routes(Box::new(routes)));
            self.settle();
        }
    }

    fn watch_devices(&mut self) {
        let Some(gone) = self.devices.changes() else { return };
        for source in gone {
            self.rack.order(Order::Unplugged(source));
        }
        self.route();
        self.world.news.push(Happened::SourcesChanged);
    }

    fn watch_recording(&mut self) {
        let Some(Recording { recorder, .. }) = &mut self.recording else { return };
        let lost = recorder.newly_lost();
        if lost > 0 {
            let why = format!("the disk is too slow: {lost} frames are missing in the recording");
            self.world.news.push(Happened::Message(why));
        }
        if let Some(why) = recorder.broke_off() {
            self.world.news.push(Happened::Message(format!("the recording has ended: {why}")));
        }
    }

    /// Tells the program what the audio thread said.
    fn hear(&mut self) {
        let place = self.place();
        while let Some(said) = self.rack.hear() {
            if let Said::Mark { number, frame, beat, tempo } = said {
                let recording = self.recording.as_mut().filter(|recording| recording.mark == number);
                recording.into_iter().for_each(|recording| recording.at = Some((frame, beat, tempo)));
                continue;
            }
            self.world.news.push(match said {
                Said::Note { played: Played { instrument, key }, velocity: Some(velocity), beat } => {
                    let beat = beat - self.ahead(&Place { beat, ..place });
                    Happened::NotePlayed { instrument, key, velocity, beat }
                }
                Said::Note { played: Played { instrument, key }, velocity: None, beat } => {
                    let beat = beat - self.ahead(&Place { beat, ..place });
                    Happened::NoteReleased { instrument, key, beat }
                }
                Said::Controller { source, channel, number, value } => {
                    Happened::Controller { source: source.0, channel, number, value }
                }
                Said::Mark { .. } => continue,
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

impl Drop for Engine {
    fn drop(&mut self) {
        self.close_card();
        if let Some(playback) = self.playback.take() {
            let rack = std::mem::replace(&mut self.rack, Rack::new(self.how, None).0);
            rack.dismantle(playback, &mut self.world);
        }
    }
}
