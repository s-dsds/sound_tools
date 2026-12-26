use super::*;
use crate::kind::STYLES;
use crate::patch::Patch;
use crate::player::{Action, Player};

const RATE: f64 = 48_000.0;

/// The voices and the player that moves them, without the rack.
struct Bench {
    player: Player,
    voices: Voices,
}

impl Bench {
    fn new(kind: Kind, values: &[(&str, f32)]) -> Self {
        let plain = Patch::init(kind).with("play_human", 0.0).with("play_touch", 0.0).with("strings_drift", 0.0);
        let patch = values.iter().fold(plain, |p, (key, v)| p.with(key, *v));
        let mut player = Player::new(kind, RATE);
        player.set_values(&patch.values);
        Self { player, voices: Voices::new(kind, RATE, &Setup::new(kind, &patch.values)) }
    }
    fn on(&mut self, key: u8) -> &mut Self {
        self.player.note_on(key, 0.78);
        self
    }
    fn off(&mut self, key: u8) -> &mut Self {
        self.player.note_off(key);
        self
    }
    fn seconds(&mut self, seconds: f64) -> &mut Self {
        for _ in 0..(seconds * RATE) as usize / STEP {
            self.voices.begin(0.0, true);
            let voices = &mut self.voices;
            self.player.advance(STEP, |at, action: Action| {
                voices.run(at);
                voices.act(&action);
            });
            self.voices.end(0.0, true);
        }
        self
    }
}

fn hz(key: f32) -> f32 {
    440.0 * ((key - 69.0) / 12.0).exp2()
}

fn style_key(kind: Kind, name: &str) -> u8 {
    kind.style_key() + kind.style_named(name).unwrap() as u8
}

#[test]
fn weight_goes_with_the_note_after_a_harmonic() {
    let kind = Kind::Roots;
    assert!(STYLES > 0);
    for (legato, to) in [(1.0, 40u8), (1.0, 36), (2.0, 40)] {
        let mut b = Bench::new(kind, &[("play_legato", legato)]);
        b.on(style_key(kind, "harmonic")).on(38).seconds(0.3);
        assert!(b.voices.lowest() > 1.5 * hz(38.0), "a harmonic is as high as it sounds");
        b.off(style_key(kind, "harmonic")).seconds(0.1).on(to).seconds(0.02).off(38).seconds(0.5);
        let told = b.voices.lowest();
        assert!((told / hz(to.into()) - 1.0).abs() < 0.01, "{told:.1} Hz for {:.1}", hz(to.into()));
    }
}

#[test]
fn weight_goes_with_what_is_heard_and_not_with_a_string_that_has_died_away() {
    let kind = Kind::Roots;
    let mut b = Bench::new(kind, &[("bass_voices", 1.0)]);
    // Two that ring count as the lower one.
    b.on(28).seconds(0.2).on(50).seconds(0.2);
    assert!((b.voices.lowest() / hz(28.0) - 1.0).abs() < 0.01, "{:.1} Hz", b.voices.lowest());
    // After some seconds the low one is all but gone, though its key is still down.
    b.off(50).seconds(6.0).on(50).seconds(0.3);
    assert!((b.voices.lowest() / hz(50.0) - 1.0).abs() < 0.01, "{:.1} Hz", b.voices.lowest());
}
