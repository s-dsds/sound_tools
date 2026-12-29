//! The built-in tables. All are made from formulas when they are first asked for.
//!
//! Formants are placed for a wave played at F1, the middle of the range basses live in. What the
//! ear follows in a growl is how the spectrum moves between 300 Hz and 4 kHz while the position is
//! modulated, so the tables are built around that: big, smooth moves of strong peaks, with a
//! fundamental that stays where it is so the low end does not wobble along.
//!
//! Neighbouring frames are mixed while the position moves. Two frames only mix well when each
//! harmonic has nearly the same phase in both, which every formula here takes care of (there is a
//! test for it).

mod analog;
mod digital;
mod growl;
mod harsh;
mod metal;
mod modern;
mod reese;
mod sound;
mod vocal;

use crate::table::Wavetable;
use sound::Sound;
use std::sync::{Arc, LazyLock, OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FactoryTable {
    pub key: &'static str,
    pub name: &'static str,
    pub category: &'static str,
}

/// How a table is made: the number of frames, and the wave at a position 0..=1.
struct Recipe {
    table: FactoryTable,
    frames: usize,
    wave: fn(f64) -> Sound,
}

const fn recipe(category: &'static str, key: &'static str, name: &'static str, frames: usize, wave: fn(f64) -> Sound) -> Recipe {
    Recipe { table: FactoryTable { key, name, category }, frames, wave }
}

fn recipes() -> impl Iterator<Item = &'static Recipe> {
    [analog::ALL, growl::ALL, vocal::ALL, reese::ALL, metal::ALL, digital::ALL, harsh::ALL, modern::ALL].into_iter().flatten()
}

/// Every table, grouped by category. New ones come last: the order is that of the lists people know.
pub fn factory_tables() -> &'static [FactoryTable] {
    static LIST: LazyLock<Vec<FactoryTable>> = LazyLock::new(|| recipes().map(|r| r.table).collect());
    &LIST
}

/// Built on first use, then shared by every instance in the process. Not for the audio thread.
pub fn factory(key: &str) -> Option<Arc<Wavetable>> {
    static BUILT: LazyLock<Vec<OnceLock<Arc<Wavetable>>>> = LazyLock::new(|| recipes().map(|_| OnceLock::new()).collect());
    let (recipe, built) = recipes().zip(BUILT.iter()).find(|(r, _)| r.table.key == key)?;
    Some(built.get_or_init(|| Arc::new(build(recipe))).clone())
}

fn build(recipe: &Recipe) -> Wavetable {
    let last = (recipe.frames - 1).max(1) as f64;
    let samples: Vec<f32> = (0..recipe.frames).flat_map(|k| (recipe.wave)(k as f64 / last).frame()).collect();
    Wavetable::new(recipe.table.name, &samples)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_plenty_of_tables_and_every_key_is_its_own() {
        let list = factory_tables();
        assert!(list.len() >= 40);
        let keys: std::collections::BTreeSet<_> = list.iter().map(|t| t.key).collect();
        let names: std::collections::BTreeSet<_> = list.iter().map(|t| t.name).collect();
        assert_eq!((keys.len(), names.len()), (list.len(), list.len()));
        for category in ["Analog", "Growl", "Vocal", "Reese", "Metal", "Digital", "Harsh", "Clean"] {
            assert!(list.iter().filter(|t| t.category == category).count() >= 5, "{category}");
        }
        assert!(factory("no such table").is_none());
    }

    #[test]
    fn a_table_is_built_once_and_shared() {
        assert!(Arc::ptr_eq(&factory("saw_square").unwrap(), &factory("saw_square").unwrap()));
    }

    #[test]
    fn neighbouring_frames_mix_without_cancelling() {
        let mut weak = Vec::new();
        for recipe in recipes() {
            let last = (recipe.frames - 1) as f64;
            let frames: Vec<Vec<f32>> = (0..recipe.frames).map(|k| (recipe.wave)(k as f64 / last).frame()).collect();
            let power = |f: &mut dyn Iterator<Item = f32>| f.map(|v| f64::from(v * v)).sum::<f64>();
            let kept = frames
                .windows(2)
                .map(|w| {
                    let mixed = power(&mut w[0].iter().zip(&w[1]).map(|(a, b)| 0.5 * (a + b)));
                    mixed / (0.5 * (power(&mut w[0].iter().copied()) + power(&mut w[1].iter().copied())))
                })
                .fold(1.0, f64::min);
            // 0.7 is a dip of 1.5 dB halfway between two frames.
            if kept < 0.7 {
                weak.push((recipe.table.key, kept));
            }
        }
        assert!(weak.is_empty(), "power kept halfway between two frames: {weak:.2?}");
    }

    #[test]
    fn every_table_is_loud_finite_and_has_a_fundamental() {
        for table in factory_tables() {
            let table = factory(table.key).unwrap();
            for step in 0..=8 {
                let mut wave = [0.0f32; 2048];
                table.draw(step as f32 / 8.0, &mut wave);
                assert!(wave.iter().all(|v| v.is_finite() && v.abs() < 1.6), "{}", table.name());
                let rms = (wave.iter().map(|v| v * v).sum::<f32>() / 2048.0).sqrt();
                assert!((0.15..0.95).contains(&rms), "{} at {step}/8: {rms}", table.name());
                let spectrum = Sound::draw(|p| f64::from(wave[(p * 2048.0) as usize % 2048]));
                assert!(spectrum.size(1) > 0.05, "{} at {step}/8: {}", table.name(), spectrum.size(1));
            }
        }
    }

    #[test]
    fn growls_and_voices_move_a_lot_where_the_ear_listens() {
        for recipe in growl::ALL.iter().chain(vocal::ALL) {
            // The centre of gravity between 300 Hz and 4 kHz (harmonics 7 to 92 at F1), in octaves.
            let centres: Vec<f64> = (0..=32)
                .map(|k| {
                    let s = (recipe.wave)(k as f64 / 32.0);
                    let (sum, weight) = (7..92).fold((0.0, 0.0), |(s0, w0), h| {
                        let p = s.size(h).powi(2);
                        (s0 + p * (h as f64).log2(), w0 + p)
                    });
                    sum / weight
                })
                .collect();
            let range = centres.iter().fold(f64::MIN, |m, v| m.max(*v)) - centres.iter().fold(f64::MAX, |m, v| m.min(*v));
            println!("{:16} {range:.2} octaves", recipe.table.key);
            assert!(range > 0.4, "{} moves {range:.2} octaves", recipe.table.key);
        }
    }
}
