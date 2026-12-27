//! Frames to pixels and back.

/// Pixels a frame is at the closest.
const WIDEST_FRAME: f64 = 32.0;

/// Which frames are on screen. Pixels count from the left edge of the wave.
///
/// A frame lies at the pixel where it begins, so a place between two frames and the frame after it are the same
/// pixel. Closer than one frame on a pixel every frame can be pointed at exactly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    /// The frame at pixel 0.
    pub first: f64,
    pub per_px: f64,
    pub width: i32,
}

impl Scale {
    /// All of the sound.
    pub fn whole(frames: usize, width: i32) -> Self {
        Self { first: 0.0, per_px: widest(frames, width), width: width.max(1) }
    }

    /// So that this stretch fills the screen.
    pub fn of(range: std::ops::Range<usize>, frames: usize, width: i32) -> Self {
        let scale = Self { first: range.start as f64, ..Self::whole(range.len(), width) };
        scale.settled(frames)
    }

    pub fn is_whole(&self, frames: usize) -> bool {
        self.per_px >= widest(frames, self.width)
    }

    pub fn x(&self, frame: usize) -> i32 {
        ((frame as f64 - self.first) / self.per_px).round().clamp(-1e6, 1e6) as i32
    }

    pub fn frame_at(&self, x: i32) -> f64 {
        self.first + f64::from(x) * self.per_px
    }

    /// The place in the sound that a pixel points at.
    pub fn nearest(&self, x: i32, frames: usize) -> usize {
        (self.frame_at(x).round().max(0.0) as usize).min(frames)
    }

    /// Frames an arrow key moves by.
    pub fn step(&self) -> usize {
        (self.per_px.round() as usize).max(1)
    }

    /// Frames on the whole screen.
    pub fn span(&self) -> f64 {
        self.per_px * f64::from(self.width)
    }

    /// Pixels between two frames.
    pub fn px_per_frame(&self) -> f64 {
        1.0 / self.per_px
    }

    /// `factor` times as many frames on a pixel. The place `around` stays at its pixel; if it was not on the screen
    /// it comes to the middle.
    pub fn zoomed(self, factor: f64, around: usize, frames: usize) -> Self {
        let mut per_px = self.per_px * factor;
        if per_px < 1.0 {
            // Whole pixels for a frame, so that the dots stand evenly.
            let px = 1.0 / per_px;
            per_px = 1.0 / if factor < 1.0 { px.ceil() } else { px.floor() };
        }
        let per_px = per_px.clamp(1.0 / WIDEST_FRAME, widest(frames, self.width));
        let x = (around as f64 - self.first) / self.per_px;
        let x = if (0.0..=f64::from(self.width)).contains(&x) { x } else { f64::from(self.width) / 2.0 };
        Self { first: around as f64 - x * per_px, per_px, ..self }.settled(frames)
    }

    /// As close as it gets.
    pub fn closest(self, around: usize, frames: usize) -> Self {
        self.zoomed(1.0 / WIDEST_FRAME / self.per_px, around, frames)
    }

    pub fn moved(self, by: f64, frames: usize) -> Self {
        Self { first: self.first + by, ..self }.settled(frames)
    }

    pub fn centered(self, frame: f64, frames: usize) -> Self {
        Self { first: frame - self.span() / 2.0, ..self }.settled(frames)
    }

    /// Scrolls as far as it takes to see a place, and a little further.
    pub fn revealed(self, frame: usize, frames: usize) -> Self {
        let x = (frame as f64 - self.first) / self.per_px;
        let (width, margin) = (f64::from(self.width), f64::from(self.width) / 8.0);
        if (0.0..width).contains(&x) {
            self
        } else if (-width..0.0).contains(&x) {
            self.moved((x - margin) * self.per_px, frames)
        } else if (width..2.0 * width).contains(&x) {
            self.moved((x - width + margin) * self.per_px, frames)
        } else {
            self.centered(frame as f64, frames)
        }
    }

    /// Held inside the sound.
    pub fn settled(self, frames: usize) -> Self {
        let per_px = self.per_px.min(widest(frames, self.width));
        let last = (frames as f64 - per_px * f64::from(self.width)).max(0.0);
        let first = self.first.clamp(0.0, last);
        // Closer than a pixel for a frame the screen begins with a whole one: then places are exact.
        let first = if per_px <= 1.0 { first.round().min(last.ceil()) } else { first };
        Self { first, per_px, ..self }
    }

