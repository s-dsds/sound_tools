//! The presets on show, while a host loads one by itself. Skipped quietly where there is no display.

use std::sync::Arc;
use std::time::{Duration, Instant};
use string_engine::{factory_patches, Kind};
use string_shell::core::{Core, PresetId};
use string_shell::editor::{spots, Editor, HEIGHT, WIDTH};
use string_shell::looks;
use ui_kit::window::{Act, Snapshot};
use ui_kit::{open, App, Ui, WindowOptions};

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
            self.core.load_take(3, 1).unwrap();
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
    let folder = std::env::temp_dir().join(format!("string-shell-window-presets-{}", std::process::id()));
    let core = Core::with_folder(Kind::Roots, Some(folder.clone()));
    let end = Instant::now() + Duration::from_secs(20);
    while core.is_scanning() {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(2));
    }
    let picture = folder.with_extension("png");
    let save = spots::save_preset().center();
    let mut script = vec![Act::Wait; 6];
    script.extend([Act::Move(save), Act::Press, Act::Wait, Act::Release, Act::Wait, Act::Wait]);
    let options = WindowOptions {
        title: "string-shell presets".into(), width: WIDTH, height: HEIGHT,
        snapshot: Some(Snapshot { path: picture.clone(), frame: 1 }), script, ..WindowOptions::default()
    };
    let shown = core.clone();
    let window = open(options, None, move |_| {
        let mut editor = Editor::new(shown.clone(), looks::of(shown.kind()));
        editor.show_presets(true);
        Played { editor, core: shown, frames: 0 }
    });
    window.expect("a window").run_until_closed().expect("it ran");
    let sound = &factory_patches(Kind::Roots)[3];
    let presets = core.presets();
    let own: Vec<_> = presets.iter().filter(|p| p.is_user()).map(|p| (p.name.as_str(), p.category.as_str())).collect();
    assert_eq!(own, [(sound.name.as_str(), sound.category.as_str())]);
    assert!(matches!(core.preset(), Some(PresetId::User(_))));
    core.shutdown();
    let _ = std::fs::remove_file(picture);
    let _ = std::fs::remove_dir_all(folder);
}
