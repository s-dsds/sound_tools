//! Plugins of this repository as files that the program can load.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// A folder with `Upright.clap` (an instrument) and `Dubwise.clap` (an effect), and nothing else.
pub fn folder() -> &'static Path {
    static FOLDER: OnceLock<PathBuf> = OnceLock::new();
    FOLDER.get_or_init(|| {
        let libraries = built(&["upright", "dubwise"]);
        // Beside the libraries, so in the same target folder. The name does not change between runs: the program
        // remembers what it scanned, and a new name each time would leave a folder behind each time.
        let folder = libraries[0].parent().unwrap().join("hum-test-plugins");
        std::fs::create_dir_all(&folder).unwrap();
        for (library, name) in libraries.iter().zip(["Upright.clap", "Dubwise.clap"]) {
            // Several test programs may do this at once: each writes its own and renames it.
            let part = folder.join(format!("{name}.{}", std::process::id()));
            std::fs::copy(library, &part).unwrap();
            std::fs::rename(&part, folder.join(name)).unwrap();
        }
        folder
    })
}

/// Builds plugins into the target folder of this test and gives their libraries, in the same order.
fn built(names: &[&str]) -> Vec<PathBuf> {
    let mut cargo = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cargo.args(["build", "--offline", "--message-format=json", "-j", "4"]).current_dir(env!("CARGO_MANIFEST_DIR"));
    for name in names {
        cargo.args(["-p", name]);
    }
    let told = cargo.output().unwrap();
    assert!(told.status.success(), "{}", String::from_utf8_lossy(&told.stderr));
    let told = String::from_utf8(told.stdout).unwrap();
    let lines: Vec<serde_json::Value> = told.lines().filter_map(|line| serde_json::from_str(line).ok()).collect();
    let library = |name: &&str| {
        let target = lines.iter().find(|line| line["reason"] == "compiler-artifact" && line["target"]["name"] == **name);
        let files = target.and_then(|line| line["filenames"].as_array()).into_iter().flatten();
        let mut files = files.filter_map(|file| file.as_str()).filter(|file| file.ends_with(std::env::consts::DLL_SUFFIX));
        PathBuf::from(files.next().unwrap_or_else(|| panic!("no library of {name} in {told}")))
    };
    names.iter().map(library).collect()
}
