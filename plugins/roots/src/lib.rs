//! Roots: a deep roots and dub bass guitar. The plugin and its window are in
//! `crates/string-shell`, the sound in `crates/string-engine`.

use clack_plugin::prelude::SinglePluginEntry;
use string_shell::{Instrument, Kind, Look, StringPlugin};

pub struct Roots;

impl Instrument for Roots {
    const KIND: Kind = Kind::Roots;
    const ID: &'static str = "com.dsds.roots";
    const DESCRIPTION: &'static str = "A deep roots and dub bass guitar: flatwounds, foam, a big warm amp and a dub desk. No samples.";
    fn look() -> &'static Look {
        &string_shell::looks::ROOTS
    }
}

plugin_kit::export_entry!(SinglePluginEntry<StringPlugin<Roots>>);
