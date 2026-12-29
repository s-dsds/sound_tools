//! pattern_edit's feel, spread and phrase: played notes, written into the pattern.

use super::Bench;
use hum_seq::{Event, EventKind, Expression, MachineId, Plan, Player, Sink};
use hum_song::{Column, Note, NoteCell, NoteColumn, Pattern, Song};
use serde_json::{json, Value};
use std::sync::Arc;

fn column(pattern: &Pattern, track: usize, column: usize) -> &NoteColumn {
    let Column::Notes(notes) = &pattern.tracks[track].columns[column] else { panic!("notes") };
    notes
}

/// Where the cells of a column begin, in 256ths of a row, with the cells.
fn begins(pattern: &Pattern, track: usize, at: usize) -> Vec<(i64, NoteCell)> {
    let cells = column(pattern, track, at).cells.iter().enumerate();
    cells.filter(|(_, cell)| !cell.is_empty()).map(|(row, cell)| (row as i64 * 256 + i64::from(cell.delay), *cell)).collect()
}

/// The cells as `row:note:volume+delay`, with the letters of their commands.
fn words(pattern: &Pattern, track: usize, at: usize) -> String {
    let word = |(at, cell): &(i64, NoteCell)| {
        let fx: String = cell.fx.iter().filter(|fx| fx.command != 0).map(|fx| format!("/{}{:02X}", char::from(fx.command), fx.value)).collect();
        format!("{:02X}+{:02X}:{}{fx}", at / 256, at % 256, cell.note)
    };
    begins(pattern, track, at).iter().map(word).collect::<Vec<_>>().join(" ")
}

/// A pattern of its own with this text at this tempo.
fn with(bpm: u32, rows: u32, text: &str) -> Bench {
    let mut bench = Bench::small();
    bench.call("song_set", json!({"bpm": bpm}));
    bench.call("pattern_write", json!({"pattern": "P", "rows": rows, "text": text}));
    bench
}

fn edit(bench: &mut Bench, arguments: Value) -> (String, Pattern) {
    let mut all = json!({"pattern": "P"});
    all.as_object_mut().unwrap().extend(arguments.as_object().unwrap().clone());
    let (answer, song) = bench.change("pattern_edit", all);
    (answer, Pattern::clone(song.patterns.last().unwrap()))
}

fn edited(bpm: u32, rows: u32, text: &str, arguments: Value) -> (String, Pattern) {
    edit(&mut with(bpm, rows, text), arguments)
}

/// Nothing but the push: no template, no chance, volumes as they are.
fn push(ms: f64) -> Value {
    json!({"op": "feel", "amount": "Straight", "push": ms, "loose": 0, "drift": 0, "accent": 0})
}

fn volumes(pattern: &Pattern, track: usize, at: usize) -> Vec<u8> {
    begins(pattern, track, at).iter().filter_map(|(_, cell)| cell.volume).collect()
}

#[test]
fn the_same_seed_gives_the_same_cells_and_another_seed_others() {
    let text = "hits Drums C-3 X.x.\nhits Drums:2 D-3 ..X.";
    let play = |seed: u32| edited(104, 64, text, json!({"op": "feel", "amount": "Pocket", "seed": seed})).1.tracks;
    assert_eq!(play(3), play(3));
    assert_ne!(play(3), play(4));
    let chords = "line Bass step=4 C-4+E-4+G-4 D-4+F-4+A-4";
    let spread = |seed: u32| edited(104, 32, chords, json!({"op": "spread", "amount": 12, "seed": seed})).1.tracks;
    assert_eq!(spread(1), spread(1));
    assert_ne!(spread(1), spread(2));
}

#[test]
fn an_early_note_goes_into_the_row_before() {
    // At 102 BPM a row is 147.06 ms, so 5 ms are 8.7 of its 256ths.
    let (answer, pattern) = edited(102, 16, "row: Drums\n04: C-3 .. 60", push(-5.0));
    assert_eq!(words(&pattern, 0, 0), "03+F7:C-3");
    assert_eq!(volumes(&pattern, 0, 0), [0x60], "accent 0 leaves the volumes");
    assert!(answer.contains("feel Straight") && answer.contains("1 note") && !answer.contains("could not"), "{answer}");
    let (_, pattern) = edited(102, 16, "row: Drums\n04: C-3 .. 60", push(5.0));
    assert_eq!(words(&pattern, 0, 0), "04+09:C-3");
}

