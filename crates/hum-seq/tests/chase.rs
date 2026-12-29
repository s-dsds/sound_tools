//! Beginning in the middle as if the song had been played up to there.

mod common;

use common::*;
use hum_seq::{Arrival, EventKind, Plan, Player};
use hum_song::*;
use std::sync::Arc;

type Heard = Vec<(i64, MachineId, String)>;

/// What a player sends in so many frames, by frame. Ids of notes are left out: they are others.
fn heard(player: &mut Player, frames: i64, block: usize) -> Heard {
    struct List(i64, Heard);
    impl hum_seq::Sink for List {
        fn event(&mut self, machine: MachineId, event: hum_seq::Event) {
            let words = match event.kind {
                EventKind::NoteOn { note, velocity } => format!("on {} {velocity:.3}", note.key),
                EventKind::NoteOff { note, .. } => format!("off {}", note.key),
                EventKind::NoteChoke { note } => format!("cut {}", note.key),
                EventKind::NoteExpression { note, expression, value } => format!("{expression:?} {} {value:.4}", note.key),
                EventKind::ParamValue { id, value } => format!("param {id} {value:.4}"),
                other => format!("{other:?}"),
            };
            self.1.push((self.0 + i64::from(event.frame), machine, words));
        }
    }
    let (mut list, mut at) = (List(0, Vec::new()), 0);
    while at < frames {
        list.0 = at;
        at += player.segment(block.min((frames - at) as usize), &mut list).frames as i64;
    }
    list.1
}

fn arrive(plan: &Arc<Plan>, beat: f64) -> (Player, Heard) {
    let mut player = Player::new(plan.clone(), RATE);
    let mut now = Vec::new();
    struct Now<'a>(&'a mut Heard);
    impl hum_seq::Sink for Now<'_> {
        fn event(&mut self, machine: MachineId, event: hum_seq::Event) {
            assert_eq!(event.frame, 0);
            self.0.push((0, machine, match event.kind {
                EventKind::NoteOn { note, velocity } => format!("on {} {velocity:.3}", note.key),
                EventKind::NoteOff { note, .. } => format!("off {}", note.key),
                EventKind::NoteExpression { note, expression, value } => format!("{expression:?} {} {value:.4}", note.key),
                EventKind::ParamValue { id, value } => format!("param {id} {value:.4}"),
                other => format!("{other:?}"),
            }));
        }
    }
    assert!(player.arrive(&mut Arrival::at(plan, RATE, beat), &mut Now(&mut now)));
    (player, now)
}

fn compiled(song: &Song) -> Arc<Plan> {
    Arc::new(Plan::compile(song, None))
}

/// Eight beats in which much happens, with a tempo that changes, twice.
fn lively() -> Song {
    let mut song = song();
    let lead = notes(32, &[(0, "C-5 v50"), (3, "E-5 E02"), (9, "G-5 v60 H42"), (10, "H00"), (14, "D04"), (20, "=== T90"), (26, "A-5 X20"), (31, "D02")]);
    let bass = notes(32, &[(2, "C-3"), (17, "D-3 G08"), (18, "G08"), (19, "F01"), (28, "^^^"), (30, "F-3 T60")]);
    let cutoff = values(at(LEAD, CUTOFF), 32, &[(4, 0x4000, true), (24, 0xC000, false)]);
    let pattern = add_pattern(&mut song, 32, vec![track(1, vec![lead, cutoff]), track(2, vec![bass])]);
    add_lane(&mut song, &[(pattern, 0.0, 8.0, 0), (pattern, 8.0, 8.0, 0)]);
    add_envelope(&mut song, EnvTarget::Param(at(BASS, WIDTH)), &[(0.0, 0.0, Shape::Line), (16.0, 1.0, Shape::Line)]);
    song
}

#[test]
fn whatever_the_beat_the_song_goes_on_from_there_as_if_it_had_been_played() {
    let plan = compiled(&lively());
    for beat in [0.25, 1.0, 2.3, 4.5, 5.0, 5.125, 7.25, 7.5, 8.0, 9.9, 13.0, 15.75] {
        let mut whole = Player::new(plan.clone(), RATE);
        whole.play_song_from(0.0);
        let mut before = 0;
        while whole.transport().position_beats < beat - 1e-6 {
            before += heard(&mut whole, 1, 1).len();
        }
        let (mut middle, _) = arrive(&plan, beat);
        assert_eq!(middle.transport(), whole.transport(), "at beat {beat}");
        // The notes that end at this very frame are not begun, so they do not end either.
        let at_once = |events: &Heard| events.iter().filter(|(at, _, words)| *at == 0 && words.starts_with("off")).count();
        let (mut expected, mut got) = (heard(&mut whole, 200_000, 512), heard(&mut middle, 200_000, 700));
        assert!(before > 0 && expected.len() > 10 && at_once(&got) == 0, "at beat {beat}");
        expected.retain(|(at, _, words)| *at > 0 || !words.starts_with("off") && !words.starts_with("cut"));
        got.retain(|(at, _, words)| *at > 0 || !words.starts_with("cut"));
        assert_eq!(got, expected, "at beat {beat}");
    }
}

#[test]
fn a_held_note_begins_at_the_beat_as_loud_and_as_bent_as_it_is_there() {
    let plan = compiled(&one_track(16, vec![notes(16, &[(0, "C-5 v40"), (1, "D02 F10"), (8, "===")])]));
    let (mut player, now) = arrive(&plan, 1.0);
    let sent: Vec<&str> = now.iter().map(|(_, machine, words)| { assert_eq!(*machine, LEAD); words.as_str() }).collect();
    assert_eq!(sent.len(), 3, "{sent:?}");
    assert!(sent[0] == "on 60 0.504" && sent[1].starts_with("Tuning 60 ") && sent[2].starts_with("Volume 60 0."), "{sent:?}");
    assert_eq!(heard(&mut player, 2 * BEAT, 512), [(BEAT, LEAD, "off 60".to_owned())]);
}

