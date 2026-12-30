//! What a computer does for whoever owns it: the programs the vote has work for owners, the slots that
//! answer the owner, their agents and whom they lend to, whichever those are at each call, and what one
//! computer does and what is in its way.
use ::program::{Error, ExecCtx, QueryCtx, Range, invalid, unexpected_reply, wrong_state};
use abi::open::Open;
use halo_contract::tables::{GRANTS, UNRUNNABLE};
use identity_contract::{AccountNumber, RequireAccount as _};
use store::{Map, Set};

use crate::placements::{
    Answers, SLOTS, accepts, answers, cut_page, held_id, in_order, may_place, missing, node,
    node_takes, numbered, owner_grants, page_size, placed_at, rostered, rule, ruled_to, seat,
    stands, terms_for, told_lacks, voted,
};
use crate::{
    Capability, Does, Grants, Later, Node, PlacementId, Slot, Stands, Terms, may, over_a_computer,
};

pub(crate) const FOR_OWNERS: Map<String, bool> = Map::new("for-owners/");
pub(crate) const OWNERS_SLOTS: Set<PlacementId> = Set::new("owners-slots/");
pub(crate) const LENT: Set<(AccountNumber, AccountNumber)> = Set::new("lent/");

pub(crate) fn set_for_owners(
    ctx: &ExecCtx,
    program: String,
    starts: Option<bool>,
) -> Result<(), Error> {
    ctx.env().authority().map_err(|_| {
        voted(
            ctx,
            "whether a program works for a computer's owner is the validators' vote",
        )
    })?;
    match starts {
        Some(starts) => FOR_OWNERS.put(ctx, &program, &starts),
        None => FOR_OWNERS.remove(ctx, &program),
    }
    Ok(())
}

pub(crate) fn for_owners(ctx: &QueryCtx, program: &str) -> Result<Option<bool>, Error> {
    FOR_OWNERS.get(ctx, &program.to_owned())
}

pub(crate) fn lend_to(
    ctx: &ExecCtx,
    add: Vec<AccountNumber>,
    remove: Vec<AccountNumber>,
) -> Result<(), Error> {
    let owner = ctx.sender_account()?;
    for account in remove {
        LENT.remove(ctx, &(owner, account));
    }
    for account in add {
        ctx.require_account(account)?;
        LENT.insert(ctx, &(owner, account));
    }
    Ok(())
}

pub(crate) fn lent_to(
    ctx: &QueryCtx,
    owner: AccountNumber,
    after: Option<AccountNumber>,
    limit: Option<u32>,
) -> Result<(Vec<AccountNumber>, Option<AccountNumber>), Error> {
    let mut range = LENT.prefix_of(&owner);
    if let Some(after) = after {
        range = range.after(LENT.key(&(owner, after)));
    }
    let rows = LENT.scan(ctx, range.limit(u64::from(page_size(limit)) + 1))?;
    let mut accounts: Vec<AccountNumber> = rows.into_iter().map(|(_, account)| account).collect();
    let next = cut_page(&mut accounts, page_size(limit)).copied();
    Ok((accounts, next))
}

pub(crate) fn place_for(
    ctx: &ExecCtx,
    node: Vec<u8>,
    program: String,
    callers: Option<Vec<AccountNumber>>,
) -> Result<(), Error> {
    let (listed, acting) = may_place(ctx, &node, &program)?;
    let for_its_owner = callers.is_none();
    match &callers {
        Some(named) if named.is_empty() => {
            return Err(invalid(
                "callers names at least one account, or is null for the computer's owner, every agent of theirs and whoever they lend their computers to",
            ));
        }
        Some(_) => {}
        None => works_for_an_owner(ctx, &program, listed.owner)?,
    }
    let named = callers.unwrap_or_default();
    let Some(id) = held_id(ctx, &node, &program)? else {
        node_takes(ctx, &listed, &program, acting.by())?;
        let now = Answers {
            terms: Some(terms_for(&node, named)),
            for_its_owner,
        };
        return placed(ctx, &node, &program, acting.by(), now);
    };
    if listed.owner == Some(acting.by()) {
        becomes_its_owners(ctx, &node, id, acting.by())?;
    }
    let ruled = answers(ctx, id)?.terms.unwrap_or_default();
    let now = Answers {
        terms: Some(in_order(Terms {
            callers: Some(named),
            ..ruled
        })),
        for_its_owner,
    };
    rule(ctx, &node, id, &program, now)
}

/// A slot whose owner says whom it answers is one they placed from then on, whoever placed it before: it
/// may be handed what only the owner's own placement has.
fn becomes_its_owners(
    ctx: &ExecCtx,
    node: &[u8],
    id: PlacementId,
    owner: AccountNumber,
) -> Result<(), Error> {
    let at = (node.to_vec(), id);
    if let Some(slot) = SLOTS.get(ctx, &at)? {
        SLOTS.put(ctx, &at, &Slot { by: owner, ..slot });
    }
    Ok(())
}

fn works_for_an_owner(
    ctx: &ExecCtx,
    program: &str,
    owner: Option<AccountNumber>,
) -> Result<(), Error> {
    if for_owners(ctx, program)?.is_none() {
        return Err(wrong_state(format!(
            "the vote does not have {program} work for a computer's owner (ForOwners): name the accounts it answers in callers"
        )));
    }
    match owner {
        Some(_) => Ok(()),
        None => Err(wrong_state(
            "nobody owns this computer yet, so there is no owner it could work for: Claim makes it somebody's",
        )),
    }
}

