//! What the strings are made of.

/// One string on its instrument.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StringSpec {
    /// Pitch of the open string.
    pub open_hz: f64,
    /// Metres from nut to bridge.
    pub length: f64,
    /// Kilograms per metre.
    pub mass: f64,
    /// Inharmonicity B of the open string: partial n lies at n f0 sqrt(1 + B n^2).
    pub stiffness: f64,
    /// Seconds for the lowest partials of the open string to fall 60 dB.
    pub sustain: f64,
    /// Where partials fall 60 dB in one second by the loss of the highs alone (Hz); it grows with
    /// the square of the frequency.
    pub highs: f64,
    /// What a stopping finger takes at each round trip, in nepers. A fret takes hardly anything.
    pub finger_loss: f64,
    /// Pull (N) of the strongest pluck.
    pub pull: f64,
    /// Cents the strongest pluck starts sharp.
    pub stretch: f64,
    /// How much the winding squeaks and scrapes, 0..=1.
    pub winding: f64,
    /// How smoothly it slides over frets, 0..=1: 0 jumps from one to the next, 1 is as on a bare
    /// board. It is the part of the way between two frets that the flesh takes to roll over one.
    pub smooth: f64,
    /// Seconds a fingertip of the left hand needs to bring the string down when it hammers softly;
    /// hard it takes a third of that. The harder a string is to press, the more the flesh gives way.
    pub landing: f64,
    pub board: BoardSpec,
}

/// The fingerboard under a string.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoardSpec {
    /// Frets there are; 0 is a bare board.
    pub frets: u32,
    /// Metres from the bridge to the end of a bare board.
    pub end: f64,
    /// Height of the string over the line of the board at the bridge (m), with the action in the
    /// middle. The clearance grows evenly from the stop to there.
    pub height: f64,
    /// Hollow of the neck in its middle (m).
    pub relief: f64,
    /// Stiffness (N/m) and loss (Ns/m) of what the string hits.
    pub stiffness: f64,
    pub loss: f64,
}

const UPRIGHT_BOARD: BoardSpec = BoardSpec { frets: 0, end: 0.2, height: 0.0110, relief: 0.0012, stiffness: 2.5e5, loss: 6.0 };
const BASS_BOARD: BoardSpec = BoardSpec { frets: 20, end: 0.25, height: 0.0062, relief: 0.0003, stiffness: 6e5, loss: 1.2 };
const GUITAR_BOARD: BoardSpec = BoardSpec { frets: 21, end: 0.18, height: 0.0048, relief: 0.0002, stiffness: 5e5, loss: 0.3 };

impl StringSpec {
    fn new(open_hz: f64, length: f64, tension: f64, board: BoardSpec) -> Self {
        let speed = 2.0 * length * open_hz;
        Self {
            open_hz,
            length,
            mass: tension / (speed * speed),
            stiffness: 1e-4,
            sustain: 6.0,
            highs: 1500.0,
            finger_loss: 0.0,
            pull: 8.0,
            stretch: 20.0,
            winding: 0.5,
            smooth: 0.0,
            landing: 0.0022,
            board,
        }
    }

    /// Double bass, 1.05 m. `kind`: 0 steel, 1 gut, 2 nylon; `string` 0 is the low E.
    pub fn for_upright(kind: usize, string: usize) -> Self {
        let s = string.min(3);
        let hz = [41.203, 55.0, 73.416, 97.999][s];
        // Ropes of steel under 270-290 N; gut and nylon slacker and far stiffer for their weight.
        let (tension, stiffness, sustain, highs, winding) = match kind {
            0 => ([285.0, 285.0, 280.0, 275.0][s], [3.6e-4, 2.6e-4, 1.9e-4, 1.4e-4][s], [6.5, 6.0, 5.5, 5.0][s], 1050.0, 0.5),
            1 => ([235.0, 230.0, 225.0, 230.0][s], [4.5e-4, 5e-4, 9e-4, 6e-4][s], [3.0, 2.8, 2.5, 2.3][s], 560.0, 0.25),
            _ => ([250.0, 245.0, 240.0, 240.0][s], [4e-4, 3.6e-4, 3e-4, 2.6e-4][s], [4.2, 4.0, 3.7, 3.4][s], 720.0, 0.35),
        };
        Self {
            stiffness,
            sustain,
            highs,
            winding,
            finger_loss: 0.022,
            landing: 0.0050,
            pull: 17.0,
            stretch: 24.0,
            ..Self::new(hz, 1.05, tension, UPRIGHT_BOARD)
        }
    }

