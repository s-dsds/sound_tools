//! Tiny pictures of what a layer plays: each played drum seen from the side, a drum head for
//! anything synthesized, a few bars of waveform for a sample.

use crate::doc::SourceDoc;
use drum_synth::Model;
use ui_kit::{Color, Painter, Pos, Rect};

/// The picture of a drum model, centred on `c`, `size` high and wide.
pub fn drum_glyph(p: &mut Painter, c: Pos, size: f32, model: Model, color: Color) {
    let s = size;
    let w = (s / 11.0).max(1.1);
    let at = |x: f32, y: f32| Pos::new(c.x + x * s, c.y + y * s);
    let bar = |p: &mut Painter, x: f32, y: f32, long: f32, thick: f32| {
        let r = Rect::new(c.x + (x - long * 0.5) * s, c.y + y * s - thick * 0.5, long * s, thick);
        p.rrect(r, thick * 0.5, color);
    };
    match model {
        // Seen from the front, with the beater on it.
        Model::PlayedKick => {
            p.circle_stroke(c, 0.44 * s, w, color);
            p.line(at(0.0, 0.46), at(0.0, 0.08), w, color);
            p.circle(at(0.0, 0.0), 0.13 * s, color);
        }
        // Shallow, with its wires under it.
        Model::PlayedSnare => {
            bar(p, 0.0, -0.24, 0.92, w * 1.4);
            bar(p, 0.0, 0.16, 0.92, w * 1.4);
            p.line(at(-0.4, -0.24), at(-0.4, 0.16), w, color);
            p.line(at(0.4, -0.24), at(0.4, 0.16), w, color);
            let mut zigzag = [Pos::new(0.0, 0.0); 7];
            for (i, z) in zigzag.iter_mut().enumerate() {
                *z = at(-0.3 + 0.1 * i as f32, if i % 2 == 0 { 0.3 } else { 0.42 });
            }
            p.polyline(&zigzag, w * 0.8, color);
        }
        // Deep, on its legs.
        Model::PlayedTom => {
            bar(p, 0.0, -0.36, 0.8, w * 1.4);
            bar(p, 0.0, 0.2, 0.8, w * 1.4);
            p.line(at(-0.35, -0.36), at(-0.35, 0.46), w, color);
            p.line(at(0.35, -0.36), at(0.35, 0.46), w, color);
        }
        // Two plates on a rod.
        Model::PlayedHat => {
            p.polyline(&[at(-0.46, -0.08), at(0.0, -0.22), at(0.46, -0.08)], w * 1.2, color);
            p.polyline(&[at(-0.46, 0.06), at(0.0, 0.2), at(0.46, 0.06)], w * 1.2, color);
            p.line(at(0.0, -0.46), at(0.0, 0.48), w * 0.8, color);
        }
        // One, tilted.
        Model::PlayedCymbal => {
            p.polyline(&[at(-0.48, 0.06), at(-0.06, -0.24), at(0.46, -0.3)], w * 1.4, color);
            p.line(at(-0.03, -0.2), at(0.1, 0.48), w * 0.8, color);
        }
        Model::Stick => {
            p.line(at(-0.42, 0.4), at(0.36, -0.34), w * 1.1, color);
            p.line(at(0.42, 0.4), at(-0.36, -0.34), w * 1.1, color);
            p.circle(at(0.38, -0.36), 0.09 * s, color);
            p.circle(at(-0.38, -0.36), 0.09 * s, color);
        }
        // A barrel.
        Model::HandDrum => {
            bar(p, 0.0, -0.4, 0.56, w * 1.4);
            p.polyline(&[at(-0.26, -0.4), at(-0.34, -0.08), at(-0.18, 0.44), at(0.18, 0.44), at(0.34, -0.08), at(0.26, -0.4)], w, color);
        }
        _ => {
            p.circle_stroke(c, s * 0.42, 1.4, color);
            p.circle(c, s * 0.16, color);
        }
    }
}

/// A few bars of waveform.
pub fn sample_glyph(p: &mut Painter, c: Pos, size: f32, color: Color) {
    let w = (size / 6.0).max(1.4);
    for (k, h) in [0.45f32, 1.0, 0.7, 0.35].iter().enumerate() {
        let x = c.x - size * 0.42 + k as f32 * size * 0.28;
        let bar = h * size * 0.9;
        p.rrect(Rect::new(x - w * 0.5, c.y - bar * 0.5, w, bar), w * 0.5, color);
    }
}

/// What a layer plays.
pub fn source_glyph(p: &mut Painter, c: Pos, size: f32, source: &SourceDoc, color: Color) {
    match source {
        SourceDoc::Synth(sound) => drum_glyph(p, c, size, sound.model, color),
        SourceDoc::Sample { .. } => sample_glyph(p, c, size, color),
    }
}
