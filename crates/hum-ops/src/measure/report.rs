//! All that can be said about one sound.

use super::words::{db, lufs, time};
use super::{level, note_name, Grid, Loudness, Peaks, Spectrum, Tilt, BANDS};
use sample_ops::Sound;

/// Most of what is called bass; what small speakers play begins above it.
const LOW: f64 = 120.0;
/// True peak that leaves room for what a converter or an encoder adds.
pub const SAFE_PEAK: f64 = -1.0;
const ALL: (f64, f64) = (20.0, 20_000.0);
/// Where width is heard as width.
const WIDE: (f64, f64) = (200.0, 8000.0);
/// Less of the sides than this is next to mono.
const NARROW: f64 = 0.05;

#[derive(Clone, Debug)]
pub struct Report {
    pub seconds: f64,
    pub sample_rate: f64,
    pub loudness: Loudness,
    pub peaks: Peaks,
    pub spectrum: Spectrum,
    pub grid: Grid,
    /// Level of the last hundredth of a second.
    end: f64,
    stereo: bool,
}

impl Report {
    pub fn of(sound: &Sound) -> Self {
        let (channels, rate) = (&sound.channels[..sound.channels.len().min(2)], sound.sample_rate);
        let last = sound.frames().saturating_sub((rate * 0.01) as usize);
        let ends = channels.iter().map(|channel| &channel[last..]);
        let power = |x: &[f32]| x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len().max(1) as f64;
        Self {
            seconds: sound.duration(),
            sample_rate: rate,
            loudness: Loudness::of(channels, rate),
            peaks: Peaks::of(channels),
            spectrum: Spectrum::of(channels, rate),
            grid: Grid::of(channels, rate),
            end: level(ends.map(power).fold(0.0, f64::max)),
            stereo: channels.len() > 1,
        }
    }

    /// None for silence.
    pub fn tilt(&self) -> Option<Tilt> {
        Tilt::of(&self.spectrum)
    }

    /// How much of the sound between 200 Hz and 8 kHz is at the sides, 0 to 1.
    pub fn side(&self) -> Option<f64> {
        self.spectrum.side_share(WIDE.0, WIDE.1).filter(|_| self.stereo)
    }

    pub fn is_silent(&self) -> bool {
        level(self.peaks.power.iter().copied().fold(0.0, f64::max)) < -90.0
    }

    /// How far the loudest peak stands out over the loudness (PLR): small is squashed flat, large is all hits.
    pub fn crest(&self) -> Option<f64> {
        self.loudness.integrated().map(|loudness| self.peaks.true_peak_db() - loudness)
    }

    /// The band with most in it.
    pub fn main_band(&self) -> usize {
        let bands = self.spectrum.bands();
        (0..bands.len()).max_by(|a, b| bands[*a].total_cmp(&bands[*b])).unwrap_or(0)
    }

    pub fn loudness_line(&self) -> String {
        let mut line = format!("loudness  {} LUFS", lufs(self.loudness.integrated()));
        if let Some(range) = self.loudness.range() {
            line += &format!("   range {range:.1} LU");
        }
        if let (Some(loudest), true) = (self.loudness.short_term(), self.seconds >= 6.0) {
            line += &format!("   loudest 3 s {loudest:.1} (PLR {:.1})", ((self.peaks.true_peak_db() - loudest) * 10.0).round() / 10.0 + 0.0);
        }
        line += &format!("   true peak {} dBTP", db(self.peaks.true_peak_db()));
        if let Some(crest) = self.crest() {
            line += &format!(" (PLR {:.1} dB: so far above the loudness)", (crest * 10.0).round() / 10.0 + 0.0);
        }
        line + &format!("   clipped samples {}", self.peaks.clipped)
    }

    pub fn balance_line(&self) -> String {
        let bands = BANDS.iter().zip(self.spectrum.bands()).map(|((name, ..), level)| format!("{name} {}", db(level)));
        format!("balance   {} dB", bands.collect::<Vec<_>>().join(" | "))
    }

    /// `tilt      -1.4 dB per octave, 2.5 kHz stands out by 4.0 dB`
    pub fn tilt_line(&self) -> Option<String> {
        self.tilt().map(|tilt| format!("tilt      {}", tilt.words()))
    }

    pub fn stereo_line(&self) -> String {
        if !self.stereo {
            return "stereo    a mono sound".to_owned();
        }
        let word = |value: Option<f64>| value.map_or("one side silent".to_owned(), |value| format!("{value:.2}"));
        let all = word(self.spectrum.correlation(ALL.0, ALL.1));
        let power = |from, to| level(self.spectrum.power(from, to));
        let has_lows = power(ALL.0, LOW) > power(ALL.0, ALL.1) - 40.0;
        let low = if has_lows { word(self.spectrum.correlation(ALL.0, LOW)) } else { "nothing".to_owned() };
        let side = level(self.peaks.power[1]) - level(self.peaks.power[0]);
        let side = match side {
            _ if side.abs() < 0.3 => "in the middle".to_owned(),
            _ if side > 0.0 => format!("{side:.1} dB more on the right"),
            _ => format!("{:.1} dB more on the left", -side),
        };
        let wide = self.side().map(|side| format!("sides {:.0} % of 200 Hz to 8 kHz, ", side * 100.0)).unwrap_or_default();
        format!("stereo    {wide}correlation {all}, below 120 Hz {low}, {side}")
    }

