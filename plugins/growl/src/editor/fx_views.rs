//! Small pictures of what each effect does, drawn from its settings (as they are now, modulation
//! included).

use super::filters::{decades, response_line};
use super::look;
use super::response::{self, Eq, Shape};
use super::Editor;
use bass_engine::params::{self, delay, dist, eq, fxfilter, hyper, phaser, reverb, shifter, RATE_BEATS};
use bass_engine::patch::Fx;
use ui_kit::{Align, Color, Pos, Rect, Text, Ui};

/// What a distortion makes of the level `x` (-1..=1), roughly. `drive` 0..=1, `bias` -1..=1.
fn bent(kind: usize, x: f32, drive: f32, bias: f32) -> f32 {
    use std::f32::consts::PI;
    let v = x * (1.0 + 9.0 * drive * drive) + 0.5 * bias * drive.max(0.2);
    let y = match kind {
        0 => if v > 0.0 { v.tanh() } else { (0.8 * v).tanh() * 0.9 },
        1 => v.clamp(-1.0, 1.0) * (1.5 - 0.5 * v.clamp(-1.0, 1.0).powi(2)),
        2 => v.clamp(-0.9, 0.9),
        3 => if v > 0.0 { 1.0 - (-1.6 * v).exp() } else { (0.35 * v).tanh() },
        4 => ((v + 1.0).rem_euclid(4.0) - 2.0).abs() - 1.0,
        5 => (v * PI * 0.5).sin(),
        6 => {
            let mix = 0.4 + 0.6 * drive;
            v.tanh() * (1.0 - mix) + (v.abs().tanh() * 2.0 - 1.0) * mix
        }
        7 => {
            let steps = (2.0 + 10.0 * (1.0 - drive)).round();
            (x * steps).round() / steps
        }
        // Downsampling holds a wave; as a transfer it is a coarser staircase over time.
        8 => {
            let steps = (3.0 + 12.0 * (1.0 - drive)).round();
            ((x * steps).floor() + 0.5) / steps
        }
        _ => x,
    };
    if y.is_finite() { y.clamp(-1.0, 1.0) } else { 0.0 }
}

/// Echoes as (time 0..1 of the drawing, loudness 0..=1, side -1..=1).
fn echoes(beats: f32, feedback: f32, pingpong: f32) -> Vec<(f32, f32, f32)> {
    const SHOWN: f32 = 4.0;
    let step = beats.max(0.0625);
    let mut loud = 1.0;
    let mut all = Vec::new();
    for i in 1..=32 {
        let at = i as f32 * step / SHOWN;
        if at >= 1.0 || loud < 0.03 {
            break;
        }
        all.push((at, loud, if i % 2 == 1 { -pingpong } else { pingpong }));
        loud *= feedback.clamp(0.0, 1.0);
    }
    all
}

impl Editor {
    /// A parameter of an effect as it is now, in plain units.
    fn now(&self, index: usize) -> f32 {
        params::table()[index].spec.from_normalized(self.live(index))
    }

