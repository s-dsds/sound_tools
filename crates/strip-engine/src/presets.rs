//! The factory's settings, named by what they are for. What a preset does not mention is as in
//! [`Settings::default`], which lets everything through.

use crate::params::*;
use crate::Settings;

/// One ready-made setting.
#[derive(Clone, Copy, Debug)]
pub struct Preset {
    pub group: &'static str,
    pub name: &'static str,
    /// One sentence for a tooltip.
    pub hint: &'static str,
    values: &'static [(usize, f32)],
}

impl Preset {
    pub fn settings(&self) -> Settings {
        self.values.iter().fold(Settings::default(), |s, &(i, v)| s.with(i, v))
    }
}

/// All of them, group by group.
pub fn presets() -> &'static [Preset] {
    &PRESETS
}

pub fn find(name: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.name == name)
}

const fn preset(group: &'static str, name: &'static str, hint: &'static str, values: &'static [(usize, f32)]) -> Preset {
    Preset { group, name, hint, values }
}

const START: &str = "Start";
const MASTER: &str = "Master";
const DRUMS: &str = "Drums";
const BASS: &str = "Bass";
const TONES: &str = "Instruments";
const EFFECTS: &str = "Effects";
const TOOLS: &str = "Tools";
const CLEAN: &str = "Clean";

const ON: f32 = 1.0;
// Choices by name.
const DB12: f32 = 1.0;
const DB24: f32 = 2.0;
const AVERAGE: f32 = 1.0;
const KEY: f32 = 1.0;
const COMP_FIRST: f32 = 1.0;
const TUBE: f32 = 1.0;
const CLIP: f32 = 2.0;

