//! What somebody does at the desk, as text: `throw 4..5, drop 8..12, kick 10, hand1 0..4 0..1`.
#![allow(dead_code)]

use string_engine::render::Move;

/// Shorter words for what one grabs most. Throw is one by itself.
const SHORT: [(&str, &str); 6] = [
    ("drop", "desk_drop"), ("hold", "desk_hold"), ("kick", "desk_kick"), ("hand1", "desk_hand1"), ("hand2", "desk_hand2"),
    ("input", "desk_input"),
];
/// Seconds from one value to the next on a way.
const STEP: f64 = 0.01;

fn span(text: &str) -> Result<(f64, f64), String> {
    let number = |t: &str| t.parse::<f64>().map_err(|_| format!("{t:?} is not a number"));
    let (from, to) = text.split_once("..").unwrap_or((text, text));
    Ok((number(from)?, number(to)?))
}

/// Things are parted by commas. `throw 4..5` presses a pad from second 4 to second 5, `kick 10` for a tenth of a
/// second. `hand1 2..4 0..1` moves something from 0 to 1 on the way, and `rig_a_mix 3 0.5` sets it once, by its
/// parameter's key.
pub fn read(text: &str) -> Result<Vec<Move>, String> {
    let mut all = Vec::new();
    for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let words: Vec<&str> = part.split_whitespace().collect();
        let (name, when) = (words[0], span(words.get(1).ok_or_else(|| format!("{part:?}: when?"))?)?);
        let key = SHORT.iter().find(|s| s.0 == name).map_or(name, |s| s.1);
        if string_engine::params::index_of(key).is_none() {
            return Err(format!("there is no {name}"));
        }
        let Some(way) = words.get(2) else {
            let end = if when.1 > when.0 { when.1 } else { when.0 + 0.1 };
            all.extend([Move::new(when.0, key, 1.0), Move::new(end, key, 0.0)]);
            continue;
        };
        let way = span(way)?;
        let steps = ((when.1 - when.0) / STEP).max(0.0).ceil() as usize;
        for i in 0..=steps {
            let x = if steps == 0 { 1.0 } else { i as f64 / steps as f64 };
            all.push(Move::new(when.0 + x * (when.1 - when.0), key, (way.0 + x * (way.1 - way.0)) as f32));
        }
    }
    Ok(all)
}
