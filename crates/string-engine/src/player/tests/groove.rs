use super::*;
use crate::patch::Patch;

const SR: f64 = 48_000.0;

struct Setup {
    s: Settings,
    clock: Clock,
    grooves: Grooves,
    stepper: Stepper,
    now: u64,
}

fn step(style: &str) -> Step {
    Step { on: true, style: Kind::Roots.style_named(style).unwrap() as u8, ..Step::OFF }
}

impl Setup {
    /// A pattern with every step on, and nobody but a machine to play it.
    fn new() -> Self {
        let patch = Patch::init(Kind::Roots).with("play_human", 0.0).with("groove_vary", 0.0).with("groove_on", 1.0);
        let mut grooves = patch.grooves;
        for g in &mut grooves {
            g.steps = [step("finger"); STEPS];
        }
        let mut clock = Clock::new(SR);
        clock.set(120.0, Some(0.0), 0, true);
        Self { s: Settings::new(Kind::Roots, &patch.values), clock, grooves, stepper: Stepper::default(), now: 0 }
    }
    fn reading(&self) -> Reading<'_> {
        Reading { kind: Kind::Roots, s: &self.s, clock: &self.clock, grooves: &self.grooves, slot: self.s.slot }
    }
    /// Steps decided in the next frames.
    fn run(&mut self, frames: u64) -> Vec<Due> {
        let end = self.now + frames;
        let mut out = Vec::new();
        let mut stepper = self.stepper;
        while let Some(due) = stepper.due(&self.reading(), self.now, end) {
            stepper.done(due);
            self.now = due.frame;
            out.push(due);
        }
        (self.stepper, self.now) = (stepper, end);
        out
    }
    fn jump(&mut self, bpm: f64, beat: f64) {
        if self.clock.set(bpm, Some(beat), self.now, true) {
            let mut stepper = self.stepper;
            stepper.seek(&self.reading(), self.now);
            self.stepper = stepper;
        }
    }
}

fn places(due: &[Due]) -> Vec<(u64, u8)> {
    due.iter().map(|d| (d.at, d.place)).collect()
}

#[test]
fn sixteenths_fall_on_their_frames() {
    let mut t = Setup::new();
    // At 120 bpm a sixteenth is 6000 frames; the end of a stretch is not part of it.
    assert_eq!(places(&t.run(18_000)), [(0, 0), (6000, 1), (12_000, 2)]);
    assert_eq!(places(&t.run(1)), [(18_000, 3)]);
    assert_eq!(places(&t.run(100_000))[12], (96_000, 0), "sixteen to the pattern");
}

#[test]
fn swing_reaches_a_triplet_and_leaves_triplets_alone() {
    let mut t = Setup::new();
    t.s.swing = 1.0;
    assert_eq!(places(&t.run(20_000)), [(0, 0), (8000, 1), (12_000, 2)]);
    let mut t = Setup::new();
    t.s.swing = 1.0;
    t.grooves[0].grid = Grid::EighthTriplet;
    assert_eq!(places(&t.run(20_000)), [(0, 0), (8000, 1), (16_000, 2)]);
}

#[test]
fn a_negative_feel_runs_ahead_and_a_positive_one_lies_back() {
    let mut t = Setup::new();
    t.s.feel = -0.01;
    // The first has no time to be early; the others are 480 frames ahead.
    assert_eq!(places(&t.run(12_000)), [(0, 0), (5520, 1), (11_520, 2)]);
    let mut t = Setup::new();
    t.s.feel = 0.01;
    let due = t.run(12_000);
    assert_eq!(places(&due), [(480, 0), (6480, 1)]);
    assert!(due.iter().all(|d| d.frame + 480 == d.at), "decided on the beat, so a loop cannot lose it");
}

#[test]
fn a_loop_of_the_song_neither_drops_nor_doubles_a_step() {
    for feel in [-0.03, -0.01, 0.0, 0.02] {
        let mut t = Setup::new();
        t.s.feel = feel;
        let mut all = Vec::new();
        // Four bars that loop, in blocks that do not fit the steps.
        for round in 0..4 {
            let mut left = 96_000;
            t.jump(120.0, 0.0);
            while left > 0 {
                let n = left.min(701);
                all.extend(t.run(n));
                left -= n;
                if left > 0 {
                    t.clock.set(120.0, Some((96_000 - left) as f64 / 24_000.0), t.now, true);
                }
            }
            assert_eq!(all.len(), 16 * (round + 1) + usize::from(feel < 0.0), "feel {feel}, round {round}");
        }
        for (i, pair) in all.windows(2).enumerate() {
            assert_eq!(pair[1].place, (pair[0].place + 1) % 16, "feel {feel}, step {i}");
            let apart = pair[1].at - pair[0].at;
            assert!((5990..=6010).contains(&apart) || i == 0, "feel {feel}, step {i}: {apart}");
        }
    }
}

#[test]
fn jumps_go_to_the_step_that_is_there() {
    let mut t = Setup::new();
    t.run(10_000);
    t.jump(120.0, 65.6);
    // Step 262.4: the next is 263, seven into the pattern.
    assert_eq!(places(&t.run(6000)), [(10_000 + 3600, 7)]);
    t.jump(120.0, -1.0);
    assert_eq!(places(&t.run(6000)), [(16_000, 12)], "the count-in too");
}

