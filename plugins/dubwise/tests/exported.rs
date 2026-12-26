#[path = "../../../crates/string-shell/tests/common/exported.rs"]
mod exported;

#[test]
fn the_plugin_file_holds_the_effect() {
    exported::check(&dubwise::clap_entry, "com.dsds.dubwise", string_engine::Kind::Dubwise);
}
