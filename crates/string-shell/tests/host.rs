//! Drives the plugins through the CLAP API the way a host does, in-process.

mod common;

use clack_extensions::audio_ports::{AudioPortFlags, AudioPortInfoBuffer, AudioPortType, PluginAudioPorts};
use clack_extensions::note_name::{NoteNameBuffer, PluginNoteName};
use clack_extensions::note_ports::{NoteDialect, NoteDialects, NotePortInfoBuffer, PluginNotePorts};
use clack_extensions::params::{ParamInfoBuffer, ParamInfoFlags, ParamRescanFlags, PluginParams};
use clack_host::events::event_types::NoteExpressionType;
use clack_host::prelude::*;
use common::*;
use string_engine::params::{box_at, exposed, index_of, table};
use string_engine::patch::{Groove, Step};
use string_engine::rig::names;
use string_engine::{Board, Kind, Patch};

fn at(key: &str) -> usize {
    index_of(key).unwrap_or_else(|| panic!("no parameter {key}"))
}

/// A key in the middle of what the instrument plays.
fn middle(kind: Kind) -> u8 {
    kind.range().0 + 12
}

// ---- what they say they are ---------------------------------------------------------------

#[test]
fn each_describes_itself_as_a_stereo_instrument() {
    for kind in Kind::INSTRUMENTS {
        let entry = entry(kind);
        let factory = entry.get_plugin_factory().unwrap();
        let descriptors: Vec<_> = factory.plugin_descriptors().collect();
        assert_eq!(descriptors.len(), 1);
        assert_eq!(descriptors[0].name().unwrap().to_str().unwrap(), kind.name());
        let features: Vec<&str> = descriptors[0].features().map(|f| f.to_str().unwrap()).collect();
        assert_eq!(features, ["instrument", "synthesizer", "stereo"]);

        let mut instance = new_instance(kind);
        let plugin = instance.plugin_handle();
        let ports = plugin.get_extension::<PluginAudioPorts>().unwrap();
        assert_eq!((ports.count(&plugin, true), ports.count(&plugin, false)), (0, 1));
        let mut buffer = AudioPortInfoBuffer::new();
        let info = ports.get(&plugin, 0, false, &mut buffer).unwrap();
        assert_eq!((info.channel_count, info.port_type, info.flags), (2, Some(AudioPortType::STEREO), AudioPortFlags::IS_MAIN));
        let notes = plugin.get_extension::<PluginNotePorts>().unwrap();
        assert_eq!((notes.count(&plugin, true), notes.count(&plugin, false)), (1, 0));
        let mut buffer = NotePortInfoBuffer::new();
        let info = notes.get(&plugin, 0, true, &mut buffer).unwrap();
        assert!(info.supported_dialects.contains(NoteDialects::CLAP | NoteDialects::MIDI));
        assert_eq!(info.preferred_dialect, Some(NoteDialect::Midi));
    }
}

#[test]
fn a_host_sees_the_parameters_the_instrument_has_and_no_others() {
    for kind in Kind::INSTRUMENTS {
        let mut instance = new_instance(kind);
        let plugin = instance.plugin_handle();
        let params = plugin.get_extension::<PluginParams>().unwrap();
        let (table, shown, rig) = (table(kind), exposed(kind), Patch::init(kind).rig);
        assert_eq!(params.count(&plugin) as usize, shown.len());
        for (n, &index) in shown.iter().enumerate() {
            let p = &table[index];
            let mut buffer = ParamInfoBuffer::new();
            let info = params.get_info(&plugin, n as u32, &mut buffer).unwrap();
            assert_eq!((info.id.get(), info.name), (p.id, names::name(&rig, kind, index).as_bytes()));
            assert_eq!(info.default_value, f64::from(names::default(&rig, kind, index)), "{}", p.key);
            assert_eq!(info.flags.contains(ParamInfoFlags::IS_HIDDEN), !names::in_use(&rig, kind, index), "{}", p.key);
            assert!(info.flags.contains(ParamInfoFlags::IS_AUTOMATABLE));
            assert_eq!(info.flags.contains(ParamInfoFlags::IS_STEPPED), p.spec.is_stepped(), "{}", p.key);
            assert!(!info.module.is_empty(), "{}", p.key);
        }
        assert!(params.get_info(&plugin, shown.len() as u32, &mut ParamInfoBuffer::new()).is_none());
        for hidden in (0..table.len()).filter(|i| !shown.contains(i)) {
            assert_eq!(params.get_value(&plugin, id(hidden)), None, "{} of {}", table[hidden].key, kind.name());
        }
        let mut buffer = [0u8; 64];
        let text = params.value_to_text(&plugin, id(at("master_volume")), -6.0, &mut buffer).unwrap();
        assert_eq!(String::from_utf8_lossy(text), "-6.0 dB");
        assert_eq!(params.text_to_value(&plugin, id(at("master_volume")), c"-12 dB"), Some(-12.0));
    }
}

