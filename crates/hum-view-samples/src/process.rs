//! The edits of a sound, as values: a command makes one, it can run on another thread, and it can be done again.

use sample_ops::clicks::{repair_clicks, Click};
use sample_ops::level::{self, Curve, Over};
use sample_ops::rate::{self, Dither, Edges};
use sample_ops::stretch::{self, Material};
use sample_ops::{edit, find, repair, to_db, Cancelled, Channels, Progress, Sound};
use std::ops::Range;
use std::sync::Arc;

/// How a sound is made longer or shorter without changing its pitch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Clean(Material),
    /// The old samplers' way, in pieces of so many milliseconds.
    Cycles(u32),
}

impl Way {
    pub const ALL: [Way; 6] = [
        Way::Clean(Material::Music),
        Way::Clean(Material::Voice),
        Way::Clean(Material::Drums),
        Way::Cycles(20),
        Way::Cycles(40),
        Way::Cycles(80),
    ];

    pub fn next(self) -> Self {
        let at = Self::ALL.iter().position(|way| *way == self).map_or(0, |at| at + 1);
        Self::ALL[at % Self::ALL.len()]
    }

    pub fn name(self) -> String {
        match self {
            Way::Clean(Material::Music) => "music".into(),
            Way::Clean(Material::Voice) => "voice".into(),
            Way::Clean(Material::Drums) => "drums".into(),
            Way::Cycles(ms) => format!("cycles {ms} ms"),
        }
    }
}

/// The curves a fade can have, in the order the key goes through them.
pub const CURVES: [(Curve, &str); 5] = [
    (Curve::Linear, "line"),
    (Curve::EqualPower, "equal power"),
    (Curve::Smooth, "smooth"),
    (Curve::Exponential, "slow, then fast"),
    (Curve::Logarithmic, "fast, then slow"),
];

#[derive(Clone, Debug, PartialEq)]
pub enum Process {
    /// Percent of the level there is, clipping hard: the distorted kick.
    Amplify(f64),
    Gain(f64),
    /// To a peak in dB.
    Normalise(f64),
    FadeIn(Curve),
    FadeOut(Curve),
    Silence,
    Reverse,
    Invert,
    RemoveDc,
    SwapChannels,
    ToMono,
    ToStereo,
    Bits(u32),
    /// Another sample rate; it sounds the same.
    Rate(f64),
    /// Semitones, like a record at another speed.
    Pitch(f64),
    /// Semitones at the same length.
    Shift(f64, Way),
    /// So many times as long.
    Stretch(f64, Way),
    /// Until it lasts so many seconds.
    Fit(f64, Way),
    Cut,
    Delete,
    Crop,
    InsertSilence(f64),
    Paste(Arc<Sound>),
    PasteOver(Arc<Sound>),
    Mix(Arc<Sound>),
    /// Redraws the range from what is around it.
    Repair,
    RepairClicks(Vec<Click>),
    /// Milliseconds of the loop's end that fade into what leads up to its start.
    CrossfadeLoop(f64),
    CutBeforeLoop,
    CutAfterLoop,
    /// The pencil.
    Draw(Channels, Vec<(usize, f32)>),
}

/// What came of an edit besides the sound.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// Where that is now what the edit worked on.
    pub range: Range<usize>,
    /// Something worth telling: how much louder it became.
    pub said: Option<String>,
}

impl Process {
    /// For the undo list.
    pub fn label(&self) -> String {
        match self {
            Process::Amplify(percent) => format!("Amplify {percent:.0} %"),
            Process::Gain(db) => format!("Gain {db:+.1} dB"),
            Process::Normalise(_) => "Normalise".into(),
            Process::FadeIn(_) => "Fade in".into(),
            Process::FadeOut(_) => "Fade out".into(),
            Process::Silence => "Silence".into(),
            Process::Reverse => "Reverse".into(),
            Process::Invert => "Invert".into(),
            Process::RemoveDc => "Remove DC".into(),
            Process::SwapChannels => "Swap channels".into(),
            Process::ToMono => "To mono".into(),
            Process::ToStereo => "To stereo".into(),
            Process::Bits(bits) => format!("Reduce to {bits} bits"),
            Process::Rate(rate) => format!("Resample to {rate:.0} Hz"),
            Process::Pitch(by) => format!("Speed {by:+.2} semitones"),
            Process::Shift(by, _) => format!("Pitch {by:+.2} semitones"),
            Process::Stretch(..) | Process::Fit(..) => "Time-stretch".into(),
            Process::Cut => "Cut sound".into(),
            Process::Delete => "Delete sound".into(),
            Process::Crop => "Crop".into(),
            Process::InsertSilence(_) => "Insert silence".into(),
            Process::Paste(_) => "Paste sound".into(),
            Process::PasteOver(_) => "Paste over".into(),
            Process::Mix(_) => "Mix paste".into(),
            Process::Repair => "Repair click".into(),
            Process::RepairClicks(clicks) if clicks.len() == 1 => "Repair click".into(),
            Process::RepairClicks(clicks) => format!("Repair {} clicks", clicks.len()),
            Process::CrossfadeLoop(_) => "Crossfade loop".into(),
            Process::CutBeforeLoop => "Cut before the loop".into(),
            Process::CutAfterLoop => "Cut after the loop".into(),
            Process::Draw(..) => "Draw samples".into(),
        }
    }

