//! A physical model of plucked, slapped, bowed, slid and muted strings, what they are mounted on,
//! and what listens to them: no samples, and no memory allocated once built. It plays the double
//! bass, bass guitar and guitar of the plugins Upright, Offbeat, Wacka and Roots.
//!
//! A [`Rig`] is up to [`STRINGS`] strings on one bridge ([`Support`]) with a magnetic pickup
//! ([`PickupSettings`]). Each of its [`StringVoice`]s is made as a [`StringSpec`] says and is played
//! by calling what a hand does: [`StringVoice::stop`], [`StringVoice::pluck`] and so on. The pull on
//! the bridge that comes out next to the pickup's signal drives a [`Body`].
//!
//! Three ideas carry it:
//!
//! - The string is two waves of displacement in two directions of motion: towards the board and
//!   across it (`waves`). All that is lost and bent on a round trip is lost in one place, at the
//!   stop (`end`).
//! - What touches the string is a contact with a force of its own, solved together with the string
//!   at every sample, so that it can only take energy: the fingerboard (`board`), fingers
//!   (`hand`), hands at rest (`touch`), the bow (`bow`). Growl, buzz, mwah and slap are not
//!   added; they are what happens.
//! - A pluck does not start from nothing: the string is put where the finger has pulled it, held,
//!   and let go the way flesh or a pick does.
//!
//! The section "string-model" of `docs/design/strings.md` has the numbers and where they are from.

pub mod analysis;
mod board;
mod body;
mod bow;
mod bridge;
mod clank;
mod ease;
mod end;
mod fade;
mod gesture;
mod half;
mod hand;
mod pair;
mod pickup;
mod rig;
mod setup;
mod spec;
mod string;
#[cfg(test)]
mod tests;
mod touch;
mod trip;
mod waves;

pub use body::{Body, BodySettings};
pub use bow::Bow;
pub use bridge::Support;
pub use hand::{Pluck, Strike, Tip};
pub use pickup::{Coil, PickupSettings};
pub use rig::{Rig, STRINGS};
pub use setup::{BoardSpec, Setup, GROWLS};
pub use spec::{StringSettings, StringSpec};
pub use string::{StringVoice, TOUCHES};
pub use touch::Touch;

/// `value` between `low` and `high`; what is not a number becomes `otherwise`.
pub(crate) fn clean(value: f64, low: f64, high: f64, otherwise: f64) -> f64 {
    if value.is_nan() {
        otherwise
    } else {
        value.clamp(low, high)
    }
}
