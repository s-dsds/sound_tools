//! Plays a song into memory or a file, as fast as it goes.

use crate::background::Threads;
use crate::loudness::Meter;
use crate::orders::Order;
use crate::playback::Playback;
use crate::rack::{How, Rack, MAX_FRAMES};
use crate::wiring;
use crate::world::World;
use hum_graph::{Tap, TapPoint};
use hum_link::{Happened, Point, Render, Rendered, RunUp};
use hum_song::{CableKind, Clip, ClipContent, ClipId, Lane, LaneId, MachineId, Song};
use hum_tape::Reading;
use sample_kit::marks::Marks;
use sample_kit::sample::SampleData;
use sample_kit::wav::{self, WavFormat};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A peak from which on an output counts as one that sounds: -60 dB.
const SOUNDS: f32 = 1e-3;
const GIVEN_UP: &str = "the rendering was given up";
/// As long as the loader takes in a file; more would not fit in memory beside everything else.
const LONGEST: f64 = 4.0 * 3600.0;
/// The longest that a plugin may take to load what it plays.
const LOADING: Duration = Duration::from_secs(20);
/// Seconds that a render plays before a start in the middle of a song, so that rooms, echoes and compressors are where they
/// would be; more if a note is held there that began earlier, but not more than the second.
const RUN_UP: f64 = 8.0;
const LONGEST_RUN_UP: f64 = 30.0;
/// Between two calls of `progress`.
const REPORT_EVERY: Duration = Duration::from_millis(30);
/// Blocks between two rounds of what the main thread has to do.
const TEND_EVERY: usize = 8;

/// The sound so far.
struct Tape {
    left: Vec<f32>,
    right: Vec<f32>,
    /// Listens at a point other than the master, whose sound comes out of the playback itself.
    tap: Option<Tap>,
    buffer: Vec<[f32; 2]>,
}

/// Tells the caller how far it is, now and then, and hears whether to go on.
struct Progress<'a> {
    call: &'a mut dyn FnMut(f32) -> bool,
    last: Instant,
}

impl Progress<'_> {
    fn say(&mut self, share: f64) -> Result<(), String> {
        self.last = Instant::now();
        if (self.call)(share.clamp(0.0, 1.0) as f32) { Ok(()) } else { Err(GIVEN_UP.to_owned()) }
    }

    fn at(&mut self, share: f64) -> Result<(), String> {
        if self.last.elapsed() < REPORT_EVERY { Ok(()) } else { self.say(share) }
    }
}

pub(crate) fn render(what: &Render, world: &mut World, progress: &mut dyn FnMut(f32) -> bool) -> Result<Rendered, String> {
    let rate = f64::from(what.sample_rate);
    if !(8_000.0..=384_000.0).contains(&rate) {
        return Err(format!("{rate} Hz is no sample rate to render at"));
    }
    if !(what.from >= 0.0 && what.to > what.from && what.to.is_finite() && (0.0..=LONGEST).contains(&what.tail)) {
        return Err(format!("there is nothing between beat {} and beat {}", what.from, what.to));
    }
    let format = match what.bits {
        16 => WavFormat::Int16,
        24 => WavFormat::Int24,
        32 => WavFormat::Float32,
        bits => return Err(format!("a sound file has 16, 24 or 32 bits, not {bits}")),
    };
    check(&what.song, what.point)?;
    let mut progress = Progress { call: progress, last: Instant::now() };
    progress.say(0.0)?;
    let song = Arc::new(song_to_play(what)?);
    let how = How { sample_rate: rate, reading: Reading::Waiting };
    let (mut rack, mut playback) = Rack::new(how, Some(wiring::upstream(&song, what.point)));
    // The windows belong to the plugins that play live, and so do the news so far.
    let (windows, news) = (std::mem::take(&mut world.windows), std::mem::take(&mut world.news));
    let before = Threads::now();
    rack.follow(&song, world);
    if !before.since().wait(LOADING) {
        world.news.push(Happened::Message("a plugin was still busy loading when the rendering began".to_owned()));
    }
    let sound = play(what, &mut rack, &mut playback, world, &mut progress);
    let leads_nowhere = leads_nowhere(&what.song, &mut rack);
    rack.dismantle(playback, world);
    world.windows = windows;
    let heard = std::mem::replace(&mut world.news, news);
    // These name machines and samples of the song as the live engine does; the rest is about plugins that are gone.
    let concerns = |happened: &Happened| {
        matches!(happened, Happened::MachineFailed { .. } | Happened::SampleFailed { .. } | Happened::Message(_))
    };
    for happened in heard.into_iter().filter(concerns) {
        if !world.news.contains(&happened) {
            world.news.push(happened);
        }
    }
    let (began, left, right) = sound?;
    let peak = left.iter().chain(&right).fold(0.0f32, |peak, sample| peak.max(sample.abs()));
    let mut meter = Meter::new(rate);
    meter.feed(&left, &right);
    let (frames, channels) = (left.len() as u64, vec![left, right]);
    if let Some(file) = &what.file {
        let call = std::cell::RefCell::new(&mut progress);
        let go_on = |_: usize| call.borrow_mut().at(1.0).is_ok();
        wav::write(file, &channels, rate, format, &Marks::default(), &go_on).map_err(|error| match error.kind() {
            std::io::ErrorKind::Interrupted => GIVEN_UP.to_owned(),
            _ => format!("{}: {error}", file.display()),
        })?;
    }
    progress.say(1.0)?;
    let sound = what.keep.then(|| Arc::new(SampleData::new(channels, rate)));
    Ok(Rendered { began, leads_nowhere, sound, file: what.file.clone(), frames, sample_rate: what.sample_rate, peak, loudness: meter.integrated() })
}

