#[path = "../../../crates/string-shell/tests/common/exported.rs"]
mod exported;

#[test]
fn the_plugin_file_holds_the_instrument() {
    exported::check(&roots::clap_entry, "com.dsds.roots", string_engine::Kind::Roots);
}
