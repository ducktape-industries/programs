//! What a computer does for whoever owns it: the programs the vote has work for owners, started as a
//! computer a line brought becomes its owner's, the slots that answer the owner, their agents and whom they lend to,
//! whichever those are at each call, and what one computer does and what is in its way.
use ::program::{Error, ExecCtx, QueryCtx, Range, invalid, unexpected_reply, wrong_state};
use abi::open::Open;
use halo_contract::tables::{GRANTS, OWNER_GRANTS, UNRUNNABLE};
use identity_contract::{AccountNumber, RequireAccount as _};
use store::{Map, Set};

use crate::placements::{
    Answers, accepts, answers, cut_page, held_id, in_order, may_place, missing, node, node_takes,
    numbered, owner_grants, page_size, placed_at, rostered, rule, ruled_to, seat, stands,
    terms_for, told_lacks, voted,
};
use crate::{Capability, Does, Grants, PlacementId, Slot, Stands, Terms};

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

pub(crate) fn started(ctx: &ExecCtx, node: &[u8], owner: AccountNumber) -> Result<(), Error> {
    for (program, starts) in FOR_OWNERS.scan(ctx, Range::prefix(FOR_OWNERS.prefix()))? {
        let row = GRANTS.get(ctx, &program)?;
        let runs_here = rostered(ctx, &program)?.is_some();
        let stands_already = placed_at(ctx, program.clone(), node.to_vec())?.is_some();
        let (true, true, false, Some(row)) = (starts, runs_here, stands_already, row) else {
            continue;
        };
        allowed(ctx, node, &row)?;
        let its_owners = Answers {
            terms: Some(terms_for(node, Vec::new())),
            for_its_owner: true,
        };
        placed(ctx, node, &program, owner, its_owners)?;
    }
    Ok(())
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
    let row = GRANTS.get(ctx, &program)?.unwrap_or_default();
    let its_owner_says_so = listed.owner == Some(acting.by());
    if its_owner_says_so {
        allowed(ctx, &node, &row)?;
    }
    let named = callers.unwrap_or_default();
    let Some(id) = held_id(ctx, &node, &program)? else {
        node_takes(ctx, &node, &program)?;
        let now = Answers {
            terms: Some(terms_for(&node, named)),
            for_its_owner,
        };
        return placed(ctx, &node, &program, acting.by(), now);
    };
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

fn allowed(ctx: &ExecCtx, node: &[u8], row: &Grants) -> Result<(), Error> {
    let mut allowed = owner_grants(ctx, node)?;
    let kept_back = missing(&row.grants, &allowed);
    if kept_back.is_empty() {
        return Ok(());
    }
    allowed.extend(kept_back);
    allowed.sort();
    OWNER_GRANTS.put(ctx, &node.to_vec(), &allowed);
    Ok(())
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
    if node(ctx, &key)?.is_none() {
        return Ok((Vec::new(), None));
    }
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
        key,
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
    key: Vec<u8>,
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
        let stands = match placed_at(ctx, program.clone(), self.key.clone())? {
            Some(id) => Some(self.stands(ctx, id, live)?),
            None => None,
        };
        let lacks = (row.grants.iter()).filter_map(|grant| {
            let told = self.told.iter().find(|(lacked, _)| lacked == grant);
            let why = told.map(|(_, why)| why.clone());
            let does_all_of_it = self.can.contains(grant) && why.is_none();
            (!does_all_of_it).then_some((*grant, why))
        });
        Ok(Does {
            for_owners: for_owners(ctx, &program)?.is_some(),
            lacks: lacks.collect(),
            kept_back: missing(&row.grants, &self.allowed),
            stands,
            program,
        })
    }

    fn stands(&self, ctx: &QueryCtx, id: PlacementId, live: abi::BlobId) -> Result<Stands, Error> {
        let Answers {
            terms,
            for_its_owner,
        } = answers(ctx, id)?;
        let told = UNRUNNABLE.get(ctx, &(self.key.clone(), id))?;
        let of_the_live_code = told.filter(|(code, _)| *code == live);
        Ok(Stands {
            id,
            callers: terms.unwrap_or_default().callers,
            for_its_owner,
            unrunnable: of_the_live_code.map(|(_, why)| why),
        })
    }
}
