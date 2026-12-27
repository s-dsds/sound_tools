//! Opens the window with the stand-in engine for some seconds, idle or busy, and says what it cost.
//!
//! HUM_TEST_DISPLAY=:9 DISPLAY=:9 cargo run -p hum-app --example window -- [idle|machines|play|noise] [SECONDS] [WIDTH HEIGHT]

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    linux::main()
}

#[cfg(target_os = "linux")]
mod linux {
    use hum_app::{window, App, Pump};
    use hum_link::Fake;
    use hum_screen::input::{Key, KeyEvent};
    use hum_screen::{Cells, Color, Screen};
    use hum_ui::{Ctx, HelpLine, Session, View, Which};
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Instant;

    /// Fills all of its cells anew in every frame: as much as a view can ask for.
    struct Noise(Rc<Cell<u32>>);

    impl View for Noise {
        fn title(&self) -> &'static str {
            "Noise"
        }

        fn draw(&mut self, _: &mut Ctx, screen: &mut Screen, area: Cells) {
            self.0.set(self.0.get() + 1);
            for row in area.row..area.row + area.rows {
                let ch = char::from(b'!' + ((self.0.get() as i32 + row) % 90) as u8);
                screen.fill_cells(Cells::new(area.col, row, area.cols, 1), ch, Color::WHITE, Color::BLACK);
            }
        }

        fn key(&mut self, _: &mut Ctx, _: &KeyEvent) -> bool {
            false
        }

        fn help(&self) -> Vec<HelpLine> {
            Vec::new()
        }

        fn lively(&self, _: &Ctx) -> bool {
            true
        }
    }

    /// Notes the processor time this process used since the window settled.
    struct Clock {
        opened: Instant,
        until: f64,
        since: Option<(Instant, f64)>,
    }

    impl Pump for Clock {
        fn pump(&mut self, _: &mut hum_ops::Workspace, _: &mut Session) -> bool {
            if self.since.is_none() && self.opened.elapsed().as_secs_f64() > 2.0 {
                self.since = Some((Instant::now(), processor_seconds()));
            }
            if let Some((start, used)) = self.since.filter(|(start, _)| start.elapsed().as_secs_f64() > self.until) {
                let (spent, passed) = (processor_seconds() - used, start.elapsed().as_secs_f64());
                println!("{spent:.3} s of one processor in {passed:.1} s: {:.2} %", spent / passed * 100.0);
                std::process::exit(0);
            }
            false
        }
    }

    /// User and system time of all threads, from the kernel's count in hundredths of a second.
    fn processor_seconds() -> f64 {
        let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
        let after_name = stat.rsplit(')').next().unwrap_or_default();
        after_name.split_whitespace().skip(11).take(2).filter_map(|ticks| ticks.parse::<f64>().ok()).sum::<f64>() / 100.0
    }

    pub fn main() -> Result<(), Box<dyn std::error::Error>> {
        if std::env::var("HUM_TEST_DISPLAY").ok() != std::env::var("DISPLAY").ok() || std::env::var("DISPLAY").is_err() {
            return Err("this opens a window only on the display that HUM_TEST_DISPLAY names".into());
        }
        let mut args = std::env::args().skip(1);
        let mode = args.next().unwrap_or_else(|| "idle".into());
        let until = args.next().map_or(Ok(10.0), |arg| arg.parse())?;
        let size = args.next().zip(args.next()).map(|(w, h)| Ok::<_, std::num::ParseIntError>((w.parse()?, h.parse()?))).transpose()?;
        let mut app = App::new(Box::new(Fake::with_plugins()), Default::default(), std::env::temp_dir().join("hum-window-settings"));
        app.add_pump(Box::new(Clock { opened: Instant::now(), until, since: None }));
        let drawn = Rc::new(Cell::new(0));
        match mode.as_str() {
            "play" => app.key(&KeyEvent::press(Key::F5)),
            // It asks for every frame, whatever happens.
            "machines" => app.key(&KeyEvent::press(Key::F4)),
            "noise" => {
                let drawn = drawn.clone();
                app.put_view(Which::Pattern, move || Box::new(Noise(drawn.clone())));
            }
            _ => {}
        }
        window::run(&mut app, window::Options { size, ..Default::default() })?;
        Ok(())
    }
}
