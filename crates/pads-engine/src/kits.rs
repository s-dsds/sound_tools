//! The ready-made kits: the drums of [`drum_synth::kits`] on the pads of bank A, balanced and placed
//! as seen from the stool, and what each wants of the room and the main bus.
//!
//! A played kit stands in a room of wood; its drums ring over each other, only the hats choke each
//! other. *Synthetic* is what every project was made with before there were others, and stays as it was.
//!
//! The club kits come finished: every drum has its density already, so nothing here adds any. No room, no
//! glue, no grit, no clip: the kit is the sum of its pads and nothing else.
//!
//! The clean kits are played kits with everything that adds something to the drums taken off the bus.

use crate::engine::Controls;
use crate::kit::{Kit, Layer, Pad, Source, BANK_PADS};
use crate::rooms::RoomKind;

/// Pads of every ready-made kit in bank A, a General MIDI drum map from key 36.
pub(crate) mod factory_pads {
    pub const CLOSED_HAT: usize = 6;
    pub const PEDAL_HAT: usize = 8;
    pub const OPEN_HAT: usize = 10;
}

/// What a kit wants of the room and the main bus: the [`Controls`] that belong to its sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BusSettings {
    pub room: f32,
    pub room_size: f32,
    pub room_decay: f32,
    pub room_damp: f32,
    pub glue: f32,
    pub grit: f32,
    pub clip: f32,
    pub humanize: f32,
}

impl BusSettings {
    /// `controls` with these settings; the volume and the trims stay.
    pub fn on(&self, controls: Controls) -> Controls {
        let Self { room, room_size, room_decay, room_damp, glue, grit, clip, humanize } = *self;
        Controls { room, room_size, room_decay, room_damp, glue, grit, clip, humanize, ..controls }
    }
}

/// What the engine starts with, and what was all there was before the played kits.
impl Default for BusSettings {
    fn default() -> Self {
        let Controls { room, room_size, room_decay, room_damp, glue, grit, clip, humanize, .. } = Controls::default();
        Self { room, room_size, room_decay, room_damp, glue, grit, clip, humanize }
    }
}