    pub(super) fn fx_view(&mut self, ui: &mut Ui, area: Rect, fx: Fx) {
        ui.well(area);
        let inner = area.inset(4.0);
        let (block, copy) = fx.block();
        let first = block.at(copy, 0);
        let t = ui.theme;
        let bright = t.accent.mix(Color::WHITE, 0.3);
        match fx {
            Fx::Dist1 | Fx::Dist2 => {
                let kind = self.core.params.get(first + dist::KIND) as usize;
                let (drive, bias) = (self.now(first + dist::DRIVE), self.now(first + dist::BIAS));
                ui.p.hline(inner.x, inner.right(), inner.center().y, t.border);
                ui.p.vline(inner.center().x, inner.y, inner.bottom(), t.border);
                let line: Vec<f32> = (0..=90).map(|i| 0.5 + 0.47 * bent(kind, i as f32 / 45.0 - 1.0, drive, bias)).collect();
                look::glow_line(&mut ui.p, &look::trace(inner, &line), 1.7, bright);
            }
            Fx::Filter => {
                decades(ui, inner);
                let shape = Shape {
                    kind: self.core.params.get(first + fxfilter::KIND) as usize,
                    cutoff: self.now(first + fxfilter::CUTOFF),
                    reso: self.now(first + fxfilter::RESO),
                    morph: self.now(first + fxfilter::MORPH),
                    mix: self.now(first + fxfilter::MIX),
                };
                self.curve(ui, inner, |hz| response::filter_db(&shape, hz), (-42.0, 24.0));
            }
            Fx::Phaser => {
                decades(ui, inner);
                let kind = [13, 11, 13][(self.core.params.get(first + phaser::KIND) as usize).min(2)];
                let shape = Shape {
                    kind,
                    cutoff: self.now(first + phaser::CENTER),
                    reso: self.now(first + phaser::FEEDBACK).abs(),
                    morph: 0.3,
                    mix: self.now(first + phaser::MIX),
                };
                self.curve(ui, inner, |hz| response::filter_db(&shape, hz), (-30.0, 14.0));
            }
            Fx::Eq => {
                decades(ui, inner);
                ui.p.hline(inner.x, inner.right(), inner.center().y, t.border);
                let e = Eq {
                    low: (self.now(first + eq::LOW_FREQ), self.now(first + eq::LOW)),
                    mid: (self.now(first + eq::MID_FREQ), self.now(first + eq::MID), self.now(first + eq::MID_Q)),
                    high: (self.now(first + eq::HIGH_FREQ), self.now(first + eq::HIGH)),
                };
                self.curve(ui, inner, |hz| response::eq_db(&e, hz), (-20.0, 20.0));
            }
            Fx::Squash => self.squash_view(ui, inner),
            Fx::Hyper => {
                let (detune, size) = (self.now(first + hyper::DETUNE), self.now(first + hyper::SIZE));
                for copy in (0..5).rev() {
                    let off = copy as f32 - 2.0;
                    let line: Vec<f32> = (0..=70)
                        .map(|i| {
                            let x = i as f32 / 70.0;
                            0.5 + (0.42 - 0.05 * off.abs()) * ((x * (2.0 + 0.28 * off * detune) + 0.05 * off * size) * std::f32::consts::TAU).sin()
                        })
                        .collect();
                    let color = if copy == 2 { bright } else { t.accent.alpha(0.45) };
                    ui.p.polyline(&look::trace(inner, &line), if copy == 2 { 1.6 } else { 1.0 }, color);
                }
            }
            Fx::Shifter => {
                let shift = self.now(first + shifter::SHIFT);
                for partial in 1..=14 {
                    let hz = 220.0 * partial as f32;
                    let tall = inner.h * (0.95 / (partial as f32).powf(0.55));
                    let mut bar = |hz: f32, color: Color, w: f32| {
                        let x = inner.x + inner.w * hz.abs() / 3600.0;
                        if x < inner.right() - w {
                            ui.p.rect(Rect::new(x, inner.bottom() - tall, w, tall), color);
                        }
                    };
                    bar(hz, t.text_faint.alpha(0.5), 1.0);
                    bar(hz + shift, bright, 2.0);
                }
            }
            Fx::Delay => {
                let rate = (self.now(first + delay::TIME) as usize).min(RATE_BEATS.len() - 1);
                let middle = inner.center().y;
                ui.p.hline(inner.x, inner.right(), middle, t.border);
                ui.p.rrect(Rect::new(inner.x + 1.0, inner.y, 3.0, inner.h), 1.5, t.text_faint);
                for (at, loud, side) in echoes(RATE_BEATS[rate] as f32, self.now(first + delay::FEEDBACK), self.now(first + delay::PINGPONG)) {
                    let half = 0.5 * inner.h * loud;
                    let (up, down) = (half * (1.0 - side.max(0.0)), half * (1.0 + side.min(0.0)));
                    ui.p.rrect(Rect::new(inner.x + 1.0 + at * (inner.w - 6.0), middle - up, 3.0, up + down), 1.5, bright);
                }
            }
            Fx::Reverb => {
                let (decay, size) = (self.now(first + reverb::DECAY), self.now(first + reverb::SIZE));
                let gap = 0.02 + 0.07 * size;
                let bars = (inner.w / 3.0) as usize;
                for i in 0..bars {
                    let x = i as f32 / bars as f32;
                    if x > 0.02 && x < gap {
                        continue;
                    }
                    let grain = 0.72 + 0.28 * ((i * i * 7 + i * 13) % 11) as f32 / 10.0;
                    let tall = inner.h * (-6.9 * x * 2.5 / decay.max(0.1)).exp() * grain;
                    if tall > 0.7 {
                        ui.p.rect(Rect::new(inner.x + x * inner.w, inner.center().y - 0.5 * tall, 2.0, tall), bright.alpha(0.85));
                    }
                }
            }
        }
    }

