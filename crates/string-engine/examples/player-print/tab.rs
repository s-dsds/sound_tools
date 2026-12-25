//! Movements as tab.

use string_engine::player::chords::note_name;
use string_engine::player::{Action, Landing, Tool};
use string_engine::Kind;

/// Characters for a beat.
const BEAT: f64 = 32.0;
const BAR: f64 = 4.0;

/// A line that things are written on at their place, or right after what is there already.
struct Row {
    label: String,
    text: String,
    filler: char,
}

impl Row {
    fn write(&mut self, at: usize, what: &str) {
        let long = self.text.chars().count();
        self.text.extend(std::iter::repeat_n(self.filler, at.saturating_sub(long)));
        self.text.push_str(what);
    }
}

pub fn write(kind: Kind, actions: &[(f64, Action)], bpm: f64, beats: f64) -> String {
    let tuning = kind.tuning();
    let n = tuning.len();
    let mut out = String::new();
    let mut fret = [0f32; 6];
    let mut damped = [true; 6];
    let mut node = [false; 6];
    let mut last_stroke = (f64::NEG_INFINITY, false);
    let mut next = 0;
    let bars = (beats / BAR).ceil() as usize;
    for bar in 0..bars {
        let row = |label: String, filler| Row { label, text: String::new(), filler };
        let mut strings: Vec<Row> = (0..n).map(|s| row(format!("{:<2}", note_name(tuning[s])), '-')).collect();
        let mut hand = row("  ".into(), ' ');
        let mut rest = row("  ".into(), ' ');
        let mut foot = row("wa".into(), ' ');
        while let Some((t, action)) = actions.get(next) {
            // To the nearest character; what is played a little before the bar belongs to it.
            let beat = t * bpm / 60.0 + 0.5 / BEAT;
            if beat >= (bar + 1) as f64 * BAR {
                break;
            }
            next += 1;
            let at = ((beat - bar as f64 * BAR) * BEAT).max(0.0) as usize;
            let show = |f: f32| format!("{}", (f * 10.0).round() / 10.0);
            match *action {
                Action::Stop { string, fret: to, how, .. } => {
                    let s = string as usize;
                    let text = match how {
                        Landing::Set => None,
                        Landing::Hammer(_) => Some("h"),
                        Landing::Pull(_) => Some("p"),
                        Landing::Slide(_) if to < fret[s] => Some("\\"),
                        Landing::Slide(_) => Some("/"),
                    };
                    if let Some(sign) = text {
                        strings[s].write(at, &format!("{sign}{}", show(to)));
                    }
                    (fret[s], damped[s], node[s]) = (to, false, false);
                }
                Action::Damp { string, .. } => {
                    let s = string as usize;
                    // Said with its strike if one follows at once.
                    let struck = actions[next..].iter().take_while(|a| a.0 - t < 1e-4).any(|a| matches!(a.1, Action::Strike { string: o, .. } if o == string));
                    if !damped[s] && !struck {
                        strings[s].write(at, ".");
                    }
                    (damped[s], node[s]) = (true, false);
                }
                Action::Touch { string, node: to } => node[string as usize] = to != 0.0,
                Action::Push { string, .. } => strings[string as usize].write(at, "b"),
                Action::Strike { string, strike } => {
                    let s = string as usize;
                    let text = match (strike.tool, damped[s], node[s]) {
                        (Tool::Palm, ..) => "X".into(),
                        (_, true, _) => "x".into(),
                        (_, _, true) => format!("<{}>", show(fret[s])),
                        _ => show(fret[s]),
                    };
                    strings[s].write(at, &text);
                    // One sign for a stroke over many strings.
                    if t - last_stroke.0 > 0.02 || last_stroke.1 != strike.up {
                        let way = if strike.up { '^' } else { 'v' };
                        hand.write(at, &format!("{way}{}", (strike.strength * 9.99) as u8));
                    }
                    last_stroke = (*t, strike.up);
                }
                Action::Bow { string, force, .. } => {
                    if force > 0.0 {
                        strings[string as usize].write(at, &format!("={}", show(fret[string as usize])));
                    }
                }
                Action::Knock { place, strength } => rest.write(at, &format!("knock({place:.1},{strength:.1})")),
                Action::Splash { .. } => rest.write(at, "splash"),
                Action::Throw { on } => rest.write(at, if on { "echo[" } else { "]" }),
                Action::Foot { to, .. } => foot.write(at, &format!("{:02}", (to * 99.0) as u8)),
                Action::Bend { .. } | Action::Vibrato { .. } | Action::Palm { .. } => {}
            }
        }
        let width = (BAR * BEAT) as usize;
        let mut ruler = row("  ".into(), ' ');
        for i in 0..16 {
            let sign = ["1", "e", "&", "a"][i % 4];
            ruler.write(i * 8, &if i % 4 == 0 { (i / 4 + 1).to_string() } else { sign.into() });
        }
        for line in std::iter::once(&mut ruler).chain(strings.iter_mut().rev()).chain([&mut hand, &mut rest, &mut foot]) {
            if line.filler == ' ' && line.text.is_empty() {
                continue;
            }
            line.write(width, "");
            let edge = if line.filler == '-' { "|" } else { " " };
            out.push_str(format!("{}{edge}{}{edge}\n", line.label, line.text).trim_end());
            out.push('\n');
        }
        out.push('\n');
    }
    out
}
