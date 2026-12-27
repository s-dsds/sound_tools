//! Plugins of this repository as files that the program can load.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// A folder with `Upright.clap` (an instrument) and `Dubwise.clap` (an effect), and nothing else.
pub fn folder() -> &'static Path {
    static FOLDER: OnceLock<PathBuf> = OnceLock::new();
    FOLDER.get_or_init(|| {
        let libraries = [example("libplugin_upright.so"), example("libplugin_dubwise.so")];
        // Beside the libraries, and always of the same name, so that no run leaves another copy behind.
        let folder = libraries[0].parent().unwrap().join("clap");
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

/// Something `cargo test` has built from the folder `examples`. Where that is from here depends on the cargo.
fn example(name: &str) -> PathBuf {
    let tests = std::env::current_exe().unwrap();
    let found = tests.ancestors().skip(1).map(|folder| folder.join("examples").join(name)).find(|path| path.is_file());
    found.unwrap_or_else(|| panic!("no example {name}: `cargo test --test ...` does not build it, `cargo build --examples` does"))
}