    /// `55.0 Hz (A-2) -12.0 dB, ...`
    pub fn partials(&self, count: usize) -> String {
        let partials = self.spectrum.partials(count);
        let words = partials.iter().map(|partial| format!("{:.1} Hz ({}) {} dB", partial.hz, note_name(partial.hz), db(partial.level)));
        words.collect::<Vec<_>>().join(", ")
    }

    /// Peaks that will not survive a sound card or a file. `place` names a time in seconds.
    pub fn too_loud(&self, place: &dyn Fn(f64) -> String) -> Option<String> {
        let peak = self.peaks.true_peak_db();
        if let Some(first) = self.peaks.first_clip {
            let (count, at) = (self.peaks.clipped, place(first as f64 / self.sample_rate));
            let by = (peak - SAFE_PEAK).max(1.0);
            return Some(format!("clips: {count} samples at or over full scale, first at {at}; turn it down by {by:.1} dB"));
        }
        let by = peak - SAFE_PEAK;
        (by > 0.05).then(|| format!("true peak {peak:.1} dB: turn it down by {by:.1} dB to stay below {SAFE_PEAK:.0}"))
    }

    /// What is wrong with the sound itself, whatever it is part of and however loud it is.
    pub fn faults(&self) -> Vec<String> {
        if self.is_silent() {
            return vec!["nothing is heard at all".to_owned()];
        }
        let mut faults = Vec::new();
        let powers: Vec<f64> = self.peaks.power.iter().map(|power| level(*power)).collect();
        if let [left, right] = powers[..] {
            if (left - right).abs() > 40.0 {
                faults.push(format!("the {} side is silent", if left < right { "left" } else { "right" }));
            }
        }
        if let Some(offset) = self.peaks.offset.iter().copied().find(|offset| offset.abs() > 0.003) {
            faults.push(format!("the wave sits {:.1} % off the middle (DC): it costs headroom and clicks at the ends", offset * 100.0));
        }
        if self.spectrum.correlation(ALL.0, ALL.1).is_some_and(|correlation| correlation < -0.2) {
            faults.push("the two sides cancel each other in mono: turn one of them around, or make it narrower".to_owned());
        }
        let low_matters = level(self.spectrum.power(ALL.0, LOW)) > level(self.spectrum.power(ALL.0, ALL.1)) - 12.0;
        if let Some(low) = self.spectrum.correlation(ALL.0, LOW).filter(|low| *low < 0.7 && low_matters) {
            faults.push(format!("the bass is wide (correlation {low:.2} below 120 Hz): it is weak on big systems and in mono"));
        }
        faults
    }

    /// The sound still goes on where it ends.
    pub fn cut_off(&self) -> Option<String> {
        (self.end > -50.0 && !self.is_silent())
            .then(|| format!("the sound is cut off at its end, still at {} dB: give it more tail, or let it fade", db(self.end)))
    }

    /// For something that is meant to be heard as bass: whether small speakers have any of it.
    pub fn only_for_large_speakers(&self) -> Option<String> {
        let (low, rest) = (level(self.spectrum.power(ALL.0, 80.0)), level(self.spectrum.power(100.0, ALL.1)));
        let partial = self.spectrum.partials(1).first().copied()?;
        (rest < low - 20.0 && partial.hz < 65.0).then(|| {
            let name = note_name(partial.hz);
            format!(
                "its strongest partial is {:.1} Hz ({name}) and there is next to nothing above 100 Hz: small speakers will not play it; \
                 some drive, or a quiet layer an octave or two up, makes it heard",
                partial.hz
            )
        })
    }

    /// The picture of the whole: too dark, too bright, no bass.
    pub fn balance_words(&self) -> Vec<String> {
        let [sub, bass, low_mid, high_mid, high] = self.spectrum.bands();
        let low = sub.max(bass);
        let mut words = Vec::new();
        if high < low - 30.0 && high_mid < low - 20.0 {
            words.push(format!("dull: the highs are {:.0} dB below the bass", low - high));
        }
        if high.max(high_mid) > low + 3.0 {
            words.push(format!("thin and sharp: 1 to 20 kHz has {:.0} dB more than the bass", high.max(high_mid) - low));
        }
        if low_mid > low + 4.0 && low_mid > high_mid + 6.0 {
            words.push("muddy or boxed in: 250 Hz to 1 kHz is louder than all the rest".to_owned());
        }
        words.extend(self.tilt().and_then(|tilt| tilt.warning()));
        if let Some(side) = self.side().filter(|side| *side < NARROW) {
            words.push(format!("nearly mono: {:.0} % of it is at the sides; pan some machines, or send them to a wide room", side * 100.0));
        }
        words
    }

