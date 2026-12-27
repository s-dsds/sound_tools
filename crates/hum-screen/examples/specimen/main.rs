//! Draws the fonts, the themes, every widget and a mock of the whole program into PNG files.
//!
//! `cargo run -p hum-screen --example specimen -- FOLDER`

mod data;
mod mock;
mod mock_lower;
mod mock_machines;
mod sheets;

use hum_screen::{Font, Screen, Theme};
use std::path::Path;

fn main() -> std::io::Result<()> {
    let Some(folder) = std::env::args().nth(1) else {
        eprintln!("usage: specimen FOLDER");
        std::process::exit(2);
    };
    let folder = Path::new(&folder);
    std::fs::create_dir_all(folder)?;
    let save = |name: &str, screen: &Screen, scale: i32| {
        let path = folder.join(format!("{name}.png"));
        println!("{}", path.display());
        screen.image(screen.area()).scaled(scale).save_png(path)
    };
    for (name, sheet) in [("font-8x16", sheets::font(Font::Tall)), ("font-8x8", sheets::font(Font::Dense))] {
        save(&format!("{name}-1x"), &sheet, 1)?;
        save(&format!("{name}-2x"), &sheet, 2)?;
    }
    for theme in Theme::ALL {
        save(&format!("palette-{}", theme.name), &sheets::palette(theme), 1)?;
        save(&format!("widgets-{}", theme.name), &sheets::widgets(theme), 1)?;
        let mut screen = Screen::new(1600, 1000);
        mock::draw(&mut screen, theme, Font::Tall);
        save(&format!("mock-{}", theme.name), &screen, 1)?;
        if theme.name == "amber" {
            let mut dense = Screen::new(1600, 1000);
            mock::draw(&mut dense, theme, Font::Dense);
            save("mock-dense", &dense, 1)?;
            std::fs::write(folder.join("mock-amber.txt"), screen.dump_text())?;
            let mut with_menu = screen.clone();
            sheets::menu().draw(&mut with_menu, theme, 62, 24);
            save("mock-menu", &with_menu, 1)?;
            sheets::prompt().draw(&mut screen, theme);
            save("mock-prompt", &screen, 1)?;
        }
    }
    Ok(())
}