/// A ready-made kit.
#[derive(Clone, Debug, PartialEq)]
pub struct ReadyKit {
    pub name: &'static str,
    /// One sentence about it.
    pub about: &'static str,
    /// Names of the pads of bank A.
    pub pads: [&'static str; BANK_PADS],
    pub kit: Kit,
    pub bus: BusSettings,
}

/// Per pad: level (dB).
type Levels = [f32; BANK_PADS];
/// Per pad: pan, room send.
type Places = [(f32, f32); BANK_PADS];

/// How a kit of [`drum_synth::kits`] is set up here.
struct Setup {
    /// Its name there.
    of: &'static str,
    room: RoomKind,
    bus: BusSettings,
    levels: Levels,
    places: Places,
}

const SYNTHETIC: Setup = Setup {
    of: "Synthetic",
    room: RoomKind::Smooth,
    bus: BusSettings { room: 0.2, room_size: 0.4, room_decay: 0.8, room_damp: 0.5, glue: 0.0, grit: 0.0, clip: 0.0, humanize: 0.0 },
    // Each model peaks near -6 dBFS at full velocity; hats and cymbals sit under the kick and snare,
    // and panned toms lose what the pan law adds.
    levels: [0.0, -3.0, 0.0, -2.0, -1.0, -2.0, -7.0, -2.0, -8.0, -1.5, -6.0, -1.0, -1.5, -6.0, -2.0, -7.0],
    places: [
        (0.0, 0.25),    // kick
        (0.0, 0.5),     // side stick
        (0.0, 0.6),     // snare
        (0.05, 0.55),   // clap
        (0.0, 0.6),     // snare 2
        (0.4, 0.55),    // floor tom
        (-0.3, 0.3),    // closed hat
        (0.3, 0.55),    // floor tom 2
        (-0.3, 0.3),    // pedal hat
        (0.15, 0.55),   // low tom
        (-0.3, 0.35),   // open hat
        (0.0, 0.55),    // mid tom
        (-0.15, 0.55),  // high-mid tom
        (-0.4, 0.45),   // crash
        (-0.3, 0.55),   // high tom
        (0.4, 0.4),     // ride
    ],
};

/// The played kits, the default first. Their levels are set by the loudness of a hard stroke, as
/// `examples/kit-levels.rs` measures it: the snare the loudest, the kick beside it, a closed hat some
/// ten decibels under them.
const PLAYED: [Setup; 5] = [
    Setup {
        of: "Dry Seventies",
        room: RoomKind::Wood,
        bus: BusSettings { room: 0.18, room_size: 0.12, room_decay: 0.3, room_damp: 0.4, glue: 0.25, grit: 0.35, clip: 0.0, humanize: 0.35 },
        levels: [3.5, 4.0, 3.5, 1.0, -0.5, -0.5, -2.5, 0.0, -4.5, 0.5, -10.5, -0.5, -2.5, -6.5, -2.5, -9.5],
        places: STOOL,
    },
    Setup {
        of: "One Drop",
        room: RoomKind::Wood,
        bus: BusSettings { room: 0.4, room_size: 0.25, room_decay: 0.45, room_damp: 0.45, glue: 0.3, grit: 0.5, clip: 0.0, humanize: 0.35 },
        levels: [2.5, 6.0, 0.5, 1.0, -1.5, -0.5, -4.5, -1.5, -6.5, -1.0, -7.5, -2.5, -2.5, -4.5, -1.5, -6.5],
        places: STOOL,
    },
    Setup {
        of: "Break Room",
        room: RoomKind::Wood,
        bus: BusSettings { room: 0.9, room_size: 0.45, room_decay: 0.8, room_damp: 0.25, glue: 0.6, grit: 0.7, clip: 0.15, humanize: 0.4 },
        levels: [4.0, 3.0, 2.5, 0.0, 0.5, 0.5, -2.5, 1.0, -2.0, 1.0, -7.5, -0.5, 0.0, -9.5, -0.5, -7.0],
        places: STOOL,
    },
    Setup {
        of: "Walking Brushes",
        room: RoomKind::Wood,
        bus: BusSettings { room: 0.55, room_size: 0.45, room_decay: 0.8, room_damp: 0.4, glue: 0.0, grit: 0.3, clip: 0.0, humanize: 0.45 },
        levels: [-2.5, 0.5, 0.5, -4.5, -3.5, -4.0, -9.0, -5.5, -2.0, -4.5, -11.5, -4.0, -4.5, -9.5, -5.0, -7.0],
        places: STOOL,
    },
    Setup {
        of: "Two-Tone",
        room: RoomKind::Wood,
        bus: BusSettings { room: 0.8, room_size: 0.35, room_decay: 0.6, room_damp: 0.15, glue: 0.35, grit: 0.4, clip: 0.0, humanize: 0.35 },
        levels: [5.0, 5.5, 3.0, 1.0, 0.0, 0.5, -4.5, 1.0, -3.5, -0.5, -7.5, -0.5, 0.0, -9.5, 0.5, -4.5],
        places: STOOL,
    },
];

/// As seen from the stool, the hat on the left; the kick hardly reaches the walls.
const STOOL: Places = [
    (0.0, 0.2),     // kick
    (-0.08, 0.5),   // side stick
    (-0.05, 0.6),   // snare
    (0.1, 0.6),     // clap
    (0.05, 0.6),    // snare 2
    (0.45, 0.5),    // floor tom
    (-0.35, 0.35),  // closed hat
    (0.35, 0.5),    // floor tom 2
    (-0.35, 0.35),  // pedal hat
    (0.2, 0.5),     // low tom
    (-0.35, 0.4),   // open hat
    (0.05, 0.5),    // mid tom
    (-0.1, 0.5),    // high-mid tom
    (-0.45, 0.5),   // crash
    (-0.25, 0.5),   // high tom
    (0.45, 0.45),   // ride
];

/// A club kit, and what lies under a pad's first drum: pad, sound, dB under it.
struct Club {
    setup: Setup,
    under: &'static [(usize, &'static str, f32)],
}