fn note_names(instance: &mut Instance) -> Vec<(u16, String)> {
    let plugin = instance.plugin_handle();
    let ext = plugin.get_extension::<PluginNoteName>().unwrap();
    (0..ext.count(&plugin) as u32)
        .map(|i| {
            let mut buffer = NoteNameBuffer::new();
            let name = ext.get(&plugin, i, &mut buffer).unwrap();
            (name.key.into_specific().unwrap(), String::from_utf8_lossy(name.name).into_owned())
        })
        .collect()
}

#[test]
fn style_and_right_hand_keys_have_names_that_follow_their_switch() {
    for (kind, first, third) in [
        (Kind::Upright, (12, "Finger"), (86, "Fifth")),
        (Kind::Offbeat, (24, "Chop"), (86, "Up stroke")),
        (Kind::Wacka, (24, "Stab"), (86, "Up stroke")),
        (Kind::Roots, (12, "Finger"), (86, "Fifth")),
    ] {
        let mut rig = Rig::with(&Patch::init(kind).pick("play_right_keys", "Strokes"));
        rig.instance.call_on_main_thread_callback();
        let names = note_names(&mut rig.instance);
        assert_eq!(names.len(), 24);
        assert_eq!((&names[0], &names[14]), (&(first.0, first.1.to_owned()), &(third.0, third.1.to_owned())));

        let (asked, before) = (callback_requests(&rig.instance), heard(&rig.instance));
        rig.run(BLOCK, &[(100, Ev::Param(at("play_right_keys"), 2.0))]);
        assert!(callback_requests(&rig.instance) > asked, "automation asks for the main thread");
        rig.instance.call_on_main_thread_callback();
        assert_eq!(heard(&rig.instance).1, before.1 + 1);
        assert_eq!(note_names(&mut rig.instance)[12], (84, "Pattern A".to_owned()));
        rig.instance.call_on_main_thread_callback();
        assert_eq!(heard(&rig.instance).1, before.1 + 1, "told once");
    }
}

// ---- playing ------------------------------------------------------------------------------

#[test]
fn whatever_a_host_sends_comes_out_finite_in_every_block_size() {
    for kind in Kind::INSTRUMENTS {
        let k = middle(kind);
        let events = [
            (0, Ev::On(k, 0.9)),
            (10, Ev::On(kind.style_key() + 3, 0.5)),
            (300, Ev::Midi([0xe0, 0, 127])),
            (900, Ev::Midi([0xb0, 64, 127])),
            (1200, Ev::Off(k)),
            (1300, Ev::Midi([0x92, k + 5, 100])),
            (1301, Ev::Midi([0x92, k + 5, 0])),
            (2000, Ev::Express(k, NoteExpressionType::Tuning, 7.0)),
            (2100, Ev::Express(k, NoteExpressionType::Pressure, 0.7)),
            (2200, Ev::On(86, 1.0)),
            (2300, Ev::Param(at("hand_place"), 0.9)),
            (2400, Ev::Param(at("body_size"), 0.9)),
            (2500, Ev::Choke(k + 5)),
            (2600, Ev::OffAll),
            (2700, Ev::On(127, 1.0)),
            (2701, Ev::On(0, 1.0)),
            (3000, Ev::Midi([0xb0, 120, 0])),
        ];
        for block in [1, 37, BLOCK, MAX_FRAMES] {
            let mut rig = Rig::new(kind);
            rig.song = Some((172.0, 3.9));
            rig.run_in(if block == 1 { 3200 } else { 9600 }, &events, block);
        }
    }
}

