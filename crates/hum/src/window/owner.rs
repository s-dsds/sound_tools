//! The windows of plugins belong to Hum's window: they stay above it and are minimised with it.

use hum_app::{App, Pump};
use hum_engine::Engine;
use std::cell::Cell;
use std::rc::Rc;

/// Tells the engine which window that is, now and each time it is opened anew.
#[derive(Default)]
pub struct Owner {
    window: Rc<Cell<Option<u32>>>,
    told: Option<u32>,
}

impl Owner {
    /// For [`Options::opened`](hum_app::window::Options): hears of the window.
    pub fn ear(&self) -> Box<dyn FnMut(u32, u32)> {
        let window = self.window.clone();
        Box::new(move |outer, _| window.set(Some(outer)))
    }
}

impl Pump for Owner {
    fn turn(&mut self, app: &mut App) -> bool {
        let window = self.window.get();
        if window != self.told {
            self.told = window;
            if let Some(engine) = app.workspace().link().as_any().downcast_mut::<Engine>() {
                engine.set_owner(window);
            }
        }
        false
    }
}