/// Nothing on the bus. A little variation is for the hats: a club kick is the same at every hit, and on
/// time, whatever it says.
const CLEAN: BusSettings =
    BusSettings { room: 0.0, room_size: 0.2, room_decay: 0.4, room_damp: 0.4, glue: 0.0, grit: 0.0, clip: 0.0, humanize: 0.15 };

const CLUB: [Club; 3] = [
    Club {
        setup: Setup {
            of: "Modern Bass",
            room: RoomKind::Smooth,
            bus: CLEAN,
            levels: [0.0, -3.0, -1.0, -4.0, -1.0, 0.0, -2.0, -1.0, -4.0, -3.0, -6.0, -3.0, -2.0, -9.0, -8.0, -9.0],
            places: FRONT,
        },
        under: &[(2, "Club clap", -10.0)],
    },
    Club {
        setup: Setup {
            of: "Half-Time",
            room: RoomKind::Smooth,
            bus: CLEAN,
            levels: [0.0, -3.0, -1.5, -4.0, -1.5, 0.0, -3.0, 0.0, -5.0, -3.0, -7.0, -3.0, -3.0, -9.0, -8.0, -10.0],
            places: FRONT,
        },
        under: &[(2, "Club wide clap", -9.0)],
    },
    Club {
        setup: Setup {
            of: "Hard Dance",
            room: RoomKind::Smooth,
            bus: CLEAN,
            levels: [0.0, -4.0, 0.0, 0.0, -1.0, 0.0, -2.0, -4.0, -4.0, -3.0, -6.0, -3.0, -3.0, -9.0, -8.0, -9.0],
            places: FRONT,
        },
        under: &[],
    },
];

/// As a club hears it: what carries in the middle, the rest a little to the sides. The room is off; turned
/// up, it leaves the kicks alone.
const FRONT: Places = [
    (0.0, 0.0),    // kick
    (0.0, 0.4),    // ghost snare
    (0.0, 0.5),    // snare
    (0.0, 0.5),    // clap
    (0.0, 0.5),    // second snare
    (0.0, 0.0),    // second kick
    (0.0, 0.2),    // closed hat
    (0.0, 0.2),
    (0.2, 0.3),    // shaker
    (0.15, 0.3),   // low tom
    (0.0, 0.3),    // open hat
    (-0.15, 0.3),  // high tom
    (-0.1, 0.2),
    (-0.15, 0.4),  // crash
    (0.2, 0.4),    // splash
    (0.15, 0.3),   // ride
];

/// A played kit without the dirt on its bus: the same drums at the same levels and places.
struct Clean {
    name: &'static str,
    about: &'static str,
    of: &'static str,
    /// Its room, where that of the dirty one is too much without the tape over it.
    room: Option<f32>,
}

const WASHED: [Clean; 4] = [
    Clean {
        name: "Dry Seventies Clean",
        about: "Dry Seventies without the tape and with hardly any glue: every stroke as it was struck.",
        of: "Dry Seventies",
        room: None,
    },
    Clean {
        name: "Break Room Clean",
        about: "Break Room without tape and clipping, the walls further off: the big drums as they are.",
        of: "Break Room",
        room: Some(0.35),
    },
    Clean {
        name: "Two-Tone Clean",
        about: "Two-Tone without the tape: tight, bright and open, nothing rounded off.",
        of: "Two-Tone",
        room: None,
    },
    Clean {
        name: "One Drop Clean",
        about: "One Drop without the tape: the deep kick and the rim, with air around them.",
        of: "One Drop",
        room: None,
    },
];

impl Clean {
    fn build(&self) -> Option<ReadyKit> {
        let ready = PLAYED.iter().find(|s| s.of == self.of)?.build()?;
        let bus = BusSettings { room: self.room.unwrap_or(ready.bus.room), glue: 0.1, grit: 0.0, clip: 0.0, ..ready.bus };
        Some(ReadyKit { name: self.name, about: self.about, bus, ..ready })
    }
}