    /// The same frames on a screen of another width.
    pub fn resized(self, width: i32, frames: usize) -> Self {
        if self.width == width {
            return self;
        }
        if self.is_whole(frames) {
            return Self::whole(frames, width);
        }
        Self { width: width.max(1), ..self }.settled(frames)
    }

    /// How the zoom is written: "1:58" for frames on a pixel, "8:1" for pixels for a frame.
    pub fn name(&self) -> String {
        if self.per_px >= 1.0 {
            format!("1:{}", tidy(self.per_px))
        } else {
            format!("{}:1", tidy(1.0 / self.per_px))
        }
    }
}

fn tidy(ratio: f64) -> String {
    if ratio < 10.0 && (ratio - ratio.round()).abs() > 0.05 { format!("{ratio:.1}") } else { format!("{ratio:.0}") }
}

fn widest(frames: usize, width: i32) -> f64 {
    (frames.max(1) as f64 / f64::from(width.max(1))).max(1.0 / WIDEST_FRAME)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAMES: usize = 480_000;

    #[test]
    fn the_whole_sound_reaches_from_edge_to_edge() {
        let scale = Scale::whole(FRAMES, 1200);
        assert_eq!((scale.x(0), scale.x(FRAMES)), (0, 1200));
        assert_eq!(scale.nearest(600, FRAMES), FRAMES / 2);
        assert!(scale.is_whole(FRAMES));
    }

    #[test]
    fn a_place_comes_back_within_half_a_pixel_and_exactly_when_a_frame_is_a_pixel_or_more() {
        let mut scale = Scale::whole(FRAMES, 1200);
        while scale.per_px > 1.0 / WIDEST_FRAME {
            for frame in (scale.first.ceil() as usize..).step_by(1 + (scale.span() / 50.0) as usize).take(40) {
                let back = scale.nearest(scale.x(frame), FRAMES);
                let off = back.abs_diff(frame) as f64;
                assert!(off <= scale.per_px / 2.0 + 1.0 && (scale.per_px > 1.0 || back == frame), "{frame} at {}", scale.name());
            }
            scale = scale.zoomed(0.5, 123_457, FRAMES);
        }
        assert_eq!(scale.name(), "32:1");
        assert_eq!(scale.x(123_458) - scale.x(123_457), 32);
    }

    #[test]
    fn zooming_keeps_the_place_at_its_pixel_and_every_step_changes_something() {
        let mut scale = Scale::whole(FRAMES, 1200);
        let at = scale.x(200_000);
        for _ in 0..12 {
            let next = scale.zoomed(std::f64::consts::FRAC_1_SQRT_2, 200_000, FRAMES);
            assert!(next.per_px < scale.per_px);
            assert!((next.x(200_000) - at).abs() <= 1);
            scale = next;
        }
        while !scale.is_whole(FRAMES) {
            let next = scale.zoomed(std::f64::consts::SQRT_2, 200_000, FRAMES);
            assert!(next.per_px > scale.per_px);
            scale = next;
        }
        assert_eq!(scale.first, 0.0);
    }

    #[test]
    fn the_screen_never_leaves_the_sound_and_follows_a_place() {
        let scale = Scale::of(1000..2200, FRAMES, 1200);
        assert_eq!((scale.first, scale.per_px), (1000.0, 1.0));
        assert_eq!(scale.moved(-1e9, FRAMES).first, 0.0);
        assert_eq!(scale.moved(1e9, FRAMES).first, (FRAMES - 1200) as f64);
        assert_eq!(scale.revealed(1500, FRAMES), scale);
        for frame in [0, 900, 2300, 400_000, FRAMES] {
            let x = scale.revealed(frame, FRAMES).x(frame);
            assert!((0..=1200).contains(&x), "{frame} at {x}");
        }
    }

    #[test]
    fn a_sound_shorter_than_the_screen_is_wide_fills_it_as_far_as_the_closest_zoom_allows() {
        assert_eq!(Scale::whole(100, 1200).x(100), 1200);
        assert_eq!(Scale::whole(3, 1200).x(3), 96);
        assert_eq!(Scale::whole(0, 1200).nearest(500, 0), 0);
    }
}
