//! What the host is told when the sound comes late, and the new knobs through the host's eyes.

#[path = "common/hosted.rs"]
mod hosted;

use bass_engine::params::{index_of, table};
use hosted::{hosted, Playing};
use plugin_host::{Event, Notice, Plugin};

fn id(key: &str) -> u32 {
    table()[index_of(key).unwrap()].id
}

fn set(key: &str, value: f64) -> Event {
    Event::param(0, id(key), value)
}

fn asks_to_restart(plugin: &mut Plugin) -> bool {
    plugin.poll().iter().any(|n| matches!(n, Notice::RestartWanted))
}

#[test]
fn listening_ahead_is_reported_once_the_host_starts_it_again() {
    let mut plugin = hosted();
    let mut playing = Playing::new(&mut plugin);
    assert_eq!(plugin.latency(), 0);
    playing.block(&[set("squash_catch", 1.0)]);
    playing.block(&[]);
    assert!(!asks_to_restart(&mut plugin), "the squash is off");
    playing.block(&[set("squash_on", 1.0)]);
    playing.block(&[]);
    assert!(asks_to_restart(&mut plugin));
    playing.block(&[]);
    assert!(!asks_to_restart(&mut plugin), "once is enough");
    assert_eq!(plugin.latency(), 0, "nothing changes under a running host");
    plugin.deactivate(playing.processor).unwrap();
    let mut playing = Playing::new(&mut plugin);
    assert_eq!(plugin.latency(), 144);
    playing.block(&[]);
    assert!(!asks_to_restart(&mut plugin));
}

#[test]
fn the_quality_and_the_lane_are_there_by_name() {
    let plugin = hosted();
    let info = |key: &str| plugin.params().iter().find(|p| p.id == id(key)).unwrap().name.clone();
    assert_eq!(info("wobble_lane"), "Wobble Lane");
    println!("{} | {} | {} | {}", info("master_quality"), info("squash_catch"), info("squash_tilt"), info("dist1_band"));
}
