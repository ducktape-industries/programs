//! What the halo role is asked of whole things at once: where a program runs and whose calls it takes there,
//! what the network lets programs do on computers, and the computers themselves.
use ::program::{Error, QueryCtx, invalid};
use abi::open::Open;

use crate::place::{answers, takes_call};
use crate::placements::{
    cut_page, grants, node, nodes, nodes_of, optional, other_key, page_size, placed_at, ran,
    slot_of, slots_of,
};
use crate::share::lent_of;
use crate::{
    Call, Computer, Given, Later, MAX_PAGE, Node, Permitted, Which, Working, gave, named_by_place,
};

type Page<T> = (Vec<T>, Option<Vec<u8>>);

pub(crate) fn slots(
    ctx: &QueryCtx,
    program: String,
    node: Option<Vec<u8>>,
    taking: Option<Call>,
    after: Option<Vec<u8>>,
    limit: Option<u32>,
) -> Result<Page<Open<Working>>, Error> {
    let (running, next) = match node {
        Some(node) => (Vec::from_iter(slot_of(ctx, program, node)?), None),
        None => slots_of(ctx, program, after, limit)?,
    };
    let mut slots = Vec::with_capacity(running.len());
    for placement in running {
        let takes = match &taking {
            Some(call) => takes_call(ctx, placement.id, &call.labels, call.caller)?,
            None => true,
        };
        if takes {
            let terms = answers(ctx, placement.id)?;
            slots.push(Open::of(&Working { placement, terms }));
        }
    }
    Ok((slots, next))
}

pub(crate) fn permits(
    ctx: &QueryCtx,
    programs: Vec<String>,
    on: Option<Vec<u8>>,
) -> Result<Vec<Option<Open<Permitted>>>, Error> {
    no_more_than_a_page("programs", programs.len())?;
    let on = match on {
        Some(key) => node(ctx, &key)?.map(|node| node.key),
        None => None,
    };
    let each = programs
        .iter()
        .map(|program| permitted(ctx, program, on.as_deref()));
    each.collect()
}

fn permitted(
    ctx: &QueryCtx,
    program: &str,
    on: Option<&[u8]>,
) -> Result<Option<Open<Permitted>>, Error> {
    let Some(grants) = grants(ctx, program)? else {
        return Ok(None);
    };
    let (given, placed) = match on {
        Some(node) => {
            let slot = placed_at(ctx, program.to_owned(), node.to_vec())?;
            let given = gave::named_by_a_place(ctx, node, program)?;
            (given, slot.is_some())
        }
        None => (Given::default(), false),
    };
    let says_all = on.is_some() && gave::is_noted(ctx)?;
    let whole = says_all.then(|| Open::of(&given));
    let mut does = given.powers;
    does.retain(|power| named_by_place(*power));
    let permitted = Permitted {
        grants,
        optional: optional(ctx, program)?,
        does,
        placed,
        given: Later(whole),
    };
    Ok(Some(Open::of(&permitted)))
}

pub(crate) fn computers(
    ctx: &QueryCtx,
    which: Which,
    after: Option<Vec<u8>>,
    limit: Option<u32>,
) -> Result<Page<Open<Computer>>, Error> {
    let (listed, next) = match which {
        Which::Keys(keys) => under(ctx, keys, after, limit)?,
        Which::Of(owner) => nodes_of(ctx, owner, after, limit)?,
        Which::All => nodes(ctx, after, limit)?,
    };
    let each = listed.into_iter().map(|node| computer(ctx, node));
    Ok((each.collect::<Result<_, _>>()?, next))
}

fn under(
    ctx: &QueryCtx,
    mut keys: Vec<Vec<u8>>,
    after: Option<Vec<u8>>,
    limit: Option<u32>,
) -> Result<Page<Node>, Error> {
    no_more_than_a_page("keys", keys.len())?;
    keys.sort();
    keys.dedup();
    if let Some(after) = after {
        keys.retain(|key| *key > after);
    }
    let next = cut_page(&mut keys, page_size(limit)).cloned();
    let mut listed = Vec::with_capacity(keys.len());
    for key in &keys {
        listed.extend(node(ctx, key)?);
    }
    Ok((listed, next))
}

fn computer(ctx: &QueryCtx, node: Node) -> Result<Open<Computer>, Error> {
    let computer = Computer {
        owner: node.owner,
        since: node.since,
        beside: other_key(ctx, &node.key)?,
        runs: ran(ctx, &node.key)?,
        lent: lent_of(ctx, &node.key)?,
        key: node.key,
    };
    Ok(Open::of(&computer))
}

fn no_more_than_a_page(what: &str, named: usize) -> Result<(), Error> {
    match named > MAX_PAGE as usize {
        true => Err(invalid(format!(
            "{named} {what} are more than the {MAX_PAGE} one query answers"
        ))),
        false => Ok(()),
    }
}
