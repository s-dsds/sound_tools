//! Whole rigs to start from.
//!
//! Each is written down as its boxes, with the knobs that do not stand as they come out of the carton, and
//! its cables as chains: `in > desk > cut > out | desk > echo*0.4 > tank > echo*0.5` is a desk, a filter
//! behind it, and an echo beside it that gets 40 % of the desk, feeds the springs, and hears them again. A
//! number belongs to the cable that leads there. Knobs are in the units of the device's table, choices go by
//! their label with `_` for a space.

pub mod desks;

use crate::kind::Kind;
use crate::rig::{tidy::tidy, Board, End, Grip, Handle, Name};
use dsp_kit::spec::Shape;
use std::sync::LazyLock;

/// Shelves in the shop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Jamaica,
    Uk,
    Seventies,
    Clean,
}

impl Group {
    pub const ALL: [Group; 4] = [Group::Jamaica, Group::Uk, Group::Seventies, Group::Clean];
    pub const fn name(self) -> &'static str {
        ["Jamaica", "UK", "Seventies", "Clean"][self as usize]
    }
}

/// What a rig was made for. It works with all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fits {
    Both,
    Basses,
    Guitars,
}

impl Fits {
    pub fn kind(self, kind: Kind) -> bool {
        match self {
            Fits::Both => true,
            Fits::Basses => !kind.is_guitar(),
            Fits::Guitars => kind.is_guitar(),
        }
    }
}

/// A rig in the shop.
#[derive(Clone, Debug)]
pub struct RigPreset {
    pub group: Group,
    pub fits: Fits,
    /// One sentence for a tooltip.
    pub about: &'static str,
    /// Its name is in its rig.
    pub board: Board,
}

impl RigPreset {
    pub fn name(&self) -> &str {
        self.board.rig.name.as_str()
    }
}

/// How one is written down.
struct Recipe {
    name: &'static str,
    group: Group,
    fits: Fits,
    about: &'static str,
    /// What the cables call it, the key of the device, and its knobs.
    boxes: &'static [(&'static str, &'static str, &'static str)],
    cables: &'static str,
    /// What the wheel and the pressure move when they are on the rig, and how far: "desk > echo" or
    /// "cut.low".
    hands: [(&'static str, f32); 2],
}

const NONE: (&str, f32) = ("", 0.0);

/// "desk > echo": the cable between two boxes.
fn end(names: &[&str], name: &str) -> Option<End> {
    match name {
        "in" => Some(End::Input(0)),
        "mic" => Some(End::Input(1)),
        "out" => Some(End::Output),
        _ => names.iter().position(|n| *n == name).map(|i| End::Box(i as u8)),
    }
}

/// Builds it, or says what is not there.
fn read(r: &Recipe) -> Result<Board, String> {
    let mut board = Board::EMPTY;
    board.rig.name = Name::new(r.name);
    let names: Vec<&str> = r.boxes.iter().map(|b| b.0).collect();
    for (name, device, knobs) in r.boxes {
        let place = board.put(device, (0.0, 0.0), &[]).ok_or_else(|| (*device).to_owned())?;
        for word in knobs.split_whitespace() {
            let (key, value) = word.split_once('=').ok_or_else(|| format!("{name}: {word}"))?;
            let model = board.rig.device(place.into()).ok_or("no device")?;
            let spec = model.knob(key).map(|k| model.knobs[k]).ok_or_else(|| format!("{name} has no {key}"))?;
            // Spaces part the knobs, so in lists a _ stands for one. Labels first: "15 ips" would do as a
            // number too.
            let label = match spec.shape {
                Shape::Choice(labels) => labels.iter().position(|l| l.replace(' ', "_") == value).map(|i| i as f32),
                _ => None,
            };
            let value = label.or_else(|| value.parse().ok()).filter(|v| (spec.min..=spec.max).contains(v));
            let value = value.ok_or_else(|| format!("{name}: {word}"))?;
            board.set(place.into(), key, value);
        }
    }
    for chain in r.cables.split('|') {
        let mut from: Option<End> = None;
        for link in chain.split('>') {
            let (name, gain) = link.trim().split_once('*').unwrap_or((link.trim(), "1"));
            let to = end(&names, name).ok_or_else(|| format!("{:?}: what is {name:?}?", r.name))?;
            let gain = gain.parse().map_err(|_| format!("{link:?}"))?;
            if let Some(from) = from {
                board.rig.connect(from, to, gain).ok_or_else(|| format!("{:?}: no cable to {name:?}", r.name))?;
            }
            from = Some(to);
        }
    }
    tidy(&mut board.rig);
    for (hand, (what, to)) in r.hands.iter().enumerate().filter(|(_, h)| !h.0.is_empty()) {
        let on = if let Some((from, to)) = what.split_once('>') {
            let ends = end(&names, from.trim()).zip(end(&names, to.trim()));
            ends.and_then(|(from, to)| board.rig.between(from, to)).map(|i| Handle::Cable(i as u8))
        } else {
            let place = what.split_once('.').and_then(|(name, knob)| Some((names.iter().position(|n| *n == name)?, knob)));
            place.and_then(|(i, knob)| Some(Handle::Knob { place: i as u8, knob: board.rig.device(i)?.knob(knob)? as u8 }))
        };
        board.rig.hands[hand] = Some(Grip { on: on.ok_or_else(|| format!("{:?}: no {what:?}", r.name))?, to: *to });
    }
    Ok(board.sanitized())
}

static RIGS: LazyLock<Vec<RigPreset>> = LazyLock::new(|| {
    let made = |r: &Recipe| read(r).ok().map(|board| RigPreset { group: r.group, fits: r.fits, about: r.about, board });
    RECIPES.iter().filter_map(made).collect()
});

/// All of them, by group. Built on first use, not for the audio thread.
pub fn rigs() -> &'static [RigPreset] {
    &RIGS
}