    fn curve(&self, ui: &mut Ui, area: Rect, db: impl Fn(f32) -> f32, range: (f32, f32)) {
        let accent = ui.theme.accent;
        let line = response_line(area, range, db);
        look::fill_to(&mut ui.p, &line, area.bottom(), (area.y, area.bottom()), accent.alpha(0.35));
        look::glow_line(&mut ui.p, &line, 1.6, accent.mix(Color::WHITE, 0.3));
    }

    /// How much each band is lifted (right) or held down (left) right now.
    fn squash_view(&self, ui: &mut Ui, area: Rect) {
        let t = ui.theme;
        for (i, (name, gain)) in ["Low", "Mid", "High"].iter().zip(self.tel.squash_gain).enumerate() {
            let mut row = area.row(i, 3, 2.0);
            ui.p.text_in(row.take_left(26.0), name, Text::new(9.5, t.text_dim));
            let gain = if self.playing && gain.is_finite() { gain } else { 0.0 };
            let text = if gain == 0.0 { "0 dB".to_owned() } else { format!("{gain:+.0} dB") };
            ui.p.text_in(row.take_right(34.0), &text, Text::new(9.5, t.text_dim).align(Align::Right));
            let track = Rect::new(row.x, row.center().y - 2.0, row.w - 2.0, 4.0);
            ui.p.rrect(track, 2.0, t.control);
            let middle = track.center().x;
            let to = middle + 0.5 * track.w * (gain / 30.0).clamp(-1.0, 1.0);
            let lit = Rect::new(middle.min(to), track.y, (to - middle).abs(), track.h);
            ui.p.rrect(lit, 2.0, if gain > 0.0 { look::LIME } else { t.accent });
            ui.p.vline(middle, track.y - 2.0, track.bottom() + 2.0, t.text_faint);
        }
    }

    /// How the pump ducks over one beat.
    pub(super) fn pump_view(&self, ui: &mut Ui, area: Rect, depth: f32, seconds: f32) {
        ui.well(area);
        let inner = area.inset(4.0);
        let line: Vec<f32> = (0..=80)
            .map(|i| {
                let x = i as f32 / 40.0;
                let t = x.fract() * 0.5;
                0.95 - 0.9 * depth * (1.0 - (t / seconds.max(0.01)).min(1.0)).powi(2)
            })
            .collect();
        let line: Vec<Pos> = look::trace(inner, &line);
        look::glow_line(&mut ui.p, &line, 1.6, ui.theme.accent.mix(Color::WHITE, 0.3));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_distortion_draws_a_curve_inside_its_frame() {
        for kind in 0..dist::KINDS.len() + 1 {
            for drive in [0.0, 0.5, 1.0] {
                for bias in [-1.0, 0.0, 1.0] {
                    assert!((-20..=20).all(|i| bent(kind, i as f32 / 20.0, drive, bias).abs() <= 1.0), "{kind}");
                }
            }
        }
        assert!(bent(2, 0.5, 1.0, 0.0) > 0.85, "driven hard it clips early");
    }

    #[test]
    fn echoes_fade_change_sides_and_end() {
        let all = echoes(0.5, 0.5, 1.0);
        assert!(all.len() > 3 && all.windows(2).all(|w| w[1].1 < w[0].1 && w[1].0 > w[0].0 && w[0].2 == -w[1].2));
        assert_eq!(echoes(0.5, 0.0, 0.0).len(), 1);
        assert!(echoes(0.0, 1.0, 1.0).len() <= 32);
        assert!(echoes(32.0, 1.0, 1.0).is_empty(), "too late to be drawn");
    }
}
