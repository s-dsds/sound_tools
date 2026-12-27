//! The mouse, from baseview's words into Hum's.

use baseview::{MouseEvent as Theirs, ScrollDelta};
use hum_screen::input::{Mods, MouseButton, MouseEvent, MouseKind};
use keyboard_types::Modifiers;
use std::time::{Duration, Instant};

/// Two presses closer together than this, in time and in window pixels, are a double click.
const DOUBLE: Duration = Duration::from_millis(400);
const NEAR: f64 = 5.0;
/// Pixels of a finer wheel that make a line.
const LINE: f32 = 40.0;

#[derive(Default)]
pub struct Pointer {
    /// In pixels of the window.
    at: (f64, f64),
    last: Option<Press>,
}

#[derive(Clone, Copy)]
struct Press {
    button: MouseButton,
    when: Instant,
    at: (f64, f64),
    clicks: u8,
}

impl Pointer {
    /// None for what Hum has no use for. `scale`: window pixels for each pixel of the screen.
    pub fn event(&mut self, event: &Theirs, when: Instant, scale: i32) -> Option<MouseEvent> {
        let (kind, held, clicks) = match event {
            Theirs::CursorMoved { position, modifiers } => {
                self.at = (position.x, position.y);
                (MouseKind::Move, *modifiers, 0)
            }
            Theirs::ButtonPressed { button, modifiers } => {
                let button = translated(*button)?;
                (MouseKind::Down(button), *modifiers, self.press(button, when))
            }
            Theirs::ButtonReleased { button, modifiers } => {
                let button = translated(*button)?;
                let clicks = self.last.filter(|press| press.button == button).map_or(1, |press| press.clicks);
                (MouseKind::Up(button), *modifiers, clicks)
            }
            Theirs::WheelScrolled { delta, modifiers } => {
                let (x, y) = match *delta {
                    ScrollDelta::Lines { x, y } => (x, y),
                    ScrollDelta::Pixels { x, y } => (x / LINE, y / LINE),
                };
                (MouseKind::Wheel { x, y }, *modifiers, 0)
            }
            Theirs::CursorLeft => (MouseKind::Leave, Modifiers::empty(), 0),
            _ => return None,
        };
        let on_screen = |at: f64| (at / f64::from(scale.max(1))).floor() as i32;
        let mods = Mods {
            ctrl: held.contains(Modifiers::CONTROL),
            shift: held.contains(Modifiers::SHIFT),
            alt: held.contains(Modifiers::ALT),
            meta: held.contains(Modifiers::META),
        };
        Some(MouseEvent { x: on_screen(self.at.0), y: on_screen(self.at.1), kind, mods, clicks })
    }

    /// Counts to three, then from one again.
    fn press(&mut self, button: MouseButton, when: Instant) -> u8 {
        let near = |press: &Press| (press.at.0 - self.at.0).abs() < NEAR && (press.at.1 - self.at.1).abs() < NEAR;
        let again = self.last.filter(|press| press.button == button && when.duration_since(press.when) < DOUBLE && near(press));
        let clicks = again.map_or(1, |press| press.clicks % 3 + 1);
        self.last = Some(Press { button, when, at: self.at, clicks });
        clicks
    }
}

fn translated(button: baseview::MouseButton) -> Option<MouseButton> {
    Some(match button {
        baseview::MouseButton::Left => MouseButton::Left,
        baseview::MouseButton::Middle => MouseButton::Middle,
        baseview::MouseButton::Right => MouseButton::Right,
        baseview::MouseButton::Back => MouseButton::Back,
        baseview::MouseButton::Forward => MouseButton::Forward,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use baseview::dpi::PhysicalPosition;

    fn to(x: f64, y: f64) -> Theirs {
        Theirs::CursorMoved { position: PhysicalPosition::new(x, y), modifiers: Modifiers::empty() }
    }

    fn press(button: baseview::MouseButton) -> Theirs {
        Theirs::ButtonPressed { button, modifiers: Modifiers::empty() }
    }

    const LEFT: baseview::MouseButton = baseview::MouseButton::Left;

    /// The clicks counted for presses of these buttons at these places and milliseconds.
    fn clicks(presses: &[(baseview::MouseButton, f64, u64)]) -> Vec<u8> {
        let (mut pointer, start) = (Pointer::default(), Instant::now());
        let count = |(button, x, after): &(_, f64, u64)| {
            let when = start + Duration::from_millis(*after);
            pointer.event(&to(*x, 10.0), when, 1);
            pointer.event(&press(*button), when, 1).unwrap().clicks
        };
        presses.iter().map(count).collect()
    }

    #[test]
    fn places_are_divided_by_the_scale_also_left_of_the_window() {
        let (mut pointer, now) = (Pointer::default(), Instant::now());
        let place = |event: MouseEvent| (event.x, event.y);
        assert_eq!(pointer.event(&to(101.0, 50.0), now, 2).map(place), Some((50, 25)));
        assert_eq!(pointer.event(&press(LEFT), now, 2).map(place), Some((50, 25)), "a press has the place of the last move");
        assert_eq!(pointer.event(&to(-1.0, -4.0), now, 3).map(place), Some((-1, -2)));
    }

    #[test]
    fn quick_presses_in_one_place_count_to_three_and_start_over() {
        assert_eq!(clicks(&[(LEFT, 10.0, 0), (LEFT, 11.0, 200), (LEFT, 12.0, 400), (LEFT, 12.0, 600)]), [1, 2, 3, 1]);
        assert_eq!(clicks(&[(LEFT, 10.0, 0), (LEFT, 30.0, 100)]), [1, 1], "elsewhere");
        assert_eq!(clicks(&[(LEFT, 10.0, 0), (LEFT, 10.0, 500)]), [1, 1], "too late");
        assert_eq!(clicks(&[(LEFT, 10.0, 0), (baseview::MouseButton::Right, 10.0, 100)]), [1, 1], "another button");
    }

    #[test]
    fn a_release_has_the_count_of_its_press() {
        let (mut pointer, now) = (Pointer::default(), Instant::now());
        for _ in 0..2 {
            pointer.event(&press(LEFT), now, 1);
        }
        let release = Theirs::ButtonReleased { button: LEFT, modifiers: Modifiers::SHIFT };
        let event = pointer.event(&release, now, 1).unwrap();
        assert_eq!((event.kind, event.clicks, event.mods), (MouseKind::Up(MouseButton::Left), 2, Mods::SHIFT));
    }

    #[test]
    fn the_wheel_comes_in_lines() {
        let (mut pointer, now) = (Pointer::default(), Instant::now());
        let mut kind = |delta| pointer.event(&Theirs::WheelScrolled { delta, modifiers: Modifiers::CONTROL }, now, 2).unwrap();
        let lines = kind(ScrollDelta::Lines { x: 0.0, y: 1.0 });
        assert_eq!((lines.kind, lines.mods), (MouseKind::Wheel { x: 0.0, y: 1.0 }, Mods::CTRL));
        assert_eq!(kind(ScrollDelta::Pixels { x: 80.0, y: -20.0 }).kind, MouseKind::Wheel { x: 2.0, y: -0.5 });
    }

    #[test]
    fn leaving_the_window_is_told_and_entering_is_not() {
        let (mut pointer, now) = (Pointer::default(), Instant::now());
        assert_eq!(pointer.event(&Theirs::CursorLeft, now, 1).map(|event| event.kind), Some(MouseKind::Leave));
        assert_eq!(pointer.event(&Theirs::CursorEntered, now, 1), None);
        assert_eq!(pointer.event(&press(baseview::MouseButton::Other(12)), now, 1), None);
    }
}
