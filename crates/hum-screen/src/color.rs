//! Colours of eight bits a channel, with alpha.

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    /// 255 covers what is below, 0 draws nothing.
    pub a: u8,
}

impl std::fmt::Debug for Color {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, self.a)
    }
}

impl Color {
    /// Draws nothing. As a background it leaves what is there.
    pub const NONE: Color = Color { r: 0, g: 0, b: 0, a: 0 };
    pub const BLACK: Color = Color::rgb(0, 0, 0);
    pub const WHITE: Color = Color::rgb(255, 255, 255);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// `Color::hex(0xffb000)`.
    pub const fn hex(rgb: u32) -> Self {
        Self::rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
    }

    pub const fn alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    /// The way from this colour to the other: 0 is this one, 1 the other.
    pub fn mix(self, other: Color, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
        Self { r: mix(self.r, other.r), g: mix(self.g, other.g), b: mix(self.b, other.b), a: mix(self.a, other.a) }
    }

    /// This colour laid on an opaque one. The result is opaque.
    #[inline]
    pub fn over(self, under: Color) -> Self {
        let a = u32::from(self.a);
        let mix = |top: u8, below: u8| ((u32::from(top) * a + u32::from(below) * (255 - a) + 127) / 255) as u8;
        Self::rgb(mix(self.r, under.r), mix(self.g, under.g), mix(self.b, under.b))
    }

    /// How well one colour reads on the other, from 1 to 21, as the web guidelines count it: 4.5 is
    /// enough for text, 7 is good.
    pub fn contrast(self, other: Color) -> f32 {
        let light = |c: Color| {
            let part = |v: u8| {
                let v = f32::from(v) / 255.0;
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * part(c.r) + 0.7152 * part(c.g) + 0.0722 * part(c.b)
        };
        let (a, b) = (light(self), light(other));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    pub const fn bytes(self) -> [u8; 4] {
        [self.r, self.g, self.b, self.a]
    }

    pub const fn from_bytes([r, g, b, a]: [u8; 4]) -> Self {
        Self { r, g, b, a }
    }
}