    /// Goes to the cursor when nothing is selected, not over everything.
    pub fn at_cursor(&self) -> bool {
        matches!(self, Process::InsertSilence(_) | Process::Paste(_) | Process::PasteOver(_) | Process::Mix(_))
    }

    /// Always about the whole sound or a place of its own, whatever is selected: the selection stays.
    pub fn keeps_selection(&self) -> bool {
        matches!(self, Process::RepairClicks(_) | Process::CrossfadeLoop(_) | Process::Draw(..))
    }

    /// Can be done to something else by the key for "again".
    pub fn repeats(&self) -> bool {
        !matches!(self, Process::RepairClicks(_) | Process::Draw(..) | Process::CutBeforeLoop | Process::CutAfterLoop)
    }

    /// About how many times the work of a simple gain it is.
    pub fn weight(&self) -> usize {
        match self {
            Process::Stretch(..) | Process::Fit(..) | Process::Shift(..) => 16,
            Process::Rate(_) | Process::Pitch(_) | Process::Repair => 8,
            _ => 1,
        }
    }

    pub fn apply(&self, sound: &mut Sound, range: Range<usize>, progress: Progress) -> Result<Outcome, Cancelled> {
        const ALL: Channels = Channels::ALL;
        let range = sound.clamp(range);
        let at = range.start;
        let mut said = None;
        let mut now = range.clone();
        match self {
            Process::Amplify(percent) => level::gain(sound, range, ALL, to_db(percent / 100.0), Over::Clip),
            Process::Gain(db) => level::gain(sound, range, ALL, *db, Over::Clip),
            Process::Normalise(db) => {
                let by = level::normalise_peak(sound, range, ALL, *db);
                said = Some(format!("{by:+.1} dB"));
            }
            Process::FadeIn(curve) => level::fade_in(sound, range, ALL, *curve),
            Process::FadeOut(curve) => level::fade_out(sound, range, ALL, *curve),
            Process::Silence => level::silence(sound, range, ALL),
            Process::Reverse => edit::reverse(sound, range, ALL),
            Process::Invert => level::invert(sound, range, ALL),
            Process::RemoveDc => {
                let off = level::remove_dc(sound, range, ALL);
                said = Some(format!("The offset was {:.2} % of full level", off.abs() * 100.0));
            }
            Process::SwapChannels => edit::swap_channels(sound, range),
            Process::ToMono => edit::to_mono(sound, edit::Mono::Mix),
            Process::ToStereo => edit::to_stereo(sound),
            Process::Bits(bits) => rate::reduce_bits(sound, range, ALL, *bits, Dither::None),
            Process::Rate(rate) => {
                let by = rate / sound.sample_rate;
                rate::resample(sound, *rate, Edges::Silence, progress)?;
                let moved = |frame: usize| ((frame as f64 * by).round() as usize).min(sound.frames());
                now = moved(range.start)..moved(range.end);
            }
            Process::Pitch(by) => now.end = at + rate::change_pitch(sound, range, *by, Edges::Silence, progress)?,
            Process::Shift(by, Way::Clean(material)) => stretch::shift_pitch(sound, range, *by, *material, progress)?,
            Process::Shift(by, way @ Way::Cycles(_)) => {
                // Longer in cycles, then faster by as much.
                let long = (range.len() as f64 * 2f64.powf(by / 12.0)).round() as usize;
                lengthen(sound, range, long, *way, progress)?;
                now.end = at + rate::change_pitch(sound, at..at + long, *by, Edges::Silence, progress)?;
            }
            Process::Stretch(times, way) => {
                let long = ((range.len() as f64 * times).round() as usize).max(1);
                lengthen(sound, range, long, *way, progress)?;
                now.end = at + long;
            }
            Process::Fit(seconds, way) => {
                let long = ((seconds * sound.sample_rate).round() as usize).max(1);
                lengthen(sound, range, long, *way, progress)?;
                now.end = at + long;
            }
            Process::Cut | Process::Delete => {
                edit::delete(sound, range);
                now.end = at;
            }
            Process::Crop => {
                edit::crop(sound, range);
                now = sound.all();
            }
            Process::InsertSilence(seconds) => {
                let frames = (seconds * sound.sample_rate).round() as usize;
                edit::insert_silence(sound, at, frames);
                now = at..at + frames;
            }
            Process::Paste(piece) if range.is_empty() => now = edit::insert(sound, at, piece),
            Process::Paste(piece) => now = edit::replace(sound, range, piece),
            Process::PasteOver(piece) => {
                let frames = edit::fitted(piece, sound).frames();
                let end = (at + frames).min(sound.frames());
                now = edit::replace(sound, at..end, piece);
            }
            Process::Mix(piece) => now = edit::mix(sound, at, piece, 0.0),
            Process::Repair => repair::repair(sound, range, ALL),
            Process::RepairClicks(clicks) => repair_clicks(sound, clicks),
            Process::CrossfadeLoop(ms) => {
                if let Some(turn) = sound.marks.loops.first().map(|l| l.start..l.end) {
                    let wanted = (ms / 1000.0 * sound.sample_rate).round() as usize;
                    let faded = find::crossfade_loop(sound, turn, wanted);
                    said = Some(match faded {
                        0 => "The loop starts too early to be faded".into(),
                        n => format!("Faded over {:.1} ms", n as f64 / sound.sample_rate * 1000.0),
                    });
                }
            }
            Process::CutBeforeLoop | Process::CutAfterLoop => {
                if let Some(turn) = sound.marks.loops.first().copied() {
                    let away = if *self == Process::CutBeforeLoop { 0..turn.start } else { turn.end..sound.frames() };
                    edit::delete(sound, away);
                }
                now = 0..0;
            }
            Process::Draw(channels, path) => _ = repair::draw(sound, *channels, path),
        }
        progress(1.0);
        Ok(Outcome { range: now, said })
    }
}