#[test]
fn a_note_sounds_until_it_is_let_go_in_every_dialect() {
    for kind in Kind::INSTRUMENTS {
        let k = middle(kind);
        for (on, off) in [
            (Ev::On(k, 0.8), Ev::Off(k)), (Ev::Midi([0x93, k, 100]), Ev::Midi([0x83, k, 0])), (Ev::On(k, 0.8), Ev::OffAll),
        ] {
            let mut rig = Rig::new(kind);
            let [l, r] = rig.run(96_000, &[(1000, on), (20_000, off)]);
            let floor = peak(&l[..1000]);
            assert!(peak(&l[1000..12_000]) > 0.02 + 2.0 * floor && peak(&r[1000..12_000]) > 0.02, "{} is heard", kind.name());
            assert!(peak(&l[84_000..]) < 0.3 * peak(&l[1000..12_000]), "{} ends", kind.name());
        }
    }
}

#[test]
fn a_pattern_plays_over_a_held_key_and_follows_the_song() {
    for kind in Kind::INSTRUMENTS {
        let mut groove = Groove::empty();
        for step in [0, 4, 8, 12] {
            groove.steps[step] = Step { on: true, velocity: 0.9, length: 1.0, ..Step::OFF };
        }
        let patch = Patch::init(kind).with("groove_on", 1.0).groove(0, groove);
        let play = |beat| {
            let mut rig = Rig::with(&patch);
            rig.song = Some((120.0, beat));
            rig.run(48_000, &[(0, Ev::On(middle(kind), 0.9))])
        };
        let here = play(4.0);
        assert!(peak(&here[0]) > 0.02, "{}", kind.name());
        assert!(here == play(4.0), "{}: the same place sounds the same", kind.name());
        assert!(here != play(4.4), "{}: another place does not", kind.name());
    }
}

#[test]
fn a_mono_output_gets_the_middle() {
    for kind in Kind::INSTRUMENTS {
        let mut events = EventBuffer::new();
        Ev::On(middle(kind), 1.0).push(&mut events, 0);
        let stereo = Rig::new(kind).block(MAX_FRAMES, 2, &events);
        let mono = Rig::new(kind).block(MAX_FRAMES, 1, &events);
        for ((m, l), r) in mono[0].iter().zip(&stereo[0]).zip(&stereo[1]) {
            assert!((m - 0.5 * (l + r)).abs() < 1e-6, "{}", kind.name());
        }
    }
}

// ---- parameters and state -----------------------------------------------------------------

#[test]
fn parameters_change_by_events_and_by_flush() {
    let (place, attack) = (at("hand_place"), at("hand_hard"));
    let mut rig = Rig::new(Kind::Offbeat);
    rig.run(BLOCK, &[(10, Ev::Param(place, 0.5)), (20, Ev::Param(attack, 0.25))]);
    assert_eq!((param(&mut rig.instance, place), param(&mut rig.instance, attack)), (Some(0.5), Some(0.25)));

    let mut instance = new_instance(Kind::Offbeat);
    let params = instance.plugin_handle().get_extension::<PluginParams>().unwrap();
    let (mut events, mut out) = (EventBuffer::new(), EventBuffer::new());
    Ev::Param(place, 0.125).push(&mut events, 0);
    let mut handle = instance.inactive_plugin_handle().unwrap();
    params.flush(&mut handle, &InputEvents::from_buffer(&events), &mut OutputEvents::from_buffer(&mut out));
    assert_eq!(param(&mut instance, place), Some(0.125));
    assert_eq!(out.len(), 0, "the plugin has nothing to say back");
}

#[test]
fn a_parameter_the_instrument_does_not_show_cannot_be_automated() {
    let before = save(&mut new_instance(Kind::Upright));
    let mut rig = Rig::new(Kind::Upright);
    let hidden = (0..table(Kind::Upright).len()).find(|i| !exposed(Kind::Upright).contains(i)).unwrap();
    rig.run(BLOCK, &[(10, Ev::Param(hidden, 1.0))]);
    assert_eq!(save(&mut rig.instance), before);
}

/// What a host may be asked to read again when another rig is there.
const ANOTHER_RIG: ParamRescanFlags = ParamRescanFlags::INFO.union(ParamRescanFlags::TEXT).union(ParamRescanFlags::VALUES);

/// Id, name, folder and whether it is hidden, of every parameter.
fn infos(instance: &mut Instance) -> Vec<(u32, String, String, bool)> {
    let plugin = instance.plugin_handle();
    let params = plugin.get_extension::<PluginParams>().unwrap();
    let text = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).unwrap();
    (0..params.count(&plugin))
        .map(|n| {
            let mut buffer = ParamInfoBuffer::new();
            let info = params.get_info(&plugin, n, &mut buffer).unwrap();
            (info.id.get(), text(info.name), text(info.module), info.flags.contains(ParamInfoFlags::IS_HIDDEN))
        })
        .collect()
}

