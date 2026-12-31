//! How far each agent reaches on a node, set by the node's owner and counted while that account owns
//! it; an open call keeps the reach it was claimed with, and ends once its agent's reach is less. No agent
//! reaches what halo says the owner gave workspace there nothing of, so such a reach is refused as it is set.
use std::path::{Path, PathBuf};

use ::program::kernel::error_from;
use ::program::{Ctx, Error, ExecCtx, QueryCtx, unauthorized, wrong_state};
use abi::role::halo::{Capability, MAX_PAGE, Opened as Folder};
use halo_queue::{First, Given, given};
use identity_role::{AccountNumber, AsksAccount as _};
use store::Map;

use crate::{Calling, Opened, PageRequest, PageResponse, Reach, Reached, held, stopping};

pub const REACHES: Map<(Vec<u8>, AccountNumber, AccountNumber), Reach> = Map::new("reach/");
pub const RUNS_AS: Map<u64, Reach> = Map::new("runs_as/");
pub(crate) const BEFORE: Map<(Vec<u8>, AccountNumber), Reach> = Map::new("reaches/");

fn nothing_opened() -> Reach {
    Reach::Confined { opened: Vec::new() }
}

/// What of a computer a command that reaches so is shown.
fn opened_by(reach: &Reach) -> Given {
    match reach {
        Reach::Unconfined => given::powers(&[Capability::Shell]),
        Reach::Confined { opened } | Reach::Full { opened, .. } => folders(opened),
    }
}

fn folders(opened: &[Opened]) -> Given {
    let folder = |Opened { path, writable }: &Opened| {
        let plain: PathBuf = Path::new(path).components().collect();
        Folder {
            path: plain.to_string_lossy().into_owned(),
            writable: *writable,
        }
    };
    Given {
        folders: opened.iter().map(folder).collect(),
        ..Given::default()
    }
}

pub fn reach_of(ctx: &QueryCtx, node: Vec<u8>, agent: AccountNumber) -> Result<Reach, Error> {
    let Some(owner) = halo_queue::claimed_owner(ctx, &node)? else {
        return Ok(nothing_opened());
    };
    if let Some(set) = REACHES.get(ctx, &(node.clone(), owner, agent))? {
        return Ok(set);
    }
    let before = BEFORE.get(ctx, &(node, agent))?;
    Ok(before.unwrap_or_else(nothing_opened))
}

pub fn placed_reach(
    ctx: &QueryCtx,
    call: u64,
    node: &[u8],
    agent: AccountNumber,
) -> Result<Reach, Error> {
    let program = &ctx.env().program;
    if let Some(reach) = RUNS_AS.row_of(ctx, program, &call)? {
        return Ok(reach);
    }
    let before = BEFORE.row_of(ctx, program, &(node.to_vec(), agent))?;
    Ok(before.unwrap_or_else(nothing_opened))
}

pub(crate) fn on(
    ctx: &QueryCtx,
    node: Vec<u8>,
    page: &PageRequest,
) -> Result<PageResponse<Reached>, Error> {
    let owner = halo_queue::owner_of(ctx, &node)?;
    let page = page.bounded(u64::from(MAX_PAGE));
    let set = REACHES.range_of(ctx, &(node, owner), &page)?;
    Ok(set.map(|((_, _, agent), reach)| Reached { agent, reach }))
}

pub(crate) fn forgotten(ctx: &ExecCtx, node: &Vec<u8>, limit: u64) -> Result<bool, Error> {
    if !halo_queue::off_the_list(ctx, node)? {
        return Ok(false);
    }
    let first = PageRequest::first(limit.clamp(1, u64::from(MAX_PAGE)));
    let set = REACHES.range_of(ctx, node, &first)?;
    for (key, _) in &set.items {
        REACHES.remove(ctx, key);
    }
    Ok(set.next.is_some())
}

/// The paths and ports one change gives an agent and takes back, beside all else it has.
pub(crate) struct Changed {
    pub open: Vec<Opened>,
    pub close: Vec<String>,
    pub connect: Vec<u16>,
    pub disconnect: Vec<u16>,
}