#[test]
fn a_note_stays_where_there_is_no_room_before_it_and_the_answer_counts_it() {
    let (answer, pattern) = edited(102, 16, "row: Drums\n00: C-3\n01: C-3\n04: C-3\n05: ===\n06: C-3", push(-5.0));
    // Row 00 is the first; the cell of 01 cannot go into it; the end of 04 has made room for 06.
    assert_eq!(words(&pattern, 0, 0), "00+00:C-3 01+00:C-3 03+F7:C-3 04+F7:=== 05+F7:C-3");
    assert!(answer.contains("2 notes could not come early"), "{answer}");
    let mut arguments = push(-5.0);
    arguments["rows"] = json!("04-07");
    let (answer, pattern) = edited(102, 16, "row: Drums\n04: C-3\n06: C-3\n08: C-3", arguments);
    assert_eq!(words(&pattern, 0, 0), "04+00:C-3 05+F7:C-3 08+00:C-3", "nothing leaves the rows that were named");
    assert!(answer.contains("1 note could not come early"), "{answer}");
}

#[test]
fn a_delay_that_is_there_is_kept_under_the_feel() {
    let mut bench = with(102, 16, "hits Drums C-3 .X..");
    bench.call("pattern_edit", json!({"pattern": "P", "op": "swing", "amount": 58}));
    let (_, pattern) = edit(&mut bench, push(-5.0));
    // 58% is 41 of 256ths late; 9 less are 32.
    assert_eq!(words(&pattern, 0, 0), "01+20:C-3 05+20:C-3 09+20:C-3 0D+20:C-3");
}

#[test]
fn a_note_keeps_its_length() {
    let text = "line Bass step=2 gate=1 D-3 F-3 A-3 D-3";
    let before = edited(104, 256, text, json!({"op": "volume", "amount": "90%"})).1;
    for template in ["Straight", "Pocket", "Laid Back", "Evening", "Upstroke", "Shuffle Light"] {
        let after = edited(104, 256, text, json!({"op": "feel", "amount": template, "push": 12})).1;
        let lengths = |pattern: &Pattern| -> Vec<i64> {
            begins(pattern, 0, 0).chunks(2).map(|pair| {
                assert!(matches!((pair[0].1.note, pair[1].1.note), (Note::Key(_), Note::Off)));
                pair[1].0 - pair[0].0
            }).collect()
        };
        assert_ne!(begins(&before, 0, 0), begins(&after, 0, 0));
        assert_eq!(lengths(&before), lengths(&after), "{template}");
    }
}

#[test]
fn columns_with_the_same_seed_drift_together_and_each_is_loose_by_itself() {
    let text = "hits Drums C-3 X...\nhits Bass D-3 X...";
    let shifts = |arguments: Value| {
        let pattern = edited(104, 512, text, arguments).1;
        [0, 1].map(|track| begins(&pattern, track, 0).iter().map(|(at, _)| at % 1024).collect::<Vec<_>>())
    };
    let [drums, bass] = shifts(json!({"op": "feel", "amount": "Pocket", "push": 20, "loose": 0}));
    assert_eq!(drums, bass);
    assert!(drums.iter().any(|&at| at != drums[0]), "it does drift");
    let [drums, bass] = shifts(json!({"op": "feel", "amount": "Pocket", "push": 20}));
    assert_ne!(drums, bass);
}

#[test]
fn patterns_with_other_rows_in_a_beat_share_the_drift() {
    let beats = |lpb: u32| {
        let mut bench = Bench::small();
        bench.call("song_set", json!({"bpm": 60}));
        let text = format!("hits Drums C-3 step={lpb} X");
        bench.call("pattern_write", json!({"pattern": "P", "rows": 64 * lpb, "lpb": lpb, "text": text}));
        let pattern = edit(&mut bench, json!({"op": "feel", "amount": "Straight", "push": 40, "loose": 0, "drift": 5})).1;
        begins(&pattern, 0, 0).iter().map(|(at, _)| *at as f64 / 256.0 / f64::from(lpb) * 1000.0).collect::<Vec<_>>()
    };
    for (one, two) in beats(4).iter().zip(beats(8)) {
        assert!((one - two).abs() < 1.0, "{one} ms and {two} ms");
    }
}

