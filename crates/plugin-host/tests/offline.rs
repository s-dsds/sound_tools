//! Playing into a file.

mod common;

use common::{load, logs};

#[test]
fn a_plugin_is_told_whether_somebody_waits_for_its_sound() {
    let mut plugin = load();
    assert!(plugin.set_offline(true));
    assert_eq!(logs(&plugin.poll()), ["render Offline"]);
    assert!(plugin.set_offline(false));
    assert_eq!(logs(&plugin.poll()), ["render Realtime"]);
}
