//! Wacka: a seventies funk guitar with a foot on the wah. The plugin and its window are in
//! `crates/string-shell`, the sound in `crates/string-engine`.

use clack_plugin::prelude::SinglePluginEntry;
use string_shell::{Instrument, Kind, Look, StringPlugin};

pub struct Wacka;

impl Instrument for Wacka {
    const KIND: Kind = Kind::Wacka;
    const ID: &'static str = "com.dsds.wacka";
    const DESCRIPTION: &'static str = "A seventies funk guitar with a foot on the wah: stabs, scratches and chicken picking. No samples.";
    fn look() -> &'static Look {
        &string_shell::looks::WACKA
    }
}

plugin_kit::export_entry!(SinglePluginEntry<StringPlugin<Wacka>>);
