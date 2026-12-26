//! The sounds of the effect: the desks of [`crate::rigs::desks`] as patches.

use crate::kind::Kind;
use crate::patch::Patch;
use crate::rigs::desks::{desks, Desk};

pub(super) fn all() -> Vec<Patch> {
    desks().iter().map(patch).collect()
}

fn patch(desk: &Desk) -> Patch {
    let mut patch = Patch::named(Kind::Dubwise, desk.name(), desk.group.name());
    patch.set_board(&desk.board);
    patch.all(desk.values)
}