#[test]
fn a_note_that_ends_at_the_beat_is_not_begun() {
    let plan = compiled(&one_track(16, vec![notes(16, &[(0, "C-5"), (4, "==="), (8, "D-5"), (12, "E-5")])]));
    for (beat, begun) in [(0.75, 1), (1.0, 0), (1.5, 0), (2.5, 1), (3.0, 0)] {
        assert_eq!(arrive(&plan, beat).1.len(), begun, "at beat {beat}");
    }
}

#[test]
fn parameters_have_the_value_they_were_left_at_by_clips_that_are_over() {
    let mut song = song();
    let first = add_pattern(&mut song, 16, vec![track(1, vec![values(at(LEAD, CUTOFF), 16, &[(0, 0xFFFF, false), (8, 0x8000, false)])])]);
    let second = add_pattern(&mut song, 16, vec![track(1, vec![notes(16, &[(0, "C-5 T96")])])]);
    add_lane(&mut song, &[(first, 0.0, 4.0, 0), (second, 4.0, 4.0, 0)]);
    let (player, now) = arrive(&compiled(&song), 6.0);
    assert!(now.iter().any(|(_, machine, words)| *machine == LEAD && words == "param 10 0.5000"), "{now:?}");
    assert_eq!(player.transport().tempo, 150.0, "and the tempo that a command set");
}

#[test]
fn a_song_that_plays_lets_go_of_its_notes_and_begins_the_others_with_new_ids() {
    #[derive(Default)]
    struct Ids(Vec<i32>, Vec<i32>);
    impl hum_seq::Sink for Ids {
        fn event(&mut self, _: MachineId, event: hum_seq::Event) {
            match event.kind {
                EventKind::NoteOn { note, .. } => self.0.push(note.id),
                EventKind::NoteOff { note, .. } => self.1.push(note.id),
                _ => {}
            }
        }
    }
    let plan = compiled(&one_track(16, vec![notes(16, &[(0, "C-5"), (6, "D-5")])]));
    let mut player = Player::new(plan.clone(), RATE);
    let mut ids = Ids::default();
    player.play_song_from(0.0);
    player.segment(100, &mut ids);
    assert!(player.arrive(&mut Arrival::at(&plan, RATE, 2.0), &mut ids));
    assert_eq!((ids.0.as_slice(), ids.1.as_slice()), ([1, 2].as_slice(), [1].as_slice()));
    player.stop(&mut ids);
    assert_eq!(ids.1, [1, 2]);
    // One that was made for another song is of no use.
    assert!(!player.arrive(&mut Arrival::at(&compiled(&lively()), RATE, 2.0), &mut ids));
}

#[test]
fn a_loop_is_kept_and_reached() {
    let mut song = one_track(16, vec![notes(16, &[(0, "C-5"), (4, "D-5")])]);
    (song.loop_on, song.loop_start, song.loop_end) = (true, 1.0, 3.0);
    let (mut player, _) = arrive(&compiled(&song), 2.0);
    let ons: Vec<i64> = heard(&mut player, 3 * BEAT, 512).into_iter().filter(|(_, _, words)| words.starts_with("on")).map(|(at, ..)| at).collect();
    assert_eq!(ons, [BEAT]);
}

#[test]
fn the_run_up_is_long_enough_reaches_back_to_held_notes_and_has_an_end() {
    // 125 beats a minute: 8 seconds are 16.67 beats, 30 are 62.5.
    let song = one_track(512, vec![notes(512, &[(0, "C-5"), (4, "==="), (180, "D-5"), (500, "===")])]);
    let plan = compiled(&song);
    let begin = |beat: f64| Arrival::at(&plan, RATE, beat).run_up(8.0, 30.0);
    assert_eq!(begin(10.0), 0.0);
    assert_eq!(begin(40.0), 20.0, "23.3, at its bar");
    assert_eq!(begin(80.0), 44.0, "the note began at beat 45");
    assert_eq!(begin(112.0), 48.0, "49.5: no further back than half a minute");
    assert_eq!(begin(127.0), 64.0, "its release and its room are still heard: 64.5, half a minute");
    let song = one_track(512, vec![notes(512, &[(68, "D-5"), (176, "==="), (300, "C-5"), (301, "===")])]);
    let begin = |beat: f64| Arrival::at(&compiled(&song), RATE, beat).run_up(8.0, 30.0);
    assert_eq!(begin(48.0), 16.0, "it ended at beat 44: from its start at 17, and not from 28 with half of it");
    assert_eq!(begin(60.0), 40.0, "that is over for long");
}

#[test]
fn some_machines_can_be_left_out() {
    let mut song = song();
    let pattern = add_pattern(&mut song, 16, vec![track(1, vec![notes(16, &[(0, "C-5")])]), track(2, vec![notes(16, &[(0, "C-3")])])]);
    add_lane(&mut song, &[(pattern, 0.0, 4.0, 0)]);
    let plan = compiled(&song);
    let mut player = Player::new(plan.clone(), RATE);
    let mut arrival = Arrival::at(&plan, RATE, 1.0).without(|machine| machine == LEAD);
    struct Struck(Vec<MachineId>);
    impl hum_seq::Sink for Struck {
        fn event(&mut self, machine: MachineId, _: hum_seq::Event) {
            self.0.push(machine);
        }
    }
    let mut struck = Struck(Vec::new());
    player.arrive(&mut arrival, &mut struck);
    assert_eq!(struck.0, [BASS]);
}
