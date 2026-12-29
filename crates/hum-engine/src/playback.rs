//! The audio thread's side of the engine: a song that plays, whoever asks for the frames.

use crate::late::Waiting;
use crate::midi::{Midi, Now};
use crate::orders::{Inbox, Order, Said, Worn, NO_PATTERN};
use crate::songs::Songs;
use crate::voices::Voices;
use crate::wiring::{fader, node};
use hum_graph::{Graph, NodeDevice, NodeId};
use hum_seq::{Player, Sink};
use hum_song::{CableId, MachineId, ParamTarget, MASTER_VOLUME};
use plugin_host::{Event, EventKind, Transport};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

/// How many times faster than now the song may be from one frame to the next: from 20 to 999 beats a minute.
const FASTER: u64 = 50;

/// Plays what its other half, on the main thread, tells it to. Made for the callback of a sound card and for a loop that
/// writes a file alike: whoever has it calls [`process`](Self::process) for as many frames as are needed.
///
/// After it was made nothing in it allocates, frees, locks or waits. Dropping it does: it goes back to the main thread
/// for that, best to the engine it came from.
pub struct Playback {
    player: Player,
    graph: Graph,
    inbox: Inbox,
    /// What the song has to say to machines that get their sound late.
    waiting: Waiting,
    songs: Songs,
    voices: Voices,
    midi: Midi,
    /// To be answered with the next frame.
    mark: Option<u64>,
    /// A pattern plays by itself: the tapes keep still, which play the song's clips.
    alone: Arc<AtomicBool>,
    sample_rate: f64,
    max_frames: usize,
}

/// Brings what the sequencer sends to the machines.
struct Machines<'a> {
    graph: &'a mut Graph,
    waiting: &'a mut Waiting,
    /// Gets nothing: the value comes from there.
    except: Option<ParamTarget>,
}

impl Sink for Machines<'_> {
    fn event(&mut self, machine: MachineId, event: Event) {
        if let (Some(source), EventKind::ParamValue { id, .. }) = (self.except, event.kind) {
            if source == (ParamTarget { machine, param: id }) {
                return;
            }
        }
        self.waiting.send(self.graph, node(machine), event);
    }

    fn cable_gain(&mut self, cable: CableId, frame: u32, gain: f32) {
        self.waiting.send(self.graph, fader(cable), Event::param(frame, MASTER_VOLUME, gain.into()));
    }
}

impl Playback {
    pub(crate) fn new(player: Player, graph: Graph, inbox: Inbox, alone: Arc<AtomicBool>, sample_rate: f64, max_frames: usize) -> Self {
        let (waiting, songs) = (Waiting::default(), Songs::new(sample_rate));
        Self { player, graph, inbox, waiting, songs, voices: Voices::default(), midi: Midi::new(), mark: None, alone, sample_rate, max_frames }
    }

    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    /// Frames made so far.
    pub fn now(&self) -> u64 {
        self.graph.now()
    }

    /// Where the song is at the next frame.
    pub fn transport(&self) -> Transport {
        self.player.transport()
    }

