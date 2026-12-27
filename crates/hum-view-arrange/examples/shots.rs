//! Renders the arrangement in several states into PNG files, to look at: `cargo run --example shots -- FOLDER`.

use hum_screen::input::{Key, Mods, MouseEvent};
use hum_song::*;
use hum_ui::Harness;
use hum_view_arrange::ArrangeView;
use sample_kit::sample::SampleData;
use std::path::PathBuf;
use std::sync::Arc;

type Bench = Harness<ArrangeView>;

const RATE: u32 = 8000;

fn pattern(id: u32, name: &str, rows: u32, keys: &[(usize, u8)]) -> Arc<Pattern> {
    let mut cells = vec![NoteCell::default(); rows as usize];
    for (row, key) in keys.iter().filter(|(row, _)| *row < rows as usize) {
        cells[*row].note = Note::Key(*key);
    }
    let columns = vec![Column::Notes(NoteColumn { cells, shown: Shown::default() })];
    let track = Track { name: name.into(), instrument: 1, muted: false, collapsed: false, columns };
    Arc::new(Pattern { id: PatternId(id), name: name.into(), rows, lpb: 0, tracks: vec![track], curves: Vec::new() })
}

fn every(rows: u32, step: usize, key: impl Fn(usize) -> u8) -> Vec<(usize, u8)> {
    (0..rows as usize).step_by(step).enumerate().map(|(i, row)| (row, key(i))).collect()
}

/// Words with pauses between them, or hits that die away.
fn sound(seconds: f64, sung: bool) -> SampleData {
    let wave = (0..(seconds * f64::from(RATE)) as usize).map(|i| {
        let t = i as f32 / RATE as f32;
        let noise = ((i * 7919 % 1013) as f32 / 506.0) - 1.0;
        if sung {
            let word = (t * 1.7).sin().max(0.0).powf(0.6) * (0.55 + 0.45 * (t * 0.61).sin());
            let breath = (t * 9.0).sin() * 0.2 + 0.8;
            word * breath * ((t * 1400.0).sin() * 0.6 + noise * 0.35)
        } else {
            let hit = [0.0, 0.5, 0.75, 1.25, 1.5].map(|at| if t % 2.0 >= at { (-(t % 2.0 - at) * 9.0).exp() } else { 0.0 });
            hit.iter().sum::<f32>().min(1.0) * noise * 0.9
        }
    });
    SampleData::new(vec![wave.collect()], f64::from(RATE))
}

fn song() -> Song {
    let mut song = Song::new();
    song.title = "warehouse 91".into();
    song.next_id = 5000;
    let master = song.master_id();
    if let Some(tempo) = song.machine_mut(master).and_then(|m| m.params.iter_mut().find(|p| p.id == MASTER_TEMPO)) {
        tempo.value = 140.0;
    }
    let mut growl = song.master().clone();
    let cutoff = Param {
        id: 7, name: "Cutoff".into(), module: "Filter".into(), min: 0.0, max: 1.0, default: 0.5, value: 0.25,
        stepped: false, hidden: false, automatable: true,
    };
    let drive = Param { id: 8, name: "Drive".into(), module: "Output".into(), ..cutoff.clone() };
    (growl.id, growl.name, growl.kind, growl.params) = (MachineId(40), "Growl".into(), MachineKind::Macro, vec![cutoff, drive]);
    song.machines.push(Arc::new(growl));
    let kind = CableKind::Audio { from_port: 0, to_port: 0, gain: 1.0, pan: 0.0 };
    song.cables.push(Cable { id: CableId(60), from: MachineId(40), to: master, muted: false, kind });
    song.instruments.push(Instrument {
        number: 1, name: "Growl".into(), machine: MachineId(40), transpose: 0, offset_param: None, z_param: None,
    });
    song.patterns = vec![
        pattern(1, "Break", 64, &every(64, 2, |i| [36, 42, 38, 42, 36, 36, 38, 44][i % 8])),
        pattern(2, "Break fill", 32, &every(32, 1, |i| [38, 40, 43, 45, 38, 36][i % 6])),
        pattern(3, "Half time", 64, &every(64, 8, |i| [36, 38][i % 2])),
        pattern(4, "Reese", 64, &[(0, 29), (12, 32), (16, 27), (32, 29), (44, 34), (48, 24)]),
        pattern(5, "Reese up", 32, &[(0, 29), (6, 32), (12, 36), (24, 39)]),
        pattern(6, "Stabs", 32, &[(3, 60), (6, 60), (11, 63), (19, 60), (22, 58), (27, 63)]),
        pattern(7, "Pads", 128, &[(0, 53), (32, 56), (64, 51), (96, 48)]),
        pattern(8, "Outro", 64, &every(64, 16, |i| 40 + i as u8)),
    ];
    let samples = [(50, "vocal take 3", 41.0), (51, "break loop", 8.0), (52, "siren", 6.5)];
    for (id, name, seconds) in samples {
        song.samples.push(Arc::new(Sample {
            id: SampleId(id), name: name.into(), file: format!("{name}.wav"), frames: (seconds * f64::from(RATE)) as u64, rate: RATE,
            channels: 1, root: 60, cents: 0.0, looping: None, slices: Vec::new(),
        }));
    }
    let mut next = 200;
    let mut lane = |song: &mut Song, name: &str, clips: &[(u32, f64, f64)]| {
        let id = song.add_lane(name);
        for (pattern, bar, bars) in clips {
            next += 1;
            let content = ClipContent::Pattern { pattern: PatternId(*pattern), first_row: 0 };
            let clip = Clip { id: ClipId(next), start: bar * 4.0, length: bars * 4.0, muted: false, content };
            song.lane_mut(id).expect("just made").clips.push(clip);
        }
        id
    };
    lane(&mut song, "Breaks", &[(3, 4.0, 4.0), (1, 8.0, 6.0), (2, 14.0, 2.0), (1, 16.0, 7.0), (2, 23.0, 1.0), (3, 28.0, 4.0)]);
    let bass = lane(&mut song, "Bass", &[(4, 8.0, 4.0), (5, 12.0, 2.0), (4, 16.0, 4.0), (5, 20.0, 4.0)]);
    lane(&mut song, "Stabs", &[(6, 12.0, 4.0), (6, 20.0, 4.0)]);
    lane(&mut song, "Pads", &[(7, 0.0, 8.0), (7, 16.0, 8.0), (8, 28.0, 4.0)]);
    let voice = lane(&mut song, "Vocals", &[]);
    let loops = lane(&mut song, "Loops", &[]);
    for (lane, sample, bar) in [(voice, 50, 4.0), (loops, 51, 0.0), (loops, 51, 24.0), (loops, 52, 14.0)] {
        song.add_audio_clip(lane, SampleId(sample), bar * 4.0).expect("the sample is there");
    }
    let take = song.lane(voice).expect("there").clips[0].id;
    if let Some(ClipContent::Audio(audio)) = song.clip_mut(take).map(|clip| &mut clip.content) {
        (audio.fade_in, audio.fade_out) = (1.5, 4.0);
    }
    let late = song.lane(loops).expect("there").clips[1].id;
    song.clip_mut(late).expect("there").muted = true;
    let sweep = song.add_envelope(bass, EnvTarget::Param(ParamTarget { machine: MachineId(40), param: 7 })).expect("there is such a knob");
    let points = [(32.0, 0.2, Shape::Smooth), (56.0, 0.85, Shape::Hold), (64.0, 0.4, Shape::Line), (80.0, 0.95, Shape::Line), (96.0, 0.1, Shape::Line)];
    song.lane_mut(bass).expect("there").envelopes.iter_mut().filter(|envelope| envelope.id == sweep).for_each(|envelope| {
        envelope.points = points.iter().map(|(at, value, shape)| Point { at: *at, value: *value, shape: *shape }).collect();
    });
    for (bar, name) in [(0.0, "Intro"), (8.0, "Drop"), (16.0, "Second"), (24.0, "Break"), (28.0, "Out")] {
        song.add_marker(bar * 4.0, name).expect("a good place");
    }
    (song.loop_on, song.loop_start, song.loop_end) = (true, 32.0, 64.0);
    song
}

