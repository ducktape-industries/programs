//! What one sender adds to a list halo keeps and takes off it, laid on the list as it stands: two
//! who each change one at once both have theirs, and who may is as for the op that sets the whole.
use ::program::{Error, ExecCtx, wrong_state};
use identity_contract::AccountNumber;

use crate::may;
use crate::owners::is_the_owners;
use crate::placements::{self, Answers, owner_grants};
use crate::{Capability, Grants, PlacementId, Terms};

pub(crate) struct Changed<T> {
    add: Vec<T>,
    remove: Vec<T>,
}

impl<T: PartialEq> Changed<T> {
    pub(crate) fn new(add: Vec<T>, remove: Vec<T>) -> Changed<T> {
        Changed { add, remove }
    }

    fn on(self, mut list: Vec<T>) -> Vec<T> {
        list.retain(|held| !self.remove.contains(held));
        for added in self.add {
            if !list.contains(&added) {
                list.push(added);
            }
        }
        list
    }
}

pub(crate) fn allowed(
    ctx: &ExecCtx,
    node: Vec<u8>,
    add: Vec<Capability>,
    remove: Vec<Capability>,
) -> Result<(), Error> {
    let allowed = Changed::new(add, remove).on(owner_grants(ctx, &node)?);
    placements::allow(ctx, node, allowed)
}

pub(crate) fn may(
    ctx: &ExecCtx,
    node: Vec<u8>,
    program: String,
    add: Vec<Capability>,
    remove: Vec<Capability>,
) -> Result<(), Error> {
    if !add.is_empty() {
        identity_contract::in_person_or_agreed(ctx)?;
    }
    let now = Changed::new(add, remove).on(may::may(ctx, &node, &program)?);
    may::set(ctx, node, program, now)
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

pub(crate) fn terms(
    ctx: &ExecCtx,
    id: PlacementId,
    labels: Changed<String>,
    reserved: Option<bool>,
    callers: Changed<AccountNumber>,
) -> Result<(), Error> {
    let kept = placements::answers(ctx, id)?;
    let ruled = kept.terms.unwrap_or_default();
    let callers = match ruled.callers {
        Some(named) => {
            if kept.for_its_owner {
                none_of_the_owners(ctx, id, &callers.remove)?;
            }
            Some(callers.on(named))
        }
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
    let now = Answers {
        terms: Some(changed),
        ..kept
    };
    placements::set_terms(ctx, id, now)
}

fn none_of_the_owners(
    ctx: &ExecCtx,
    id: PlacementId,
    remove: &[AccountNumber],
) -> Result<(), Error> {
    let Some(slot) = placements::stands(ctx, id)? else {
        return Ok(());
    };
    for account in remove {
        if !is_the_owners(ctx, &slot, *account)? {
            continue;
        }
        return Err(wrong_state(format!(
            "account {account} calls placement {id} as its computer's owner, an agent of theirs or one they lend their computers to, so it is not taken off alone: PlaceFor with callers names exactly whom {} answers there",
            slot.program
        )));
    }
    Ok(())
}