impl Club {
    fn build(&self) -> Option<ReadyKit> {
        let mut ready = self.setup.build()?;
        for &(pad, name, level) in self.under {
            let sound = drum_synth::factory_sounds().into_iter().find(|(n, _)| *n == name)?.1;
            ready.kit.pads[pad].layers[1] = Some(Layer::synth(sound).with("vel_level", 1.0).with("level", level));
        }
        // Every hat stops the others; so does each new stroke on a ride the one before. A shaker stops nothing.
        for (pad, name) in ready.pads.iter().enumerate() {
            let group = if name.ends_with("hat") { 1.0 } else if *name == "Ride" { 2.0 } else { 0.0 };
            let kick = matches!(&ready.kit.pads[pad].layers[0], Some(Layer { source: Source::Synth(s), .. }) if s.model.is_exact());
            let p = std::mem::take(&mut ready.kit.pads[pad]);
            // One kick at a time: two that overlap would add up to something else at every distance.
            let voices = if kick { 0.0 } else { p.get("voices") };
            ready.kit.pads[pad] = p.with("cut", group).with("cut_by", group).with("voices", voices);
        }
        Some(ready)
    }
}

impl Setup {
    fn build(&self) -> Option<ReadyKit> {
        let from = drum_synth::kits().iter().find(|k| k.name == self.of)?;
        let mut kit = Kit::new();
        kit.room = self.room;
        for (i, ((_, sound), (level, &(pan, send)))) in from.sounds.iter().zip(self.levels.iter().zip(&self.places)).enumerate() {
            use factory_pads::*;
            // The model's own velocity response sets loudness and brightness.
            let layer = Layer::synth(*sound).with("vel_level", 1.0);
            let mut pad = Pad::new().with_layer(layer).with("level", *level).with("pan", pan).with("send", send);
            if matches!(i, CLOSED_HAT | PEDAL_HAT | OPEN_HAT) {
                pad = pad.with("cut", 1.0).with("cut_by", 1.0);
            }
            kit.pads[i] = pad;
        }
        Some(ReadyKit { name: from.name, about: from.about, pads: from.sounds.map(|s| s.0), kit, bus: self.bus })
    }
}

/// Every ready-made kit: the default first, *Synthetic* after the played ones, then the club kits, then the
/// clean ones. Projects and hosts may count on the order: it grows only at its end. Built on each call; not for
/// the audio thread.
pub fn kits() -> Vec<ReadyKit> {
    let first = PLAYED.iter().chain([&SYNTHETIC]).filter_map(Setup::build);
    first.chain(CLUB.iter().filter_map(Club::build)).chain(WASHED.iter().filter_map(Clean::build)).collect()
}

/// The ready-made kit of this name.
pub fn kit_named(name: &str) -> Option<ReadyKit> {
    let club = || CLUB.iter().find(|c| c.setup.of == name)?.build();
    let clean = || WASHED.iter().find(|c| c.name == name)?.build();
    PLAYED.iter().chain([&SYNTHETIC]).find(|s| s.of == name).and_then(Setup::build).or_else(club).or_else(clean)
}

/// The kit a new instance starts with: the first of [`kits`].
pub fn factory_kit() -> Kit {
    PLAYED[0].build().map_or_else(Kit::new, |k| k.kit)
}

/// The drum machine that was the factory kit before there were played ones. Projects from then that
/// say nothing about their pads mean this one.
pub fn synthetic_kit() -> Kit {
    SYNTHETIC.build().map_or_else(Kit::new, |k| k.kit)
}