#[test]
fn tempo_changes_move_the_steps_with_the_beat() {
    let mut t = Setup::new();
    // A block at a time, each a little faster, as a host with a tempo curve does it.
    let mut beat = 0.0;
    let mut exact = Vec::new();
    let mut got = Vec::new();
    let mut frame = 0u64;
    for block in 0..400 {
        let bpm = 90.0 + 0.2 * block as f64;
        t.jump(bpm, beat);
        let rate = bpm / 60.0 / SR;
        for i in 0..512u64 {
            // The first frame at or after each sixteenth.
            let (a, b) = (beat + i as f64 * rate, beat + (i as f64 - 1.0) * rate);
            if (a * 4.0 + 1e-9).floor() > (b * 4.0 + 1e-9).floor() {
                exact.push(frame + i);
            }
        }
        got.extend(t.run(512).iter().map(|d| d.at));
        beat += 512.0 * rate;
        frame += 512;
    }
    assert!(exact.len() > 30);
    assert_eq!(got, exact);
}

#[test]
fn a_phrase_counts_from_its_first_key() {
    let mut t = Setup::new();
    t.s.key_sync = true;
    t.run(1000);
    t.now = 1000;
    t.clock.start(1000);
    t.stepper.forget();
    assert_eq!(places(&t.run(7000)), [(1000, 0), (7000, 1)]);
    // Without a song that runs, Song counts like this too.
    let mut t = Setup::new();
    t.clock.set(120.0, None, 0, true);
    t.clock.start(0);
    assert_eq!(places(&t.run(7000)), [(0, 0), (6000, 1)]);
}

#[test]
fn a_song_that_stops_leaves_the_player_going() {
    let mut t = Setup::new();
    t.run(9000);
    assert!(t.clock.set(120.0, None, t.now, true));
    t.stepper.seek(&Reading { kind: Kind::Roots, s: &t.s, clock: &t.clock, grooves: &t.grooves, slot: 0 }, 9000);
    assert_eq!(places(&t.run(10_000)), [(12_000, 2), (18_000, 3)]);
}

#[test]
fn another_pattern_goes_on_from_the_same_place_in_the_song() {
    let mut t = Setup::new();
    t.grooves[1].grid = Grid::Eighth;
    t.grooves[1].len = 8;
    t.run(13_000);
    t.s.slot = 1;
    assert_eq!(places(&t.run(24_000)), [(24_000, 2), (36_000, 3)]);
    t.s.speed = 2.0;
    assert_eq!(places(&t.run(6000)), [(42_000, 7)], "twice as fast is twice as far");
}

#[test]
fn slides_and_rakes_begin_before_the_beat() {
    let mut t = Setup::new();
    t.grooves[0].steps[1] = step("slide");
    let due = t.run(12_001);
    assert_eq!(places(&due), [(0, 0), (6000, 1), (12_000, 2)]);
    assert_eq!(due[1].frame, 6000 - (0.09 * SR) as u64, "Slide Time early");
}

#[test]
fn vary_is_a_player_and_not_a_dice() {
    let mut t = Setup::new();
    for i in [1, 3, 5, 6, 7, 9, 11, 13, 14, 15] {
        t.grooves[0].steps[i] = Step::OFF;
    }
    t.grooves[0].steps[7] = Step { velocity: 0.4, ..step("finger") };
    // This one rings on over the next three.
    t.grooves[0].steps[12] = Step { length: 4.0, ..step("finger") };
    let written = t.grooves[0];
    let take = |vary: f32, seed: u32| -> Vec<Step> {
        let s = Settings { vary, seed, ..t.s };
        (0..640).map(|i| varied(Kind::Roots, &written, i, &s)).collect()
    };
    assert_eq!(take(0.0, 1), (0..640).map(|i| written.steps[i % 16]).collect::<Vec<_>>(), "as written");
    let played = take(0.5, 1);
    assert_eq!(played, take(0.5, 1), "the same take is the same");
    assert_ne!(played, take(0.5, 2));
    let (mut added, mut skipped) = (0, 0);
    for (i, p) in played.iter().enumerate() {
        let w = written.steps[i % 16];
        if i % 4 == 0 {
            assert!(p.on && p.style == w.style && p.degree == w.degree, "beats stay");
        }
        if (13..16).contains(&(i % 16)) {
            assert!(!p.on, "nothing is put into a note that rings");
        }
        added += usize::from(p.on && !w.on);
        skipped += usize::from(!p.on && w.on);
        assert!(!p.on || w.on || p.style == styles::ghost(Kind::Roots));
    }
    assert!((10..80).contains(&added) && (1..20).contains(&skipped), "{added} added, {skipped} skipped");
}

#[test]
fn an_empty_pattern_stays_empty() {
    let s = Settings { vary: 1.0, ..Setup::new().s };
    assert!((0..100).all(|i| !varied(Kind::Roots, &Groove::empty(), i, &s).on));
}
