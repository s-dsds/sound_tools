//! The tape: the last few beats of input, newest at the right edge. While a Tape pad acts, the
//! slice it repeats and the playhead; along the top, where Chaos recently fired a pad.

use super::{kind_color, Editor};
use plugin_kit::tape::{self, Slice, TapeView};
use repeater_engine::TAPE_SECONDS;
use ui_kit::{Pos, Rect, Ui};

const HINT: &str = "The last 8 beats of input, newest on the right. Lit: the slice a Tape pad repeats. Ticks: Chaos firings.";

impl Editor {
    pub(super) fn tape(&mut self, ui: &mut Ui, rect: Rect) {
        self.hover(ui, rect, HINT);
        let t = self.telemetry.tape;
        let view = self.tape.as_ref().map(|tape| TapeView {
            scope: &tape.scope,
            sample_rate: tape.sample_rate,
            bpm: self.core.live_bpm(),
            head: t.head,
            song: self.song,
            seconds: TAPE_SECONDS,
            slice: t.active.then_some(Slice {
                start: t.window_start,
                len: t.window_len,
                read_pos: t.read_pos,
                period: t.period,
                phase: t.phase,
                pass: t.pass,
                gain: t.gain,
                speed: t.speed,
            }),
            color: kind_color(glitch_engine::Kind::Tape),
        });
        let Some(map) = tape::draw(ui, rect, view.as_ref()) else { return };

        // Chaos firings: a notch in the pad's colour where each began.
        let wave = map.wave;
        ui.p.clipped(wave, |p| {
            for &(head, pad) in &self.firings {
                let x = map.x(head as f64);
                if x < wave.x || x > wave.right() {
                    continue;
                }
                let color = kind_color(self.doc.pads[pad].pad.kind);
                p.polygon(&[Pos::new(x - 4.0, wave.y), Pos::new(x + 4.0, wave.y), Pos::new(x, wave.y + 6.0)], color);
                p.vline(x, wave.y, wave.bottom(), color.alpha(0.35));
            }
        });
    }
}
