//! How loud a cable or the master is, in the numbers that mixes are judged by.

use hum_link::Status;
use hum_ops::measure::Live;

/// Since play began, or since one began to look, if that was later.
#[derive(Default)]
pub struct Numbers {
    live: Option<Live>,
    playing: bool,
    /// Frames that the engine had left out in all when this began.
    lost: u64,
    /// Some were left out since: what was measured is not all of it.
    gaps: bool,
}

impl Numbers {
    /// Something else is looked at.
    pub fn clear(&mut self) {
        *self = Self { playing: self.playing, ..Self::default() };
    }

    pub fn feed(&mut self, frames: &[[f32; 2]], status: &Status, lost: u64) {
        let rate = f64::from(status.sample_rate.max(1));
        let begins = status.playing && !self.playing;
        self.playing = status.playing;
        if begins || self.live.as_ref().is_none_or(|live| live.rate() != rate) {
            (self.live, self.lost, self.gaps) = (Some(Live::new(rate)), lost, false);
        }
        self.gaps |= lost != self.lost;
        if let Some(live) = &mut self.live {
            live.feed(frames);
        }
    }

    /// Names and values, as many as fit into so many columns with two spaces between them.
    pub fn words(&self, cols: usize) -> Vec<(&'static str, String)> {
        let number = |value: Option<f64>| value.map_or("-".to_owned(), |value| format!("{value:.1}"));
        let live = self.live.as_ref();
        let mut words = vec![("3 s", format!("{} LUFS", number(live.and_then(Live::short))))];
        if !self.gaps {
            words.push(("all", number(live.and_then(Live::all))));
        }
        words.push(("true peak", number(live.and_then(Live::true_peak))));
        words.push(("sides", live.and_then(Live::sides).map_or("-".to_owned(), |share| format!("{:.0}%", share * 100.0))));
        let wide = |words: &[(&str, String)]| words.iter().map(|(name, value)| name.len() + value.len() + 3).sum::<usize>() - 2;
        while words.len() > 1 && wide(&words) > cols {
            words.pop();
        }
        words
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(numbers: &Numbers) -> String {
        numbers.words(60).iter().map(|(name, value)| format!("{name} {value}")).collect::<Vec<_>>().join("  ")
    }

    fn tone(gain: f32) -> Vec<[f32; 2]> {
        (0..48_000).map(|i| [(i as f32 * 997.0 / 48_000.0 * std::f32::consts::TAU).sin() * gain; 2]).collect()
    }

    #[test]
    fn the_numbers_begin_anew_when_play_begins_and_stay_when_it_stops() {
        let mut numbers = Numbers::default();
        let mut status = Status::default();
        assert_eq!(said(&numbers), "3 s - LUFS  all -  true peak -  sides -");
        numbers.feed(&tone(1.0), &status, 5);
        status.playing = true;
        numbers.feed(&tone(0.1), &status, 5);
        assert_eq!(said(&numbers), "3 s -20.0 LUFS  all -20.0  true peak -20.0  sides 0%");
        status.playing = false;
        numbers.feed(&vec![[0.0; 2]; 480_000], &status, 5);
        // The pieces of 400 ms at the edge of the tone are heard too.
        assert_eq!(said(&numbers), "3 s - LUFS  all -20.7  true peak -20.0  sides 0%");
    }

    #[test]
    fn what_was_not_all_heard_is_not_called_all() {
        let mut numbers = Numbers::default();
        let status = Status { playing: true, ..Status::default() };
        numbers.feed(&tone(0.1), &status, 0);
        numbers.feed(&tone(0.1), &status, 300);
        assert_eq!(said(&numbers), "3 s -20.0 LUFS  true peak -20.0  sides 0%");
        numbers.clear();
        numbers.feed(&tone(0.1), &status, 300);
        assert!(said(&numbers).contains("all -20.0"), "another cable starts whole");
    }

    #[test]
    fn a_narrow_panel_leaves_out_the_last_ones() {
        let mut numbers = Numbers::default();
        numbers.feed(&tone(0.1), &Status::default(), 0);
        assert_eq!(numbers.words(52).len(), 4);
        assert_eq!(numbers.words(30).len(), 2);
        assert_eq!(numbers.words(3).len(), 1);
    }
}