    /// Makes the next frames, as many as both sides have room for.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.obey();
        let frames = left.len().min(right.len());
        let mut at = 0;
        while at < frames {
            at += self.piece(frames - at, &mut left[at..], &mut right[at..]);
        }
        self.voices.play(&mut left[..frames], &mut right[..frames], &mut self.inbox);
        self.report(frames > 0);
    }

    /// The same for the callback of a sound card.
    pub fn fill(&mut self, block: &mut audio_io::Block) {
        self.midi.take_in(block.time());
        let mut channels = block.split();
        match (channels.next(), channels.next()) {
            (Some(left), Some(right)) => self.process(left, right),
            // A card with a single channel gets the middle.
            (Some(both), None) => {
                let mut right = [0.0; 256];
                for left in both.chunks_mut(right.len()) {
                    let right = &mut right[..left.len()];
                    self.process(left, right);
                    left.iter_mut().zip(right).for_each(|(left, right)| *left = 0.5 * (*left + *right));
                }
            }
            _ => {}
        }
    }

    /// As [`process`](Self::process), but the song does not play on beyond a beat. Returns how many frames were made: fewer than there is
    /// room for if the beat has come. For a song that plays, without a loop on its way there.
    pub(crate) fn process_until(&mut self, beat: f64, left: &mut [f32], right: &mut [f32]) -> usize {
        self.obey();
        let frames = left.len().min(right.len());
        let mut at = 0;
        let mut probed = false;
        while at < frames {
            let ahead = self.frames_until(beat);
            if ahead == 0 {
                break;
            }
            // How far it is depends on the tempo, and that the song may change it at the very next frame is only known
            // once that frame has been played. So near the end a single frame goes first.
            let near = ahead <= FASTER * self.max_frames as u64;
            let most = if near && !probed { 1 } else { ahead.min((frames - at) as u64) as usize };
            probed = near && !probed;
            at += self.piece(most, &mut left[at..], &mut right[at..]);
        }
        self.report(at > 0);
        at
    }

    /// The first frame that is not before the beat, counted from the next one.
    fn frames_until(&self, beat: f64) -> u64 {
        let song = self.player.transport();
        // The sequencer lets a beat be late by this part of a frame, too.
        let frames = (beat - song.position_beats) * 60.0 * self.sample_rate / song.tempo - 1e-4;
        frames.ceil().max(0.0) as u64
    }

    /// Carries out what was ordered, and takes over from another playback what does not belong to a song.
    pub(crate) fn take_over(&mut self, other: &mut Self) {
        other.obey();
        std::mem::swap(&mut self.midi, &mut other.midi);
        self.midi.start_over();
    }

    /// Passes over what came from MIDI devices while nobody played. The end of a note may be among it, so all that they
    /// hold is let go: the machines are those from before and still sound.
    pub(crate) fn skip_midi(&mut self) {
        self.obey();
        let mut machines = Machines { graph: &mut self.graph, waiting: &mut self.waiting, except: None };
        self.midi.let_all_go(&mut Now {
            song: &self.player.transport(),
            sample_rate: self.sample_rate,
            send: &mut |machine, event| machines.event(machine, event),
            say: &mut |said| self.inbox.say(said),
        });
        self.midi.start_over();
    }

    /// Plays on as far as the song goes on evenly.
    fn piece(&mut self, most: usize, left: &mut [f32], right: &mut [f32]) -> usize {
        let most = most.min(self.max_frames);
        let mut machines = Machines { graph: &mut self.graph, waiting: &mut self.waiting, except: None };
        let segment = self.player.segment(most, &mut machines);
        let song = &segment.transport;
        self.midi.play(segment.frames, &mut Now {
            song,
            sample_rate: self.sample_rate,
            send: &mut |machine, event| machines.event(machine, event),
            say: &mut |said| self.inbox.say(said),
        });
        if let Some(number) = self.mark.take() {
            let beat = song.playing.then_some(song.position_beats);
            self.inbox.say(Said::Mark { number, frame: self.graph.now(), beat, tempo: song.tempo });
        }
        self.songs.note(self.graph.now(), &segment.transport);
        self.waiting.hand_over(&mut self.graph, segment.frames, &self.songs);
        self.alone.store(self.player.audition().is_some(), Relaxed);
        self.graph.process(segment.frames, &segment.transport, left, right);
        segment.frames
    }

    fn obey(&mut self) {
        // What the graph was sent before, such as the nodes these orders are about, is there first.
        let song = self.player.transport();
        self.graph.process(0, &song, &mut [], &mut []);
        while let Some(order) = self.inbox.next() {
            let mut machines = Machines { graph: &mut self.graph, waiting: &mut self.waiting, except: None };
            match order {
                Order::Plan(plan) => {
                    let old = self.player.swap_plan(plan);
                    self.inbox.give_back(Worn::Plan(old));
                }
                Order::Late(mut waiting) => {
                    waiting.take_over(&mut self.waiting, &mut self.graph);
                    std::mem::swap(&mut *waiting, &mut self.waiting);
                    self.inbox.give_back(Worn::Late(waiting));
                }
                Order::PlaySong { from } => self.player.play_song_from(from),
                Order::Arrive { mut arrival, seeking } => {
                    // A song that stands still, or waits behind a pattern, is only moved.
                    let plays = self.player.is_playing() && self.player.audition().is_none();
                    match seeking && !plays {
                        true => self.player.seek(arrival.beat()),
                        false if self.player.arrive(&mut arrival, &mut machines) => {}
                        false => self.player.play_song_from(arrival.beat()),
                    }
                    self.inbox.give_back(Worn::Arrival(arrival));
                }
                Order::PlayPattern { pattern, from_row, looped } => _ = self.player.play_pattern(pattern, from_row, looped),
                Order::Stop => self.player.stop(&mut machines),
                Order::Seek(beat) => self.player.seek(beat),
                Order::Set { target, value, itself } => {
                    machines.except = (!itself).then_some(target);
                    self.player.set_param(target, value, &mut machines);
                }
                Order::Send { machine, kind } => machines.event(machine, Event::new(0, kind)),
                Order::Note { machine, note, velocity, played } => {
                    let kind = match velocity {
                        Some(velocity) => EventKind::NoteOn { note, velocity },
                        None => EventKind::NoteOff { note, velocity: 0.0 },
                    };
                    machines.event(machine, Event { frame: 0, live: true, kind });
                    let song = self.player.transport();
                    if song.playing {
                        let velocity = velocity.map(|velocity| velocity as f32);
                        self.inbox.say(Said::Note { played, velocity, beat: song.position_beats });
                    }
                }
                Order::Fader { cable, gain } => machines.cable_gain(cable, 0, gain),
                Order::Routes(mut routes) => {
                    std::mem::swap(&mut routes, &mut self.midi.routes);
                    self.inbox.give_back(Worn::Routes(routes));
                }
                Order::Listen(mut receiver) => {
                    std::mem::swap(&mut *receiver, &mut self.midi.receiver);
                    self.inbox.give_back(Worn::Listen(receiver));
                }
                Order::Unplugged(source) => {
                    self.midi.unplugged(source, &mut Now {
                        song: &self.player.transport(),
                        sample_rate: self.sample_rate,
                        send: &mut |machine, event| machines.event(machine, event),
                        say: &mut |said| self.inbox.say(said),
                    });
                }
                Order::Mark(number) => self.mark = Some(number),
                Order::Audition(voice) => self.voices.begin(voice, &mut self.inbox),
                Order::Hush => {
                    self.midi.hush(&mut Now {
                        song: &self.player.transport(),
                        sample_rate: self.sample_rate,
                        send: &mut |machine, event| machines.event(machine, event),
                        say: &mut |said| self.inbox.say(said),
                    });
                    self.graph.reset();
                    self.voices.begin(None, &mut self.inbox);
                }
            }
        }
    }

    /// `heard` if the machines have been through a block since the orders were carried out.
    fn report(&mut self, heard: bool) {
        let dial = &self.inbox.dial;
        let song = self.player.transport();
        dial.playing.store(self.player.is_playing(), Relaxed);
        dial.beat.store(song.position_beats.to_bits(), Relaxed);
        dial.tempo.store(song.tempo.to_bits(), Relaxed);
        dial.frame.store(self.graph.now(), Relaxed);
        let audition = self.player.audition();
        dial.pattern.store(audition.map_or(NO_PATTERN, |(pattern, _)| pattern.0), Relaxed);
        dial.row.store(audition.map_or(0.0, |(_, row)| row).to_bits(), Relaxed);
        dial.lost.store(self.player.lost(), Relaxed);
        self.inbox.report_shown();
        if heard {
            self.inbox.report_done(self.graph.now(), self.waiting.longest());
        }
    }

    /// Takes it apart, on the main thread, and gives the devices to whoever knows their other halves.
    pub(crate) fn dismantle(self) -> Vec<(NodeId, Box<dyn NodeDevice>)> {
        self.graph.dismantle()
    }
}
