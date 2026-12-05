//! The tape: the last few beats of input, newest at the right edge, with the slice being
//! repeated, the playhead and the repeat boundaries.

use super::Editor;
use plugin_kit::tape::{self, Slice, TapeView};
use repeater_engine::TAPE_SECONDS;
use ui_kit::{Rect, Ui};

const HINT: &str = "The last 8 beats of input, newest on the right. Lit: the slice being repeated, with the playhead.";

impl Editor {
    pub(super) fn tape(&mut self, ui: &mut Ui, rect: Rect) {
        self.hover(ui, rect, HINT);
        let t = self.telemetry;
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
            color: ui.theme.accent,
        });
        tape::draw(ui, rect, view.as_ref());
    }
}