    /// `12.50 s, 48000 Hz, stereo`.
    pub fn size(&self) -> String {
        format!("{}, {} Hz, {}", time(self.seconds), self.sample_rate.round(), if self.stereo { "stereo" } else { "mono" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pool::stage::{sine, RATE};

    fn faults(sound: &Sound) -> String {
        let report = Report::of(sound);
        report.too_loud(&|seconds| format!("{seconds:.1} s")).into_iter().chain(report.faults()).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn a_plain_tone_has_no_faults_and_reads_as_what_it_is() {
        let report = Report::of(&sine(1000.0, -20.0, 10.0));
        assert_eq!((report.faults(), report.too_loud(&|_| String::new())), (Vec::new(), None));
        assert_eq!(
            report.loudness_line(),
            "loudness  -20.0 LUFS   range 0.0 LU   loudest 3 s -20.0 (PLR 0.0)   true peak -20.0 dBTP (PLR 0.0 dB: so far above the loudness)   clipped samples 0"
        );
        assert!(Report::of(&sine(440.0, -20.0, 2.0)).balance_line().contains("| low mid 250-1k -20.0 |"));
        assert_eq!(report.stereo_line(), "stereo    sides 0 % of 200 Hz to 8 kHz, correlation 1.00, below 120 Hz nothing, in the middle");
        assert_eq!(report.partials(2), "1000.0 Hz (B-6 +21c) -20.0 dB");
    }

    #[test]
    fn each_fault_is_named() {
        assert_eq!(faults(&Sound::new(vec![vec![0.0; 1000]; 2], RATE)), "nothing is heard at all");
        let loud = faults(&sine(100.0, 3.0, 1.0));
        assert!(loud.starts_with("clips: ") && loud.contains("first at 0.0 s") && loud.contains("down by 4.0 dB"), "{loud}");
        assert!(faults(&sine(100.0, -0.5, 1.0)).contains("true peak -0.5 dB"));
        let mut sound = sine(1000.0, -20.0, 1.0);
        sound.channels[1].fill(0.0);
        assert_eq!(faults(&sound), "the right side is silent");
        let mut sound = sine(1000.0, -20.0, 1.0);
        sound.channels[1].iter_mut().for_each(|v| *v = -*v);
        assert!(faults(&sound).contains("cancel each other"));
        let mut sound = sine(1000.0, -20.0, 1.0);
        sound.channels.iter_mut().flatten().for_each(|v| *v += 0.05);
        assert!(faults(&sound).contains("5.0 % off the middle"), "{}", faults(&sound));
        let (left, right) = (sine(50.0, -10.0, 2.0), sine(57.0, -10.0, 2.0));
        let wide = Sound::new(vec![left.channels[0].clone(), right.channels[0].clone()], RATE);
        assert!(faults(&wide).contains("the bass is wide"), "{}", faults(&wide));
    }

    #[test]
    fn a_tail_that_is_cut_off_and_a_bass_too_low_are_told() {
        assert!(Report::of(&sine(100.0, -20.0, 1.003)).cut_off().is_some());
        let mut faded = sine(100.0, -20.0, 1.0);
        faded.channels.iter_mut().for_each(|channel| channel.extend([0.0; 4800]));
        assert!(Report::of(&faded).cut_off().is_none());
        assert!(Report::of(&sine(36.7, -10.0, 2.0)).only_for_large_speakers().unwrap().contains("36.7 Hz (D-2)"));
        assert!(Report::of(&sine(110.0, -10.0, 2.0)).only_for_large_speakers().is_none());
    }

    #[test]
    fn a_dull_and_a_thin_sound_are_called_so() {
        assert!(Report::of(&sine(80.0, -10.0, 2.0)).balance_words()[0].starts_with("dull"));
        assert!(Report::of(&sine(6000.0, -10.0, 2.0)).balance_words()[0].starts_with("thin"));
        assert!(Report::of(&sine(500.0, -10.0, 2.0)).balance_words()[0].starts_with("muddy"));
    }

    #[test]
    fn scraps_and_nonsense_do_no_harm() {
        for channels in [vec![], vec![vec![]], vec![vec![0.5]], vec![vec![f32::NAN; 100]], vec![vec![0.1; 20]; 3]] {
            let report = Report::of(&Sound::new(channels, RATE));
            let _ = (report.faults(), report.too_loud(&|_| String::new()));
            let _ = (report.loudness_line(), report.balance_line(), report.stereo_line(), report.partials(3), report.size());
            let _ = (report.tilt_line(), report.side());
            let _ = (report.cut_off(), report.only_for_large_speakers(), report.balance_words(), report.crest());
        }
    }
}