#[test]
fn another_rig_has_the_host_read_names_again_while_it_plays() {
    let kind = Kind::Roots;
    let mut board = Board::EMPTY;
    board.put("tape_echo", (0.0, 0.0), &[]).unwrap();
    let mut echo = Patch::init(kind);
    echo.set_board(&board);
    let mut spring = echo.clone();
    assert!(board.exchange(0, "spring"));
    spring.set_board(&board);

    let mut rig = Rig::with(&echo);
    rig.instance.call_on_main_thread_callback();
    rescans(&rig.instance);
    let with_echo = infos(&mut rig.instance);
    let of = |infos: &[(u32, String, String, bool)], index: usize| {
        infos.iter().find(|info| info.0 == id(index).get()).cloned().unwrap()
    };
    let (switch, first, free) = (box_at(0, 0), box_at(0, 1), box_at(5, 1));
    assert_eq!(of(&with_echo, switch).2, "Rig/Tape Echo");
    assert!(of(&with_echo, first).1.starts_with("Tape Echo: ") && !of(&with_echo, first).3);
    assert!(of(&with_echo, free).3, "nothing stands there");

    // It plays on while the rig changes: by a project here, by the window in life.
    rig.run(BLOCK, &[(0, Ev::On(40, 0.9))]);
    assert!(load(&mut rig.instance, spring.to_json().as_bytes()));
    rig.run(BLOCK, &[]);
    rig.instance.call_on_main_thread_callback();
    assert_eq!(rescans(&rig.instance), [ANOTHER_RIG]);
    let with_spring = infos(&mut rig.instance);
    let ids = |infos: &[(u32, String, String, bool)]| infos.iter().map(|info| info.0).collect::<Vec<_>>();
    assert_eq!(ids(&with_echo), ids(&with_spring), "ids stay");
    assert_ne!(of(&with_echo, first).1, of(&with_spring, first).1);

    // Another sound with the same boxes: only the values are new.
    assert!(load(&mut rig.instance, spring.clone().with("hand_mute", 0.7).to_json().as_bytes()));
    rig.instance.call_on_main_thread_callback();
    assert_eq!(rescans(&rig.instance), [ParamRescanFlags::VALUES]);
}

#[test]
fn a_box_is_automated_shown_and_typed_in_the_words_of_its_device() {
    let kind = Kind::Offbeat;
    let mut board = Board::EMPTY;
    let place = usize::from(board.put("tape_echo", (0.0, 0.0), &[]).unwrap());
    let mut patch = Patch::init(kind);
    patch.set_board(&board);
    let model = patch.rig.device(place).unwrap();
    let knob = |key: &str| box_at(place, 1 + model.knob(key).unwrap());
    let mut rig = Rig::with(&patch);
    let shown = |rig: &mut Rig, index: usize, value: f64| {
        let plugin = rig.instance.plugin_handle();
        let params = plugin.get_extension::<PluginParams>().unwrap();
        let mut buffer = [0u8; 64];
        String::from_utf8(params.value_to_text(&plugin, id(index), value, &mut buffer).unwrap().to_vec()).unwrap()
    };
    let typed = |rig: &mut Rig, index: usize, text: &std::ffi::CStr| {
        let plugin = rig.instance.plugin_handle();
        plugin.get_extension::<PluginParams>().unwrap().text_to_value(&plugin, id(index), text)
    };
    let quarter = typed(&mut rig, knob("time"), c"1/4").unwrap();
    assert!((0.0..=1.0).contains(&quarter));
    assert_eq!(shown(&mut rig, knob("time"), quarter), "1/4");
    let half = typed(&mut rig, knob("feedback"), c"50 %").unwrap();
    assert!(shown(&mut rig, knob("feedback"), half).starts_with("50"));

    rig.run(BLOCK, &[(5, Ev::Param(knob("feedback"), 0.75)), (9, Ev::Param(box_at(7, 1), 0.9))]);
    assert_eq!(param(&mut rig.instance, knob("feedback")), Some(0.75));
    let saved = Patch::from_json(kind, &save(&mut rig.instance)).unwrap();
    assert_eq!(saved.values[knob("feedback")], 0.75);
    assert_eq!(saved.rig, patch.rig);
}

