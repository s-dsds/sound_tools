//! The ready-made kits as a host lists and loads them, without the window.

#[path = "common/hosted.rs"]
mod hosted;

use hosted::{hosted, Playing};
use pads::doc::{self, Document};
use pads::params::{self, DEFS};
use pads_engine::kits::kits;
use plugin_host::{Error, Event, Notice, Plugin};
use plugin_kit::Params;

/// The kit that is in a state, and the settings of its room and bus.
fn kit(state: &[u8]) -> (Document, Vec<f64>) {
    let (values, doc) = doc::load_state(state).unwrap();
    let params = Params::new(&DEFS);
    params.load(&values);
    (doc, params::BUS.iter().map(|i| params.get(*i)).collect())
}

fn loaded(plugin: &Plugin) -> (Document, Vec<f64>) {
    kit(&plugin.save_state().unwrap())
}

/// All sixteen pads of bank A, one after the other.
fn heard(mut plugin: Plugin) -> Vec<f32> {
    let mut playing = Playing::new(&mut plugin);
    let mut all = Vec::new();
    for block in 0..64 {
        let hit = [Event::note_on(0, 36 + block / 4, 0.9)];
        all.extend_from_slice(playing.block(if block % 4 == 0 { &hit } else { &[] }));
        plugin.poll();
    }
    all
}

#[test]
fn the_list_has_the_cards_of_the_window() {
    let plugin = hosted();
    let listed: Vec<_> = plugin.sounds().iter().map(|s| (s.name.as_str(), s.group.as_str(), s.user)).collect();
    let kits = kits();
    assert_eq!(listed, kits.iter().map(|kit| (kit.name, "Kits", false)).collect::<Vec<_>>());
    let doc = loaded(&plugin).0;
    let shown = kits.iter().position(|kit| Document::from_ready(kit).pads == doc.pads);
    assert_eq!(plugin.current_sound(), shown, "the card that says so");
    println!("Pads: {} kits, {:?}", listed.len(), listed.iter().take(3).map(|kit| kit.0).collect::<Vec<_>>());
}

#[test]
fn every_kit_loads_as_the_engine_has_it_and_sounds_like_it() {
    let mut one = hosted();
    for (index, ready) in kits().iter().enumerate() {
        let name = ready.name;
        one.load_sound(index).unwrap();
        let (doc, bus) = loaded(&one);
        let expected = Document::from_ready(ready);
        assert_eq!((&doc.pads, &doc.kit_name, doc.room), (&expected.pads, &expected.kit_name, expected.room), "{name}");
        assert_eq!(bus, params::bus_values(&ready.bus), "{name}");
        assert_eq!(one.current_sound(), Some(index), "{name}");
        let (mut other, mut opened) = (hosted(), hosted());
        other.load_sound(index).unwrap();
        opened.load_state(&one.save_state().unwrap()).unwrap();
        assert_eq!(opened.current_sound(), Some(index), "{name}: a project knows it too");
        let made = heard(other);
        assert!(made == heard(opened), "{name} does not sound like itself");
        assert!(made.iter().any(|v| v.abs() > 0.05), "{name} is silent");
    }
}

#[test]
fn a_kit_that_is_loaded_again_puts_back_its_room_and_bus_and_is_news_for_the_project() {
    let mut plugin = hosted();
    plugin.load_sound(1).unwrap();
    let notices = plugin.poll();
    assert!(notices.contains(&Notice::StateDirty), "{notices:?}");
    assert!(!notices.contains(&Notice::SoundsChanged));
    let before = loaded(&plugin);
    plugin.load_sound(1).unwrap();
    assert_eq!(loaded(&plugin), before, "twice is the same");
    let room = plugin.params().iter().find(|param| param.name == "Room").unwrap().id;
    plugin.set_param(room, 0.77).unwrap();
    assert_ne!(loaded(&plugin), before);
    assert_eq!(plugin.current_sound(), Some(1));
    plugin.load_sound(1).unwrap();
    assert_eq!(loaded(&plugin), before);
    let count = plugin.sounds().len();
    assert_eq!(plugin.load_sound(count), Err(Error::UnknownSound(count)));
    assert_eq!((loaded(&plugin), plugin.current_sound()), (before, Some(1)));
}

#[test]
fn a_kit_over_renamed_pads_is_news_of_the_key_names_and_an_edited_kit_is_still_the_current_one() {
    let mut plugin = hosted();
    let names = plugin.note_names().to_vec();
    let mut doc = loaded(&plugin).0;
    let current = plugin.current_sound();
    doc.pads[0].name = "Boom".into();
    plugin.load_state(&doc::save_state(&Params::new(&DEFS), &doc)).unwrap();
    plugin.poll();
    assert_ne!(plugin.note_names(), names);
    assert_eq!(plugin.current_sound(), current);
    plugin.load_sound(1).unwrap();
    assert_eq!(plugin.note_names(), names);
    assert!(plugin.poll().contains(&Notice::NoteNamesChanged));
}
