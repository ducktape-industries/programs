//! What putting a program on a computer lets it do there.
use crate::{Capability, over_a_computer, unheld};

/// What placing a program that needs `needs` takes, of all it may ask a computer's owner for. What it can do
/// without and shows, types, reads or runs what is the owner's own waits for a yes by itself, but where some
/// program is let do it `there` already, since a node would hand it over anyway.
pub fn placed_with(
    needs: &[Capability],
    optional: &[Capability],
    there: &[Capability],
) -> Vec<Capability> {
    let comes_along = |power: &&Capability| there.contains(power) || !is_asked_apart(**power);
    let beside = optional.iter().filter(comes_along);
    let takes = needs.iter().chain(beside).copied();
    unheld(&[], takes.filter(|power| over_a_computer(*power)).collect())
}

fn is_asked_apart(power: Capability) -> bool {
    matches!(
        power,
        Capability::Shell
            | Capability::Screen
            | Capability::Input
            | Capability::Loopback
            | Capability::Command
            | Capability::Other(_)
    )
}
