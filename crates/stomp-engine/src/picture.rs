//! One hit as a window draws it: how high it reaches in three bands, column by column.

use crate::config::Cut;
use crate::engine::{Engine, Note, Who};
use crate::filter::{Coefs, Filter, Kind};
use crate::params::Values;

/// Where the bands part, in Hz.
pub const PARTS: [f64; 2] = [140.0, 1400.0];
/// Enough for eyes, and quick.
const RATE: f64 = 44_100.0;
const RATIO: usize = 2;

/// Of one column: the least and the most of everything, and how high low, middle and high reach.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Column {
    pub least: f32,
    pub most: f32,
    pub bands: [f32; 3],
}

/// Draws `key` held for `held` seconds in `columns` pieces of `seconds` altogether.
pub fn draw(values: &Values, cut: Cut, key: u8, held: f64, seconds: f64, bpm: f64, columns: usize) -> Vec<Column> {
    let mut engine = Engine::with_ratio(RATE, RATIO);
    engine.set_values(values);
    engine.listen(cut);
    engine.reset();
    engine.tempo(bpm);
    let frames = (seconds.clamp(0.01, 10.0) * RATE) as usize;
    let up = ((held * RATE) as usize).min(frames);
    let (mut left, mut right) = (vec![0.0; frames], vec![0.0; frames]);
    engine.note_on(Note { key, channel: 0, id: None }, 1.0);
    engine.process(&mut left[..up], &mut right[..up]);
    engine.note_off(Who::default());
    engine.process(&mut left[up..], &mut right[up..]);
    let split = PARTS.map(|hz| Coefs::new(Kind::HighCut { q: 0.5 }, hz, RATE));
    let mut filters = [Filter::default(); 2];
    let mut out = vec![Column::default(); columns.max(1)];
    for (i, (l, r)) in left.iter().zip(&right).enumerate() {
        let x = 0.5 * (l + r);
        let low = filters[0].tick(&split[0], f64::from(x)) as f32;
        let under = filters[1].tick(&split[1], f64::from(x)) as f32;
        let column = &mut out[i * columns.max(1) / frames];
        (column.least, column.most) = (column.least.min(x), column.most.max(x));
        for (band, x) in column.bands.iter_mut().zip([low, under - low, x - under]) {
            *band = band.max(x.abs());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hit_is_loud_where_it_sounds_and_empty_after_it() {
        let columns = draw(&crate::params::defaults(), Cut::Out, 31, 0.3, 0.4, 150.0, 200);
        assert_eq!(columns.len(), 200);
        assert!(columns[2..148].iter().all(|c| c.most - c.least > 0.2));
        assert!(columns[165..].iter().all(|c| c.most < 1e-3 && c.least > -1e-3));
        assert!(columns[120].bands.iter().all(|b| *b > 0.02), "{:?}", columns[120]);
        let punch = draw(&crate::params::defaults(), Cut::Punch, 31, 0.3, 0.4, 150.0, 200);
        assert!(punch[120].most < 1e-3, "nothing but the punch");
    }
}
