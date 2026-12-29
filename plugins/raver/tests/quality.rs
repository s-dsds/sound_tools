//! What the host is told when the clean distortion comes late.

#[path = "common/hosted.rs"]
mod hosted;

use hosted::{hosted, Playing};
use plugin_host::{Event, Notice, Plugin};
use raver_engine::params::{index_of, TABLE};

fn set(key: &str, value: f64) -> Event {
    Event::param(0, TABLE[index_of(key).unwrap()].id, value)
}

fn asks_to_restart(plugin: &mut Plugin) -> bool {
    plugin.poll().iter().any(|n| matches!(n, Notice::RestartWanted))
}

#[test]
fn the_clean_distortion_is_reported_once_the_host_starts_it_again() {
    let mut plugin = hosted();
    let mut playing = Playing::new(&mut plugin);
    assert_eq!(plugin.latency(), 0);
    for events in [[set("dist", 0.0), set("dist_quality", 1.0)], [set("dist", 1.0), set("dist_quality", 0.0)]] {
        playing.block(&events);
        playing.block(&[]);
        assert!(!asks_to_restart(&mut plugin), "it is not heard");
    }
    playing.block(&[set("dist_quality", 1.0)]);
    playing.block(&[]);
    assert!(asks_to_restart(&mut plugin));
    playing.block(&[]);
    assert!(!asks_to_restart(&mut plugin), "once is enough");
    assert_eq!(plugin.latency(), 0, "nothing changes under a running host");
    plugin.deactivate(playing.processor).unwrap();
    let mut playing = Playing::new(&mut plugin);
    assert_eq!(plugin.latency(), 18);
    playing.block(&[]);
    assert!(!asks_to_restart(&mut plugin));
    playing.block(&[set("dist_quality", 0.0)]);
    playing.block(&[]);
    assert!(asks_to_restart(&mut plugin), "and back");
    plugin.deactivate(playing.processor).unwrap();
    let playing = Playing::new(&mut plugin);
    assert_eq!(plugin.latency(), 0);
    plugin.deactivate(playing.processor).unwrap();
}
