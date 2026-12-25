#[path = "../../../crates/string-shell/tests/common/exported.rs"]
mod exported;

#[test]
fn the_plugin_file_holds_the_instrument() {
    exported::check(&offbeat::clap_entry, "com.dsds.offbeat", string_engine::Kind::Offbeat);
}
