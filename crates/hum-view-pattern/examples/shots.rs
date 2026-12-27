//! Pictures of the pattern editor in its main states, to be looked at: `cargo run --example shots -- FOLDER`.

use hum_screen::input::{Key, Mods, MouseEvent, MouseKind, Physical};
use hum_screen::Theme;
use hum_song::{Builder, Column, PatternId, Shown, Song, TrackSpec};
use hum_ui::Harness;
use hum_view_pattern::PatternView;
use std::fmt::Write;
use std::path::Path;

type Stage = Harness<PatternView>;

/// Two bars of drums, bass, chords and a track of values, and a second pattern on another lane.
fn song() -> (Song, PatternId, PatternId) {
    let mut b = Builder::new("Shots", 168.0);
    let kick = b.synth("Kick", &["Punch", "Decay"]);
    let amen = b.synth("Breaks", &["Start", "Crush"]);
    let growl = b.synth("Growl", &["Cutoff", "Fold", "Resonance"]);
    let pad = b.synth("Pads", &["Attack", "Space"]);
    let stab = b.synth("Stab", &["Cutoff"]);
    let echo = b.effect("Dub echo", &["Send", "Feedback", "Time"]);
    b.through(stab, echo);
    let [kick_i, amen_i, growl_i, pad_i, stab_i] = [kick, amen, growl, pad, stab].map(|machine| b.instrument(machine));
    let tracks = [
        TrackSpec::notes("Kick", kick_i, 1),
        TrackSpec::notes("Breaks", amen_i, 1),
        TrackSpec::notes("Growl", growl_i, 1).value(growl, 0).value(growl, 1),
        TrackSpec::notes("Pads", pad_i, 3),
        TrackSpec::notes("Stab", stab_i, 1).value(echo, 0),
        TrackSpec::values("Control").value(echo, 1).fine_value(b.song.master_id(), hum_song::MASTER_TEMPO),
    ];
    let mut text = String::new();
    for bar in 0..4 {
        let row = |line: u32| bar * 16 + line;
        let fill = if bar == 3 { "C-5 02 7F .. .. Q83" } else { "E-5 02 60" };
        let bass = if bar % 2 == 0 { ("F-2", "G#2", "C-3") } else { ("D#2", "F-2", "A#2") };
        let chord = if bar % 2 == 0 { "F-4 04 50  G#4 04 48  C-5 04 48" } else { "D#4 04 50  G-4 04 48  A#4 04 48" };
        let lines = [
            (0, format!("C-4 01 7F | C-5 02 7F | {} 03 7F  20~  10 | {chord} | ... | 40  8000", bass.0)),
            (2, "... | D-5 02 50 | ... | ... | C-5 05 60  7F | ...".into()),
            (4, format!("... | E-5 02 7F .. .. O40 | {} 03 60 | ...", bass.0)),
            (6, format!("C-4 01 60 | C-5 02 48 | {} 03 70 .. .. G18  A0~ | ...  ...  ... | ... | 58", bass.1)),
            (7, "... | D-5 02 30 | ===".into()),
            (8, format!("... | F-5 02 7F | {} 03 7F  C0~  40 | ... | D#5 05 58  60 | 70", bass.0)),
            (10, format!("C-4 01 7F | E-5 02 60 .. 80 S42 | {} 03 58 | ===  ===  === | ===  00", bass.2)),
            (12, format!("... | C-5 02 7F | {} 03 70 .. .. H46  30  7F | ... | G-5 05 60  7F | A0  8400", bass.1)),
            (13, "... | D-5 02 3C | ^^^".into()),
            (14, format!("C-4 01 50 | {fill} | {} 03 60 | ... | ===  00 | 40", bass.0)),
        ];
        for (line, cells) in lines {
            writeln!(text, "{:02X}: {cells}", row(line)).unwrap();
        }
    }
    let id = b.pattern("Amen chop", 64, &tracks, &text);
    let bass = [TrackSpec::notes("Reese", growl_i, 1).value(growl, 0)];
    let beside = b.pattern("Reese low", 32, &bass, "00: F-1 03 7F  20~\n08: F-1 03 70\n10: D#1 03 7F  80~\n18: C-1 03 7F  20\n1E: ===");
    b.pattern("Intro", 128, &[TrackSpec::notes("Pads", pad_i, 2)], "");
    let (one, two) = (b.lane("Drums"), b.lane("Bass"));
    b.clip(one, id, 0.0);
    b.clip(two, beside, 0.0);
    b.clip(two, beside, 8.0);
    let mut song = b.build();
    song.edit_pattern(id, |pattern| {
        for (track, column, shown) in [
            (1, 0, Shown { delay: true, ..Shown::default() }),
            (3, 0, Shown { effects: 0, ..Shown::default() }),
            (3, 1, Shown { instrument: false, effects: 0, ..Shown::default() }),
            (3, 2, Shown { instrument: false, effects: 0, ..Shown::default() }),
        ] {
            if let Column::Notes(notes) = &mut pattern.tracks[track].columns[column] {
                notes.shown = shown;
            }
        }
        Ok(())
    })
    .unwrap();
    (song, id, beside)
}

