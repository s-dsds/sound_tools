//! The two filters of a voice.

use crate::fade::{Pair, OVER};
use crate::params::{filter, voice, FILTER, VOICE};
use crate::voice::Voice;
use crate::wobble::soft;

impl Voice {
    /// Filter 1 and 2 into the effects bus; Filter Routing sends the first into the second.
    pub(crate) fn play_filters(&mut self, fade: f32, bus: &mut [Pair; 4], used: &mut [bool; 4]) {
        let from = self.routing;
        let to = self.values[VOICE.at(0, voice::ROUTING)];
        self.routing = to;
        let [first, second, fx, _] = bus;
        if self.filter(0, fade, used[0], first) {
            let serial = from > 0.0 || to > 0.0;
            for ((x, y2), y) in first.iter().zip(second.iter_mut()).zip(fx.iter_mut()) {
                if !serial {
                    x.iter().zip(y).for_each(|(x, y)| *y += x);
                    continue;
                }
                for (i, ((x, y2), y)) in x.iter().zip(y2).zip(y).enumerate() {
                    let s = from + (to - from) * i as f32 / OVER as f32;
                    *y2 += x * s;
                    *y += x * (1.0 - s);
                }
            }
            used[1] |= serial;
            used[2] = true;
        }
        if self.filter(1, fade, used[1], second) {
            for (x, y) in second.iter().zip(fx) {
                x.iter().zip(y).for_each(|(x, y)| *y += x);
            }
            used[2] = true;
        }
    }

    /// Runs a filter over its bus; `fade` is how far a switch gets in this step. Says whether
    /// there is anything on the bus: without input a filter may still ring.
    fn filter(&mut self, i: usize, fade: f32, input: bool, bus: &mut Pair) -> bool {
        let goal = f32::from(self.is_on(FILTER.at(i, filter::ON)));
        let was = self.filtering[i];
        let now = was + (goal - was).clamp(-fade, fade);
        self.filtering[i] = now;
        if was == 0.0 && now == 0.0 {
            return input;
        }
        if was == 0.0 {
            self.filters[i].reset();
            self.fed[i] = 0.0;
        }
        if !input && self.filters[i].idle() {
            return false;
        }
        let fed = self.fed[i];
        self.fed[i] = (fed + fade).min(1.0);
        let settings = self.filter_settings(i);
        self.filters[i].set(&settings);
        if was == 1.0 && now == 1.0 && fed == 1.0 {
            let [l, r] = bus;
            self.filters[i].process(l, r);
            return true;
        }
        // The sound as it is, and more and more of what the filter makes of its input.
        let at = |from: f32, to: f32, k: usize| soft(from + (to - from) * (k + 1) as f32 / OVER as f32);
        let mut wet = *bus;
        for x in &mut wet {
            x.iter_mut().enumerate().for_each(|(k, x)| *x *= at(fed, self.fed[i], k));
        }
        let into = wet;
        let [l, r] = &mut wet;
        self.filters[i].process(l, r);
        for ((y, wet), into) in bus.iter_mut().zip(&wet).zip(&into) {
            for (k, ((y, w), x)) in y.iter_mut().zip(wet).zip(into).enumerate() {
                *y += (w - x) * at(was, now, k);
            }
        }
        true
    }
}
