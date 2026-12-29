//! Ska played clean: every stroke on its way up, over the thin strings first. The first milliseconds of a hard stroke
//! stand far over the chord, and nothing holds them: so these are some 8 dB quieter than the rest of the bank.

use crate::kind::Kind;
use crate::patch::{Grid, Patch};

fn clean(take: usize, name: &str) -> Patch {
    Patch::recorded(Kind::Offbeat, take, name, "Ska Clean")
        .all(&[("tape_on", 0.0), ("pickup_hum", 0.0), ("play_noise", 0.2), ("master_clip", 0.0), ("strings_drift", 0.03)])
        .all(&[("play_human", 0.35), ("play_velocity", 0.65), ("play_dead", 0.95), ("groove_ghosts", 0.4), ("groove_vary", 0.05), ("groove_feel", -3.0), ("strings_action", 0.12)])
        .pick("chord_direction", "Up")
        .pick("amp_model", "Black panel")
        .pick("amp_cab", "2x12 open")
        .all(&[("amp_drive", 0.0), ("amp_bass", 0.4), ("amp_mid", 0.55), ("amp_treble", 0.65), ("amp_mic", 0.4), ("amp_age", 0.0)])
        .all(&[("amp_sag", 0.15), ("amp_direct", 0.0), ("amp_level", 8.0), ("hand_hard", 0.42), ("hand_dig", 0.45), ("chord_accent", 0.45)])
        // The other guitar is on a longer cable.
        .with("pickup_cable", 0.75)
        .only("worn", |p| p.with("pickup_cable", 0.5))
}

/// The patterns are the same three for all of them: what differs is the guitar.
fn skanks(p: Patch) -> Patch {
    p.plays(0, "Up and up", Grid::Eighth, ". chop<*90 . chop<*84 | . chop<*88 . chop<*86")
        .plays(1, "With a scratch", Grid::Sixteenth, ". . chop<*90 . | scratch>*46 . chop<*84 . | . . chop<*88 . | scratch>*46 . chop<*84 scratch<*42")
        .plays(2, "Change", Grid::Eighth, ". chop<*90 . chop<*86 | . chop+5<*90 . chop+5<*86")
}

pub fn all(take: usize) -> Vec<Patch> {
    let clean = |name: &str| clean(take, name);
    vec![
        skanks(
            clean("Hollow Upstroke")
                .pick("pickup_select", "Humbucker")
                .pick("strings_kind", "Nickel")
                .pick("chord_strings", "Top 3")
                .all(&[("strings_bright", 1.0), ("pickup_tone", 1.0), ("hand_place", 0.32), ("hand_hard", 0.5), ("chord_strum", 14.0), ("hand_length", 70.0)])
                .all(&[("amp_treble", 0.6), ("amp_mic", 0.2), ("amp_mid", 1.0), ("amp_bass", 0.6), ("pickup_cable", 1.0)]),
        )
        .loud([-18.8, -18.6]),
        skanks(
            clean("Bright Upstroke")
                .pick("pickup_select", "Bridge")
                .pick("strings_kind", "Nickel")
                .pick("chord_strings", "Top 4")
                .all(&[("strings_bright", 0.9), ("pickup_tone", 0.9), ("hand_place", 0.32), ("amp_treble", 0.74), ("chord_strum", 9.0), ("hand_length", 55.0)]),
        )
        .loud([-17.8, -17.4]),
        skanks(
            clean("Old Upstroke")
                .pick("pickup_select", "Neck")
                .pick("strings_kind", "Flatwound")
                .pick("chord_strings", "Top 4")
                .all(&[("strings_bright", 1.0), ("pickup_tone", 1.0), ("hand_place", 0.55), ("amp_bass", 0.2), ("amp_treble", 0.85)])
                .all(&[("chord_strum", 12.0), ("hand_length", 80.0)]),
        )
        .loud([-16.6, -16.4]),
    ]
}
