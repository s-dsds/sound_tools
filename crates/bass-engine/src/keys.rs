//! Which keys are down.

/// Keys that are down, the latest last.
#[derive(Clone, Copy)]
pub struct Keys {
    list: [(u8, f32); 128],
    len: usize,
}

impl Keys {
    pub const NONE: Self = Self { list: [(0, 0.0); 128], len: 0 };
    pub fn down(&self) -> &[(u8, f32)] {
        &self.list[..self.len]
    }
    pub fn holds(&self, key: u8) -> bool {
        self.down().iter().any(|k| k.0 == key)
    }
    pub fn press(&mut self, key: u8, velocity: f32) {
        self.lift(key);
        // Each key is in the list once and there are 128 of them, so there is always room.
        self.list[self.len] = (key, velocity);
        self.len += 1;
    }
    pub fn lift(&mut self, key: u8) -> bool {
        let Some(i) = self.down().iter().position(|k| k.0 == key) else { return false };
        self.list.copy_within(i + 1..self.len, i);
        self.len -= 1;
        true
    }
    pub fn last(&self) -> Option<(u8, f32)> {
        self.down().last().copied()
    }
}
