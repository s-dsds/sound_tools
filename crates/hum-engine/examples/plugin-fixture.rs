//! The small plugin of plugin-host's tests as a file: its second output is a tenth of the velocity for as long as a note
//! lasts, to the sample, and its first one is its input times its gain. See `crates/plugin-host/tests/common`.

#[path = "../../plugin-host/tests/common/fixture.rs"]
mod fixture;
#[path = "../../plugin-host/tests/common/voice.rs"]
mod voice;

clack_plugin::clack_export_entry!(fixture::FixtureEntry);
