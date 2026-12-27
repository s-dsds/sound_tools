//! The window's two halves and the frame they show, and what the user sees and can do while long work holds the app.

use super::inner::{Inner, Message};
use super::outer::{Notice, Outer};
use super::{times, LEAST};
use crate::App;
use hum_screen::{Cells, Screen, Theme};
use hum_ui::Look;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

/// Sixty frames a second while something moves.
const FRAME: Duration = Duration::from_millis(16);
/// After so many frames in a row that all looked the same, a view that wants one after the other gets fewer: a meter
/// in silence. The first one that differs brings them back.
const ALIKE: u32 = 30;
const CALM: Duration = Duration::from_millis(50);
/// How often one is told how far long work is.
const TOLD: Duration = Duration::from_millis(100);

/// Who does the long work.
#[derive(Clone, Copy, PartialEq)]
pub enum Whose {
    /// The user asked for it, and saw a frame that says so before it began.
    Deed,
    /// An assistant asked for it. The user may be in the middle of something.
    Tool,
}

/// The long work of this turn.
struct Work {
    look: Look,
    told: Instant,
    /// The last row says so.
    is_shown: bool,
    given_up: bool,
}

pub struct Face {
    // The one inside goes first.
    pub inner: Inner,
    pub outer: Outer,
    screen: Screen,
    pub scale: u32,
    drawn: Option<Instant>,
    /// Frames since the last one that looked different.
    alike: u32,
    work: Option<Work>,
    /// What came in while long work was going on, for later.
    messages: Vec<Message>,
    notices: Vec<Notice>,
}

impl Face {
    pub fn new(inner: Inner, outer: Outer, screen: Screen, scale: u32) -> Self {
        let (messages, notices) = (Vec::new(), Vec::new());
        Self { inner, outer, screen, scale, drawn: Some(Instant::now()), alike: 0, work: None, messages, notices }
    }

    /// Waits so long for something to happen, and gives all that did.
    pub fn news(&mut self, wait: Duration) -> Result<(Vec<Message>, Vec<Notice>), String> {
        match self.inner.messages.recv_timeout(wait) {
            Ok(message) => self.messages.push(message),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err("The window went away.".into()),
        }
        self.messages.extend(self.inner.messages.try_iter());
        self.hear()?;
        Ok((std::mem::take(&mut self.messages), std::mem::take(&mut self.notices)))
    }

    fn hear(&mut self) -> Result<(), String> {
        for notice in self.outer.notices()? {
            if !self.notices.contains(&notice) {
                self.notices.push(notice);
            }
        }
        Ok(())
    }

    /// Another scale means another number of pixels in the same window.
    pub fn follow_look(&mut self, app: &mut App) {
        let scale = app.look().scale.max(1) as u32;
        if scale != self.scale {
            self.scale = scale;
            self.outer.set_least(times(LEAST, scale));
            self.redraw(app);
        }
    }

    /// Draws, but not more often than the eye can follow; returns how long to wait for the next turn.
    pub fn draw(&mut self, app: &mut App) -> Duration {
        let since = self.drawn.map_or(FRAME, |drawn| drawn.elapsed());
        if since < FRAME {
            return FRAME - since;
        }
        self.redraw(app);
        if self.alike < ALIKE { FRAME } else { CALM }
    }

    pub fn redraw(&mut self, app: &mut App) {
        let new = fitting(self.outer.size(), self.scale);
        if (self.screen.width(), self.screen.height()) != (new.width(), new.height()) {
            self.screen = new;
        }
        app.draw(&mut self.screen);
        self.alike = if self.inner.show(&self.screen, self.scale) { 0 } else { self.alike.saturating_add(1) };
        self.drawn = Some(Instant::now());
    }

    /// Before each turn of the app: what it does from here on may take long.
    pub fn begin(&mut self, look: Look) {
        self.work = Some(Work { look, told: Instant::now(), is_shown: false, given_up: false });
    }

    /// Called again and again while long work goes on. The last row tells how far it is, over the frame from before.
    /// False once the user has given it up: with Esc, or by closing the window.
    pub fn working(&mut self, done: f32, whose: Whose) -> bool {
        // Without a connection there is nobody to go on for; the next turn finds out as well, and ends.
        let is_lost = self.hear().is_err();
        let Some(work) = &mut self.work else { return true };
        for message in self.inner.messages.try_iter() {
            match &message {
                // Before it is said, the key is meant for something else.
                Message::Key(key) if key.code == keyboard_types::Code::Escape && (whose == Whose::Deed || work.is_shown) => {
                    work.given_up |= key.state.is_down();
                }
                // Presses are for the screen as it will be after a deed, and nobody can see that yet.
                Message::Key(key) if whose == Whose::Deed && key.state.is_down() => {}
                Message::Mouse(baseview::MouseEvent::ButtonPressed { .. }, _) if whose == Whose::Deed => {}
                _ => self.messages.push(message),
            }
        }
        work.given_up |= is_lost || self.notices.contains(&Notice::Close);
        let go_on = !work.given_up;
        if work.told.elapsed() >= TOLD {
            (work.told, work.is_shown) = (Instant::now(), true);
            self.say_progress(done, whose);
        }
        go_on
    }

    fn say_progress(&mut self, done: f32, whose: Whose) {
        let Some(Work { look, given_up, .. }) = self.work else { return };
        let size = self.outer.size();
        let grown = fitting(size, self.scale);
        if (self.screen.width(), self.screen.height()) != (grown.width(), grown.height()) {
            // The app cannot draw now: what was there keeps its place, and the lines around it are for later.
            let old = std::mem::replace(&mut self.screen, grown);
            self.screen.blit(&old.image(old.area()), 0, 0, 1);
            let _ = self.inner.resize(size);
        }
        let screen = &mut self.screen;
        screen.set_font(look.font);
        let theme = Theme::by_name(look.theme).unwrap_or_default();
        let row = Cells::new(0, screen.rows() - 1, screen.cols(), 1);
        let percent = if done.is_finite() { (done.clamp(0.0, 1.0) * 100.0) as i32 } else { 0 };
        let text = match (given_up, whose) {
            (true, _) => "Giving up...".to_owned(),
            (_, Whose::Deed) => format!("Working... {percent}%   Esc gives up"),
            (_, Whose::Tool) => format!("Working for the assistant... {percent}%   Esc gives up"),
        };
        screen.fill_cells(row, ' ', theme.text, theme.panel);
        screen.print(1, row.row, &text, theme.text, theme.panel);
        self.inner.show(&self.screen, self.scale);
    }
}

pub fn fitting(window: (u32, u32), scale: u32) -> Screen {
    Screen::new((window.0 / scale) as i32, (window.1 / scale) as i32)
}
