//! Keys that are down.

/// One key that is down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Key {
    pub key: u8,
    pub velocity: f32,
    /// The frame it went down.
    pub at: u64,
    /// Left over from the chord before: still down, but not meant any more.
    pub stale: bool,
}

/// The keys of one hand that are down, the latest last. Each is in the list once.
#[derive(Clone, Copy, Debug)]
pub struct Keys {
    list: [Key; Keys::SIZE],
    len: usize,
}

impl Keys {
    const SIZE: usize = 128;
    pub const NONE: Self = Self { list: [Key { key: 0, velocity: 0.0, at: 0, stale: false }; Self::SIZE], len: 0 };

    pub fn down(&self) -> &[Key] {
        &self.list[..self.len]
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    /// Those that are meant.
    pub fn meant(&self) -> impl DoubleEndedIterator<Item = &Key> + Clone {
        self.down().iter().filter(|k| !k.stale)
    }
    pub fn holds(&self, key: u8) -> bool {
        self.down().iter().any(|k| k.key == key)
    }
    /// The one pressed last of those that are meant.
    pub fn last(&self) -> Option<&Key> {
        self.meant().next_back()
    }
    pub fn press(&mut self, key: u8, velocity: f32, at: u64) {
        self.lift(key);
        // Every key at most once and room for all 128; larger numbers are no keys.
        if key < 128 {
            self.list[self.len] = Key { key, velocity, at, stale: false };
            self.len += 1;
        }
    }
    pub fn lift(&mut self, key: u8) -> bool {
        let Some(i) = self.down().iter().position(|k| k.key == key) else { return false };
        self.list.copy_within(i + 1..self.len, i);
        self.len -= 1;
        // Only what a newer key took the place of is left: that is meant again.
        if self.last().is_none() {
            self.list[..self.len].iter_mut().for_each(|k| k.stale = false);
        }
        true
    }
    pub fn clear(&mut self) {
        self.len = 0;
    }

    /// A line has gone on to `key`; the others are only not let go yet.
    pub fn drop_all_but(&mut self, key: u8) {
        for k in &mut self.list[..self.len] {
            k.stale |= k.key != key;
        }
    }

    /// A new chord often arrives before the old one is let go. Once at least two keys came since
    /// `since`, the older ones a step or less away from them, or all of them when the new chord is
    /// as large, belong to the chord before.
    pub fn drop_the_chord_before(&mut self, since: u64) {
        let fresh = self.meant().filter(|k| k.at >= since).count();
        let old = self.meant().filter(|k| k.at < since).count();
        if fresh < 2 || old == 0 {
            return;
        }
        let mut new = 0u128;
        for k in self.meant().filter(|k| k.at >= since) {
            new |= 1 << k.key;
        }
        for k in &mut self.list[..self.len] {
            let near = (k.key.saturating_sub(2)..=(k.key + 2).min(127)).any(|n| new & 1 << n != 0);
            k.stale |= k.at < since && (fresh >= old || near);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meant(keys: &Keys) -> Vec<u8> {
        keys.meant().map(|k| k.key).collect()
    }

    #[test]
    fn a_chord_change_with_overlap_leaves_the_old_chord_behind() {
        // C E G to C F A, the C held: E and G are a step from the new ones.
        let mut keys = Keys::NONE;
        for k in [60, 64, 67] {
            keys.press(k, 0.8, 0);
        }
        keys.press(65, 0.8, 1000);
        keys.drop_the_chord_before(1000);
        assert_eq!(meant(&keys), [60, 64, 67, 65], "one key more is an addition");
        keys.press(69, 0.8, 1010);
        keys.drop_the_chord_before(1000);
        assert_eq!(meant(&keys), [60, 65, 69]);
        assert!(keys.holds(64) && keys.lift(64) && !keys.lift(64));
        // A whole new triad far away replaces everything.
        for (i, k) in [48, 52, 55].into_iter().enumerate() {
            keys.press(k, 0.8, 2000 + i as u64);
        }
        keys.drop_the_chord_before(2000);
        assert_eq!(meant(&keys), [48, 52, 55]);
    }

    #[test]
    fn pressing_a_key_again_moves_it_to_the_end() {
        let mut keys = Keys::NONE;
        for k in [40, 41, 40, 200] {
            keys.press(k, 0.5, 0);
        }
        assert_eq!(meant(&keys), [41, 40]);
        assert_eq!(keys.last().map(|k| k.key), Some(40));
    }
}