#[test]
fn the_chances_have_the_measure_that_was_asked_for() {
    // 4096 notes for each seed; the drift is slow, so its mean is found over several seeds.
    let mut means = Vec::new();
    for seed in 1..=8 {
        let arguments = json!({"op": "feel", "amount": "Straight", "push": 4, "loose": 2.5, "drift": 3, "accent": 0, "seed": seed});
        let (answer, pattern) = edited(104, 16384, "hits Drums C-3 ..X.", arguments);
        assert!(!answer.contains("could not"), "{answer}");
        let row = 60_000.0 / 104.0 / 4.0;
        let ms: Vec<f64> = begins(&pattern, 0, 0).iter().map(|(at, _)| ((at - 512 + 128).rem_euclid(1024) - 128) as f64 / 256.0 * row).collect();
        assert_eq!(ms.len(), 4096);
        let mean = ms.iter().sum::<f64>() / 4096.0;
        let spread = (ms.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / 4096.0).sqrt();
        let wanted = (2.5f64.powi(2) + 3.0f64.powi(2)).sqrt();
        assert!((spread / wanted - 1.0).abs() < 0.1, "seed {seed}: {spread} ms, not {wanted}");
        means.push(mean);
    }
    let mean = means.iter().sum::<f64>() / means.len() as f64;
    println!("means {means:?}, of all {mean}");
    assert!((mean - 4.0).abs() < 0.3, "{mean}");
}

#[test]
fn editing_one_note_does_not_move_the_others() {
    let play = |text: &str| begins(&edited(104, 64, text, json!({"op": "feel", "amount": "Pocket", "push": 12})).1, 0, 0);
    let (one, two) = (play("row: Drums\n00: C-3\n06: C-3\n08: C-3\n0E: C-3"), play("row: Drums\n00: C-3\n08: C-3\n0E: C-3"));
    assert_eq!([one[0], one[2], one[3]], [two[0], two[1], two[2]]);
}

#[test]
fn a_template_says_when_and_how_hard_and_ghosts_stay_ghosts() {
    let still = json!({"op": "feel", "amount": "pocket", "loose": 0, "drift": 0, "accent": 100});
    let (_, pattern) = edited(104, 16, "hits Drums C-3 vol=70 XXXX", still.clone());
    let row = 60_000.0 / 104.0 / 4.0;
    let ms: Vec<f64> = begins(&pattern, 0, 0).iter().map(|(at, _)| (at % 256) as f64 / 256.0 * row).collect();
    let wanted = [0.0, 5.0, 2.0, 8.0, 7.0, 6.0, 2.0, 9.0, 1.0, 5.0, 2.0, 8.0, 8.0, 6.0, 3.0, 9.0];
    for (step, (ms, wanted)) in ms.iter().zip(wanted).enumerate() {
        assert!((ms - wanted).abs() < 0.3, "step {step}: {ms}, not {wanted}");
    }
    let force = volumes(&pattern, 0, 0);
    let mean = |step: usize| f64::from(force[step] as u32 + force[step + 8] as u32) / 2.0 / f64::from(0x70);
    assert!((mean(1) - 0.72).abs() < 0.1 && (mean(2) - 0.9).abs() < 0.12, "{force:02X?}");
    let (_, pattern) = edited(104, 16, "hits Drums C-3 vol=20 XXXX", still.clone());
    assert!(volumes(&pattern, 0, 0).iter().all(|volume| (0x1C..=0x24).contains(volume)), "{:02X?}", volumes(&pattern, 0, 0));
    // Three rows in a beat: the steps between two sixteenths are between their numbers.
    let mut bench = Bench::small();
    bench.call("song_set", json!({"bpm": 60}));
    bench.call("pattern_write", json!({"pattern": "P", "rows": 12, "lpb": 3, "text": "hits Drums C-3 .X."}));
    let (_, pattern) = edit(&mut bench, json!({"op": "feel", "amount": "Pocket", "loose": 0, "drift": 0, "accent": 0}));
    let ms = begins(&pattern, 0, 0).iter().map(|(at, _)| (at % 256) as f64 / 256.0 * 1000.0 / 3.0).collect::<Vec<_>>();
    assert!((ms[0] - 4.0).abs() < 0.7, "a third after 5 ms and before 2: {ms:?}");
}

