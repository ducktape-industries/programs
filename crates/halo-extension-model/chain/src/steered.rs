//! Whose calls a computer may answer beyond whose it takes. Whoever answers an agent steers it, so a
//! computer the network didn't choose (its slot is reserved, and model names it by itself) answers its
//! owner and the agents they manage alone. Every other call goes where the network sends its work.
use ::program::{Error, ExecCtx, QueryCtx, unexpected_reply};
use abi::AccountNumber;
use abi::role::halo::{Placement, PlacementId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use halo_contract as halo;
use identity_contract as identity;
use store::{Indexed, Map, REACHED};

/// A slot that answered others by its name before model kept to this, and goes on with them until it is
/// taken off: anyone, or these accounts and the agents they manage.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Answered {
    pub(crate) slot: PlacementId,
    pub(crate) answers: Option<Vec<AccountNumber>>,
}

pub(crate) const ANSWERED: Map<Vec<u8>, Answered> = Map::new("answered-before/");
pub(crate) const NOTED: Indexed = Indexed::new("answered-before-noted");

/// Whom halo named for a slot while model asked it of nobody. The slot goes on past that list, so that no
/// agent falls silent, until its owner says another or model is off that computer.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Past {
    slot: PlacementId,
    named: Vec<AccountNumber>,
}

pub(crate) const PAST: Map<Vec<u8>, Past> = Map::new("answered-past/");
pub(crate) const PAST_NOTED: Indexed = Indexed::new("answered-past-noted");

/// The walk of the first code that asked halo of each call, let go since. Where it went, no slot answered
/// past its list.
const ASKED_HALO: &str = "computers that answer their owner alone";

/// The label a call has to name to reach a slot that is reserved, as an owner's own placement is.
pub(crate) fn kept_by_its_owner(terms: &halo::Terms, node: &[u8]) -> Option<String> {
    terms.naming(node).filter(|_| terms.reserved)
}

/// Whether the slot on `node` goes on past the list halo keeps of it. Whom it answers then is what
/// `may_answer` says.
pub(crate) fn answers_past_its_list(
    ctx: &QueryCtx,
    (slot, node): (PlacementId, &[u8]),
) -> Result<bool, Error> {
    match PAST.get(ctx, &node.to_vec())? {
        Some(past) => Ok(past.slot == slot),
        None => Ok(!PAST_NOTED.whole(ctx)? && !asked_halo_before(ctx)),
    }
}

fn asked_halo_before(ctx: &QueryCtx) -> bool {
    REACHED.has(ctx, &ASKED_HALO.to_owned())
}

fn named_there(ctx: &QueryCtx, node: &[u8]) -> Result<Option<Vec<AccountNumber>>, Error> {
    let there = halo_queue::does_there(ctx, node, &ctx.env().program)?;
    Ok(there
        .and_then(|does| does.stands)
        .and_then(|stands| stands.callers))
}

/// Halo tells that whom `slot` answers has changed. A list it went on past ends for good once it names
/// others, also where its owner says the same accounts again later.
pub(crate) fn told_whom_it_answers(ctx: &ExecCtx, slot: &Placement) -> Result<bool, Error> {
    let Some(past) = PAST.get(ctx, &slot.node)? else {
        return Ok(false);
    };
    let is_as_noted =
        past.slot == slot.id && named_there(ctx, &slot.node)?.as_ref() == Some(&past.named);
    if !is_as_noted {
        PAST.remove(ctx, &slot.node);
    }
    Ok(!is_as_noted)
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
    match asker {
        Some(account) => acts_for_its_owner(ctx, node, before, account),
        None => Ok(false),
    }
}

/// Whether `account` is `node`'s owner, one of `others`, or an agent one of these manages.
pub(crate) fn acts_for_its_owner(
    ctx: &QueryCtx,
    node: &[u8],
    others: Vec<AccountNumber>,
    account: AccountNumber,
) -> Result<bool, Error> {
    let owner = halo_queue::claimed_owner(ctx, node)?;
    let program = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity::Query::ActsFor {
        account,
        any_of: owner.into_iter().chain(others).collect(),
    };
    match ctx.query(program.clone(), &asked)? {
        identity::Reply::ActsFor(acts_for) => Ok(acts_for),
        other => Err(unexpected_reply(&program, "ActsFor", &other)),
    }
}

/// What makes the slot on `node` one the network chose, whose answers anyone its terms take may have.
pub(crate) fn chosen_by_the_network(ctx: &QueryCtx, node: &[u8]) -> Result<String, Error> {
    let sends = halo::Op::SendWork {
        node: node.to_vec(),
        program: ctx.env().program.to_string(),
        sends: true,
    };
    let ask = (ctx.env()).ask_to_vote_instead(abi::role::HALO, &abi::encode(&sends));
    Ok(format!(
        "computer {} lets them in, but whoever answers an agent steers it, so model takes the answers of an agent only from a computer of whoever manages it or from one the network sends its work to. The validators' vote makes it one of those, with halo's SendWork. {ask}",
        abi::hex(node)
    ))
}

/// Notes each slot that holds an account, one a run, since whom its terms name may be many: the code before
/// asked no terms, so any of them answered whoever asked.
pub(crate) fn note(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    let (slots, next) = halo_queue::slots(ctx, moves::row(after), 1)?;
    for slot in slots {
        let terms = halo_queue::terms_of(ctx, slot.id)?;
        let is_its_owners = kept_by_its_owner(&terms, &slot.node).is_some();
        if is_its_owners && crate::holds_an_account(ctx, &slot.node)? {
            let before = Answered {
                slot: slot.id,
                answers: None,
            };
            ANSWERED.put(ctx, &slot.node, &before);
        }
    }
    if next.is_none() {
        NOTED.begun(ctx);
    }
    Ok(next)
}

/// Notes whom halo names for each slot that holds an account, one a run, since they may be many.
pub(crate) fn note_past(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    if asked_halo_before(ctx) {
        PAST_NOTED.begun(ctx);
        return Ok(None);
    }
    let (slots, next) = halo_queue::slots(ctx, moves::row(after), 1)?;
    for slot in slots {
        if crate::holds_an_account(ctx, &slot.node)?
            && let Some(named) = named_there(ctx, &slot.node)?
        {
            let past = Past {
                slot: slot.id,
                named,
            };
            PAST.put(ctx, &slot.node, &past);
        }
    }
    if next.is_none() {
        PAST_NOTED.begun(ctx);
    }
    Ok(next)
}

/// Forgets whom the slot on `node` answered, once it is off that computer.
pub(crate) fn taken_off(ctx: &ExecCtx, node: &Vec<u8>) -> bool {
    let was_noted = ANSWERED.has(ctx, node);
    ANSWERED.remove(ctx, node);
    PAST.remove(ctx, node);
    was_noted
}
