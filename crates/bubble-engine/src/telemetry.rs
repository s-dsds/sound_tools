//! What the engine reports for the editor to draw.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Telemetry {
    /// Highest output since the last report, left and right.
    pub peak: [f32; 2],
    /// Where horn and drum point (0..1 of a turn, 0 ahead), and their speeds in turns a second.
    pub place: [f32; 2],
    pub speed: [f32; 2],
    /// Where the scanner is, 0..1, and the percussion, 1 when struck.
    pub scanner: f32,
    pub percussion: f32,
    /// The keys held, a bit for each.
    pub keys: u128,
    /// Something is still sounding.
    pub sounding: bool,
}