fn placed(
    ctx: &ExecCtx,
    node: &[u8],
    program: &str,
    by: AccountNumber,
    now: Answers,
) -> Result<(), Error> {
    let slot = Slot {
        id: numbered(ctx, None)?,
        node: node.to_vec(),
        program: program.to_owned(),
        folder: None,
        by,
        since: ctx.env().height,
    };
    seat(ctx, &slot);
    ruled_to(ctx, &slot.program, slot.id, &now)
}

pub(crate) fn is_the_owners(
    ctx: &QueryCtx,
    slot: &Slot,
    caller: AccountNumber,
) -> Result<bool, Error> {
    let owner = node(ctx, &slot.node)?.and_then(|node| node.owner);
    match owner {
        Some(owner) => lets_in(ctx, owner, caller),
        None => Ok(false),
    }
}

pub(crate) fn lets_in(
    ctx: &QueryCtx,
    owner: AccountNumber,
    caller: AccountNumber,
) -> Result<bool, Error> {
    let lent = LENT.scan(ctx, LENT.prefix_of(&owner))?;
    let lent = lent.into_iter().map(|(_, account)| account);
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_contract::Query::ActsFor {
        account: caller,
        any_of: std::iter::once(owner).chain(lent).collect(),
    };
    match ctx.query(identity.clone(), &asked)? {
        identity_contract::Reply::ActsFor(acts) => Ok(acts),
        other => Err(unexpected_reply(&identity, "ActsFor", &other)),
    }
}

pub(crate) fn takes_call(
    ctx: &QueryCtx,
    id: PlacementId,
    labels: &[String],
    caller: Option<AccountNumber>,
) -> Result<bool, Error> {
    let Some(slot) = stands(ctx, id)? else {
        return Ok(false);
    };
    let Answers {
        terms,
        for_its_owner,
    } = answers(ctx, id)?;
    let terms = terms.unwrap_or_default();
    if terms.takes(labels, caller) {
        return Ok(true);
    }
    let whoever_calls = Terms {
        callers: None,
        ..terms
    };
    let wanted = whoever_calls.takes(labels, None);
    match caller.filter(|_| for_its_owner && wanted) {
        Some(caller) => is_the_owners(ctx, &slot, caller),
        None => Ok(false),
    }
}

pub(crate) fn does(
    ctx: &QueryCtx,
    key: Vec<u8>,
    after: Option<String>,
    limit: Option<u32>,
) -> Result<(Vec<Open<Does>>, Option<String>), Error> {
    let Some(node) = node(ctx, &key)? else {
        return Ok((Vec::new(), None));
    };
    let mut range = Range::prefix(GRANTS.prefix());
    if let Some(after) = &after {
        range = range.after(GRANTS.key(after));
    }
    let mut rows = GRANTS.scan(ctx, range.limit(u64::from(page_size(limit)) + 1))?;
    let next = cut_page(&mut rows, page_size(limit)).map(|(program, _)| program.clone());
    let machine = Machine {
        can: accepts(ctx, &key)?,
        allowed: owner_grants(ctx, &key)?,
        told: told_lacks(ctx, &key)?,
        node,
    };
    let mut programs = Vec::with_capacity(rows.len());
    for (program, row) in rows {
        let live = rostered(ctx, &program)?;
        if let Some(code) = live {
            programs.push(Open::of(&machine.does(ctx, program, &row, code)?));
        }
    }
    Ok((programs, next))
}

struct Machine {
    node: Node,
    can: Vec<Capability>,
    allowed: Vec<Capability>,
    told: Vec<(Capability, String)>,
}

impl Machine {
    fn does(
        &self,
        ctx: &QueryCtx,
        program: String,
        row: &Grants,
        live: abi::BlobId,
    ) -> Result<Does, Error> {
        let stands = match placed_at(ctx, program.clone(), self.node.key.clone())? {
            Some(id) => Some(self.stands(ctx, id, live)?),
            None => None,
        };
        let lacks = (row.grants.iter()).filter_map(|grant| {
            let told = self.told.iter().find(|(lacked, _)| lacked == grant);
            let why = told.map(|(_, why)| why.clone());
            let does_all_of_it = self.can.contains(grant) && why.is_none();
            (!does_all_of_it).then_some((*grant, why))
        });
        let may = may::may(ctx, &self.node.key, &program)?;
        let could = may::asked_for(ctx, &self.node, &program, &row.grants)?;
        let kept_back = (row.grants.iter().copied()).filter(|grant| {
            let said = !over_a_computer(*grant) || may.contains(grant);
            !(said && self.allowed.contains(grant))
        });
        Ok(Does {
            for_owners: for_owners(ctx, &program)?.is_some(),
            lacks: lacks.collect(),
            kept_back: kept_back.collect(),
            stands,
            program,
            asks: Later(missing(&could, &may)),
            may: Later(may),
        })
    }

    fn stands(&self, ctx: &QueryCtx, id: PlacementId, live: abi::BlobId) -> Result<Stands, Error> {
        let Answers {
            terms,
            for_its_owner,
        } = answers(ctx, id)?;
        let told = UNRUNNABLE.get(ctx, &(self.node.key.clone(), id))?;
        let of_the_live_code = told.filter(|(code, _)| *code == live);
        Ok(Stands {
            id,
            callers: terms.unwrap_or_default().callers,
            for_its_owner,
            unrunnable: of_the_live_code.map(|(_, why)| why),
        })
    }
}