pub fn named(name: &str) -> Option<&'static RigPreset> {
    rigs().iter().find(|r| r.name().eq_ignore_ascii_case(name))
}

use Fits::{Basses, Both, Guitars};
use Group::{Clean, Jamaica, Seventies, Uk};

const RECIPES: &[Recipe] = &[
    Recipe {
        name: "Kingston Skank",
        group: Jamaica,
        fits: Guitars,
        about: "A clean combo close to the desk, a little spring, a tape pushed hard: the chop between the beats.",
        boxes: &[
            ("comp", "squeeze", "amount=0.35 speed=0.4"),
            ("amp", "amp_black", "drive=0.25 bass=0.3 mid=0.6 treble=0.5 age=0.4"),
            ("cab", "cab_open212", "mic=0.45 age=0.5"),
            ("desk", "console", "voice=Jamaican drive=0.35 lowcut=160 mid_hz=1500 mid=3"),
            ("tank", "spring", "decay=1.8 drip=0.5 tone=0.4 mix=0.16"),
            ("tape", "tape", "speed=15_ips drive=0.45 age=0.35 bump=0.3 level=1"),
        ],
        cables: "in > comp > amp > cab > desk > tank > tape > out",
        hands: [("tank.mix", 0.45), ("amp.drive", 0.7)],
    },
    Recipe {
        name: "Four Track Dub",
        group: Jamaica,
        fits: Guitars,
        about: "A slow deep phaser, three tape heads with their springs, the lows cut in front of the last tape.",
        boxes: &[
            ("amp", "amp_black", "drive=0.25 bass=0.3 mid=0.6 age=0.4"),
            ("cab", "cab_open12", "mic=0.5 age=0.5"),
            ("phase", "phaser", "voice=Deep_Twin rate=0.08 depth=0.8 feedback=0.35 width=0.5"),
            ("heads", "three_heads", "heads=1_+_3 time=1/8 feedback=0.55 tone=0.35 wear=0.5 spring=0.5 mix=1"),
            ("cut", "isolator", "low=0.35 highpass=100_Hz"),
            ("desk", "console", "voice=Jamaican drive=0.4"),
            ("tape", "tape", "speed=15_ips drive=0.45 age=0.4"),
        ],
        cables: "in > amp > cab > phase > cut > desk > tape > out | phase > heads*0.55 > cut",
        hands: [("phase > heads", 1.4), ("cut.low", 0.0)],
    },
    Recipe {
        name: "Round and Round",
        group: Jamaica,
        fits: Both,
        about: "Echo into isolator into springs and back into the echo. The dry sound goes past it all.",
        boxes: &[
            ("desk", "console", "voice=Jamaican drive=0.35"),
            ("echo", "tape_echo", "time=1/8. feedback=0.25 tone=0.35 wear=0.45 duck=0.35 width=0.5 mix=1"),
            ("cut", "isolator", "low=0.1 high=0.4 highpass=150_Hz"),
            ("tank", "spring", "decay=2.4 drip=0.6 tone=0.35 mix=1"),
            ("tape", "tape", "speed=15_ips drive=0.4 bump=0.5 age=0.35 level=-2.5"),
        ],
        cables: "in > desk > tape > out | \
            desk > echo*0.25 > cut > tape*0.8 | \
            cut > tank*0.45 > tape*0.45 | \
            cut > echo*0.45 | \
            tank > echo*0.3",
        hands: [("desk > echo", 1.2), ("cut > echo", 0.95)],
    },
    Recipe {
        name: "Tin Roof Wah",
        group: Jamaica,
        fits: Guitars,
        about: "A small tired combo, a dark pedal, a little tin behind it.",
        boxes: &[
            ("wah", "wah", "model=Velvet pedal=0.45"),
            ("amp", "amp_tweed", "drive=0.2 bass=0.35 age=0.5"),
            ("cab", "cab_open12", "mic=0.5 age=0.6"),
            ("desk", "console", "voice=Jamaican drive=0.45 lowcut=120"),
            ("tank", "spring", "decay=1.4 drip=0.35 tone=0.35 mix=0.1"),
            ("tape", "tape", "speed=7.5_ips drive=0.5 age=0.4 bump=0.4 level=2.5"),
        ],
        cables: "in > wah > amp > cab > desk > tank > tape > out",
        hands: [("wah.pedal", 1.0), ("amp.drive", 0.7)],
    },
    Recipe {
        name: "Yard Weight",
        group: Jamaica,
        fits: Basses,
        about: "A wardrobe of fifteens, the desk leaning into the lows, slow tape. No room, no echo.",
        boxes: &[
            ("comp", "squeeze", "amount=0.45 speed=0.3"),
            ("amp", "amp_fliptop", "drive=0.3 bass=0.6 mid=0.45 treble=0.2 age=0.4"),
            ("cab", "cab_wall415", "mic=0.6 age=0.6"),
            ("desk", "console", "voice=Jamaican drive=0.4 low=3 high=-4"),
            ("tape", "tape", "speed=7.5_ips drive=0.5 bump=0.8 age=0.4 level=-10.5"),
        ],
        cables: "in > comp > amp > cab > desk > tape > out",
        hands: [("amp.drive", 0.75), ("cab.mic", 0.2)],
    },
    Recipe {
        name: "Version Drop",
        group: Jamaica,
        fits: Basses,
        about: "Dry and deep, until a note is thrown: it comes back without its lows, again and again.",
        boxes: &[
            ("amp", "amp_fliptop", "drive=0.25 bass=0.6 mid=0.5 treble=0.25 age=0.4"),
            ("cab", "cab_scoop18", "mic=0.5 age=0.5"),
            ("echo", "tape_echo", "time=1/4. feedback=0.3 tone=0.4 wear=0.5 duck=0.5 width=0.4 mix=1"),
            ("cut", "isolator", "low=0 high=0.35 highpass=250_Hz"),
            ("tank", "spring", "decay=2 drip=0.5 tone=0.35 mix=1"),
            ("tape", "tape", "speed=7.5_ips drive=0.45 bump=0.7 age=0.4 level=-6"),
        ],
        cables: "in > amp > cab > tape > out | \
            cab > echo*0 > cut > tape*0.8 | \
            cut > tank*0.4 > tape*0.35 | \
            cut > echo*0.5",
        hands: [("cab > echo", 1.0), ("amp.drive", 0.7)],
    },
    Recipe {
        name: "Hotel Band",
        group: Jamaica,
        fits: Both,
        about: "One microphone, a warm desk and a small room with curtains.",
        boxes: &[
            ("desk", "console", "voice=Jamaican drive=0.25 low=2 mid_hz=900 mid=2"),
            ("room", "room", "size=0.15 decay=0.3 tone=0.3 mix=0.1"),
            ("tape", "tape", "speed=7.5_ips drive=0.4 bump=0.6 age=0.45 level=-3.5"),
        ],
        cables: "in > desk > room > tape > out",
        hands: [("desk.drive", 0.8), ("room.mix", 0.3)],
    },
    Recipe {
        name: "Checkerboard Chop",
        group: Uk,
        fits: Guitars,
        about: "Small chiming combo, a bright desk, a short dark plate: quick, dry and upstairs.",
        boxes: &[
            ("comp", "squeeze", "amount=0.4 speed=0.6"),
            ("amp", "amp_chime", "drive=0.2 bass=0.3 mid=0.5 treble=0.45 age=0.2"),
            ("cab", "cab_chime212", "mic=0.4 age=0.3"),
            ("desk", "console", "voice=British drive=0.3 lowcut=140 mid_hz=2200 mid=2"),
            ("plate", "plate", "decay=0.9 damper=0.6 predelay=8 mix=0.07"),
            ("tape", "tape", "speed=15_ips drive=0.35 level=-0.5"),
        ],
        cables: "in > comp > amp > cab > desk > plate > tape > out",
        hands: [("plate.mix", 0.35), ("amp.drive", 0.7)],
    },
    Recipe {
        name: "Basement Dub",
        group: Uk,
        fits: Guitars,
        about: "Chorus, dark echoes and a plate behind them, in a damp room under the street.",
        boxes: &[
            ("amp", "amp_solid", "drive=0.3 bass=0.4 treble=0.45"),
            ("cab", "cab_open212", "mic=0.45 age=0.3"),
            ("sway", "swirl", "voice=Chorus rate=0.5 depth=0.5 width=0.6 mix=0.35"),
            ("echo", "buckets", "time=1/8. feedback=0.55 tone=0.4 wear=0.35 duck=0.3 mix=1"),
            ("plate", "plate", "decay=2.2 damper=0.5 lowcut=300 mix=1"),
            ("desk", "console", "voice=British drive=0.35 lowcut=150 level=-0.5"),
        ],
        cables: "in > amp > cab > sway > desk > out | \
            sway > echo*0.4 > desk | \
            echo > plate*0.6 > desk*0.4 | \
            sway > plate*0.12",
        hands: [("sway > echo", 1.3), ("echo.feedback", 0.88)],
    },
    Recipe {
        name: "Night Bus Siren",
        group: Uk,
        fits: Both,
        about: "The echoes go round through a cut and a slow deep phaser: let it run and it starts to sing.",
        boxes: &[
            ("desk", "console", "voice=British drive=0.35"),
            ("echo", "buckets", "time=1/4. feedback=0.1 tone=0.5 wear=0.4 duck=0.3 width=0.5 mix=1"),
            ("cut", "isolator", "low=0 mid=0.55 highpass=250_Hz"),
            ("phase", "phaser", "voice=Deep_Twin rate=0.06 depth=0.9 feedback=0.4 width=0.6"),
            ("plate", "plate", "decay=2.6 damper=0.5 lowcut=400 mix=1"),
            ("tape", "tape", "speed=15_ips drive=0.4 age=0.2 level=-3"),
        ],
        cables: "in > desk > tape > out | \
            desk > echo*0.25 > cut > phase > tape*0.8 | \
            phase > plate*0.3 > tape*0.35 | \
            phase > echo*0.5",
        hands: [("desk > echo", 1.1), ("phase > echo", 0.95)],
    },
    Recipe {
        name: "Rainy Session",
        group: Uk,
        fits: Guitars,
        about: "A closed wall of four in a panelled room, the pedal half open.",
        boxes: &[
            ("comp", "squeeze", "amount=0.35"),
            ("wah", "wah", "model=Weeper pedal=0.4"),
            ("amp", "amp_british", "drive=0.15 bass=0.4 treble=0.4 age=0.3"),
            ("cab", "cab_closed412", "mic=0.5 age=0.5"),
            ("desk", "console", "voice=British drive=0.35 lowcut=90 mid_hz=800 mid=2"),
            ("room", "room", "size=0.5 decay=0.5 tone=0.4 mix=0.1"),
            ("tape", "tape", "speed=15_ips drive=0.45 age=0.25 level=2.5"),
        ],
        cables: "in > comp > wah > amp > cab > desk > room > tape > out",
        hands: [("wah.pedal", 1.0), ("amp.drive", 0.7)],
    },
    Recipe {
        name: "House of Joy",
        group: Uk,
        fits: Basses,
        about: "The valve amp of a sound system into a folded horn, with the isolator in the hand.",
        boxes: &[
            ("amp", "amp_house", "drive=0.3 bass=0.55 mid=0.5 treble=0.3 age=0.3"),
            ("cab", "cab_folded18", "mic=0.4 age=0.3"),
            ("cut", "isolator", "low=0.6 high=0.4"),
            ("desk", "console", "voice=British drive=0.35 low=2"),
            ("tape", "tape", "speed=15_ips drive=0.45 bump=0.6 age=0.2 level=-9"),
        ],
        cables: "in > amp > cab > cut > desk > tape > out",
        hands: [("cut.low", 0.0), ("amp.drive", 0.75)],
    },
    Recipe {
        name: "Smoke and Vinyl",
        group: Uk,
        fits: Basses,
        about: "Off an old record: thick valves, slow tape, a little hiss.",
        boxes: &[
            ("comp", "squeeze", "amount=0.4 speed=0.35"),
            ("amp", "amp_house", "drive=0.15 bass=0.45 mid=0.6 treble=0.35 age=0.3"),
            ("cab", "cab_bass15", "mic=0.5 age=0.4"),
            ("desk", "console", "voice=British drive=0.4"),
            ("room", "room", "size=0.3 decay=0.35 tone=0.25 mix=0.06"),
            ("tape", "tape", "speed=7.5_ips drive=0.55 bump=0.6 age=0.5 wow=0.35 hiss=0.3 level=-5.5"),
        ],
        cables: "in > comp > amp > cab > desk > room > tape > out",
        hands: [("tape.wow", 0.9), ("amp.drive", 0.7)],
    },
    Recipe {
        name: "Night Shift",
        group: Seventies,
        fits: Guitars,
        about: "The wide pedal, a scooped combo, a short plate far behind: a chase through a wet city.",
        boxes: &[
            ("comp", "squeeze", "amount=0.4 speed=0.5"),
            ("wah", "wah", "model=Prowler pedal=0.45"),
            ("amp", "amp_black", "drive=0.25 bass=0.4 mid=0.6 treble=0.4 age=0.4"),
            ("cab", "cab_open212", "mic=0.45 age=0.5"),
            ("desk", "console", "voice=British drive=0.35 lowcut=100"),
            ("plate", "plate", "decay=1.1 damper=0.6 predelay=18 mix=0.06"),
            ("tape", "tape", "speed=15_ips drive=0.5 age=0.3 level=3.5"),
        ],
        cables: "in > comp > wah > amp > cab > desk > plate > tape > out",
        hands: [("wah.pedal", 1.0), ("amp.drive", 0.75)],
    },
    Recipe {
        name: "Slow Traffic",
        group: Seventies,
        fits: Guitars,
        about: "Four stages of phaser into a small old combo.",
        boxes: &[
            ("phase", "phaser", "voice=Four_Stage rate=0.45 depth=0.7 center=650 feedback=0.3"),
            ("amp", "amp_tweed", "drive=0.15 bass=0.4 age=0.3"),
            ("cab", "cab_open410", "mic=0.5 age=0.5"),
            ("room", "room", "size=0.25 decay=0.3 tone=0.35 mix=0.1"),
            ("tape", "tape", "speed=15_ips drive=0.5 age=0.35 level=2"),
        ],
        cables: "in > phase > amp > cab > room > tape > out",
        hands: [("phase.rate", 0.85), ("amp.drive", 0.7)],
    },
    Recipe {
        name: "Sunday Soul",
        group: Seventies,
        fits: Guitars,
        about: "A pulsing lamp, a little spring, everything warm.",
        boxes: &[
            ("amp", "amp_tweed", "drive=0.2 bass=0.4 treble=0.45 age=0.3"),
            ("lamp", "tremolo", "time=1/8 depth=0.35"),
            ("cab", "cab_open12", "mic=0.45 age=0.5"),
            ("tank", "spring", "decay=1.6 drip=0.3 tone=0.35 mix=0.12"),
            ("desk", "console", "voice=British drive=0.3 lowcut=110"),
            ("tape", "tape", "speed=15_ips drive=0.45 age=0.3 level=-2.5"),
        ],
        cables: "in > amp > lamp > cab > tank > desk > tape > out",
        hands: [("lamp.depth", 1.0), ("amp.drive", 0.7)],
    },
    Recipe {
        name: "Two Reels",
        group: Seventies,
        fits: Guitars,
        about: "Fuzz into a cooked combo, and two tape machines that overtake each other.",
        boxes: &[
            ("fuzz", "fuzz", "gain=0.35 tone=0.4 level=-4"),
            ("amp", "amp_tweed", "drive=0.35 bass=0.4 treble=0.45 age=0.4"),
            ("cab", "cab_open410", "mic=0.5 age=0.5"),
            ("reels", "swirl", "voice=Two_Tapes rate=0.08 depth=0.8 feedback=0.15 width=0.4"),
            ("room", "room", "size=0.35 decay=0.4 tone=0.35 mix=0.1"),
            ("tape", "tape", "speed=15_ips drive=0.5 age=0.35 level=0.5"),
        ],
        cables: "in > fuzz > amp > cab > reels > room > tape > out",
        hands: [("fuzz.gain", 0.9), ("reels.feedback", 0.7)],
    },
    Recipe {
        name: "Flat Wounds",
        group: Seventies,
        fits: Basses,
        about: "The round studio amp and one big speaker, evened out, on tape.",
        boxes: &[
            ("comp", "squeeze", "amount=0.5 speed=0.4"),
            ("amp", "amp_fliptop", "drive=0.35 bass=0.5 mid=0.6 treble=0.3 age=0.3"),
            ("cab", "cab_bass15", "mic=0.45 age=0.4"),
            ("desk", "console", "voice=British drive=0.35 mid_hz=700 mid=2"),
            ("tape", "tape", "speed=15_ips drive=0.5 bump=0.6 age=0.3 level=-5"),
        ],
        cables: "in > comp > amp > cab > desk > tape > out",
        hands: [("amp.drive", 0.8), ("cab.mic", 0.1)],
    },
    Recipe {
        name: "Late Set",
        group: Seventies,
        fits: Both,
        about: "A dark little valve combo near the bar of a small club, and a microphone that hears the string itself.",
        boxes: &[
            ("amp", "amp_jazz", "drive=0.2 bass=0.45 mid=0.6 treble=0.5 age=0.3"),
            ("cab", "cab_jazz12", "mic=0.5 age=0.4"),
            ("past", "direct", "turn=110 wait=0.1"),
            ("desk", "console", "voice=British drive=0.25"),
            ("room", "room", "size=0.55 decay=0.55 tone=0.35 distance=0.5 mix=0.08"),
            ("tape", "tape", "speed=15_ips drive=0.4 age=0.3 level=-3"),
        ],
        cables: "in > amp > cab > desk*0.75 > room > tape > out | mic > past > desk*0.3",
        hands: [("amp.drive", 0.7), ("room.mix", 0.3)],
    },
    Recipe {
        name: "Mud and Gravel",
        group: Seventies,
        fits: Basses,
        about: "The lows stay clean in a big box; only what is above them goes through fuzz and a small amp.",
        boxes: &[
            ("comp", "squeeze", "amount=0.4 speed=0.4"),
            ("low", "amp_fliptop", "drive=0.2 bass=0.55 mid=0.45 treble=0.2 age=0.3"),
            ("big", "cab_bass15", "mic=0.6 age=0.4"),
            ("cut", "isolator", "low=0 highpass=150_Hz"),
            ("fuzz", "fuzz", "gain=0.4 tone=0.35"),
            ("high", "amp_tweed", "drive=0.45 bass=0.3 treble=0.35 age=0.4"),
            ("small", "cab_open12", "mic=0.6 age=0.5"),
            ("tape", "tape", "speed=15_ips drive=0.45 bump=0.5 age=0.3 level=-5"),
        ],
        cables: "in > comp > low > big > tape > out | comp > cut > fuzz > high > small > tape*0.3",
        hands: [("small > tape", 0.9), ("fuzz.gain", 0.9)],
    },
    Recipe {
        name: "Bare Wire",
        group: Clean,
        fits: Both,
        about: "The instrument straight into the output.",
        boxes: &[],
        cables: "in > out",
        hands: [NONE, NONE],
    },
    Recipe {
        name: "Straight to Tape",
        group: Clean,
        fits: Both,
        about: "Desk and tape, nothing else.",
        boxes: &[
            ("desk", "console", "voice=British drive=0.2"),
            ("tape", "tape", "speed=30_ips drive=0.25 age=0.1 level=-2.5"),
        ],
        cables: "in > desk > tape > out",
        hands: [("desk.drive", 0.8), ("tape.drive", 0.9)],
    },
    Recipe {
        name: "Glass Combo",
        group: Clean,
        fits: Guitars,
        about: "The American combo as clean as it goes, in a small wooden room.",
        boxes: &[
            ("comp", "squeeze", "amount=0.25"),
            ("amp", "amp_black", "drive=0.12 bass=0.4 mid=0.55 treble=0.5"),
            ("cab", "cab_open212", "mic=0.4 age=0.2"),
            ("room", "room", "size=0.2 decay=0.3 tone=0.4 mix=0.08"),
        ],
        cables: "in > comp > amp > cab > room > out*1.12",
        hands: [("room.mix", 0.35), ("amp.drive", 0.6)],
    },
    Recipe {
        name: "Round Fifteen",
        group: Clean,
        fits: Basses,
        about: "A quiet studio amp, and past it the string itself: a direct box, or the microphone before a double bass.",
        boxes: &[
            ("comp", "squeeze", "amount=0.3 speed=0.4"),
            ("amp", "amp_fliptop", "drive=0.1 bass=0.5 mid=0.5 treble=0.35"),
            ("cab", "cab_bass15", "mic=0.45"),
            ("past", "direct", "turn=46 wait=0.2"),
            ("desk", "mixer", ""),
        ],
        cables: "in > comp > amp > cab > desk*0.5 > out*0.89 | mic > past > desk*0.5",
        hands: [("amp.drive", 0.7), ("past > desk", 1.0)],
    },
    Recipe {
        name: "Wooden Floor",
        group: Clean,
        fits: Both,
        about: "A good microphone at some distance, and the floor of a small hall.",
        boxes: &[
            ("comp", "squeeze", "amount=0.25 speed=0.3"),
            ("desk", "console", "voice=British drive=0.15 mid_hz=1000 mid=1.5"),
            ("room", "room", "size=0.45 decay=0.5 tone=0.35 distance=0.45 mix=0.1"),
        ],
        cables: "mic > comp > desk > room > out*0.84",
        hands: [("room.mix", 0.35), ("comp.amount", 0.8)],
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use amp_kit::Category;
    use std::collections::HashSet;

    #[test]
    fn every_recipe_can_be_built() {
        let wrong: Vec<String> = RECIPES.iter().filter_map(|r| read(r).err().map(|e| format!("{}: {e}", r.name))).collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn the_shop_is_in_order() {
        let names: HashSet<&str> = rigs().iter().map(RigPreset::name).collect();
        assert_eq!(names.len(), RECIPES.len(), "no name twice, none too long");
        assert!(RECIPES.iter().all(|r| names.contains(r.name)), "and none cut short");
        for group in Group::ALL {
            for kind in Kind::INSTRUMENTS {
                assert!(rigs().iter().any(|r| r.group == group && r.fits.kind(kind)), "{group:?} for {kind:?}");
            }
        }
        for r in rigs() {
            let rig = &r.board.rig;
            assert_eq!(r.board.rig, rig.sanitized());
            assert!(r.about.ends_with('.') && rig.boxes.iter().flatten().count() <= 8, "{}", r.name());
            let heard = rig.plan().heard;
            assert!((0..rig.boxes.len()).all(|i| rig.boxes[i].is_none() || heard[i]), "{}: a box nobody hears", r.name());
            // A bass stays dry: what rings stands beside it, or its mix is low.
            for (i, m) in (0..rig.boxes.len()).filter_map(|i| Some((i, rig.device(i)?))) {
                let mix = r.board.get(i, "mix").filter(|_| matches!(m.category, Category::Spaces | Category::Echoes));
                assert!(r.fits == Fits::Guitars || mix.is_none_or(|m| m <= 0.1 || m == 1.0), "{} drowns", r.name());
            }
        }
    }
}