impl Changed {
    fn closes_alone(&self) -> bool {
        self.open.is_empty() && self.connect.is_empty()
    }

    fn on(self, agent: AccountNumber, reach: Reach) -> Result<Reach, Error> {
        match reach {
            Reach::Unconfined => {
                let takes_back = !self.close.is_empty() || !self.disconnect.is_empty();
                match takes_back {
                    true => Err(whole_alone(agent, "reaches all the halo's user reaches")),
                    false => Ok(reach),
                }
            }
            Reach::Confined { opened } => match self.disconnect.is_empty() {
                true => Ok(Reach::Confined {
                    opened: self.paths(agent, opened)?,
                }),
                false => Err(whole_alone(agent, "reaches the computer's network whole")),
            },
            Reach::Full {
                opened,
                mut connect,
            } => {
                connect.retain(|port| !self.disconnect.contains(port));
                for port in &self.connect {
                    if !connect.contains(port) {
                        connect.push(*port);
                    }
                }
                Ok(Reach::Full {
                    opened: self.paths(agent, opened)?,
                    connect,
                })
            }
        }
    }

    fn paths(self, agent: AccountNumber, mut opened: Vec<Opened>) -> Result<Vec<Opened>, Error> {
        let is_closed = |path: &Opened| self.close.iter().any(|closed| is_one(closed, &path.path));
        opened.retain(|path| !is_closed(path));
        for open in self.open {
            match opened
                .iter_mut()
                .find(|path| is_one(&path.path, &open.path))
            {
                Some(there) => there.writable = open.writable,
                None => opened.push(open),
            }
        }
        for closed in &self.close {
            let reaches_it = |path: &&Opened| Path::new(closed).starts_with(&path.path);
            if let Some(still_open) = opened.iter().find(reaches_it) {
                return Err(wrong_state(format!(
                    "account {agent} still reaches {closed} there, through {}: close that one, or open what the agent keeps of it alone",
                    still_open.path
                )));
            }
        }
        Ok(opened)
    }
}

fn is_one(path: &str, other: &str) -> bool {
    Path::new(path) == Path::new(other)
}

fn whole_alone(agent: AccountNumber, reaches: &str) -> Error {
    wrong_state(format!(
        "account {agent} {reaches} there, and nothing of that is taken back alone: Reach names what it keeps"
    ))
}

pub(crate) async fn change(
    ctx: &Ctx,
    node: Vec<u8>,
    agent: AccountNumber,
    changed: Changed,
) -> Result<(), Error> {
    let left_with_less = changed.closes_alone().then_some(agent);
    let first = halo_queue::given_first(ctx, &node, &folders(&changed.open))?;
    let owner = owned_by_the_sender(ctx, &node, left_with_less, first)?;
    let stood = reach_of(ctx, node.clone(), agent)?;
    let now = changed.on(agent, stood.clone())?;
    match now == stood {
        true => Ok(()),
        false => keep(ctx, node, owner, agent, Some(now)).await,
    }
}

/// What closing paths leaves an agent with, for whoever means to take it off the computer, which is not
/// this program's to do: only its sender knows which was meant.
fn left_running(ctx: &Ctx, node: &[u8], agent: AccountNumber) -> Result<String, Error> {
    let Some(slot) = halo_queue::slot_on(ctx, node)? else {
        return Ok(String::new());
    };
    let goes_on = format!(
        "This closes paths alone, and account {agent} goes on running commands in its own folder there."
    );
    Ok(match &slot.terms.callers {
        None => format!("{goes_on} Everyone in the network may run some there. "),
        Some(_) if halo_queue::takes(ctx, node, &slot.terms.labels, agent)? => format!(
            "{goes_on} Where it was to come off that computer, take it off there in place of this: {}. ",
            halo_queue::guide_back(ctx)?
        ),
        Some(_) => String::new(),
    })
}

