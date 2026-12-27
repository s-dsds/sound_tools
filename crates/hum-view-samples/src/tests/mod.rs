//! The view as a user has it: keys and the mouse in, the song, the requests and the screen out.

mod editing;
mod effects;
mod hearing;
mod looks;
mod loops;
mod mouse;
mod moving;
mod pool;
mod slicing;

use crate::commands::Cmd;
use crate::SamplesView;
use hum_song::{Builder, Sample, SampleId};
use hum_ui::{Action, Deed, Harness};
use sample_kit::SampleData;
use std::ops::Range;
use std::sync::Arc;

pub const RATE: f64 = 1000.0;

pub type H = Harness<SamplesView>;

/// A song at 120 with these sounds in its pool, at 1000 samples a second: a beat is 500 frames.
pub fn harness(sounds: &[Vec<Vec<f32>>]) -> H {
    let mut b = Builder::new("Test", 120.0);
    let names = ["Break", "Kick", "Stab", "Pad"];
    let ids: Vec<SampleId> = sounds.iter().zip(names).map(|(c, name)| b.sample(name, &format!("{name}.wav"), c[0].len() as u64)).collect();
    let mut song = b.build();
    for (id, channels) in ids.iter().zip(sounds) {
        let sample = song.sample_mut(*id).unwrap();
        (sample.rate, sample.channels) = (RATE as u32, channels.len() as u8);
    }
    let mut h = Harness::new(SamplesView::new()).with_song(song);
    for (id, channels) in ids.iter().zip(sounds) {
        h.fake().sounds.insert(*id, Arc::new(SampleData::new(channels.clone(), RATE)));
    }
    h.draw();
    h
}

/// Crosses zero every 50 frames, going up at 0, 100, 200 and so on.
pub fn wave(frames: usize) -> Vec<f32> {
    (0..frames).map(|i| 0.5 * ((i as f64 + 0.5) / 100.0 * std::f64::consts::TAU).sin() as f32).collect()
}

/// Every frame tells its number.
pub fn ramp(frames: usize) -> Vec<f32> {
    (0..frames).map(|i| i as f32 / 10_000.0).collect()
}

pub fn one(frames: usize) -> H {
    harness(&[vec![ramp(frames)]])
}

/// Types a shortcut as a US keyboard sends it.
pub fn keys(h: &mut H, shortcuts: &str) {
    for shortcut in shortcuts.split(' ') {
        let event = shortcut.parse::<hum_screen::input::Shortcut>().unwrap().event();
        h.key(event.clone());
        h.key(hum_screen::input::KeyEvent { down: false, ..event });
    }
}

pub fn run(h: &mut H, cmd: Cmd) {
    h.with(|view, ctx| {
        view.settle(ctx);
        view.run(ctx, cmd);
    });
}

/// Answers the prompt that is open.
pub fn answer(h: &mut H, text: &str) {
    h.type_text(text);
    keys(h, "Enter");
}

pub fn select(h: &mut H, range: Range<usize>) {
    let frames = h.view.frames;
    h.view.place.select(range, frames);
}

pub fn selection(h: &H) -> Option<Range<usize>> {
    h.view.place.selection()
}

pub fn first(h: &H) -> &Sample {
    &h.song().samples[0]
}

/// The sound that was sent out last: its channels, its record and the name of the step.
pub struct Stored {
    pub channels: Vec<Vec<f32>>,
    pub sound: Arc<SampleData>,
    pub sample: Sample,
    pub replace: Option<SampleId>,
    pub label: String,
}

pub fn stored(h: &mut H) -> Option<Stored> {
    let deeds = h.take_actions().into_iter().filter_map(|action| match action {
        Action::Do(Deed::StoreSound { sound, sample, replace, label }) => {
            Some(Stored { channels: sound.channels().to_vec(), sound, sample, replace, label })
        }
        _ => None,
    });
    deeds.last()
}

/// Does what the program does with a stored sound: it is what the sample sounds like from now on.
pub fn carry_out(h: &mut H) -> Stored {
    let stored = stored(h).expect("a sound was sent out");
    let id = stored.replace.expect("in place of a sample");
    h.fake().sounds.insert(id, stored.sound.clone());
    let sample = stored.sample.clone();
    h.ws.edit(&stored.label, |song| Ok(*song.sample_mut(id).unwrap() = Sample { id, ..sample })).unwrap();
    h.draw();
    stored
}

#[test]
fn every_command_can_be_run_at_any_time_and_none_breaks() {
    for sounds in [vec![], vec![vec![wave(4000), wave(4000)]], vec![vec![vec![0.0; 1]]]] {
        for row in crate::commands::TABLE {
            let mut h = harness(&sounds);
            if h.view.frames > 100 {
                select(&mut h, 100..300);
            }
            run(&mut h, row.cmd);
            h.draw();
            if matches!(h.view.over, crate::Over::Ask { .. }) {
                keys(&mut h, "Enter");
            }
            h.draw();
        }
    }
}

#[test]
fn every_command_does_or_says_something_when_there_is_a_sound() {
    // These change what is on screen and nothing else.
    for row in crate::commands::TABLE {
        let mut h = harness(&[vec![wave(100)], vec![wave(4000), wave(4000)], vec![wave(100)]]);
        h.session.sample = Some(h.song().samples[1].id);
        h.ws.edit("Marks", |song| {
            let id = song.samples[1].id;
            let sample = song.sample_mut(id).unwrap();
            sample.slices = vec![1010, 2000];
            sample.looping = Some(hum_song::Loop { start: 500, end: 2500, mode: Default::default() });
            Ok(())
        })
        .unwrap();
        h.draw();
        select(&mut h, 710..893);
        h.view.clip = Some(Arc::new(sample_ops::Sound::new(vec![wave(50)], RATE)));
        h.view.last = Some(crate::Last::Process(crate::process::Process::Reverse));
        // Somewhere in the middle, so that there is room to go on both sides.
        h.view.place.scale = h.view.place.scale.zoomed(0.5, 900, 4000);
        h.view.taller(2.0);
        h.view.place.note(5..10);
        h.draw();
        h.take_actions();
        let calls = h.fake().calls.len();
        let (song, picture, session) = (h.ws.song().clone(), h.draw().pixels().to_vec(), h.session.clone());
        run(&mut h, row.cmd);
        let quiet = Arc::ptr_eq(&song, h.ws.song()) && h.actions.is_empty() && h.session == session && h.fake().calls.len() == calls;
        assert!(!quiet || h.draw().pixels() != picture, "{} ({}) did nothing", row.label, row.key);
    }
}