fn lengthen(sound: &mut Sound, range: Range<usize>, frames: usize, way: Way, progress: Progress) -> Result<(), Cancelled> {
    match way {
        Way::Clean(material) => stretch::stretch(sound, range, frames, material, progress),
        Way::Cycles(ms) => {
            let cycle = (f64::from(ms) / 1000.0 * sound.sample_rate) as usize;
            stretch::stretch_cyclic(sound, range, frames, cycle, cycle / 8);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sample_ops::{Loop, LoopKind};

    fn ramp(frames: usize) -> Sound {
        Sound::new(vec![(0..frames).map(|i| i as f32 / frames as f32).collect()], 1000.0)
    }

    fn done(process: Process, sound: &mut Sound, range: Range<usize>) -> Range<usize> {
        process.apply(sound, range, &|_| true).unwrap().range
    }

    #[test]
    fn the_amplifier_counts_in_percent_and_cuts_off_flat() {
        let mut s = Sound::new(vec![vec![0.1, 0.2, 0.5, -0.5]], 1000.0);
        done(Process::Amplify(400.0), &mut s, 0..4);
        let near = s.channels[0].iter().zip([0.4, 0.8, 1.0, -1.0]).all(|(a, b)| (a - b).abs() < 1e-6);
        assert!(near, "{:?}", s.channels);
    }

    #[test]
    fn every_edit_says_where_its_piece_is_afterwards() {
        let clip = Arc::new(ramp(50));
        let way = Way::Clean(Material::Drums);
        for (process, frames, range) in [
            (Process::Reverse, 1000, 100..300),
            (Process::Delete, 800, 100..100),
            (Process::Crop, 200, 0..200),
            (Process::InsertSilence(0.1), 1100, 100..200),
            (Process::Paste(clip.clone()), 850, 100..150),
            (Process::PasteOver(clip.clone()), 1000, 100..150),
            (Process::Mix(clip), 1000, 100..150),
            (Process::Stretch(2.0, way), 1200, 100..500),
            (Process::Stretch(0.5, Way::Cycles(20)), 900, 100..200),
            (Process::Fit(0.5, way), 1300, 100..600),
            (Process::Pitch(12.0), 900, 100..200),
            (Process::Shift(12.0, way), 1000, 100..300),
            (Process::Shift(12.0, Way::Cycles(20)), 1000, 100..300),
            (Process::Rate(2000.0), 2000, 200..600),
        ] {
            let mut s = ramp(1000);
            assert_eq!(done(process.clone(), &mut s, 100..300), range, "{}", process.label());
            assert_eq!(s.frames(), frames, "{}", process.label());
        }
    }

    #[test]
    fn a_paste_goes_in_at_the_cursor_and_takes_the_place_of_a_selection() {
        let piece = Arc::new(Sound::new(vec![vec![9.0, 9.0]], 1000.0));
        let mut s = Sound::new(vec![vec![1.0, 2.0, 3.0]], 1000.0);
        done(Process::Paste(piece.clone()), &mut s, 1..1);
        assert_eq!(s.channels[0], [1.0, 9.0, 9.0, 2.0, 3.0]);
        done(Process::Paste(piece), &mut s, 0..4);
        assert_eq!(s.channels[0], [9.0, 9.0, 3.0]);
    }

    #[test]
    fn what_is_before_or_after_the_loop_can_go() {
        let mut s = ramp(100);
        s.marks.loops = vec![Loop { start: 20, end: 70, kind: LoopKind::Forward }];
        done(Process::CutAfterLoop, &mut s, 0..100);
        done(Process::CutBeforeLoop, &mut s, 0..100);
        assert_eq!((s.frames(), s.channels[0][0]), (50, 0.2));
        assert_eq!((s.marks.loops[0].start, s.marks.loops[0].end), (0, 50));
    }

    #[test]
    fn the_ways_to_stretch_go_round() {
        let mut way = Way::ALL[0];
        Way::ALL.iter().for_each(|_| way = way.next());
        assert_eq!(way, Way::ALL[0]);
    }
}