    /// Bass guitar, 34 inch. `kind`: 0 flatwound, 1 nickel, 2 tapewound, 3 steel; `string` 0 is
    /// the low E.
    pub fn for_bass(kind: usize, string: usize) -> Self {
        let s = string.min(3);
        let hz = [41.203, 55.0, 73.416, 97.999][s];
        // Decays of new round strings: Fleischer 2000 (loss factors 0.0005-0.001, so 20-50 s for
        // the open ones); flats and old strings die several times faster.
        let (tension, stiffness, sustain, highs, winding) = match kind {
            0 => ([215.0, 205.0, 215.0, 205.0][s], [1.6e-4, 1.1e-4, 9e-5, 7e-5][s], [9.0, 8.5, 8.0, 7.0][s], 950.0, 0.12),
            1 => ([180.0, 185.0, 195.0, 180.0][s], [1.3e-4, 9e-5, 7e-5, 6e-5][s], [16.0, 15.0, 14.0, 12.0][s], 2500.0, 0.7),
            2 => ([170.0, 170.0, 180.0, 170.0][s], [1.8e-4, 1.2e-4, 1e-4, 8e-5][s], [6.5, 6.0, 5.5, 5.0][s], 680.0, 0.06),
            _ => ([180.0, 190.0, 200.0, 185.0][s], [1.2e-4, 8e-5, 6.5e-5, 5.5e-5][s], [18.0, 17.0, 15.0, 13.0][s], 3400.0, 1.0),
        };
        // A finger covers some 15 mm of string, the frets are 25 to 40 mm apart: that much of the way
        // it hands the string over. On a smooth winding it does so without a catch.
        let (smooth, landing) = match kind {
            0 => (0.75, 0.0060),
            1 => (0.45, 0.0045),
            2 => (0.85, 0.0065),
            _ => (0.35, 0.0040),
        };
        Self {
            stiffness,
            sustain,
            highs,
            winding,
            smooth,
            landing,
            finger_loss: 0.012,
            pull: 11.0,
            stretch: 22.0,
            ..Self::new(hz, 0.864, tension, BASS_BOARD)
        }
    }

    /// Electric guitar, 25.5 inch. `kind`: 0 nickel, 1 flatwound, 2 steel; `string` 0 is the low E.
    pub fn for_guitar(kind: usize, string: usize) -> Self {
        let s = string.min(5);
        let hz = [82.407, 110.0, 146.832, 195.998, 246.942, 329.628][s];
        // 10-46: B of the wound strings as measured by Zollner (1.1e-4, 6.5e-5, 4.5e-5), of the
        // plain ones from their gauge.
        let (tension, stiffness, sustain, highs, winding) = match kind {
            0 => ([78.0, 87.0, 82.0, 74.0, 68.5, 72.0][s], [1.1e-4, 6.5e-5, 4.5e-5, 1.1e-4, 4.5e-5, 2e-5][s], 1.0, 3900.0, 0.8),
            1 => ([105.0, 112.0, 116.0, 96.0, 84.0, 85.0][s], [1.7e-4, 1.1e-4, 8e-5, 6e-5, 6e-5, 2.6e-5][s], 0.6, 1700.0, 0.12),
            _ => ([79.0, 88.0, 83.0, 74.0, 68.5, 72.0][s], [1e-4, 6e-5, 4.2e-5, 1.1e-4, 4.5e-5, 2e-5][s], 1.15, 5200.0, 1.0),
        };
        // As for the bass, with a narrower finger and closer frets. A plain string has no winding.
        let smooth = match kind {
            0 => 0.35,
            1 => 0.7,
            _ => 0.3,
        };
        Self {
            stiffness,
            sustain: [13.0, 12.5, 11.5, 10.5, 9.0, 7.5][s] * sustain,
            highs,
            winding: if s < 3 { winding } else { 0.04 },
            smooth: if s < 3 { smooth } else { 0.4 },
            finger_loss: 0.006,
            pull: [4.5, 4.5, 4.2, 3.6, 3.2, 3.0][s],
            stretch: 16.0,
            ..Self::new(hz, 0.648, tension, GUITAR_BOARD)
        }
    }

    pub(crate) fn clean(self) -> Self {
        let c = crate::clean;
        Self {
            open_hz: c(self.open_hz, 20.0, 1000.0, 100.0),
            length: c(self.length, 0.2, 2.0, 0.7),
            mass: c(self.mass, 1e-4, 0.2, 5e-3),
            stiffness: c(self.stiffness, 0.0, 2e-3, 1e-4),
            sustain: c(self.sustain, 0.05, 120.0, 6.0),
            highs: c(self.highs, 100.0, 20_000.0, 1500.0),
            finger_loss: c(self.finger_loss, 0.0, 1.0, 0.0),
            pull: c(self.pull, 0.0, 60.0, 5.0),
            stretch: c(self.stretch, 0.0, 100.0, 20.0),
            winding: c(self.winding, 0.0, 1.0, 0.5),
            smooth: c(self.smooth, 0.0, 1.0, 0.5),
            landing: c(self.landing, 0.0003, 0.03, 0.003),
            board: BoardSpec {
                frets: self.board.frets.min(36),
                end: c(self.board.end, 0.02, 1.5, 0.2),
                height: c(self.board.height, 0.0005, 0.1, 0.005),
                relief: c(self.board.relief, 0.0, 0.01, 0.0),
                stiffness: c(self.board.stiffness, 1e3, 1e7, 3e5),
                loss: c(self.board.loss, 0.0, 1e3, 1.0),
            },
        }
    }
}
