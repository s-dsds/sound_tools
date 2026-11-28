//! Points and rectangles in logical pixels.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pos {
    pub x: f32,
    pub y: f32,
}

impl Pos {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn distance(self, other: Pos) -> f32 {
        (self.x - other.x).hypot(self.y - other.y)
    }
}

impl std::ops::Sub for Pos {
    type Output = Pos;
    fn sub(self, o: Pos) -> Pos {
        Pos::new(self.x - o.x, self.y - o.y)
    }
}

impl std::ops::Add for Pos {
    type Output = Pos;
    fn add(self, o: Pos) -> Pos {
        Pos::new(self.x + o.x, self.y + o.y)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn center(&self) -> Pos {
        Pos::new(self.x + self.w * 0.5, self.y + self.h * 0.5)
    }

    pub fn contains(&self, p: Pos) -> bool {
        p.x >= self.x && p.x < self.right() && p.y >= self.y && p.y < self.bottom()
    }

    /// Shrinks by `d` on every side (never below zero size).
    pub fn inset(&self, d: f32) -> Rect {
        self.inset_xy(d, d)
    }

    pub fn inset_xy(&self, dx: f32, dy: f32) -> Rect {
        let dx = dx.min(self.w * 0.5);
        let dy = dy.min(self.h * 0.5);
        Rect::new(self.x + dx, self.y + dy, self.w - 2.0 * dx, self.h - 2.0 * dy)
    }

    /// A `w` x `h` rectangle centred in this one.
    pub fn centered(&self, w: f32, h: f32) -> Rect {
        Rect::new(self.x + (self.w - w) * 0.5, self.y + (self.h - h) * 0.5, w, h)
    }

    /// Cuts `w` off the left edge and returns it; `self` keeps the rest.
    pub fn take_left(&mut self, w: f32) -> Rect {
        let w = w.clamp(0.0, self.w);
        let cut = Rect::new(self.x, self.y, w, self.h);
        self.x += w;
        self.w -= w;
        cut
    }

    pub fn take_right(&mut self, w: f32) -> Rect {
        let w = w.clamp(0.0, self.w);
        self.w -= w;
        Rect::new(self.right(), self.y, w, self.h)
    }

    pub fn take_top(&mut self, h: f32) -> Rect {
        let h = h.clamp(0.0, self.h);
        let cut = Rect::new(self.x, self.y, self.w, h);
        self.y += h;
        self.h -= h;
        cut
    }

    pub fn take_bottom(&mut self, h: f32) -> Rect {
        let h = h.clamp(0.0, self.h);
        self.h -= h;
        Rect::new(self.x, self.bottom(), self.w, h)
    }

    /// The overlap of two rectangles (zero-sized if they do not overlap).
    pub fn intersect(&self, other: &Rect) -> Rect {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let w = (self.right().min(other.right()) - x).max(0.0);
        let h = (self.bottom().min(other.bottom()) - y).max(0.0);
        Rect::new(x, y, w, h)
    }

    /// Column `i` of `n` equal columns separated by `gap`.
    pub fn column(&self, i: usize, n: usize, gap: f32) -> Rect {
        let n = n.max(1);
        let w = (self.w - gap * (n - 1) as f32) / n as f32;
        Rect::new(self.x + (w + gap) * i as f32, self.y, w, self.h)
    }

    /// Row `i` of `n` equal rows separated by `gap`.
    pub fn row(&self, i: usize, n: usize, gap: f32) -> Rect {
        let n = n.max(1);
        let h = (self.h - gap * (n - 1) as f32) / n as f32;
        Rect::new(self.x, self.y + (h + gap) * i as f32, self.w, h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cutting_and_columns() {
        let mut r = Rect::new(10.0, 20.0, 100.0, 50.0);
        assert_eq!(r.take_left(30.0), Rect::new(10.0, 20.0, 30.0, 50.0));
        assert_eq!(r.take_right(20.0), Rect::new(90.0, 20.0, 20.0, 50.0));
        assert_eq!(r.take_top(10.0), Rect::new(40.0, 20.0, 50.0, 10.0));
        assert_eq!(r.take_bottom(500.0), Rect::new(40.0, 30.0, 50.0, 40.0));
        assert_eq!(r.h, 0.0);
        let r = Rect::new(0.0, 0.0, 110.0, 10.0);
        assert_eq!(r.column(1, 3, 10.0), Rect::new(40.0, 0.0, 30.0, 10.0));
        assert!(r.contains(Pos::new(0.0, 0.0)) && !r.contains(Pos::new(110.0, 5.0)));
        assert_eq!(r.inset(100.0).w, 0.0);
    }
}
