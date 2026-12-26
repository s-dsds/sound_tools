//! The plugin of the tests as a file, with the entry point that hosts look for. See `tests/common/fixture.rs`.

#[path = "../tests/common/fixture.rs"]
mod fixture;
#[path = "../tests/common/voice.rs"]
mod voice;

clack_plugin::clack_export_entry!(fixture::FixtureEntry);