/// The node's owner, who sent this and gave workspace `first` there already. What gives an agent more they send
/// in person: their app names it on a card before their key signs, and nobody read one for an op somebody else
/// had sent as them. Whoever agreed ahead to all that somebody asks read on that switch's own card that it is
/// anything they can do.
fn owned_by_the_sender(
    ctx: &Ctx,
    node: &[u8],
    left_with_less: Option<AccountNumber>,
    first: Option<First>,
) -> Result<AccountNumber, Error> {
    let owner = halo_queue::owner_of(ctx, node)?;
    let sender = ctx.sender_account()?;
    if sender != owner {
        let left = match left_with_less {
            Some(agent) => left_running(ctx, node, agent)?,
            None => String::new(),
        };
        return Err(unauthorized(format!(
            "node {} is account {owner}'s, and only its owner sets how far an agent reaches on it, not account {sender}. {left}{}",
            abi::hex(node),
            ctx.ask_account_to_sign(owner, &halo_queue::this_op_after(first.as_ref()))?
        )));
    }
    if left_with_less.is_none() {
        identity_role::in_person_or_agreed(ctx)?;
    }
    match first {
        Some(first) => Err(first.is_missing(ctx, node)),
        None => Ok(owner),
    }
}

pub(crate) async fn set(
    ctx: &Ctx,
    node: Vec<u8>,
    agent: AccountNumber,
    reach: Option<Reach>,
) -> Result<(), Error> {
    let is_left_nothing = reach
        .as_ref()
        .is_none_or(|reach| *reach == nothing_opened());
    let opens = reach.as_ref().map(opened_by).unwrap_or_default();
    let first = halo_queue::given_first(ctx, &node, &opens)?;
    let owner = owned_by_the_sender(ctx, &node, is_left_nothing.then_some(agent), first)?;
    keep(ctx, node, owner, agent, reach).await
}

async fn keep(
    ctx: &Ctx,
    node: Vec<u8>,
    owner: AccountNumber,
    agent: AccountNumber,
    reach: Option<Reach>,
) -> Result<(), Error> {
    BEFORE.remove(ctx, &(node.clone(), agent));
    let key = (node.clone(), owner, agent);
    let now = match reach {
        Some(reach) => {
            REACHES.put(ctx, &key, &reach);
            reach
        }
        None => {
            REACHES.remove(ctx, &key);
            nothing_opened()
        }
    };
    ended_beyond(ctx, &node, agent, &now).await
}

async fn ended_beyond(
    ctx: &Ctx,
    node: &[u8],
    agent: AccountNumber,
    now: &Reach,
) -> Result<(), Error> {
    let mut page = PageRequest::first(MAX_PAGE.into());
    loop {
        let open = halo_queue::pending_calls(ctx, node, &page)?;
        for call in open.items {
            let calling: Calling = abi::decode(&call.ask).map_err(error_from)?;
            let began_with = RUNS_AS.get(ctx, &call.id)?;
            let within = began_with.is_none_or(|reach| now.includes(&reach));
            if (calling.agent != agent) | within {
                continue;
            }
            let ending = held(ctx, [call.id])?;
            let why = format!(
                "the owner of node {} took back part of how far account {agent} reaches there, so call {} ended",
                abi::hex(node),
                call.id
            );
            halo_queue::cut(ctx, call.id, why).await?;
            stopping(ctx, ending)?;
        }
        let Some(next) = open.next else {
            return Ok(());
        };
        page = PageRequest::resume(Some(next), MAX_PAGE.into());
    }
}

pub(crate) fn migrate(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let most = limit.clamp(1, u64::from(MAX_PAGE));
    let kept = BEFORE.batch(ctx, after.as_deref(), most)?;
    for (key, reach) in kept.rows {
        BEFORE.remove(ctx, &key);
        let (node, agent) = key;
        if let Some(owner) = halo_queue::claimed_owner(ctx, &node)? {
            REACHES.put(ctx, &(node, owner, agent), &reach);
        }
    }
    Ok(kept.next)
}
