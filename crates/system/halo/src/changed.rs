//! What one sender adds to a list halo keeps and takes off it, laid on the list as it stands: two
//! who each change one at once both have theirs, and who may is as for the op that sets the whole.
use ::program::{Error, ExecCtx, wrong_state};
use identity_role::AccountNumber;

use crate::placements;
use crate::{Capability, Grants, PlacementId, Terms, place};

pub(crate) struct Changed<T> {
    add: Vec<T>,
    remove: Vec<T>,
}

impl<T: PartialEq> Changed<T> {
    pub(crate) fn new(add: Vec<T>, remove: Vec<T>) -> Changed<T> {
        Changed { add, remove }
    }

    pub(crate) fn on(self, mut list: Vec<T>) -> Vec<T> {
        list.retain(|held| !self.remove.contains(held));
        for added in self.add {
            if !list.contains(&added) {
                list.push(added);
            }
        }
        list
    }
}

pub(crate) fn optional(
    ctx: &ExecCtx,
    program: String,
    add: Vec<Capability>,
    remove: Vec<Capability>,
) -> Result<(), Error> {
    let optional = Changed::new(add, remove).on(placements::optional(ctx, &program)?);
    placements::set_optional(ctx, program, optional)
}

pub(crate) fn grants(
    ctx: &ExecCtx,
    program: String,
    add: Grants,
    remove: Grants,
) -> Result<(), Error> {
    let kept = placements::grants(ctx, &program)?;
    let nothing = Grants::default();
    let only_takes_off = add == nothing && remove != nothing;
    let stays_unlisted = kept.is_none() && only_takes_off;
    let row = kept.unwrap_or_default();
    let changed = Grants {
        grants: Changed::new(add.grants, remove.grants).on(row.grants),
        targets: Changed::new(add.targets, remove.targets).on(row.targets),
    };
    placements::set_grants(ctx, program, (!stays_unlisted).then_some(changed))
}

pub(crate) fn permit(
    ctx: &ExecCtx,
    program: String,
    add: Grants,
    more: Vec<Capability>,
) -> Result<(), Error> {
    grants(ctx, program.clone(), add, Grants::default())?;
    match more.is_empty() {
        true => Ok(()),
        false => optional(ctx, program, more, Vec::new()),
    }
}

pub(crate) fn terms(
    ctx: &ExecCtx,
    id: PlacementId,
    labels: Changed<String>,
    reserved: Option<bool>,
    callers: Changed<AccountNumber>,
) -> Result<(), Error> {
    let ruled = place::ruled_whole(ctx, id)?;
    let callers = match ruled.callers {
        Some(named) => Some(callers.on(named)),
        None if callers.remove.is_empty() => None,
        None => {
            return Err(wrong_state(format!(
                "anyone calls placement {id}, so no account is taken off alone: Terms names whom it takes"
            )));
        }
    };
    let changed = Terms {
        labels: labels.on(ruled.labels),
        reserved: reserved.unwrap_or(ruled.reserved),
        callers,
    };
    place::set_terms(ctx, id, changed)
}
