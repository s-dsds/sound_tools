//! What all pages draw with and what does not know any parameters: text that fits, small signs,
//! shapes, buttons. The controls of parameters are methods of [`Ctx`](super::Ctx).

mod buttons;
mod shapes;
mod signs;
mod text;

pub use buttons::*;
pub use shapes::*;
pub use signs::*;
pub use text::*;
