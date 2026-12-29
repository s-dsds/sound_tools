//! How a note is played: breath and pitch over the length of a note, for each articulation.
//!
//! Everything here is a plain function of the time since the note started and since it was let go,
//! so the editor draws exactly what is played.

use crate::bell::Mute;
use crate::instrument::Make;
use crate::params::{play, player, sect, section, Articulation, Values};
use crate::voicing::Voicing;

/// What one player does with notes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub on: bool,
    pub level_db: f32,
    pub pan: f32,
    pub octave: i32,
    pub mute: Mute,
    pub soft: f32,
    pub loud: f32,
    pub curve: f32,
    pub bright: f32,
    pub tongue: f32,
    /// Times in seconds from here on, depths in semitones, but the vibrato in cents.
    pub release: f32,
    pub vib_depth: f32,
    pub vib_rate: f32,
    pub vib_delay: f32,
    pub scoop: f32,
    pub scoop_time: f32,
    pub fall: f32,
    pub fall_time: f32,
    pub doit: f32,
    pub doit_time: f32,
    pub shake: f32,
    pub shake_rate: f32,
    pub growl: f32,
    pub growl_rate: f32,
}

/// What everybody does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lead {
    pub articulation: Articulation,
    pub voicing: Voicing,
    pub solo: bool,
    pub breath: f32,
    pub hand: f32,
    pub looseness: f32,
    pub spread: f32,
    /// Times in seconds.
    pub stab: f32,
    pub swell_time: f32,
    pub swell_dip: f32,
    pub slur: f32,
    pub slide: f32,
    pub vibrato: f32,
    pub bend: f32,
    pub tune: f32,
    pub air: f32,
    pub volume_db: f32,
    pub make: Make,
    pub seat: u32,
    /// How far the section parts beyond its looseness, and how much a soloist adds.
    pub part: f32,
    pub phrasing: f32,
}

impl Style {
    pub fn read(values: &Values, who: usize) -> Self {
        let v = |offset: usize| values[player(who, offset)];
        let seconds = |offset: usize| v(offset) * 0.001;
        Self {
            on: v(play::ON) >= 0.5,
            level_db: v(play::LEVEL),
            pan: v(play::PAN),
            octave: v(play::OCTAVE).round() as i32,
            mute: Mute::from_value(v(play::MUTE)),
            soft: v(play::SOFT),
            loud: v(play::LOUD),
            curve: v(play::CURVE),
            bright: v(play::BRIGHT),
            tongue: v(play::TONGUE),
            release: seconds(play::RELEASE),
            vib_depth: v(play::VIB_DEPTH),
            vib_rate: v(play::VIB_RATE),
            vib_delay: seconds(play::VIB_DELAY),
            scoop: v(play::SCOOP),
            scoop_time: seconds(play::SCOOP_TIME),
            fall: v(play::FALL),
            fall_time: seconds(play::FALL_TIME),
            doit: v(play::DOIT),
            doit_time: seconds(play::DOIT_TIME),
            shake: v(play::SHAKE),
            shake_rate: v(play::SHAKE_RATE),
            growl: v(play::GROWL),
            growl_rate: v(play::GROWL_RATE),
        }
    }

    /// Breath for a velocity, both 0..=1.
    pub fn force(&self, velocity: f32) -> f32 {
        let v = velocity.clamp(0.0, 1.0).powf((-1.6 * self.curve).exp2());
        self.soft + (self.loud - self.soft) * v
    }
}

impl Lead {
    pub fn read(values: &Values) -> Self {
        let v = |offset: usize| values[section(offset)];
        let seconds = |offset: usize| v(offset) * 0.001;
        Self {
            articulation: Articulation::from_value(v(sect::ARTICULATION)),
            voicing: Voicing::from_value(v(sect::VOICING)),
            solo: v(sect::MODE) >= 0.5,
            breath: v(sect::BREATH),
            hand: v(sect::HAND),
            looseness: v(sect::LOOSENESS),
            spread: v(sect::SPREAD),
            stab: seconds(sect::STAB),
            swell_time: seconds(sect::SWELL_TIME),
            swell_dip: v(sect::SWELL_DIP),
            slur: seconds(sect::SLUR),
            slide: seconds(sect::SLIDE),
            vibrato: v(sect::VIBRATO),
            bend: v(sect::BEND),
            tune: v(sect::TUNE),
            air: v(sect::AIR),
            volume_db: v(sect::VOLUME),
            make: Make { clean: v(sect::BREATH_TONE) >= 0.5, open: v(sect::REED) >= 0.5, size: v(sect::SIZE).max(0.0).round() as usize },
            seat: v(sect::SEAT).max(0.0).round() as u32,
            part: v(sect::SECTION_SPREAD),
            phrasing: if v(sect::MODE) >= 0.5 { v(sect::PHRASING) } else { 0.0 },
        }
    }
}

