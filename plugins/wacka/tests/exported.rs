#[path = "../../../crates/string-shell/tests/common/exported.rs"]
mod exported;

#[test]
fn the_plugin_file_holds_the_instrument() {
    exported::check(&wacka::clap_entry, "com.dsds.wacka", string_engine::Kind::Wacka);
}
