//! Nodes and placements: a halo lists itself and its Claim binds an owner, who (or the vote) places
//! one halo code a program on it, a new Place replacing the last, with its grants and the ports a
//! Listen grant binds (no port of a node held twice), and takes it away.

use ::program::{Error, ExecCtx, QueryCtx, Range, invalid, not_found, unauthorized, wrong_state};
use abi::BlobId;
use identity_contract::AccountNumber;
use store::{Item, Map};

use crate::{Capability, Code, MAX_PAGE, Node, Placement, PlacementId, Port, Proto};

pub const NODES: Map<Vec<u8>, Node> = Map::new("n/");
const PLACED: Map<(Vec<u8>, PlacementId), Placement> = Map::new(abi::role::halo::PLACED);
const NODE_OF: Map<PlacementId, Vec<u8>> = Map::new("i/");
const OWNED: Map<(AccountNumber, Vec<u8>), u64> = Map::new("o/");
const PLACED_AS: Map<(Vec<u8>, String), PlacementId> = Map::new("a/");
const CODES: Map<String, Code> = Map::new("c/");
const LISTENING: Map<PlacementId, Vec<Port>> = Map::new(abi::role::halo::LISTENING);
const LISTENED: Map<(Vec<u8>, u8, u16), PlacementId> = Map::new("w/");

pub(crate) fn seed(ctx: &ExecCtx, codes: Vec<(String, Code)>) -> Result<(), Error> {
    for (program, code) in codes {
        CODES.put(ctx, &program, &code);
    }
    Ok(())
}

pub(crate) fn set_code(ctx: &ExecCtx, program: String, code: Option<Code>) -> Result<(), Error> {
    ctx.env()
        .authority()
        .map_err(|_| unauthorized("a program's halo code is set by the validators' vote"))?;
    match code {
        Some(mut code) => {
            code.grants.sort();
            code.grants.dedup();
            CODES.put(ctx, &program, &code);
        }
        None => CODES.remove(ctx, &program),
    }
    Ok(())
}

pub(crate) fn code(ctx: &QueryCtx, program: &str) -> Result<Option<Code>, Error> {
    CODES.get(ctx, &program.to_owned())
}
const NEXT_PLACEMENT: Item<PlacementId> = Item::new("np");

pub(crate) fn register(ctx: &ExecCtx, asks: AccountNumber) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    let node = match node(ctx, &key)? {
        Some(listed) => Node {
            asks: Some(asks),
            ..listed
        },
        None => Node {
            key,
            owner: None,
            asks: Some(asks),
            since: ctx.env().height,
        },
    };
    NODES.put(ctx, &node.key, &node);
    Ok(())
}

pub(crate) fn claim(ctx: &ExecCtx, key: Vec<u8>) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let listed = listed_node(ctx, &key)?;
    if listed.asks != Some(by) {
        return Err(unauthorized(format!(
            "node {} does not ask account {by} to claim it: its own Register names who it asks",
            abi::hex(&key)
        )));
    }
    if listed.owner != Some(by) {
        let still_placed = !PLACED
            .scan(ctx, PLACED.prefix_of(&key).limit(1))?
            .is_empty();
        if still_placed {
            return Err(wrong_state(
                "this node still holds its owner's placements: unplace each one, then claim it",
            ));
        }
        if let Some(owner) = listed.owner {
            OWNED.remove(ctx, &(owner, key.clone()));
        }
        OWNED.put(ctx, &(by, key.clone()), &listed.since);
    }
    let node = Node {
        owner: Some(by),
        asks: None,
        ..listed
    };
    NODES.put(ctx, &node.key, &node);
    Ok(())
}

pub(crate) fn leave(ctx: &ExecCtx) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    let listed = listed_node(ctx, &key)?;
    let still_placed = !PLACED
        .scan(ctx, PLACED.prefix_of(&key).limit(1))?
        .is_empty();
    if still_placed {
        return Err(invalid(
            "this node still holds placements: unplace each one, then leave",
        ));
    }
    if let Some(owner) = listed.owner {
        OWNED.remove(ctx, &(owner, key.clone()));
    }
    NODES.remove(ctx, &key);
    Ok(())
}