static PRESETS: [Preset; 54] = [
    preset(START, "As It Is", "Everything open, nothing changed.", &[]),
    // ---- the whole mix
    preset(MASTER, "Clean Master", "A little glue, bass in the middle, true peaks below -1 dB.", &[
        (HP_SLOPE, DB24), (HP_FREQ, 25.0),
        (COMP_ON, ON), (THRESHOLD, -14.0), (RATIO, 1.6), (KNEE, 10.0), (ATTACK, 30.0), (RELEASE, 180.0), (AUTO_RELEASE, ON),
        (DETECT, AVERAGE), (KEY_HP, 90.0), (MAKEUP, 1.0),
        (MONO_ON, ON), (MONO_FREQ, 90.0), (LIMIT_ON, ON), (LIMIT_DRIVE, 2.0), (CEILING, -1.2), (LIMIT_RELEASE, 120.0),
    ]),
    preset(MASTER, "Loud Master", "Glue, a touch of tape, several dB into the limiter. Louder: Limiter Drive.", &[
        (HP_SLOPE, DB24), (HP_FREQ, 28.0), (LOW_FREQ, 70.0), (LOW_GAIN, 1.0), (HIGH_FREQ, 9000.0), (HIGH_GAIN, 1.5),
        (COMP_ON, ON), (THRESHOLD, -16.0), (RATIO, 2.0), (KNEE, 8.0), (ATTACK, 25.0), (RELEASE, 140.0), (AUTO_RELEASE, ON),
        (DETECT, AVERAGE), (KEY_HP, 110.0), (MAKEUP, 2.0), (COLOUR_ON, ON), (DRIVE, 4.0), (COLOUR_MIX, 0.6),
        (MONO_ON, ON), (MONO_FREQ, 110.0), (LIMIT_ON, ON), (LIMIT_DRIVE, 6.0), (CEILING, -1.2), (LIMIT_RELEASE, 90.0),
    ]),
    preset(MASTER, "Dub Master", "Quiet and wide, deep lows, soft top, room to breathe.", &[
        (HP_SLOPE, DB12), (HP_FREQ, 25.0), (LOW_FREQ, 75.0), (LOW_GAIN, 2.5), (HIGH_FREQ, 7000.0), (HIGH_GAIN, -1.5),
        (COMP_ON, ON), (THRESHOLD, -14.0), (RATIO, 1.5), (KNEE, 12.0), (ATTACK, 45.0), (RELEASE, 300.0), (AUTO_RELEASE, ON),
        (DETECT, AVERAGE), (KEY_HP, 120.0), (COLOUR_ON, ON), (DRIVE, 3.0),
        (WIDTH, 1.3), (MONO_ON, ON), (MONO_FREQ, 120.0), (LIMIT_ON, ON), (CEILING, -1.5), (LIMIT_RELEASE, 200.0),
    ]),
    preset(MASTER, "Rave Master", "Hard: clipped, bright and pushed against the ceiling.", &[
        (HP_SLOPE, DB24), (HP_FREQ, 32.0), (LOW_FREQ, 60.0), (LOW_GAIN, 1.5), (HIGH_FREQ, 8000.0), (HIGH_GAIN, 2.0),
        (COMP_ON, ON), (THRESHOLD, -18.0), (RATIO, 2.5), (KNEE, 6.0), (ATTACK, 15.0), (RELEASE, 90.0), (DETECT, AVERAGE),
        (KEY_HP, 130.0), (MAKEUP, 3.0), (COLOUR_ON, ON), (SHAPE, CLIP), (DRIVE, 8.0), (COLOUR_MIX, 0.7),
        (MONO_ON, ON), (MONO_FREQ, 130.0), (LIMIT_ON, ON), (LIMIT_DRIVE, 8.0), (CEILING, -1.2), (LIMIT_RELEASE, 50.0),
    ]),
    preset(MASTER, "Warm Tape Master", "Rounds the peaks off instead of holding them back.", &[
        (HP_SLOPE, DB12), (HP_FREQ, 28.0), (LOW_FREQ, 90.0), (LOW_GAIN, 1.5), (COLOUR_ON, ON), (DRIVE, 8.0),
        (MONO_ON, ON), (MONO_FREQ, 100.0), (LIMIT_ON, ON), (LIMIT_DRIVE, 3.0), (CEILING, -1.2), (LIMIT_RELEASE, 120.0),
    ]),
    preset(MASTER, "Glue", "Only the compressor: two or three dB that hold a mix together.", &[
        (COMP_ON, ON), (THRESHOLD, -16.0), (RATIO, 2.0), (KNEE, 10.0), (ATTACK, 30.0), (RELEASE, 150.0), (AUTO_RELEASE, ON),
        (DETECT, AVERAGE), (KEY_HP, 100.0), (MAKEUP, 2.0),
    ]),
    // ---- drums
    preset(DRUMS, "Drum Bus", "Punch and a little dirt for the whole kit.", &[
        (HP_SLOPE, DB12), (HP_FREQ, 30.0), (MID1_FREQ, 350.0), (MID1_GAIN, -2.0), (HIGH_FREQ, 8000.0), (HIGH_GAIN, 2.0),
        (COMP_ON, ON), (THRESHOLD, -18.0), (RATIO, 4.0), (ATTACK, 20.0), (RELEASE, 80.0), (KEY_HP, 80.0), (MAKEUP, 4.0),
        (COLOUR_ON, ON), (DRIVE, 6.0), (MONO_ON, ON),
    ]),
    preset(DRUMS, "Drum Bus Crushed", "Squeezed flat and mixed under the untouched kit.", &[
        (COMP_ON, ON), (THRESHOLD, -36.0), (RATIO, 12.0), (KNEE, 3.0), (ATTACK, 1.0), (RELEASE, 60.0), (MAKEUP, 14.0),
        (COMP_MIX, 0.35), (OUT_GAIN, 1.5),
    ]),
    preset(DRUMS, "Break Glue", "A sampled break held together, with some tube on it.", &[
        (HP_SLOPE, DB12), (HP_FREQ, 40.0), (HIGH_FREQ, 7000.0), (HIGH_GAIN, 2.5),
        (COMP_ON, ON), (THRESHOLD, -20.0), (RATIO, 3.0), (ATTACK, 12.0), (RELEASE, 110.0), (AUTO_RELEASE, ON), (MAKEUP, 4.0),
        (COLOUR_ON, ON), (SHAPE, TUBE), (DRIVE, 9.0), (COLOUR_MIX, 0.7), (OUT_GAIN, 1.0),
    ]),
    preset(DRUMS, "Kick Round", "More body, less cardboard, the beater still there.", &[
        (HP_SLOPE, DB24), (HP_FREQ, 28.0), (LOW_FREQ, 65.0), (LOW_GAIN, 3.0), (MID1_FREQ, 320.0), (MID1_GAIN, -4.0),
        (MID2_FREQ, 3500.0), (MID2_GAIN, 2.0), (COMP_ON, ON), (THRESHOLD, -14.0), (RATIO, 3.0), (ATTACK, 25.0),
        (RELEASE, 90.0), (MAKEUP, 2.0), (WIDTH, 0.0), (OUT_GAIN, 1.0),
    ]),
    preset(DRUMS, "Kick Hard", "Clipped for the floor: short, flat and loud.", &[
        (HP_SLOPE, DB24), (HP_FREQ, 32.0), (LOW_FREQ, 60.0), (LOW_GAIN, 2.0), (MID1_FREQ, 280.0), (MID1_GAIN, -5.0),
        (MID2_FREQ, 4000.0), (MID2_GAIN, 4.0), (COLOUR_ON, ON), (SHAPE, CLIP), (DRIVE, 10.0), (WIDTH, 0.0), (OUT_GAIN, 2.0),
    ]),
    preset(DRUMS, "Snare Crack", "Body at 200, snap at 5000, the first blow let through.", &[
        (HP_SLOPE, DB24), (HP_FREQ, 90.0), (MID1_FREQ, 200.0), (MID1_GAIN, 2.5), (MID1_WIDTH, 1.0), (MID2_FREQ, 5000.0),
        (MID2_GAIN, 3.0), (HIGH_FREQ, 10_000.0), (HIGH_GAIN, 2.0), (COMP_ON, ON), (THRESHOLD, -18.0), (RATIO, 4.0),
        (ATTACK, 8.0), (RELEASE, 100.0), (MAKEUP, 3.0), (OUT_GAIN, 1.0),
    ]),
    preset(DRUMS, "Snare Fat", "Tape on a snare that is too thin.", &[
        (HP_SLOPE, DB12), (HP_FREQ, 70.0), (MID1_FREQ, 180.0), (MID1_GAIN, 4.0), (HIGH_FREQ, 6000.0), (HIGH_GAIN, -1.0),
        (COLOUR_ON, ON), (DRIVE, 12.0), (OUT_GAIN, -1.0),
    ]),
    preset(DRUMS, "Hats Tidy", "Takes the rumble out from under hats and cymbals.", &[
        (HP_SLOPE, DB24), (HP_FREQ, 350.0), (MID2_FREQ, 3500.0), (MID2_GAIN, -1.5), (HIGH_FREQ, 11_000.0), (HIGH_GAIN, 1.5),
    ]),
    // ---- bass
    preset(BASS, "Bass Mono Low End", "Even, and in the middle below 150 Hz.", &[
        (HP_SLOPE, DB12), (HP_FREQ, 28.0), (MID1_FREQ, 250.0), (MID1_GAIN, -2.0), (COMP_ON, ON), (THRESHOLD, -20.0),
        (RATIO, 4.0), (ATTACK, 15.0), (RELEASE, 140.0), (AUTO_RELEASE, ON), (MAKEUP, 4.0), (MONO_ON, ON), (MONO_FREQ, 150.0),
        (OUT_GAIN, 1.0),
    ]),
    preset(BASS, "Bass Ducked by Key", "Cable the kick to Key: the bass makes room for it.", &[
        (HP_SLOPE, DB12), (HP_FREQ, 28.0), (COMP_ON, ON), (SOURCE, KEY), (THRESHOLD, -30.0), (RATIO, 4.0), (ATTACK, 1.0),
        (RELEASE, 120.0), (MONO_ON, ON), (MONO_FREQ, 120.0),
    ]),
    preset(BASS, "Bass Lightly Ducked by Key", "As above, but a step back instead of out of the way.", &[
        (HP_SLOPE, DB12), (HP_FREQ, 28.0), (COMP_ON, ON), (SOURCE, KEY), (THRESHOLD, -22.0), (RATIO, 1.8), (KNEE, 8.0), (ATTACK, 2.0),
        (RELEASE, 90.0), (MONO_ON, ON), (MONO_FREQ, 120.0),
    ]),
    preset(BASS, "Bass Tube", "Overtones for small speakers.", &[
        (COLOUR_ON, ON), (SHAPE, TUBE), (DRIVE, 12.0), (COLOUR_MIX, 0.8), (MONO_ON, ON), (MONO_FREQ, 150.0), (OUT_GAIN, -1.0),
    ]),
    preset(BASS, "Sub Only", "Everything above 90 Hz taken away, all of it mono.", &[
        (LP_SLOPE, DB24), (LP_FREQ, 90.0), (HP_SLOPE, DB24), (HP_FREQ, 25.0), (WIDTH, 0.0),
    ]),
    preset(BASS, "Dub Bass", "Round and heavy, the pluck softened.", &[
        (LP_SLOPE, DB12), (LP_FREQ, 1800.0), (LOW_FREQ, 80.0), (LOW_GAIN, 4.0), (COMP_ON, ON), (THRESHOLD, -22.0), (RATIO, 3.0),
        (ATTACK, 6.0), (RELEASE, 220.0), (DETECT, AVERAGE), (MAKEUP, 3.0), (COLOUR_ON, ON), (DRIVE, 5.0), (WIDTH, 0.0),
        (OUT_GAIN, 1.0),
    ]),
    // ---- instruments
    preset(TONES, "Pad Ducked by Key", "Breathes with whatever is cabled to Key.", &[
        (HP_SLOPE, DB12), (HP_FREQ, 120.0), (COMP_ON, ON), (SOURCE, KEY), (THRESHOLD, -36.0), (RATIO, 3.0), (KNEE, 12.0),
        (ATTACK, 3.0), (RELEASE, 260.0), (WIDTH, 1.2),
    ]),
    preset(TONES, "Pump by Key", "Goes nearly silent on each kick and swells back.", &[
        (COMP_ON, ON), (SOURCE, KEY), (THRESHOLD, -45.0), (RATIO, 20.0), (KNEE, 6.0), (ATTACK, 0.5), (RELEASE, 180.0),
    ]),
    preset(TONES, "Keys Warm", "Tape and a gentle hand on a piano or an organ.", &[
        (HP_SLOPE, DB12), (HP_FREQ, 60.0), (MID1_FREQ, 300.0), (MID1_GAIN, -1.5), (COMP_ON, ON), (THRESHOLD, -20.0), (RATIO, 2.0),
        (KNEE, 12.0), (ATTACK, 20.0), (RELEASE, 200.0), (AUTO_RELEASE, ON), (MAKEUP, 2.0), (COLOUR_ON, ON), (DRIVE, 6.0), (OUT_GAIN, 1.5),
    ]),
    preset(TONES, "Pluck Forward", "Lets the attack through and holds the tail up.", &[
        (HP_SLOPE, DB12), (HP_FREQ, 90.0), (MID2_FREQ, 3000.0), (MID2_GAIN, 2.0), (COMP_ON, ON), (THRESHOLD, -26.0), (RATIO, 4.0),
        (ATTACK, 25.0), (RELEASE, 150.0), (MAKEUP, 5.0), (OUT_GAIN, 3.0),
    ]),
    preset(TONES, "Skank Chop", "Thin and bright, out of the way of the bass.", &[
        (HP_SLOPE, DB24), (HP_FREQ, 280.0), (MID2_FREQ, 2200.0), (MID2_GAIN, 3.0), (COMP_ON, ON), (THRESHOLD, -20.0), (RATIO, 4.0),
        (ATTACK, 5.0), (RELEASE, 80.0), (MAKEUP, 3.0), (COLOUR_ON, ON), (SHAPE, TUBE), (DRIVE, 6.0), (OUT_GAIN, 1.5),
    ]),
    preset(TONES, "Air", "Opens the top without touching the rest.", &[
        (MID2_FREQ, 4500.0), (MID2_GAIN, 1.0), (MID2_WIDTH, 2.5), (HIGH_FREQ, 12_000.0), (HIGH_GAIN, 5.0), (HIGH_WIDTH, 2.6),
        (OUT_GAIN, -1.0),
    ]),
    preset(TONES, "Wide Strings", "More to the sides, nothing lost in the middle.", &[
        (HP_SLOPE, DB12), (HP_FREQ, 100.0), (HIGH_FREQ, 8000.0), (HIGH_GAIN, 1.5), (WIDTH, 1.5), (MONO_ON, ON), (MONO_FREQ, 200.0),
        (OUT_GAIN, -1.0),
    ]),
    preset(TONES, "Echo Return", "Keeps the lows and the hiss out of what an echo or a reverb sends back.", &[
        (HP_SLOPE, DB12), (HP_FREQ, 220.0), (LP_SLOPE, DB12), (LP_FREQ, 5000.0), (WIDTH, 1.2),
    ]),
    preset(TONES, "Make Room", "Cuts the crowded middle so that a lead stands in front.", &[
        (MID1_FREQ, 350.0), (MID1_GAIN, -3.0), (MID1_WIDTH, 1.8), (MID2_FREQ, 2500.0), (MID2_GAIN, -3.0), (MID2_WIDTH, 1.8),
        (WIDTH, 1.2),
    ]),
    // ---- effects
    preset(EFFECTS, "Telephone", "A narrow band and a bad line.", &[
        (HP_SLOPE, DB24), (HP_FREQ, 400.0), (LP_SLOPE, DB24), (LP_FREQ, 3200.0), (RESONANCE, 0.15), (MID2_FREQ, 1800.0),
        (MID2_GAIN, 6.0), (COLOUR_ON, ON), (SHAPE, CLIP), (DRIVE, 16.0), (WIDTH, 0.0), (OUT_GAIN, 1.0),
    ]),
    preset(EFFECTS, "Pocket Radio", "A small speaker, squeezed by the station.", &[
        (HP_SLOPE, DB12), (HP_FREQ, 280.0), (LP_SLOPE, DB24), (LP_FREQ, 5000.0), (MID1_FREQ, 900.0), (MID1_GAIN, 4.0),
        (COMP_ON, ON), (THRESHOLD, -30.0), (RATIO, 8.0), (ATTACK, 2.0), (RELEASE, 150.0), (MAKEUP, 10.0),
        (COLOUR_ON, ON), (SHAPE, TUBE), (DRIVE, 10.0), (WIDTH, 0.0), (OUT_GAIN, 5.0),
    ]),
    preset(EFFECTS, "Old Loudspeaker", "Horn and cabinet: middle, bite and no bottom.", &[
        (HP_SLOPE, DB24), (HP_FREQ, 180.0), (LP_SLOPE, DB12), (LP_FREQ, 6500.0), (MID2_FREQ, 1400.0), (MID2_GAIN, 5.0),
        (MID2_WIDTH, 1.0), (COLOUR_ON, ON), (DRIVE, 14.0), (WIDTH, 0.3), (OUT_GAIN, 1.0),
    ]),
    preset(EFFECTS, "Sweep Up Start", "Move High-pass Freq from here: the bottom leaves first.", &[
        (HP_SLOPE, DB24), (HP_FREQ, 20.0), (RESONANCE, 0.3),
    ]),
    preset(EFFECTS, "Sweep Down Start", "Move Low-pass Freq from here: the top closes.", &[
        (LP_SLOPE, DB24), (LP_FREQ, 20_000.0), (RESONANCE, 0.35),
    ]),
    preset(EFFECTS, "Under Water", "The low-pass almost closed.", &[
        (LP_SLOPE, DB24), (LP_FREQ, 380.0), (RESONANCE, 0.2), (WIDTH, 1.3), (OUT_GAIN, -1.0),
    ]),
    preset(EFFECTS, "Torn Apart", "Clipped to pieces, then held.", &[
        (HP_SLOPE, DB12), (HP_FREQ, 60.0), (COLOUR_ON, ON), (SHAPE, CLIP), (DRIVE, 28.0), (LIMIT_ON, ON), (LIMIT_RELEASE, 40.0),
    ]),
    // ---- one thing only
    preset(TOOLS, "Nothing but the Limiter", "Peaks held at -1 dB; push Limiter Drive for loudness.", &[
        (IN_ON, 0.0), (EQ_ON, 0.0), (STEREO_ON, 0.0), (OUT_ON, 0.0), (LIMIT_ON, ON),
    ]),
    preset(TOOLS, "Nothing but Mono Below 120", "The bass in the middle, the rest untouched.", &[
        (IN_ON, 0.0), (EQ_ON, 0.0), (OUT_ON, 0.0), (MONO_ON, ON), (MONO_FREQ, 120.0),
    ]),
    preset(TOOLS, "Rumble Out", "A steep cut below 30 Hz.", &[(HP_SLOPE, DB24), (HP_FREQ, 30.0)]),
    preset(TOOLS, "Mono Check", "Both sides together, as a small speaker plays them.", &[(WIDTH, 0.0)]),
    preset(TOOLS, "Even Level", "The compressor first and slow, for a part that comes and goes.", &[
        (COMP_ON, ON), (ORDER, COMP_FIRST), (THRESHOLD, -28.0), (RATIO, 3.0), (KNEE, 18.0), (ATTACK, 40.0), (RELEASE, 600.0),
        (DETECT, AVERAGE), (MAKEUP, 6.0),
    ]),
    // ---- without any colour. New sounds go to the end: hosts may count on the order
    preset(CLEAN, "Clean Bus Glue", "One or two slow decibels that hold a group together, and nothing else.", &[
        (COMP_ON, ON), (THRESHOLD, -16.0), (RATIO, 1.8), (KNEE, 10.0), (ATTACK, 30.0), (RELEASE, 120.0), (AUTO_RELEASE, ON),
        (DETECT, AVERAGE), (KEY_HP, 100.0), (MAKEUP, 1.5),
    ]),
    preset(CLEAN, "Clean Drum Bus", "Fronts a little forward, less box, the kit held; no dirt.", &[
        (HP_SLOPE, DB12), (HP_FREQ, 30.0), (MID1_FREQ, 350.0), (MID1_GAIN, -2.0), (COMP_ON, ON), (THRESHOLD, -16.0), (RATIO, 3.0),
        (KNEE, 8.0), (ATTACK, 25.0), (RELEASE, 70.0), (KEY_HP, 80.0), (MAKEUP, 2.0), (SHAPE_ON, ON), (SHAPE_ATTACK, 2.0), (MONO_ON, ON),
        (MONO_FREQ, 100.0),
    ]),
    preset(CLEAN, "Clean Kick Cut", "Room under and beside the kick: rumble and cardboard out, tail a little shorter.", &[
        (HP_SLOPE, DB24), (HP_FREQ, 28.0), (MID1_FREQ, 320.0), (MID1_GAIN, -4.0), (MID1_WIDTH, 1.2), (MID2_FREQ, 3500.0), (MID2_GAIN, 1.5),
        (SHAPE_ON, ON), (SHAPE_ATTACK, 1.5), (SHAPE_SUSTAIN, -4.0), (WIDTH, 0.0),
    ]),
    preset(CLEAN, "Clean Snare", "Body at 200, snap at 5000 and a harder front.", &[
        (HP_SLOPE, DB24), (HP_FREQ, 90.0), (MID1_FREQ, 200.0), (MID1_GAIN, 2.0), (MID1_WIDTH, 1.0), (MID2_FREQ, 5000.0), (MID2_GAIN, 2.0),
        (SHAPE_ON, ON), (SHAPE_ATTACK, 3.0), (OUT_GAIN, -1.0),
    ]),
    preset(CLEAN, "Clean Bass Guitar", "Even, less mud, the fingers heard.", &[
        (HP_SLOPE, DB12), (HP_FREQ, 35.0), (MID1_FREQ, 250.0), (MID1_GAIN, -2.0), (MID2_FREQ, 900.0), (MID2_GAIN, 2.0), (COMP_ON, ON),
        (THRESHOLD, -20.0), (RATIO, 3.0), (KNEE, 8.0), (ATTACK, 20.0), (RELEASE, 140.0), (AUTO_RELEASE, ON), (MAKEUP, 3.0), (MONO_ON, ON),
        (MONO_FREQ, 150.0),
    ]),
    preset(CLEAN, "Clean Rhythm Guitar", "Thin enough to stand beside bass and keys, the strum in front.", &[
        (HP_SLOPE, DB12), (HP_FREQ, 160.0), (MID1_FREQ, 400.0), (MID1_GAIN, -2.0), (MID2_FREQ, 3000.0), (MID2_GAIN, 1.5),
    ]),
    preset(CLEAN, "Clean Keys", "A piano or an organ without the low middle that covers everything.", &[
        (HP_SLOPE, DB12), (HP_FREQ, 90.0), (MID1_FREQ, 300.0), (MID1_GAIN, -2.0),
    ]),
    preset(CLEAN, "Clean Brass", "Loud notes lose their rasp, soft ones keep their light.", &[
        (HP_SLOPE, DB12), (HP_FREQ, 140.0), (TAMER_ON, ON), (TAMER_FREQ, 3200.0), (TAMER_WIDTH, 1.4), (TAMER_RANGE, -5.0),
    ]),
    preset(CLEAN, "Clean Lead", "Stays in front without hurting: held gently, tamed at 3.5 kHz.", &[
        (HP_SLOPE, DB12), (HP_FREQ, 120.0), (TAMER_ON, ON), (TAMER_FREQ, 3500.0), (TAMER_RANGE, -4.0), (COMP_ON, ON), (THRESHOLD, -20.0),
        (RATIO, 2.0), (KNEE, 10.0), (ATTACK, 15.0), (RELEASE, 120.0), (MAKEUP, 2.0),
    ]),
    preset(CLEAN, "Reverb Send Cut", "In front of a room or a plate: no lows to mud it, no hiss to light it up.", &[
        (HP_SLOPE, DB12), (HP_FREQ, 250.0), (LP_SLOPE, DB12), (LP_FREQ, 9000.0),
    ]),
    preset(CLEAN, "Cymbals Without Bite", "The clang at 4 kHz goes down when it is loud, the air stays.", &[
        (HP_SLOPE, DB12), (HP_FREQ, 300.0), (TAMER_ON, ON), (TAMER_FREQ, 4000.0), (TAMER_WIDTH, 1.4), (TAMER_RANGE, -6.0),
    ]),
    preset(CLEAN, "Fast Limiter", "The limiter alone, back in 5 ms: louder with Limiter Drive, harder on the lows.", &[
        (IN_ON, 0.0), (EQ_ON, 0.0), (STEREO_ON, 0.0), (OUT_ON, 0.0), (LIMIT_ON, ON), (LIMIT_RELEASE, 5.0),
    ]),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_has_its_own_name_and_says_each_thing_once() {
        assert!(presets().len() >= 32);
        for (i, p) in presets().iter().enumerate() {
            assert!(presets()[..i].iter().all(|q| q.name != p.name), "{} twice", p.name);
            assert!(!p.hint.is_empty() && find(p.name).is_some());
            for (j, &(index, value)) in p.values.iter().enumerate() {
                let spec = &PARAMS[index].spec;
                assert!(p.values[..j].iter().all(|q| q.0 != index), "{}: {} twice", p.name, spec.name);
                assert_eq!(spec.sanitize(value), value, "{}: {} out of range", p.name, spec.name);
            }
            // Groups stand together.
            let first = presets().iter().position(|q| q.group == p.group).unwrap();
            assert!(presets()[first..=i].iter().all(|q| q.group == p.group), "{}", p.name);
        }
        assert_eq!(presets()[0].settings(), Settings::default());
    }

    #[test]
    fn clean_sounds_have_no_colour_and_stand_at_the_end() {
        let clean = presets().iter().filter(|p| p.group == CLEAN);
        assert!(clean.clone().count() == 12 && clean.clone().all(|p| !p.settings().on(COLOUR_ON)));
        assert!(presets()[42..].iter().all(|p| p.group == CLEAN));
    }
}
