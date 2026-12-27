//! The presets on show, while a host loads one by itself. Skipped quietly where there is no display.

use bass_engine::factory_patches;
use growl::core::{Core, PresetId};
use growl::editor::{Editor, HEIGHT, WIDTH};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ui_kit::window::{Act, Snapshot};
use ui_kit::{open, App, Key, Ui, WindowOptions};

/// The editor; the host loads a sound before the fifth frame.
struct Played {
    editor: Editor,
    core: Arc<Core>,
    frames: usize,
}

impl App for Played {
    fn frame(&mut self, ui: &mut Ui) {
        self.frames += 1;
        if self.frames == 5 {
            self.core.load_preset(&PresetId::Factory(3)).unwrap();
        }
        self.editor.frame(ui);
    }

    fn poll(&mut self) -> bool {
        true
    }
}

#[test]
fn a_sound_the_host_loads_is_saved_under_its_name_like_one_that_was_clicked() {
    if !cfg!(target_os = "linux") || std::env::var_os("DISPLAY").is_none_or(|d| d.is_empty()) {
        return;
    }
    let folder = std::env::temp_dir().join(format!("growl-window-presets-{}", std::process::id()));
    let core = Core::with_folder(Some(folder.clone()));
    let end = Instant::now() + Duration::from_secs(20);
    while core.is_scanning() {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(2));
    }
    let picture = folder.with_extension("png");
    // The keyboard is with the name of the sound to save.
    let mut script = vec![Act::Wait; 6];
    script.extend([Act::Key(Key::Enter), Act::Wait, Act::Wait]);
    let options = WindowOptions {
        title: "growl presets".into(), width: WIDTH, height: HEIGHT,
        snapshot: Some(Snapshot { path: picture.clone(), frame: 1 }), script, ..WindowOptions::default()
    };
    let shown = core.clone();
    let window = open(options, None, move |_| {
        let mut editor = Editor::new(shown.clone());
        editor.show_presets(true);
        Played { editor, core: shown, frames: 0 }
    });
    window.expect("a window").run_until_closed().expect("it ran");
    let sound = &factory_patches()[3];
    let presets = core.presets();
    let own: Vec<_> = presets.iter().filter(|p| p.is_user()).map(|p| (p.name.as_str(), p.category.as_str())).collect();
    assert_eq!(own, [(sound.name.as_str(), sound.category.as_str())]);
    core.shutdown();
    let _ = std::fs::remove_file(picture);
    let _ = std::fs::remove_dir_all(folder);
}
