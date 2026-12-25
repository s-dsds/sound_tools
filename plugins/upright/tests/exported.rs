#[path = "../../../crates/string-shell/tests/common/exported.rs"]
mod exported;

#[test]
fn the_plugin_file_holds_the_instrument() {
    exported::check(&upright::clap_entry, "com.dsds.upright", string_engine::Kind::Upright);
}