/// The outputs that sounded since they were last asked, and have no cable though another one of their machine has.
fn leads_nowhere(song: &Song, rack: &mut Rack) -> Vec<(MachineId, u16, f32)> {
    let mut found = Vec::new();
    for (machine, port) in song.outputs_without_cable() {
        let peak = rack.remote().output_peak(wiring::node(machine), port).map_or(0.0, |[left, right]| left.max(right));
        if peak > SOUNDS {
            found.push((machine, port, peak));
        }
    }
    found
}

/// Whether the song has this point.
pub(crate) fn check(song: &Song, point: Point) -> Result<(), String> {
    match point {
        Point::Master => Ok(()),
        Point::Machine { machine, port } => match song.machine(machine) {
            Some(found) if port == 0 || usize::from(port) < found.ports.audio_out.len() => Ok(()),
            Some(found) => Err(format!("{} has no output {port}", found.name)),
            None => Err(format!("the song has no machine {}", machine.0)),
        },
        Point::Cable(cable) => match song.cable(cable) {
            Some(cable) if wiring::gain(cable).is_some() => Ok(()),
            _ => Err(format!("the song has no audio cable {}", cable.0)),
        },
    }
}

/// The song without its loop, which would keep it from getting to the end. For a pattern alone, a song that is nothing
/// but the pattern.
fn song_to_play(what: &Render) -> Result<Song, String> {
    let mut song = (*what.song).clone();
    song.loop_on = false;
    if let Point::Cable(cable) = what.point {
        // Whom a solo cuts off is to be settled before the cable leads elsewhere.
        song.solo_to_mutes();
        // The machine at its end need not be loaded for what comes through it.
        let master = song.master_id();
        if let Some(cable) = song.cables.iter_mut().find(|own| own.id == cable) {
            cable.to = master;
            if let CableKind::Audio { to_port, .. } = &mut cable.kind {
                *to_port = 0;
            }
        }
    }
    if let Some(pattern) = what.pattern {
        if song.pattern(pattern).is_none() {
            return Err(format!("the song has no pattern {}", pattern.0));
        }
        let content = ClipContent::Pattern { pattern, first_row: 0 };
        let clip = Clip { id: ClipId(song.fresh_id()), start: 0.0, length: what.to, muted: false, content };
        let id = LaneId(song.fresh_id());
        let (name, clips, envelopes) = (String::new(), vec![clip], Vec::new());
        song.lanes = vec![Arc::new(Lane { id, name, muted: false, solo: false, tape: None, clips, envelopes })];
    }
    Ok(song)
}

