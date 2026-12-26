//! A break, as it is made: a drummer plays two bars, they are recorded, cut into eighths and played
//! back from pads four semitones up, in another order. The room of the recording goes faster too, and
//! every cut is heard, which is what that music is made of.

use super::feel::{Feel, Marks};
use super::{perform, Desk};
use crate::sound::{frames, Sound, RATE};
use pads_engine::{Controls, Kit, Layer, Pad, Source};
use sample_kit::SampleData;
use std::sync::Arc;

/// How much faster a recording runs that is played this many semitones up.
const UP: f32 = 4.0;
/// Pieces of the two bars, and the pad that only stops what sounds.
const PIECES: usize = 16;
const STOP: usize = PIECES;

pub struct Break {
    /// What the drummer plays, as bars 0 and 1.
    pub rows: Vec<(usize, Marks)>,
    /// (beat, piece from 0 or [`STOP`], force), in order.
    cuts: Vec<(f64, usize, f32)>,
}

impl Break {
    pub fn new(rows: Vec<(usize, Marks)>) -> Self {
        Self { rows, cuts: Vec::new() }
    }

    /// Bars from `from` on, eighth by eighth: a number starts that piece (from 1), `.` lets run what
    /// runs, `-` stops it; `5/5` are two within an eighth.
    pub fn chop(mut self, from: usize, order: &str) -> Result<Self, String> {
        let words: Vec<&str> = order.split_whitespace().filter(|w| *w != "|").collect();
        if words.len() % 8 != 0 {
            return Err(format!("not whole bars of eighths: {order}"));
        }
        for (i, word) in words.iter().enumerate() {
            let parts: Vec<&str> = word.split('/').collect();
            for (k, part) in parts.iter().enumerate() {
                let beat = 4.0 * from as f64 + 0.5 * (i as f64 + k as f64 / parts.len() as f64);
                let piece = match *part {
                    "." => continue,
                    "-" => STOP,
                    n => n.parse::<usize>().ok().filter(|n| (1..=PIECES).contains(n)).ok_or(format!("{word:?} is no piece"))? - 1,
                };
                // Pieces repeated within an eighth build up.
                let force = if parts.len() > 1 { 0.8 + 0.2 * k as f32 / (parts.len() - 1) as f32 } else { 1.0 };
                self.cuts.push((beat, piece, force));
            }
        }
        Ok(self)
    }

    /// The recording, played at `bpm` from the beat `from` on.
    pub fn render(&self, desk: &Desk, feel: &Feel, bpm: f64, from: f64, length: usize, seed: u32) -> Sound {
        if self.cuts.is_empty() {
            return [vec![0.0; length], vec![0.0; length]];
        }
        let own = bpm / 2f64.powf(f64::from(UP) / 12.0);
        let second = 60.0 / own;
        // Played three times and a bit: what rings from one time into the next belongs to it, and a
        // piece that runs over the end finds the beginning.
        let rows: Vec<(usize, Marks)> = self
            .rows
            .iter()
            .map(|(pad, marks)| (*pad, (0..4).flat_map(|n| marks.iter().map(move |w| { let mut w = *w; w.beat += 8.0 * f64::from(n); w })).collect()))
            .collect();
        let played = perform(&desk.kit, desk.controls, &feel.play(&rows, &[], own, seed), frames(28.0 * second));
        // The needle goes down just before the beat, or the first stroke would lose its edge.
        let start = frames(8.0 * second - 0.004);
        let data = Arc::new(SampleData::new(played.iter().map(|s| s[start..].to_vec()).collect(), RATE));

        let mut kit = Kit::new();
        for (i, pad) in kit.pads.iter_mut().enumerate().take(PIECES + 1) {
            *pad = Pad::new().with("cut", 1.0).with("cut_by", 1.0).with("send", 0.0);
            if i < PIECES {
                let source = Source::slice(Some(Arc::clone(&data)), frames(0.5 * second * i as f64) as u32, u32::MAX);
                *pad = std::mem::take(pad).with_layer(Layer::new(source).with("tune", UP));
            }
        }
        let cuts: Vec<_> = self
            .cuts
            .iter()
            .filter(|c| c.0 >= from)
            .map(|c| (((c.0 - from) * 60.0 / bpm - 0.003).max(0.0), c.1, c.2))
            .collect();
        perform(&Arc::new(kit), Controls { volume: 1.0, room: 0.0, humanize: 0.0, ..desk.controls }, &cuts, length)
    }
}
