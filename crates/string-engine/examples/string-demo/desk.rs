//! The desk: the channel every player goes through, and Dubwise, wherever somebody has plugged it in:
//! behind one player, on a send that several share, or behind the whole mix. The instruments are dry; all
//! that echoes and rings comes from here, as it does for whoever uses the plugins.

use crate::band::Part;
use crate::sound::{add, gain, loudness, silence, Sound, RATE};
use string_engine::Kind;

/// Spans of a song, in beats: from, to.
pub type Spans<'a> = &'a [(f64, f64)];

/// A sound of Dubwise, and what two hands do with it during the song.
#[derive(Clone)]
pub struct Effect(Part);

impl Effect {
    pub fn new(name: &str, bpm: f64) -> Self {
        Self(Part::new("dubwise", Kind::Dubwise, name, bpm))
    }
    pub fn name(&self) -> &str {
        &self.0.patch.name
    }
    pub fn check(&self) -> Result<(), String> {
        self.0.check()
    }
    /// A parameter or a word of one of its boxes, for the whole song.
    pub fn set(self, key: &str, value: f32) -> Self {
        Self(self.0.set(key, value))
    }
    /// The same along straight lines between (beat, value).
    pub fn turn(self, key: &str, points: &[(f64, f32)]) -> Self {
        Self(self.0.turn(key, points))
    }
    /// One of its two hands.
    pub fn hand(self, which: usize, points: &[(f64, f32)]) -> Self {
        self.turn(["desk_hand1", "desk_hand2"][which - 1], points)
    }

    /// Its four pads. All that sounds in these spans goes into the echoes.
    pub fn throw(self, spans: Spans) -> Self {
        self.press("throw", spans)
    }
    /// The dry sound is gone.
    pub fn drop(self, spans: Spans) -> Self {
        self.press("desk_drop", spans)
    }
    /// The echoes go round and take in nothing.
    pub fn hold(self, spans: Spans) -> Self {
        self.press("desk_hold", spans)
    }
    /// A boot against the tank.
    pub fn kick(self, beats: &[f64]) -> Self {
        let spans: Vec<_> = beats.iter().map(|b| (*b, b + 0.15)).collect();
        self.press("desk_kick", &spans)
    }
    fn press(self, pad: &str, spans: Spans) -> Self {
        let points: Vec<_> = spans.iter().flat_map(|s| [(s.0, 1.0), (s.1, 0.0)]).collect();
        Self(self.0.click(pad, &points))
    }

    /// `sound`, which begins at the beat `from`, through it.
    pub fn render(&self, sound: Sound, from: f64) -> Sound {
        self.0.play_on(sound, from)
    }
    /// Only what it adds: with Drop held down all the time, as it stands on a send.
    pub fn added(&self, sound: Sound, from: f64) -> Sound {
        let mut alone = self.clone();
        alone.0.forget("desk_drop");
        alone.0.patch.set("desk_drop", 1.0);
        alone.render(sound, from)
    }
}

/// How much of a channel goes to the effect that all share: always, or only when somebody throws.
#[derive(Clone, Default)]
struct Send {
    /// Gain.
    always: f32,
    /// From beat to beat, and the gain there.
    thrown: Vec<(f64, f64, f32)>,
}

/// Where a player's sound goes through before it meets the others.
#[derive(Clone)]
pub struct Channel {
    /// Loudness in the mix while it plays, in LUFS, whatever the preset's own is. Echoes come on top.
    pub level: f32,
    /// From left (-1) to right.
    pub pan: f32,
    /// (beat, dB), straight lines between. The last thing in the channel: what it closes, echoes and all, is gone.
    pub fader: Vec<(f64, f32)>,
    pub through: Option<Box<Effect>>,
    send: Send,
}

/// What came out of a channel.
pub struct Strip {
    pub label: &'static str,
    /// As it went into its effect, if it has one: that is where the strokes are.
    dry: Option<Sound>,
    pub sound: Sound,
    /// What it had to be turned up or down by, in dB.
    pub turned: f32,
}

impl Strip {
    pub fn strokes(&self) -> &Sound {
        self.dry.as_ref().unwrap_or(&self.sound)
    }
}

impl Channel {
    pub fn new(level: f32, pan: f32) -> Self {
        Self { level, pan, fader: Vec::new(), through: None, send: Send::default() }
    }
    pub fn check(&self) -> Result<(), String> {
        self.through.as_ref().map_or(Ok(()), |e| e.check())
    }
    /// dB on the send, all the time.
    pub fn sends(&mut self, db: f32) {
        self.send.always = gain(db);
    }
    /// dB on the send while the hand is there.
    pub fn throws(&mut self, spans: Spans, db: f32) {
        self.send.thrown.extend(spans.iter().map(|s| (s.0, s.1, gain(db))));
    }
    pub fn is_sent(&self) -> bool {
        self.send.always > 0.0 || !self.send.thrown.is_empty()
    }

    pub fn strip(&self, label: &'static str, raw: Sound, from: f64, bpm: f64) -> Strip {
        let turned = self.level - loudness(&raw);
        let mut sound = silence(raw[0].len());
        let (raw, dry) = match &self.through {
            Some(effect) => (effect.render(raw.clone(), from), Some(raw)),
            None => (raw, None),
        };
        add(&mut sound, &raw, turned, self.pan);
        if !self.fader.is_empty() {
            for side in &mut sound {
                for (i, x) in side.iter_mut().enumerate() {
                    *x *= gain(along(&self.fader, from + i as f64 / RATE * bpm / 60.0));
                }
            }
        }
        Strip { label, dry, sound, turned }
    }

    /// Adds what this channel sends. A hand on a fader takes some milliseconds.
    pub fn send(&self, strip: &Strip, to: &mut Sound, from: f64, bpm: f64) {
        let slow = 1.0 - (-1.0 / (0.004 * RATE as f32)).exp();
        let mut now = self.send.always;
        for i in 0..to[0].len() {
            let beat = from + i as f64 / RATE * bpm / 60.0;
            let wanted = self.send.thrown.iter().find(|t| (t.0..t.1).contains(&beat)).map_or(self.send.always, |t| t.2);
            now += (wanted - now) * slow;
            for (to, x) in to.iter_mut().zip(&strip.sound) {
                to[i] += now * x[i];
            }
        }
    }
}

/// On straight lines between points; before the first and after the last it stays.
fn along(points: &[(f64, f32)], x: f64) -> f32 {
    let next = points.iter().position(|p| p.0 > x).unwrap_or(points.len());
    match (next.checked_sub(1).map(|i| points[i]), points.get(next)) {
        (Some(a), Some(b)) => a.1 + (b.1 - a.1) * ((x - a.0) / (b.0 - a.0)) as f32,
        (Some(a), None) => a.1,
        (None, Some(b)) => b.1,
        (None, None) => 0.0,
    }
}