pub(crate) fn place(
    ctx: &ExecCtx,
    node: Vec<u8>,
    program: String,
    code: BlobId,
    mut grants: Vec<Capability>,
    folder: Option<String>,
    mut listen: Vec<Port>,
) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let listed = listed_node(ctx, &node)?;
    let by_its_owner = Some(by) == listed.owner;
    let by_the_vote = ctx.env().authority().is_ok();
    let admitted = by_its_owner || by_the_vote;
    if !admitted {
        let owner = match listed.owner {
            Some(owner) => format!("account {owner}"),
            None => "none until an account claims it".to_owned(),
        };
        return Err(unauthorized(format!(
            "only the node's owner ({owner}) or the validators' vote places on it"
        )));
    }
    if program.is_empty() {
        return Err(invalid(
            "a placement names the program whose halo code it runs",
        ));
    }
    grants.sort();
    grants.dedup();
    listen.sort();
    listen.dedup();
    let ungranted = !listen.is_empty() && !grants.contains(&Capability::Listen);
    if ungranted {
        return Err(invalid(
            "a placement binds ports only where it grants listen",
        ));
    }
    let slot = (node.clone(), program.clone());
    if let Some(replaced) = PLACED_AS.get(ctx, &slot)? {
        PLACED.remove(ctx, &(node.clone(), replaced));
        NODE_OF.remove(ctx, &replaced);
        release_ports(ctx, &node, replaced)?;
    }
    for port in &listen {
        if let Some(holder) = LISTENED.get(ctx, &listened(&node, port))? {
            return Err(wrong_state(format!(
                "placement {holder} binds {} port {} on this node",
                proto_name(port.proto),
                port.port
            )));
        }
    }
    let id = NEXT_PLACEMENT.get(ctx)?.unwrap_or(0);
    let placement = Placement {
        id,
        node,
        program,
        code,
        grants,
        folder,
        by,
        since: ctx.env().height,
    };
    hold_ports(ctx, &placement.node, id, listen);
    PLACED.put(ctx, &(placement.node.clone(), id), &placement);
    NODE_OF.put(ctx, &id, &placement.node);
    PLACED_AS.put(ctx, &slot, &id);
    NEXT_PLACEMENT.put(ctx, &(id + 1));
    Ok(())
}

fn listened(node: &[u8], port: &Port) -> (Vec<u8>, u8, u16) {
    let proto = match port.proto {
        Proto::Tcp => 0,
        Proto::Udp => 1,
    };
    (node.to_vec(), proto, port.port)
}

fn proto_name(proto: Proto) -> &'static str {
    match proto {
        Proto::Tcp => "tcp",
        Proto::Udp => "udp",
    }
}

fn hold_ports(ctx: &ExecCtx, node: &[u8], id: PlacementId, listen: Vec<Port>) {
    if listen.is_empty() {
        return;
    }
    for port in &listen {
        LISTENED.put(ctx, &listened(node, port), &id);
    }
    LISTENING.put(ctx, &id, &listen);
}

fn release_ports(ctx: &ExecCtx, node: &[u8], id: PlacementId) -> Result<(), Error> {
    let Some(ports) = LISTENING.get(ctx, &id)? else {
        return Ok(());
    };
    for port in &ports {
        LISTENED.remove(ctx, &listened(node, port));
    }
    LISTENING.remove(ctx, &id);
    Ok(())
}

pub(crate) fn listening(ctx: &QueryCtx, id: PlacementId) -> Result<Vec<Port>, Error> {
    Ok(LISTENING.get(ctx, &id)?.unwrap_or_default())
}

