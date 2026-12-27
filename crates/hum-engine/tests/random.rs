//! Songs that are edited at random: whatever led to a song, the engine that followed it there plays what a render with
//! new plugins plays.

mod common;

use common::*;
use hum_engine::Engine;
use hum_link::{Link, Play, Render};
use hum_song::*;
use std::sync::Arc;

/// A generator that gives the same numbers every time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % sides
    }

    fn pick<T: Clone>(&mut self, from: &[T]) -> Option<T> {
        (!from.is_empty()).then(|| from[self.roll(from.len())].clone())
    }

    fn unit(&mut self) -> f64 {
        self.roll(1001) as f64 / 1000.0
    }
}

/// One edit, of those that a user might do. Edits that the song refuses are none.
fn edit(song: &mut Song, dice: &mut Dice, template: &(Ports, Vec<Param>)) -> Option<()> {
    let machines: Vec<MachineId> = song.machines.iter().map(|machine| machine.id).collect();
    let plugins: Vec<MachineId> =
        song.machines.iter().filter(|machine| matches!(machine.kind, MachineKind::Plugin(_))).map(|machine| machine.id).collect();
    let cables: Vec<CableId> = song.cables.iter().map(|cable| cable.id).collect();
    match dice.roll(15) {
        0 => {
            let plugin = PluginRef { format: "clap".into(), id: FIXTURE.into(), name: "Fixture".into(), path: String::new() };
            let machine = song.add_plugin("More", plugin, template.0.clone(), template.1.clone(), (0, 0)).ok()?;
            song.connect_audio((machine, HELD), song.master_id()).ok()?;
            _ = song.add_instrument(machine, None, "");
        }
        1 if plugins.len() > 1 => song.remove_machine(dice.pick(&plugins)?).ok()?,
        2 | 3 => {
            let (from, to) = (dice.pick(&plugins)?, dice.pick(&machines)?);
            song.connect_audio((from, dice.roll(3) as u16), to).ok()?;
        }
        4 => _ = song.disconnect(dice.pick(&cables)?).ok()?,
        5 => song.set_cable_gain(dice.pick(&cables)?, dice.unit() as f32).ok()?,
        6 => song.set_cable_pan(dice.pick(&cables)?, 2.0 * dice.unit() as f32 - 1.0).ok()?,
        7 => song.mute_cable(dice.pick(&cables)?, dice.roll(3) == 0).ok()?,
        8 | 9 => {
            let param = [GAIN, VOICE][dice.roll(2)];
            song.set_param(ParamTarget { machine: dice.pick(&plugins)?, param }, 2.0 * dice.unit()).ok()?;
        }
        10 => song.machine_mut(dice.pick(&plugins)?)?.muted = dice.roll(3) == 0,
        11 => song.machine_mut(dice.pick(&plugins)?)?.bypassed = dice.roll(3) == 0,
        12 => {
            // As by undo or an assistant: a state with values that fit it.
            let (gain, voice) = (dice.unit(), dice.roll(4) as f64);
            let machine = song.machine_mut(dice.pick(&plugins)?)?;
            machine.state = Some(Blob::from_bytes(format!("fixture {gain} {voice}").into_bytes()));
            for param in &mut machine.params {
                param.value = if param.id == GAIN { gain } else if param.id == VOICE { voice } else { param.value };
            }
        }
        13 => {
            let pattern = song.patterns[0].id;
            let (row, key) = (dice.roll(8), 40 + dice.roll(40) as u8);
            let numbers: Vec<u8> = song.instruments.iter().map(|instrument| instrument.number).collect();
            let number = dice.pick(&numbers)?;
            song.edit_pattern(pattern, |pattern| {
                let track = &mut pattern.tracks[0];
                track.instrument = number;
                let Column::Notes(notes) = &mut track.columns[0] else { return Ok(()) };
                notes.cells[row].note = if key < 50 { Note::Off } else { Note::Key(key) };
                Ok(())
            })
            .ok()?;
        }
        14 => {
            let (lane, cable) = (song.lanes[0].id, dice.pick(&cables)?);
            let envelope = song.add_envelope(lane, EnvTarget::CableGain(cable)).ok()?;
            for at in 0..3 {
                let point = Point { at: f64::from(at), value: dice.unit() as f32, shape: Shape::Line };
                song.add_envelope_point(envelope, point).ok()?;
            }
        }
        _ => return None,
    }
    Some(())
}

#[test]
fn a_song_sounds_as_it_would_from_scratch_however_it_was_edited() {
    let mut engine = engine();
    let template = engine.template("clap", FIXTURE).unwrap();
    let template = (template.ports, template.params);
    for seed in 0..6 {
        let mut dice = Dice(seed);
        let mut b = Builder::new("Random", 180.0);
        let gate = add_gate(&mut engine, &mut b, "Gate");
        let number = b.instrument(gate);
        let pattern = b.pattern("A", 8, &[TrackSpec::notes("Notes", number, 1)], "00: C-4 .. 7F \n 03: === \n 05: E-4");
        b.play(pattern, 0.0);
        let mut song = b.build();
        for step in 0..60 {
            for _ in 0..1 + dice.roll(3) {
                _ = edit(&mut song, &mut dice, &template);
            }
            let now = Arc::new(song.clone());
            engine.set_song(&now);
            if step % 3 == 0 {
                compare(&mut engine, &now, &format!("seed {seed}, step {step}"));
            }
            if dice.roll(5) == 0 {
                engine.capture(&mut song);
            }
        }
        assert_eq!(news(&mut engine), []);
    }
}

fn compare(engine: &mut Engine, song: &Arc<Song>, place: &str) {
    let rendered = hear(engine, &Render { to: 2.0, ..everything(song) });
    let frames = rendered[0].len();
    let (mut left, mut right) = (vec![0.0; frames], vec![0.0; frames]);
    // Fades of what was edited are over by then.
    engine.pull(&mut left[..2_000], &mut right[..2_000]);
    engine.play(Play::Song { from: 0.0 });
    engine.pull(&mut left, &mut right);
    engine.stop();
    for (live, rendered) in [&left, &right].into_iter().zip(&rendered) {
        // A fader that stood elsewhere needs a moment to get to where its envelope begins.
        if let Some(at) = (64..frames).find(|at| (live[*at] - rendered[*at]).abs() > 1e-6) {
            panic!("{place}, frame {at}: {} live and {} rendered\n{song:#?}", live[at], rendered[at]);
        }
    }
}
