//! What one computer does, one program after another, and what is in the way of each.
use ::program::{Error, QueryCtx, Range};
use abi::open::Open;
use halo_contract::tables::{GRANTS, UNRUNNABLE};

use crate::older::{OWNERS_SLOTS, answered_by_name};
use crate::place::{answers, ruled};
use crate::placements::{
    accepts, cut_page, grants, missing, node, owner_grants, page_size, placed_at, rostered,
    told_lacks,
};
use crate::{Capability, Does, Grants, Later, Node, PlacementId, Stands, may, over_a_computer};

type Page = (Vec<Open<Does>>, Option<String>);

pub(crate) fn does(
    ctx: &QueryCtx,
    key: Vec<u8>,
    after: Option<String>,
    limit: Option<u32>,
) -> Result<Page, Error> {
    let Some(machine) = Machine::of(ctx, &key)? else {
        return Ok((Vec::new(), None));
    };
    let mut range = Range::prefix(GRANTS.prefix());
    if let Some(after) = &after {
        range = range.after(GRANTS.key(after));
    }
    let mut rows = GRANTS.scan(ctx, range.limit(u64::from(page_size(limit)) + 1))?;
    let next = cut_page(&mut rows, page_size(limit)).map(|(program, _)| program.clone());
    let mut programs = Vec::with_capacity(rows.len());
    for (program, row) in rows {
        programs.extend(machine.does(ctx, program, &row)?);
    }
    Ok((programs, next))
}

pub(crate) fn does_there(
    ctx: &QueryCtx,
    key: Vec<u8>,
    program: String,
) -> Result<Option<Open<Does>>, Error> {
    match (Machine::of(ctx, &key)?, grants(ctx, &program)?) {
        (Some(machine), Some(row)) => machine.does(ctx, program, &row),
        _ => Ok(None),
    }
}

struct Machine {
    node: Node,
    can: Vec<Capability>,
    allowed: Vec<Capability>,
    told: Vec<(Capability, String)>,
}

impl Machine {
    fn of(ctx: &QueryCtx, key: &Vec<u8>) -> Result<Option<Machine>, Error> {
        let Some(node) = node(ctx, key)? else {
            return Ok(None);
        };
        Ok(Some(Machine {
            can: accepts(ctx, key)?,
            allowed: owner_grants(ctx, key)?,
            told: told_lacks(ctx, key)?,
            node,
        }))
    }

    fn does(
        &self,
        ctx: &QueryCtx,
        program: String,
        row: &Grants,
    ) -> Result<Option<Open<Does>>, Error> {
        let Some(live) = rostered(ctx, &program)? else {
            return Ok(None);
        };
        let key = &self.node.key;
        let placed = placed_at(ctx, program.clone(), key.clone())?;
        let stands = match placed {
            Some(id) => Some(self.stands(ctx, id, live)?),
            None => None,
        };
        let listed = match placed {
            Some(id) => answered_by_name(ctx, &self.node, id, ruled(ctx, id)?.callers)?,
            None => None,
        };
        let lacks = (row.grants.iter()).filter_map(|grant| {
            let told = self.told.iter().find(|(lacked, _)| lacked == grant);
            let why = told.map(|(_, why)| why.clone());
            let does_all_of_it = self.can.contains(grant) && why.is_none();
            (!does_all_of_it).then_some((*grant, why))
        });
        let may = may::may(ctx, key, &program)?;
        let could = may::asked_for(ctx, &program, &row.grants)?;
        let kept_back = (row.grants.iter().copied()).filter(|grant| {
            let said = !over_a_computer(*grant) || may.contains(grant);
            !(said && self.allowed.contains(grant))
        });
        Ok(Some(Open::of(&Does {
            for_owners: true,
            lacks: lacks.collect(),
            kept_back: kept_back.collect(),
            stands,
            placing: Later(may::placing(ctx, key, &program)?),
            listed: Later(listed),
            program,
            asks: Later(missing(&could, &may)),
            may: Later(may),
        })))
    }

    fn stands(&self, ctx: &QueryCtx, id: PlacementId, live: abi::BlobId) -> Result<Stands, Error> {
        let told = UNRUNNABLE.get(ctx, &(self.node.key.clone(), id))?;
        let of_the_live_code = told.filter(|(code, _)| *code == live);
        Ok(Stands {
            id,
            callers: answered_by_name(ctx, &self.node, id, answers(ctx, id)?.callers)?,
            for_its_owner: OWNERS_SLOTS.has(ctx, &id),
            unrunnable: of_the_live_code.map(|(_, why)| why),
        })
    }
}
