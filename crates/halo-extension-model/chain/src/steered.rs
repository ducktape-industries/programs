//! Whose calls a computer may answer beyond whose it takes. Whoever answers an agent steers it, so a
//! computer the network didn't choose (its slot is reserved, and model names it by itself) answers its
//! owner and the agents they manage alone. Every other call goes where the network sends its work.
use ::program::{Error, ExecCtx, QueryCtx, unexpected_reply};
use abi::AccountNumber;
use abi::role::halo::{Placement, PlacementId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use halo_contract as halo;
use identity_contract as identity;
use store::{Indexed, Map};

/// A slot that answered others by its name before model kept to this, and goes on with them until it is
/// taken off: anyone, or these accounts and the agents they manage.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Answered {
    slot: PlacementId,
    answers: Option<Vec<AccountNumber>>,
}

pub(crate) const ANSWERED: Map<Vec<u8>, Answered> = Map::new("answered-before/");
pub(crate) const NOTED: Indexed = Indexed::new("answered-before-noted");

/// The label a call has to name to reach a slot that is reserved, as an owner's own placement is.
pub(crate) fn kept_by_its_owner(terms: &halo::Terms, node: &[u8]) -> Option<String> {
    terms.naming(node).filter(|_| terms.reserved)
}

/// Whether a reserved slot on `node` may answer `asker`, whose call its terms take.
pub(crate) fn may_answer(
    ctx: &QueryCtx,
    (slot, node): (PlacementId, &[u8]),
    asker: Option<AccountNumber>,
) -> Result<bool, Error> {
    if !NOTED.whole(ctx)? {
        return Ok(true);
    }
    let before = ANSWERED.get(ctx, &node.to_vec())?;
    let before = match before.filter(|before| before.slot == slot) {
        Some(Answered { answers: None, .. }) => return Ok(true),
        Some(Answered { answers, .. }) => answers.unwrap_or_default(),
        None => Vec::new(),
    };
    let Some(account) = asker else {
        return Ok(false);
    };
    let owner = halo_queue::claimed_owner(ctx, node)?;
    let program = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity::Query::ActsFor {
        account,
        any_of: owner.into_iter().chain(before).collect(),
    };
    match ctx.query(program.clone(), &asked)? {
        identity::Reply::ActsFor(acts_for) => Ok(acts_for),
        other => Err(unexpected_reply(&program, "ActsFor", &other)),
    }
}

/// What makes the slot on `node` one the network chose, whose answers anyone its terms take may have.
pub(crate) fn chosen_by_the_network(
    ctx: &QueryCtx,
    (slot, node): (PlacementId, &[u8]),
) -> Result<String, Error> {
    let opens = halo::Op::ChangeTerms {
        id: slot,
        add_labels: Vec::new(),
        remove_labels: Vec::new(),
        reserved: Some(false),
        add_callers: Vec::new(),
        remove_callers: Vec::new(),
    };
    let first = match halo_queue::chain_places(ctx, node)? {
        true => "",
        false => ", once its owner lets the network place programs there (halo's Attach)",
    };
    let ask = (ctx.env()).ask_to_vote_instead(abi::role::HALO, &abi::encode(&opens));
    Ok(format!(
        "computer {} lets them in, but whoever answers an agent steers it, so model takes the answers of an agent only from a computer of whoever manages it or from one the network sends its work to. The validators' vote makes slot {slot} one of those, with halo's ChangeTerms and reserved false{first}. {ask}",
        abi::hex(node)
    ))
}

/// Notes one slot a run, since whom it names may be many.
pub(crate) fn note(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    let (slots, next) = halo_queue::slots(ctx, moves::row(after), 1)?;
    for slot in slots {
        if let Some(before) = as_it_stands(ctx, &slot)? {
            ANSWERED.put(ctx, &slot.node, &before);
        }
    }
    if next.is_none() {
        NOTED.begun(ctx);
    }
    Ok(next)
}

fn as_it_stands(ctx: &QueryCtx, placed: &Placement) -> Result<Option<Answered>, Error> {
    let slot = placed.id;
    let terms = halo_queue::terms_of(ctx, slot)?;
    let Some(named) = kept_by_its_owner(&terms, &placed.node) else {
        return Ok(None);
    };
    let Some(mut others) = terms.callers else {
        return Ok(Some(Answered {
            slot,
            answers: None,
        }));
    };
    if let Some(owner) = halo_queue::claimed_owner(ctx, &placed.node)? {
        others.retain(|account| *account != owner);
        for lent in lent_to_by(ctx, owner)? {
            if halo_queue::takes(ctx, slot, std::slice::from_ref(&named), Some(lent))? {
                others.push(lent);
            }
        }
    }
    let answers_others = !others.is_empty();
    Ok(answers_others.then_some(Answered {
        slot,
        answers: Some(others),
    }))
}

fn lent_to_by(ctx: &QueryCtx, owner: AccountNumber) -> Result<Vec<AccountNumber>, Error> {
    let program = ctx.env().role(abi::role::HALO)?.clone();
    let mut lent = Vec::new();
    let mut after = None;
    loop {
        let asked = halo::Query::LentTo {
            owner,
            after,
            limit: None,
        };
        let next = match ctx.query(program.clone(), &asked)? {
            halo::Reply::LentTo { accounts, next, .. } => {
                lent.extend(accounts);
                next
            }
            other => return Err(unexpected_reply(&program, "LentTo", &other)),
        };
        if next.is_none() {
            return Ok(lent);
        }
        after = next;
    }
}

/// Forgets whom the slot on `node` answered, once it is off that computer.
pub(crate) fn taken_off(ctx: &ExecCtx, node: &Vec<u8>) -> bool {
    let was_noted = ANSWERED.has(ctx, node);
    ANSWERED.remove(ctx, node);
    was_noted
}