/// 0 to 1 with a flat start and end.
pub fn ease(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Where a note is: how long it has sounded and how long ago it was let go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    pub age: f32,
    pub let_go: Option<f32>,
}

/// The breath at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Breath {
    /// Added to the force of the note.
    pub add: f32,
    /// Share of the pressure that is left, 1 to 0.
    pub press: f32,
}

/// When a stab is cut by the tongue, and how fast.
const CUT: f32 = 0.014;
/// Before a shake begins.
const SHAKE_AFTER: f32 = 0.07;

/// How long a note goes on after it is let go.
pub fn tail(how: Articulation, style: &Style) -> f32 {
    match how {
        Articulation::Fall => style.fall_time,
        Articulation::Doit => style.doit_time,
        Articulation::Stab => CUT,
        _ => style.release,
    }
}

/// The moment as the articulation sees it: a stab is let go by itself.
pub fn seen(how: Articulation, lead: &Lead, now: Moment) -> Moment {
    if how == Articulation::Stab && now.age > lead.stab {
        let own = now.age - lead.stab;
        return Moment { age: now.age, let_go: Some(now.let_go.map_or(own, |r| r.max(own))) };
    }
    now
}

pub fn breath(how: Articulation, style: &Style, lead: &Lead, now: Moment) -> Breath {
    let now = seen(how, lead, now);
    let t = now.age;
    // The tongue lets go of pressure that has built up behind it.
    let mut add = 0.3 * style.tongue * (-t / 0.03).exp();
    let rise = 0.0015 + 0.03 * (1.0 - style.tongue).powi(2);
    let mut press = ease(t / rise);
    match how {
        Articulation::Accent => add += 0.2 * (-t / 0.06).exp() - 0.25 * (1.0 - (-t / 0.09).exp()),
        Articulation::Stab => add += 0.08,
        Articulation::Swell => {
            let up = ((t - 0.16) / lead.swell_time.max(0.01)).clamp(0.0, 1.0);
            add += 0.8 * lead.swell_dip * (up.powf(1.6) - ease((t - 0.05) / 0.11)) + 0.12 * up * up;
        }
        _ => {}
    }
    if let Some(r) = now.let_go {
        let u = (r / tail(how, style).max(0.001)).clamp(0.0, 1.0);
        match how {
            Articulation::Fall => {
                add -= 0.3 * u;
                press *= 1.0 - ease((u - 0.35) / 0.65);
            }
            Articulation::Doit => {
                add -= 0.12 * u;
                press *= 1.0 - ease((u - 0.5) / 0.5);
            }
            _ => press *= (1.0 - u) * (1.0 - u),
        }
    }
    Breath { add, press }
}

/// Semitones away from the note, without the vibrato.
pub fn bend(how: Articulation, style: &Style, now: Moment) -> f32 {
    let after = |time: f32| now.let_go.map_or(0.0, |r| (r / time.max(0.001)).clamp(0.0, 1.0));
    match how {
        Articulation::Scoop => {
            let left = 1.0 - (now.age / style.scoop_time.max(0.001)).clamp(0.0, 1.0);
            -style.scoop * left * left * (1.0 + 0.5 * (1.0 - left))
        }
        Articulation::Fall => -style.fall * after(style.fall_time).powf(1.6),
        Articulation::Doit => style.doit * after(style.doit_time).powf(1.3),
        Articulation::Shake if now.age > SHAKE_AFTER => {
            let turn = -(std::f32::consts::TAU * style.shake_rate * (now.age - SHAKE_AFTER)).cos();
            style.shake * (0.5 + 0.5 * (2.6 * turn).tanh() / 2.6f32.tanh())
        }
        _ => 0.0,
    }
}

/// How far the vibrato has come in, 0..=1.
pub fn vibrato(how: Articulation, style: &Style, now: Moment) -> f32 {
    if matches!(how, Articulation::Stab | Articulation::Shake) {
        return 0.0;
    }
    ease((now.age - style.vib_delay) / 0.45) * (1.0 - now.let_go.map_or(0.0, |r| ease(r / 0.1)))
}

