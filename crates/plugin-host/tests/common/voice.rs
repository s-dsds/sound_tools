//! The sound of the fixture. Each frame depends only on what came before it, never on where a block began.

pub struct Sound {
    rate: f64,
    /// Velocity and phase of each key.
    keys: [Option<(f64, f64)>; 128],
    bend: f32,
}

impl Sound {
    pub fn new(rate: f64) -> Self {
        Self { rate, keys: [None; 128], bend: 0.0 }
    }

    pub fn on(&mut self, key: usize, velocity: f64) {
        self.keys[key] = Some((velocity, 0.0));
    }

    /// One key, or all of them.
    pub fn off(&mut self, key: Option<usize>) {
        match key {
            Some(key) => self.keys[key] = None,
            None => self.keys = [None; 128],
        }
    }

    pub fn quiet(&mut self) {
        self.off(None);
    }

    pub fn midi(&mut self, data: [u8; 3]) {
        let [status, one, two] = data;
        match status & 0xF0 {
            0x90 if two > 0 => self.on(one.into(), f64::from(two) / 127.0),
            0x80 | 0x90 => self.off(Some(one.into())),
            0xB0 if one == 123 || one == 120 => self.quiet(),
            0xE0 => self.bend = (f32::from(two) * 128.0 + f32::from(one) - 8192.0) / 8192.0,
            _ => {}
        }
    }

    pub fn is_playing(&self) -> bool {
        self.keys.iter().any(Option::is_some)
    }

    /// Main left and right, second left and right, bend; and two for the port that comes later.
    pub fn frame(&mut self, input: [f32; 2], gain: f32, voice: f32) -> [f32; 7] {
        let (mut saws, mut held) = (0.0, 0.0);
        for (key, slot) in self.keys.iter_mut().enumerate() {
            let Some((velocity, phase)) = slot else { continue };
            saws += *velocity * (*phase - 0.5) * 0.2;
            held += *velocity * 0.1;
            *phase = (*phase + 440.0 * 2f64.powf((key as f64 - 69.0) / 12.0) / self.rate).fract();
        }
        let (saws, held) = (saws as f32, held as f32 * voice);
        [(input[0] + saws) * gain, (input[1] + 0.5 * saws) * gain, held, -held, self.bend, 0.5, 0.5]
    }
}
