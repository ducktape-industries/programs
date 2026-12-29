//! Whether a change of validators can be followed from outside the network. A phone or a linked network goes
//! by the validators that sign one epoch, and takes those of the next only where more than a third of the ones
//! it goes by signed beside them (core's `light::Trust`).

/// How many of a network's validators a block, or a vote, can do without.
pub fn may_be_away(validators: usize) -> usize {
    validators.saturating_sub(1) / 3
}

/// Whether whoever goes by `now` can take `next` from them, whichever quorum of `next` signs.
pub fn follows(now: &[Vec<u8>], next: &[Vec<u8>]) -> bool {
    let stay = next.iter().filter(|key| now.contains(key)).count();
    let sure_to_sign = stay.saturating_sub(may_be_away(next.len()));
    sure_to_sign * 3 > now.len()
}