/// Makes a bend of separate notes: `share` 0 leaves it a slide, 1 is a run in semitones.
pub fn stairs(bend: f64, share: f64) -> f64 {
    let floor = bend.floor();
    let x = bend - floor;
    let step = x * x * x * (x * (6.0 * x - 15.0) + 10.0);
    bend + share * (floor + step - bend)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{defaults, SAX, TRUMPET};

    fn at(age: f32, let_go: Option<f32>) -> Moment {
        Moment { age, let_go }
    }

    #[test]
    fn velocity_becomes_breath_between_the_softest_and_the_loudest() {
        let mut style = Style::read(&defaults(), TRUMPET);
        (style.soft, style.loud, style.curve) = (0.2, 0.8, 0.0);
        assert_eq!((style.force(0.0), style.force(1.0)), (0.2, 0.8));
        let straight = style.force(0.5);
        style.curve = 0.7;
        assert!(style.force(0.5) > straight + 0.1);
        style.curve = -0.7;
        assert!(style.force(0.5) < straight - 0.1);
        assert_eq!((style.force(0.0), style.force(1.0)), (0.2, 0.8));
    }

    #[test]
    fn a_fall_starts_when_the_note_is_let_go_and_takes_pitch_and_breath_with_it() {
        let values = defaults();
        let (style, lead) = (Style::read(&values, SAX), Lead::read(&values));
        let fall = Articulation::Fall;
        assert_eq!(bend(fall, &style, at(1.0, None)), 0.0);
        let points: Vec<f32> = (0..=10).map(|i| bend(fall, &style, at(1.0, Some(style.fall_time * i as f32 / 10.0)))).collect();
        assert!(points.windows(2).all(|w| w[1] < w[0]) && points[0] == 0.0, "{points:?}");
        assert!((points[10] + style.fall).abs() < 1e-4);
        let half = breath(fall, &style, &lead, at(1.0, Some(style.fall_time * 0.3)));
        assert!(half.press > 0.9, "still sounding as it starts to drop: {half:?}");
        assert_eq!(breath(fall, &style, &lead, at(1.0, Some(style.fall_time))).press, 0.0);
    }

    #[test]
    fn a_stab_ends_by_itself_and_an_early_release_ends_it_earlier() {
        let values = defaults();
        let (style, lead) = (Style::read(&values, SAX), Lead::read(&values));
        let press = |now| breath(Articulation::Stab, &style, &lead, now).press;
        assert!(press(at(lead.stab - 0.01, None)) > 0.99);
        assert!(press(at(lead.stab + CUT, None)) < 1e-9);
        assert_eq!(press(at(0.05, Some(CUT))), 0.0);
        assert!(breath(Articulation::Plain, &style, &lead, at(3.0, None)).press > 0.99, "a plain note is held");
    }

    #[test]
    fn a_swell_drops_and_comes_back_louder() {
        let values = defaults();
        let (style, lead) = (Style::read(&values, SAX), Lead::read(&values));
        let add = |t: f32| breath(Articulation::Swell, &style, &lead, at(t, None)).add;
        assert!(add(0.02) > 0.0 && add(0.2) < -0.4 && add(0.2 + lead.swell_time) > 0.1, "{} {} {}", add(0.02), add(0.2), add(1.3));
    }

    #[test]
    fn the_vibrato_waits() {
        let style = Style::read(&defaults(), SAX);
        assert_eq!(vibrato(Articulation::Plain, &style, at(style.vib_delay, None)), 0.0);
        assert_eq!(vibrato(Articulation::Plain, &style, at(style.vib_delay + 0.5, None)), 1.0);
    }

    #[test]
    fn stairs_keep_to_the_line_and_stand_on_the_notes() {
        for i in -40..40 {
            let x = f64::from(i) * 0.13;
            assert!((stairs(x, 1.0) - x).abs() < 0.5 && stairs(x, 0.0) == x);
        }
        assert_eq!(stairs(-3.0, 1.0), -3.0);
        let slope = |x: f64| (stairs(x + 0.01, 1.0) - stairs(x - 0.01, 1.0)) / 0.02;
        assert!(slope(-2.0) < 0.05 && slope(-2.5) > 1.5);
    }
}