#[test]
fn no_note_passes_another_and_none_is_lost() {
    for lpb in [2, 4, 8, 16, 32] {
        for ms in [-30, 40] {
            let mut bench = Bench::small();
            bench.call("song_set", json!({"bpm": 172}));
            bench.call("pattern_write", json!({"pattern": "P", "rows": 512, "lpb": lpb, "text": "line Bass C-3 D-3 === E-3 . F-3 . . G-3 . === . . ."}));
            let before = Pattern::clone(bench.ws.song().patterns.last().unwrap());
            let after = edit(&mut bench, json!({"op": "feel", "amount": "Laid Back", "push": ms, "loose": 12, "drift": 10})).1;
            let order = |pattern: &Pattern| begins(pattern, 0, 0).iter().map(|(_, cell)| cell.note).collect::<Vec<_>>();
            assert_eq!(order(&before), order(&after), "lpb {lpb}, {ms} ms");
        }
    }
}

/// What the player sends to machines, with the frames at which it does. A row is 5760 frames at 125 BPM.
struct Heard(i64, Vec<(i64, Event)>);

impl Sink for Heard {
    fn event(&mut self, _: MachineId, event: Event) {
        self.1.push((self.0 + i64::from(event.frame), event));
    }
}

fn heard(song: &Song) -> Vec<(i64, Event)> {
    let id = song.patterns.last().unwrap().id;
    let mut player = Player::new(Arc::new(Plan::compile(song, None)), 48_000.0);
    assert!(player.play_pattern(id, 0, false));
    let mut heard = Heard(0, Vec::new());
    while heard.0 < 16 * 5760 {
        heard.0 += player.segment(512, &mut heard).frames as i64;
    }
    heard.1
}

#[test]
fn what_a_command_does_during_its_row_stays_when_the_note_comes_early() {
    let mut bench = with(125, 16, "row: Bass\n04: D-3 .. 60 .. .. Q83\n05: ===\n08: D-3\n0A: F-3 .. .. .. .. G30\n0C: D-3 .. .. .. .. O20 H64");
    let strikes = |heard: &[(i64, Event)]| {
        heard.iter().filter(|(_, event)| matches!(event.kind, EventKind::NoteOn { .. })).map(|(frame, _)| *frame).collect::<Vec<_>>()
    };
    let highest = |heard: &[(i64, Event)]| {
        heard.iter().filter_map(|(_, event)| match event.kind {
            EventKind::NoteExpression { expression: Expression::Tuning, value, .. } => Some(value),
            _ => None,
        }).fold(0.0, f64::max)
    };
    let before = heard(bench.ws.song());
    let (_, pattern) = edit(&mut bench, push(-5.0));
    assert_eq!(words(&pattern, 0, 0), "03+F5:D-3 04+00:.../Q83 05+00:=== 07+F5:D-3 09+F5:F-3/G30 0A+00:.../G30 0B+F5:D-3/O20 0C+00:.../H64");
    let after = heard(bench.ws.song());
    // The roll's second stroke, and the note after the slide.
    let (before_strikes, after_strikes) = (strikes(&before), strikes(&after));
    assert_eq!((before_strikes.len(), after_strikes.len()), (4, 4));
    assert_eq!(before_strikes[1], after_strikes[1], "the roll keeps its time");
    for n in [0, 2, 3] {
        assert!((before_strikes[n] - after_strikes[n] - 240).abs() <= 12, "{n}: 5 ms earlier");
    }
    assert_eq!((highest(&before), highest(&after)), (3.0, 3.0), "the slide arrives");
}

#[test]
fn a_note_held_back_by_ticks_stays_on_its_row() {
    let (answer, pattern) = edited(125, 16, "row: Bass\n04: D-3 .. .. .. .. SD3\n08: D-3", push(-5.0));
    assert_eq!(words(&pattern, 0, 0), "04+00:D-3/SD3 07+F5:D-3");
    assert!(answer.contains("1 note could not come early"), "{answer}");
}

#[test]
fn a_note_does_not_come_before_the_value_that_is_meant_for_it() {
    let text = "row: Bass | Bass.Tone\n02: C-3 | 20%\n04: D-3 | 80%\n06: E-3 | 80%\n08: F-3 | 80%~\n0A: G-3 | 20%\n0C: A-3 |";
    let (answer, pattern) = edited(125, 16, text, push(-5.0));
    // Only the first two change at a stroke; the others stay as they are, or glide there.
    assert_eq!(words(&pattern, 0, 0), "02+00:C-3 04+00:D-3 05+F5:E-3 07+F5:F-3 09+F5:G-3 0B+F5:A-3");
    assert!(answer.contains("2 notes could not come early") && answer.contains("value"), "{answer}");
}

