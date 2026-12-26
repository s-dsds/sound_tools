//! Chains worth starting from, as text: a device and its knobs, one after the other. Choices go by their label
//! with `_` for a space.

use amp_kit::Device;

/// Whose dry sound a rig is made for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum For {
    Upright,
    Offbeat,
    Wacka,
    Roots,
}

pub struct Rig {
    pub key: &'static str,
    pub name: &'static str,
    pub instrument: For,
    pub chain: &'static [&'static str],
}

const fn rig(key: &'static str, name: &'static str, instrument: For, chain: &'static [&'static str]) -> Rig {
    Rig { key, name, instrument, chain }
}

/// Five from Jamaica, five from Britain, five from America. Basses get little room or none.
pub const RIGS: [Rig; 15] = [
    rig("ja_skank", "Kingston Skank", For::Offbeat, &[
        "squeeze amount=0.35 speed=0.4",
        "amp_black drive=0.25 bass=0.3 mid=0.6 treble=0.5 age=0.4",
        "cab_open212 mic=0.45 age=0.5",
        "console voice=Jamaican drive=0.35 lowcut=160 mid_hz=1500 mid=3",
        "spring decay=1.8 drip=0.5 tone=0.4 mix=0.16",
        "tape speed=15_ips drive=0.45 age=0.35 bump=0.3 level=-2",
    ]),
    rig("ja_weight", "Yard Weight", For::Roots, &[
        "squeeze amount=0.45 speed=0.3",
        "amp_fliptop drive=0.3 bass=0.6 mid=0.45 treble=0.2 age=0.4",
        "cab_wall415 mic=0.6 age=0.6",
        "console voice=Jamaican drive=0.4 low=3 high=-4",
        "tape speed=7.5_ips drive=0.5 bump=0.8 age=0.4 level=-9",
    ]),
    rig("ja_dub", "Four Track Dub", For::Offbeat, &[
        "amp_black drive=0.25 bass=0.3 mid=0.6 age=0.4",
        "cab_open12 mic=0.5 age=0.5",
        "phaser voice=Deep_Twin rate=0.08 depth=0.8 feedback=0.35 width=0.5",
        "three_heads heads=1_+_3 time=1/8 feedback=0.55 tone=0.35 wear=0.5 spring=0.5 mix=0.35",
        "isolator low=0.35 highpass=100_Hz",
        "console voice=Jamaican drive=0.4",
        "tape speed=15_ips drive=0.45 age=0.4 level=-1.5",
    ]),
    rig("ja_wah", "Tin Roof Wah", For::Wacka, &[
        "wah model=Velvet pedal=0.45",
        "amp_tweed drive=0.2 bass=0.35 age=0.5",
        "cab_open12 mic=0.5 age=0.6",
        "console voice=Jamaican drive=0.45 lowcut=120",
        "spring decay=1.4 drip=0.35 tone=0.35 mix=0.1",
        "tape speed=7.5_ips drive=0.5 age=0.4 bump=0.4 level=2.5",
    ]),
    rig("ja_mento", "Hotel Band", For::Upright, &[
        "console voice=Jamaican drive=0.25 low=2 mid_hz=900 mid=2",
        "room size=0.15 decay=0.3 tone=0.3 mix=0.1",
        "tape speed=7.5_ips drive=0.4 bump=0.6 age=0.45 level=-5.5",
    ]),
    rig("uk_system", "House of Joy", For::Roots, &[
        "amp_house drive=0.3 bass=0.55 mid=0.5 treble=0.3 age=0.3",
        "cab_folded18 mic=0.4 age=0.3",
        "isolator low=0.6 high=0.4",
        "console voice=British drive=0.35 low=2",
        "tape speed=15_ips drive=0.45 bump=0.6 age=0.2 level=-7",
    ]),
    rig("uk_chop", "Checkerboard Chop", For::Offbeat, &[
        "squeeze amount=0.4 speed=0.6",
        "amp_chime drive=0.2 bass=0.3 mid=0.5 treble=0.45 age=0.2",
        "cab_chime212 mic=0.4 age=0.3",
        "console voice=British drive=0.3 lowcut=140 mid_hz=2200 mid=2",
        "plate decay=0.9 damper=0.6 predelay=8 mix=0.07",
        "tape speed=15_ips drive=0.35",
    ]),
    rig("uk_dub", "Basement Dub", For::Offbeat, &[
        "amp_solid drive=0.3 bass=0.4 treble=0.45",
        "cab_open212 mic=0.45 age=0.3",
        "swirl voice=Chorus rate=0.5 depth=0.5 width=0.6 mix=0.35",
        "buckets time=1/8. feedback=0.55 tone=0.4 wear=0.35 duck=0.3 mix=0.3",
        "plate decay=2.2 damper=0.5 lowcut=300 mix=0.12",
        "console voice=British drive=0.35 lowcut=150 level=-2",
    ]),
    rig("uk_session", "Rainy Session", For::Wacka, &[
        "squeeze amount=0.35",
        "wah model=Weeper pedal=0.4",
        "amp_british drive=0.15 bass=0.4 treble=0.4 age=0.3",
        "cab_closed412 mic=0.5 age=0.5",
        "console voice=British drive=0.35 lowcut=90 mid_hz=800 mid=2",
        "room size=0.5 decay=0.5 tone=0.4 mix=0.1",
        "tape speed=15_ips drive=0.45 age=0.25 level=2",
    ]),
    rig("uk_smoke", "Smoke and Vinyl", For::Upright, &[
        "squeeze amount=0.4 speed=0.35",
        "amp_house drive=0.15 bass=0.45 mid=0.6 treble=0.35 age=0.3",
        "cab_bass15 mic=0.5 age=0.4",
        "console voice=British drive=0.4",
        "room size=0.3 decay=0.35 tone=0.25 mix=0.06",
        "tape speed=7.5_ips drive=0.55 bump=0.6 age=0.5 wow=0.35 hiss=0.3 level=-3.5",
    ]),
    rig("us_stakeout", "Night Shift", For::Wacka, &[
        "squeeze amount=0.4 speed=0.5",
        "wah model=Prowler pedal=0.45",
        "amp_black drive=0.25 bass=0.4 mid=0.6 treble=0.4 age=0.4",
        "cab_open212 mic=0.45 age=0.5",
        "console voice=British drive=0.35 lowcut=100",
        "plate decay=1.1 damper=0.6 predelay=18 mix=0.06",
        "tape speed=15_ips drive=0.5 age=0.3 level=3.5",
    ]),
    rig("us_phase", "Slow Traffic", For::Wacka, &[
        "phaser voice=Four_Stage rate=0.45 depth=0.7 center=650 feedback=0.3",
        "amp_tweed drive=0.15 bass=0.4 age=0.3",
        "cab_open410 mic=0.5 age=0.5",
        "room size=0.25 decay=0.3 tone=0.35 mix=0.1",
        "tape speed=15_ips drive=0.5 age=0.35 level=3",
    ]),
    rig("us_late", "Late Set", For::Upright, &[
        "amp_jazz drive=0.2 bass=0.45 mid=0.6 treble=0.5 age=0.3",
        "cab_jazz12 mic=0.5 age=0.4",
        "console voice=British drive=0.25",
        "room size=0.55 decay=0.55 tone=0.35 distance=0.5 mix=0.08",
        "tape speed=15_ips drive=0.4 age=0.3",
    ]),
    rig("us_flat", "Flat Wounds", For::Roots, &[
        "squeeze amount=0.5 speed=0.4",
        "amp_fliptop drive=0.35 bass=0.5 mid=0.6 treble=0.3 age=0.3",
        "cab_bass15 mic=0.45 age=0.4",
        "console voice=British drive=0.35 mid_hz=700 mid=2",
        "tape speed=15_ips drive=0.5 bump=0.6 age=0.3 level=-3",
    ]),
    rig("us_soul", "Sunday Soul", For::Offbeat, &[
        "amp_tweed drive=0.2 bass=0.4 treble=0.45 age=0.3",
        "tremolo time=1/8 depth=0.35",
        "cab_open12 mic=0.45 age=0.5",
        "spring decay=1.6 drip=0.3 tone=0.35 mix=0.12",
        "console voice=British drive=0.3 lowcut=110",
        "tape speed=15_ips drive=0.45 age=0.3",
    ]),
];

