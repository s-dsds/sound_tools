//! What all that plays has in common: one song or another, live or into a file.

use crate::editors::Windows;
use crate::finder::Finder;
use crate::pool::Pool;
use hum_link::Happened;

pub(crate) struct World {
    pub finder: Finder,
    pub pool: Pool,
    pub windows: Windows,
    /// What the program is to be told the next time it asks.
    pub news: Vec<Happened>,
}