pub(crate) fn unplace(ctx: &ExecCtx, id: PlacementId) -> Result<(), Error> {
    let placement = placement(ctx, id)?.ok_or_else(|| unplaced(id))?;
    let env = ctx.env();
    let owner = node(ctx, &placement.node)?.and_then(|listed| listed.owner);
    let by_its_owner = ctx
        .sender_account()
        .is_ok_and(|account| Some(account) == owner);
    let by_its_node = env.signer().is_ok_and(|key| key == placement.node);
    let by_the_vote = env.authority().is_ok();
    let admitted = [by_its_owner, by_its_node, by_the_vote].contains(&true);
    if !admitted {
        return Err(unauthorized(format!(
            "placement {id} is taken away by its node's owner, the node itself or the validators' vote"
        )));
    }
    release_ports(ctx, &placement.node, id)?;
    PLACED_AS.remove(ctx, &(placement.node.clone(), placement.program));
    PLACED.remove(ctx, &(placement.node, id));
    NODE_OF.remove(ctx, &id);
    Ok(())
}

pub(crate) fn node(ctx: &QueryCtx, key: &[u8]) -> Result<Option<Node>, Error> {
    NODES.get(ctx, &key.to_vec())
}

pub(crate) fn nodes(
    ctx: &QueryCtx,
    after: Option<Vec<u8>>,
    limit: Option<u32>,
) -> Result<(Vec<Node>, Option<Vec<u8>>), Error> {
    let mut range = Range::prefix(NODES.prefix());
    if let Some(after) = &after {
        range = range.after(NODES.key(after));
    }
    let rows = NODES.scan(ctx, range.limit(u64::from(page_size(limit)) + 1))?;
    let mut nodes: Vec<Node> = rows.into_iter().map(|(_, node)| node).collect();
    let next = cut_page(&mut nodes, page_size(limit)).map(|last| last.key.clone());
    Ok((nodes, next))
}

pub(crate) fn nodes_of(
    ctx: &QueryCtx,
    owner: AccountNumber,
    after: Option<Vec<u8>>,
    limit: Option<u32>,
) -> Result<(Vec<Node>, Option<Vec<u8>>), Error> {
    let mut range = OWNED.prefix_of(&owner);
    if let Some(after) = after {
        range = range.after(OWNED.key(&(owner, after)));
    }
    let rows = OWNED.scan(ctx, range.limit(u64::from(page_size(limit)) + 1))?;
    let mut nodes = Vec::with_capacity(rows.len());
    for ((_, key), _) in rows {
        nodes.push(listed_node(ctx, &key)?);
    }
    let next = cut_page(&mut nodes, page_size(limit)).map(|last| last.key.clone());
    Ok((nodes, next))
}

pub(crate) fn placements(
    ctx: &QueryCtx,
    node: Vec<u8>,
    after: Option<PlacementId>,
    limit: Option<u32>,
) -> Result<(Vec<Placement>, Option<PlacementId>), Error> {
    let mut range = PLACED.prefix_of(&node);
    if let Some(after) = after {
        range = range.after(PLACED.key(&(node.clone(), after)));
    }
    let rows = PLACED.scan(ctx, range.limit(u64::from(page_size(limit)) + 1))?;
    let mut placements: Vec<Placement> = rows.into_iter().map(|(_, placed)| placed).collect();
    let next = cut_page(&mut placements, page_size(limit)).map(|last| last.id);
    Ok((placements, next))
}

pub(crate) fn placement(ctx: &QueryCtx, id: PlacementId) -> Result<Option<Placement>, Error> {
    let Some(node) = NODE_OF.get(ctx, &id)? else {
        return Ok(None);
    };
    PLACED.get(ctx, &(node, id))
}

fn page_size(limit: Option<u32>) -> u32 {
    limit.unwrap_or(MAX_PAGE).clamp(1, MAX_PAGE)
}

fn cut_page<T>(rows: &mut Vec<T>, size: u32) -> Option<&T> {
    let size = size as usize;
    let more = rows.len() > size;
    rows.truncate(size);
    if more { rows.last() } else { None }
}

fn listed_node(ctx: &QueryCtx, key: &[u8]) -> Result<Node, Error> {
    node(ctx, key)?
        .ok_or_else(|| not_found("no node is listed under that key: it registers itself first"))
}

fn unplaced(id: PlacementId) -> Error {
    not_found(format!("no placement {id}"))
}