#[test]
fn state_round_trips_between_instances_grooves_and_all() {
    for kind in Kind::INSTRUMENTS {
        let mut groove = Groove::empty();
        groove.set_name("Mine");
        groove.steps[3] = Step { on: true, style: 5, velocity: 0.4, wah: 0.8, ..Step::OFF };
        let mut sound = Patch::named(kind, "A sound", "Test").with("hand_mute", 0.4).groove(2, groove);
        let mut board = string_engine::rigs::rigs().iter().find(|r| r.board.rig != sound.rig).unwrap().board;
        board.rig.cables.iter_mut().flatten().next().unwrap().gain = 0.4;
        sound.set_board(&board);
        let mut a = Rig::with(&sound);
        a.run(BLOCK, &[(0, Ev::Param(at("hand_place"), 0.33))]);
        let saved = save(&mut a.instance);
        let mut b = Rig::new(kind);
        assert!(load(&mut b.instance, &saved));
        assert_eq!(param(&mut b.instance, at("hand_place")), Some(f64::from(0.33f32)));
        assert_eq!(save(&mut b.instance), saved);
        let patch = Patch::from_json(kind, &saved).unwrap();
        assert_eq!(patch.board(), sound.board());
        assert_eq!((patch.name.as_str(), patch.grooves[2].name(), patch.grooves[2].steps[3].style), ("A sound", "Mine", 5));
    }
}

#[test]
fn damaged_states_and_those_of_the_other_instruments_are_refused_and_change_nothing() {
    for kind in Kind::INSTRUMENTS {
        let mut instance = new_instance(kind);
        assert!(load(&mut instance, Patch::init(kind).with("hand_mute", 0.4).to_json().as_bytes()));
        let saved = save(&mut instance);
        for bad in [&b"garbage"[..], b"", b"{\"format\":\"dsds.pads\"}", &saved[..saved.len() / 2]] {
            assert!(!load(&mut instance, bad));
        }
        for other in Kind::INSTRUMENTS.into_iter().filter(|k| *k != kind) {
            assert!(!load(&mut instance, Patch::init(other).to_json().as_bytes()), "{} in {}", other.name(), kind.name());
        }
        assert_eq!(save(&mut instance), saved);
    }
}

#[test]
fn a_new_sound_has_the_host_read_the_values_again() {
    let mut rig = Rig::new(Kind::Roots);
    rig.instance.call_on_main_thread_callback();
    let (asked, before) = (callback_requests(&rig.instance), heard(&rig.instance));
    let patch = Patch::init(Kind::Roots).with("hand_mute", 0.75).pick("play_right_keys", "Patterns");
    assert!(load(&mut rig.instance, patch.to_json().as_bytes()));
    assert!(callback_requests(&rig.instance) > asked);
    assert_eq!(heard(&rig.instance), before, "nothing is said before the host gives its main thread");
    rig.instance.call_on_main_thread_callback();
    assert_eq!(heard(&rig.instance), (before.0 + 1, before.1 + 1, before.2), "and opening a project does not change it");
    assert_eq!(param(&mut rig.instance, at("hand_mute")), Some(0.75));
    rig.instance.call_on_main_thread_callback();
    assert_eq!(heard(&rig.instance), (before.0 + 1, before.1 + 1, before.2), "said once");
}

// ---- editor window ------------------------------------------------------------------------

#[test]
fn every_window_opens_and_closes_twice() {
    use clack_extensions::gui::{GuiApiType, GuiConfiguration, GuiSize, PluginGui};
    // Windows need a display; skip quietly on headless machines (CI).
    if !cfg!(target_os = "linux") || std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty()) {
        return;
    }
    let floating = GuiConfiguration { api_type: GuiApiType::X11, is_floating: true };
    for kind in Kind::INSTRUMENTS {
        let mut instance = new_instance(kind);
        let gui = instance.plugin_handle().get_extension::<PluginGui>().unwrap();
        for _ in 0..2 {
            let plugin = instance.plugin_handle();
            gui.create(&plugin, floating).unwrap();
            gui.set_scale(&plugin, 1.0).unwrap();
            assert_eq!(gui.get_size(&plugin), Some(GuiSize { width: 1240, height: 780 }));
            gui.show(&plugin).unwrap();
            for _ in 0..40 {
                instance.call_on_main_thread_callback();
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            gui.hide(&instance.plugin_handle()).unwrap();
            gui.destroy(&instance.plugin_handle());
        }
    }
}