/// A device and its settings from text: `"room size=0.2"`.
pub fn device(text: &str, sr: f64) -> Device {
    let mut words = text.split_whitespace();
    let key = words.next().expect("the name of a device");
    let mut d = Device::new(key, sr).unwrap_or_else(|| panic!("no device called {key}"));
    for word in words {
        let (knob, value) = word.split_once('=').unwrap_or_else(|| panic!("{word}: knob=value"));
        let i = d.spec().knob(knob).unwrap_or_else(|| panic!("{key} has no knob called {knob}"));
        let k = &d.spec().knobs[i];
        // Labels first, since "15 ips" would do as a number, too; then plain values as the table has them.
        let label = match k.shape {
            dsp_kit::spec::Shape::Choice(labels) => labels.iter().position(|l| l.replace(' ', "_") == value),
            _ => None,
        };
        let value = label.map(|l| l as f32).or_else(|| value.parse().ok()).unwrap_or_else(|| panic!("{word}: what is that?"));
        assert!((k.min..=k.max).contains(&value), "{key} {word}: {} to {}", k.min, k.max);
        d.turn(i, value);
    }
    d
}

/// Runs a stereo sound through a chain, at 78 beats a minute.
pub fn play(chain: &[&str], l: &mut [f32], r: &mut [f32], sr: f64, mut after: impl FnMut(&str, &[f32], &[f32])) {
    for text in chain {
        let mut d = device(text, sr);
        d.tempo(78.0, 0.0);
        l.chunks_mut(32).zip(r.chunks_mut(32)).for_each(|(l, r)| d.process(l, r));
        after(text, l, r);
    }
}