fn stage(width: i32, height: i32) -> Stage {
    let (song, ..) = song();
    let mut h = Harness::sized(PatternView::new(), width, height).with_song(song);
    h.session.octave = 4;
    levels(&mut h);
    h
}

fn levels(h: &mut Stage) {
    let machines: Vec<_> = h.song().machines.iter().map(|machine| machine.id).collect();
    for (i, machine) in machines.into_iter().enumerate() {
        let level = [0.5, 0.7, 0.35, 0.5, 0.12, 0.2, 0.05][i % 7];
        h.fake().levels.insert(hum_link::Point::Machine { machine, port: 0 }, (level, level));
    }
}

fn times(h: &mut Stage, count: usize, mods: Mods, key: Key) {
    (0..count).for_each(|_| _ = h.press_with(mods, key));
}

fn main() -> std::io::Result<()> {
    let folder = std::env::args().nth(1).unwrap_or_else(|| "shots".to_owned());
    let folder = Path::new(&folder);
    let save = |h: &mut Stage, name: &str| h.save_png(folder.join(format!("{name}.png")));
    let both = Mods::CTRL | Mods::SHIFT;

    let mut h = stage(1600, 1000);
    times(&mut h, 4, Mods::NONE, Key::Down);
    times(&mut h, 1, Mods::NONE, Key::Tab);
    save(&mut h, "01-typing")?;

    // A block over two tracks.
    times(&mut h, 8, Mods::SHIFT, Key::Down);
    times(&mut h, 1, Mods::SHIFT, Key::Right);
    save(&mut h, "02-block")?;

    h.press(Key::Esc);
    times(&mut h, 3, Mods::NONE, Key::Down);
    h.press(Key::Right);
    save(&mut h, "03-menu")?;
    h.press(Key::Esc);
    h.press(Key::Esc);

    // Playing, with two graphs, a muted track and a folded one.
    let mut h = stage(1600, 1000);
    times(&mut h, 2, Mods::NONE, Key::Tab);
    times(&mut h, 2, Mods::NONE, Key::End);
    h.tap_with(both, Physical::KeyG);
    times(&mut h, 2, Mods::NONE, Key::Left);
    h.tap_with(both, Physical::KeyG);
    save(&mut h, "04-graphs")?;
    let mut h = stage(1600, 1000);
    times(&mut h, 3, Mods::NONE, Key::Tab);
    h.tap_with(Mods::ALT, Physical::KeyT);
    h.press(Key::Tab);
    h.tap_with(Mods::CTRL, Physical::KeyM);
    h.fake().status.playing = true;
    h.fake().status.beat = 7.1;
    h.session.record = true;
    h.now = 60.0;
    save(&mut h, "05-playing")?;

    // Beside another pattern.
    let mut h = stage(1600, 1000);
    h.tap_with(both, Physical::KeyB);
    save(&mut h, "06-choose-beside")?;
    h.press(Key::Enter);
    save(&mut h, "07-beside")?;

    let mut h = stage(1600, 1000);
    h.tap_with(both, Physical::KeyP);
    save(&mut h, "08-choose-machine")?;
    h.type_text("echo");
    save(&mut h, "09-find")?;
    h.press(Key::Esc);
    h.press(Key::Esc);
    h.tap_with(Mods::ALT, Physical::KeyH);
    save(&mut h, "10-parts")?;
    h.press(Key::Esc);
    h.tap_with(Mods::CTRL, Physical::KeyL);
    save(&mut h, "11-rows")?;
    h.press(Key::Esc);
    h.tap_with(both, Physical::KeyL);
    save(&mut h, "12-small-rows")?;

    let mut h = stage(1280, 720);
    times(&mut h, 4, Mods::NONE, Key::Tab);
    times(&mut h, 20, Mods::NONE, Key::Down);
    save(&mut h, "13-1280x720")?;
    let (x, y) = h.middle_of(60, 20);
    h.mouse(MouseEvent { kind: MouseKind::Wheel { x: 0.0, y: -2.0 }, ..MouseEvent::moved(x, y) });
    save(&mut h, "14-wheel")?;

    let mut h = stage(1600, 1000);
    h.theme = Theme::SLATE;
    times(&mut h, 2, Mods::NONE, Key::Tab);
    save(&mut h, "15-slate")?;

    let mut h = Harness::new(PatternView::new());
    save(&mut h, "16-empty-song")
}