#[test]
fn the_editor_shows_the_delays_that_were_written() {
    let mut bench = with(104, 16, "hits Drums C-3 .X.X\nline Bass at=02 step=4 C-4+E-4+G-4");
    assert!(!column(bench.ws.song().patterns.last().unwrap(), 0, 0).shown.delay);
    let (_, pattern) = edit(&mut bench, json!({"op": "feel", "amount": "Pocket", "columns": ["Drums"]}));
    assert!(column(&pattern, 0, 0).shown.delay && !column(&pattern, 1, 0).shown.delay);
    let (_, pattern) = edit(&mut bench, json!({"op": "spread", "amount": 12}));
    assert!(column(&pattern, 1, 2).shown.delay);
}

#[test]
fn a_chord_is_spread_by_pitch_from_its_first_note_to_its_last() {
    // The columns are not in the order of pitch. A row at 125 BPM is 120 ms: 12 ms are 25.6 of 256.
    let text = "line Bass step=4 G-4+C-4+E-4";
    let delays = |arguments: Value| {
        let pattern = edited(125, 16, text, arguments).1;
        (0..4).map(|chord| [1, 2, 0].map(|at| i64::from(column(&pattern, 0, at).cells[chord * 4].delay))).collect::<Vec<_>>()
    };
    for [low, middle, high] in delays(json!({"op": "spread", "amount": 12})) {
        assert!(low == 0 && (9..=16).contains(&middle) && (19..=32).contains(&high) && middle < high, "{low} {middle} {high}");
    }
    for [low, middle, high] in delays(json!({"op": "spread", "amount": "12 ms", "direction": "down"})) {
        assert!(high == 0 && high < middle && middle < low, "{low} {middle} {high}");
    }
    let ups: Vec<bool> = delays(json!({"op": "spread", "amount": 12, "direction": "alternate"})).iter().map(|chord| chord[0] < chord[2]).collect();
    assert_eq!(ups, [true, false, true, false]);
}

#[test]
fn single_notes_are_not_spread_and_a_spread_of_a_row_is_refused() {
    let mut bench = with(125, 16, "line Bass step=4 C-4 D-4\nline Drums step=4 C-3 D-3");
    let answer = bench.call("pattern_edit", json!({"pattern": "P", "op": "spread", "amount": 12}));
    assert!(answer.contains("nothing to spread"), "{answer}");
    assert!(bench.refused("pattern_edit", json!({"pattern": "P", "op": "spread", "amount": 120})).contains("a row"));
}

#[test]
fn a_phrase_swells_to_its_middle_and_falls_back() {
    let arguments = json!({"op": "phrase", "amount": "50-100%", "rows": "00-10"});
    let (answer, pattern) = edited(125, 32, "hits Bass C-4 step=4 vol=64 X", arguments);
    // 100 of 127, times 0.5, then half a sine: 0.854 at a quarter of the way.
    assert_eq!(volumes(&pattern, 0, 0), [50, 85, 100, 85, 50, 100, 100, 100]);
    assert!(answer.contains("50% to 100%") && answer.contains("5 volumes"), "{answer}");
    let (answer, pattern) = edited(125, 16, "hits Bass C-4 step=4 vol=64 X", json!({"op": "phrase", "amount": "100%-200%"}));
    assert_eq!(volumes(&pattern, 0, 0), [100, 127, 127, 127]);
    assert!(answer.contains("3 of them would be louder than 7F"), "{answer}");
}

#[test]
fn a_feel_that_cannot_be_is_refused_with_what_can() {
    let mut bench = Bench::small();
    for (arguments, wanted) in [
        (json!({"op": "feel"}), "Straight, Pocket, Laid Back"),
        (json!({"op": "feel", "amount": "Groovy"}), "Straight, Pocket, Laid Back"),
        (json!({"op": "feel", "amount": "Pocket", "push": -50}), "from -30 to 40"),
        (json!({"op": "feel", "amount": "Pocket", "loose": "much"}), "loose"),
        (json!({"op": "spread", "amount": 12, "direction": "left"}), "up, down, alternate"),
        (json!({"op": "spread"}), "amount=12"),
        (json!({"op": "phrase", "amount": "80"}), "70-110%"),
    ] {
        let mut all = json!({"pattern": "Beat"});
        all.as_object_mut().unwrap().extend(arguments.as_object().unwrap().clone());
        let error = bench.refused("pattern_edit", all);
        assert!(error.contains(wanted), "{arguments}: {error}");
    }
}