fn play(
    what: &Render, rack: &mut Rack, playback: &mut Playback, world: &mut World, progress: &mut Progress,
) -> Result<(f64, Vec<f32>, Vec<f32>), String> {
    // Plugins may want this and that before they are ready, such as a restart, which takes a few steps.
    for _ in 0..8 {
        playback.process(&mut [], &mut []);
        rack.tend(world);
    }
    let mut tape = Tape { left: Vec::new(), right: Vec::new(), tap: None, buffer: vec![[0.0; 2]; MAX_FRAMES] };
    let point = match what.point {
        Point::Master => None,
        Point::Machine { machine, port } => Some(TapPoint::Output { node: wiring::node(machine), port }),
        Point::Cable(cable) => Some(TapPoint::Cable(wiring::key(cable))),
    };
    if let Some(point) = point {
        tape.tap = Some(rack.remote().tap(point, 4 * MAX_FRAMES).ok_or("there are too many listeners")?);
    }
    // What is heard first is as late as the plugins on the way are. The file begins where the song does.
    let late = rack.latency(what.point) as usize;
    let began = match what.run_up {
        RunUp::Short if what.from > 0.0 => rack.arrival(what.from).run_up(RUN_UP, LONGEST_RUN_UP).min(what.from),
        RunUp::From(beat) if beat < what.from => beat.max(0.0),
        _ => what.from,
    };
    match what.run_up {
        RunUp::None => rack.play_song(began),
        _ => rack.play_song_as_from_its_start(began),
    };
    let most = (LONGEST * playback.sample_rate()) as usize;
    let share_of_song = {
        let song = (what.to - began) * 60.0 / rack.tempo().max(1.0);
        song / (song + what.tail)
    };
    // The way to the start is played like the rest and not kept. What the plugins on the way hold back of it is taken
    // off at the end, as it is where the song starts.
    for blocks in (1..).take_while(|_| began < what.from) {
        let made = tape.take(|left, right| playback.process_until(what.from, left, right));
        tape.forget();
        if made < MAX_FRAMES {
            break;
        }
        if blocks % TEND_EVERY == 0 {
            rack.tend(world);
        }
        progress.at(share_of_song * (playback.transport().position_beats - began) / (what.to - began))?;
    }
    // What sounded on the way does not count.
    leads_nowhere(&what.song, rack);
    for blocks in 1.. {
        let made = tape.take(|left, right| playback.process_until(what.to, left, right));
        if made < MAX_FRAMES {
            break;
        }
        if tape.left.len() > most {
            return Err("that is too long to render".to_owned());
        }
        if blocks % TEND_EVERY == 0 {
            rack.tend(world);
        }
        let beat = playback.transport().position_beats;
        progress.at(share_of_song * (beat - began) / (what.to - began))?;
    }
    rack.order(Order::Stop);
    let tail = (what.tail * playback.sample_rate()).round() as usize + late;
    let mut left_over = tail;
    while left_over > 0 {
        let now = left_over.min(TEND_EVERY * MAX_FRAMES);
        let mut to_do = now;
        while to_do > 0 {
            let frames = to_do.min(MAX_FRAMES);
            to_do -= tape.take(|left, right| {
                playback.process(&mut left[..frames], &mut right[..frames]);
                frames
            });
        }
        left_over -= now;
        rack.tend(world);
        progress.at(1.0 - (1.0 - share_of_song) * left_over as f64 / tail as f64)?;
    }
    rack.tend(world);
    for side in [&mut tape.left, &mut tape.right] {
        side.drain(..late.min(side.len()));
    }
    Ok((began, tape.left, tape.right))
}

impl Tape {
    fn forget(&mut self) {
        self.left.clear();
        self.right.clear();
    }

    /// Makes room for a block, has it filled and keeps as much as was made.
    fn take(&mut self, make: impl FnOnce(&mut [f32], &mut [f32]) -> usize) -> usize {
        let start = self.left.len();
        self.left.resize(start + MAX_FRAMES, 0.0);
        self.right.resize(start + MAX_FRAMES, 0.0);
        let made = make(&mut self.left[start..], &mut self.right[start..]);
        if let Some(tap) = &mut self.tap {
            let got = tap.read(&mut self.buffer[..made]);
            for (n, [left, right]) in self.buffer[..got].iter().enumerate() {
                (self.left[start + n], self.right[start + n]) = (*left, *right);
            }
        }
        self.left.truncate(start + made);
        self.right.truncate(start + made);
        made
    }
}