fn bench(width: i32, height: i32, across: bool) -> Bench {
    let mut bench = Harness::sized(ArrangeView::new(), width, height).with_song(song());
    for (id, seconds, sung) in [(50, 41.0, true), (51, 8.0, false), (52, 6.5, true)] {
        bench.fake().sounds.insert(SampleId(id), Arc::new(sound(seconds, sung)));
    }
    bench.session.horizontal = across;
    bench.draw();
    bench
}

fn at(bench: &mut Bench, lane: usize, beat: f64) {
    (bench.session.lane, bench.session.beat) = (Some(bench.song().lanes[lane].id), beat);
}

fn main() {
    let folder = PathBuf::from(std::env::args().nth(1).expect("the folder for the pictures"));
    let save = |bench: &mut Bench, name: &str| bench.save_png(folder.join(format!("{name}.png"))).expect("a folder to write in");
    let play = |bench: &mut Bench, beat: f64| (bench.fake().status.playing, bench.fake().status.beat) = (true, beat);
    let two = [("down", false), ("across", true)];

    for (name, across) in two {
        let mut b = bench(1600, 1000, across);
        at(&mut b, 0, 32.0);
        play(&mut b, 50.0);
        save(&mut b, &format!("{name}-playing"));

        let mut b = bench(1280, 720, across);
        at(&mut b, 4, 16.0);
        save(&mut b, &format!("{name}-small"));

        let mut b = bench(1600, 1000, across);
        at(&mut b, 1, 64.0);
        b.press(Key::Char('w'));
        save(&mut b, &format!("{name}-envelope"));

        let mut b = bench(1600, 1000, across);
        at(&mut b, 0, 32.0);
        let (later, after) = if across { (Key::Right, Key::Down) } else { (Key::Down, Key::Right) };
        for key in [later, later, later, later, later, after, after] {
            b.press_with(Mods::SHIFT, key);
        }
        save(&mut b, &format!("{name}-block"));
        b.press(Key::Esc);
        save(&mut b, &format!("{name}-menu"));

        let mut b = bench(1600, 1000, across);
        b.press(Key::Char('z'));
        save(&mut b, &format!("{name}-whole"));
        let mut b = bench(1600, 1000, across);
        at(&mut b, 4, 24.0);
        for _ in 0..if across { 4 } else { 1 } {
            b.press_with(Mods::CTRL, Key::Char('+'));
        }
        save(&mut b, &format!("{name}-close"));
        b.press(Key::Char('q'));
        save(&mut b, &format!("{name}-details"));
        b.press(Key::Esc);
        b.press(Key::Char('v'));
        save(&mut b, &format!("{name}-choose"));

        let mut b = Harness::sized(ArrangeView::new(), 1600, 1000);
        b.session.horizontal = across;
        save(&mut b, &format!("{name}-empty"));
    }

    // A clip on its way to another lane.
    let mut b = bench(1600, 1000, true);
    let (x, y) = b.screen.find_px("01 Break fill").expect("it is seen");
    b.mouse(MouseEvent::down(x + 30, y + 30));
    b.mouse(MouseEvent::moved(x + 200, y + 150));
    save(&mut b, "across-dragging");
}