/// Names of the pads of a ready-made kit in bank A.
pub fn factory_pad_names() -> [&'static str; BANK_PADS] {
    drum_synth::factory_kit().map(|(name, _)| name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use drum_synth::Family;

    #[test]
    fn every_kit_of_the_drum_synth_is_here_the_default_first() {
        let here = kits();
        let there = drum_synth::kits();
        assert_eq!(here.len(), there.len() + WASHED.len(), "and the clean ones after them");
        assert_eq!(here[0].name, there[0].name);
        assert!(here.iter().zip(there).all(|(a, b)| a.name == b.name), "in the same order");
        for k in there {
            let mine = kit_named(k.name).unwrap_or_else(|| panic!("{} is missing", k.name));
            assert!(!mine.about.is_empty());
            for (i, (_, sound)) in k.sounds.iter().enumerate() {
                let layer = mine.kit.pads[i].layers[0].as_ref().unwrap();
                assert_eq!(layer.source, crate::Source::Synth(*sound), "{} pad {i}", k.name);
            }
        }
        assert_eq!(here[0].kit, factory_kit());
        assert_eq!(kit_named("nothing"), None);
        assert!(here.iter().all(|k| kit_named(k.name).as_ref() == Some(k)));
    }

    #[test]
    fn a_clean_kit_is_the_old_one_without_dirt_on_its_bus() {
        for c in &WASHED {
            let (clean, old) = (kit_named(c.name).unwrap(), kit_named(c.of).unwrap());
            assert_eq!((clean.kit, clean.pads), (old.kit, old.pads), "{}", c.name);
            assert_eq!((clean.bus.grit, clean.bus.clip, clean.bus.glue), (0.0, 0.0, 0.1), "{}", c.name);
            assert_eq!(clean.bus.room, c.room.unwrap_or(old.bus.room), "{}", c.name);
            assert_eq!(BusSettings { room: old.bus.room, glue: old.bus.glue, grit: old.bus.grit, clip: old.bus.clip, ..clean.bus }, old.bus);
        }
        let last: Vec<_> = kits().iter().map(|k| k.name).skip(9).collect();
        assert_eq!(last, ["Dry Seventies Clean", "Break Room Clean", "Two-Tone Clean", "One Drop Clean"]);
    }

    #[test]
    fn the_kits_are_in_range_named_and_their_hats_choke() {
        for k in kits() {
            for (i, name) in k.pads.iter().enumerate() {
                assert!(!name.is_empty() && !k.pads[..i].contains(name), "{} {name}", k.name);
                let pad = &k.kit.pads[i];
                assert!(matches!(&pad.layers[0], Some(l) if l.source.is_synth() && !l.mute), "{} {name}", k.name);
                let under = CLUB.iter().filter(|c| c.setup.of == k.name).flat_map(|c| c.under).filter(|u| u.0 == i).count();
                assert_eq!(pad.layers.iter().flatten().count(), 1 + under, "{} {name}", k.name);
                assert_eq!(*pad, pad.sanitized(), "{} {name}", k.name);
                let hat = name.ends_with("hat") || (*name == "Ride" && k.bus == CLEAN);
                assert_eq!((pad.get("cut") != 0.0, pad.get("cut_by") != 0.0), (hat, hat), "{} {name}", k.name);
            }
            assert!(k.kit.pads[BANK_PADS..].iter().all(Pad::is_empty));
            let c = k.bus.on(Controls::default());
            assert_eq!(c, c.clamped(), "{}", k.name);
        }
    }

    #[test]
    fn played_kits_stand_in_wood_and_the_drum_machine_where_it_was() {
        for k in kits().iter().take(6) {
            let played = k.name != "Synthetic";
            assert_eq!(k.kit.room == RoomKind::Wood, played, "{}", k.name);
            for pad in &k.kit.pads[..BANK_PADS] {
                let Some(Layer { source: crate::Source::Synth(s), .. }) = &pad.layers[0] else { panic!() };
                assert_eq!(s.model.family() == Family::Played, played, "{}", k.name);
            }
        }
        assert_eq!(SYNTHETIC.bus, BusSettings::default());
    }

    #[test]
    fn a_club_kit_has_nothing_on_its_bus() {
        for c in &CLUB {
            let bus = kit_named(c.setup.of).unwrap().bus;
            assert_eq!((bus.room, bus.glue, bus.grit, bus.clip), (0.0, 0.0, 0.0, 0.0), "{}", c.setup.of);
        }
    }
}
