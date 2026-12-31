//! The founder's rooms, the first of them the one each newcomer is seated in, and their team: found
//! standing from a founding that stopped, or made by starting-team's one bulk, in which chief says its
//! first words.

use abi::bulk::Step;
use abi::founding::Blob;
use identity_contract::PageRequest;
use ownership_contract::{self as ownership, Policy, Writers};
use program::{Ask, Interface};
use starting_team::{Model, ONBOARDING, Reader};

use super::call::{self, Batch};
use super::network;
use crate::port::{Port, Refused};

const FILES: &str = files_contract::PROGRAM;
const CHAT: &str = chat_contract::PROGRAM;
const PAGE: u64 = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub name: &'static str,
    pub account: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Team {
    pub policy: u64,
    pub members: Vec<Member>,
}

struct Network<'a, P>(&'a P);

impl<P: Port> Reader for Network<'_, P> {
    type Refused = Refused;

    async fn asked<A: Ask + 'static>(&self, ask: A) -> Result<A::Reply, Refused> {
        call::asked(self.0, <A::Program as Interface>::NAME, ask).await
    }
}

pub fn names() -> Vec<&'static str> {
    let members = ONBOARDING.members.iter();
    members.map(|member| member.name).collect()
}

pub fn room() -> &'static str {
    ONBOARDING.room
}

pub fn rooms() -> Vec<String> {
    let rooms = starting_team::rooms();
    rooms.map(|room| format!("#{room}")).collect()
}

fn unmade(why: String) -> Refused {
    say!(team_not_made, why)
}

pub async fn open_rooms(port: &impl Port) -> Result<(), Refused> {
    let mut batch = Batch::default();
    batch.extend(starting_team::opening(&Network(port)).await?);
    seat_newcomers(port, &mut batch).await?;
    batch.send(port).await.map(drop)
}

async fn seat_newcomers(port: &impl Port, batch: &mut Batch) -> Result<(), Refused> {
    let named = call::asked(port, CHAT, chat_contract::ask::NewcomersRoom).await?;
    if named.is_none() {
        let channel_id = Some(room().to_owned());
        batch.add(CHAT, &chat_contract::Op::SetNewcomersRoom { channel_id });
    }
    Ok(())
}

pub async fn set_up(
    port: &impl Port,
    founder: u64,
    model: &Model,
    words: &str,
) -> Result<Team, Refused> {
    let plan = starting_team::ground(&Network(port)).await?.plan(model);
    let mut batch = Batch::default();
    if let Some(team) = standing(port, founder).await? {
        batch.extend(rewriting(port, &plan.files, team.policy).await?);
        batch.send(port).await?;
        return Ok(team);
    }
    let chunks = put(port, &plan.files).await?;
    let pictures = starting_team::pictures().into_iter().map(Blob::Bytes);
    let pictures = call::put(port, starting_team::PICTURE, pictures.collect()).await?;
    batch.extend(plan.steps(chunks, pictures, words).map_err(unmade)?);
    batch.send(port).await?;
    let made = standing(port, founder).await?;
    made.ok_or_else(|| say!(team_made_but_not_shown).to_owned())
}

async fn standing(port: &impl Port, founder: u64) -> Result<Option<Team>, Refused> {
    let names = names();
    let Some(lead) = names.first() else {
        return Ok(None);
    };
    for (policy, chief) in listed(&policies_of(port, founder).await?) {
        let managed = network::managed(port, chief).await?;
        if network::named(&managed, lead) != Some(chief) {
            continue;
        }
        let member = |name| {
            let account = network::named(&managed, name)?;
            Some(Member { name, account })
        };
        let members = names.iter().copied().filter_map(member).collect();
        return Ok(Some(Team { policy, members }));
    }
    Ok(None)
}

fn listed(policies: &[Policy]) -> Vec<(u64, u64)> {
    let alone = |policy: &Policy| match &policy.write {
        Writers::Listed(listed) => match listed.as_slice() {
            [ownership::Party::Account(account)] => Some((policy.id, *account)),
            _ => None,
        },
        _ => None,
    };
    policies
        .iter()
        .filter(|policy| !policy.retired & policy.switched_to.is_none())
        .filter(|policy| policy.name == starting_team::POLICY)
        .filter_map(alone)
        .collect()
}

async fn put(port: &impl Port, files: &[(String, Vec<u8>)]) -> Result<Vec<abi::BlobId>, Refused> {
    let chunks = starting_team::chunks(files).into_iter();
    call::put(
        port,
        files_contract::CHUNK,
        chunks.map(Blob::Bytes).collect(),
    )
    .await
}

pub async fn rewriting(
    port: &impl Port,
    wanted: &[(String, Vec<u8>)],
    policy: u64,
) -> Result<Vec<Step>, Refused> {
    let (mut first, mut base, mut writes) = (None, None, Vec::new());
    let mut unguarded = Vec::new();
    for (path, bytes) in wanted {
        let stat = files_contract::ask::Stat {
            path: path.clone(),
            at: None,
        };
        let (snapshot, entry) = call::asked(port, FILES, stat).await?;
        first = first.or(snapshot);
        if entry.is_none() {
            unguarded.push(path.clone());
            writes.push((path.clone(), bytes.clone()));
            continue;
        }
        let read = files_contract::ask::Read {
            path: path.clone(),
            at: None,
            offset: 0,
            len: bytes.len() as u64 + 1,
        };
        if call::asked(port, FILES, read).await?.bytes != *bytes {
            base = first;
            writes.push((path.clone(), bytes.clone()));
        }
    }
    if writes.is_empty() {
        return Ok(Vec::new());
    }
    let chunks = put(port, &writes).await?;
    let steps = starting_team::rewriting(&writes, chunks, base, &unguarded, policy);
    steps.map_err(unmade)
}

async fn policies_of(port: &impl Port, owner: u64) -> Result<Vec<Policy>, Refused> {
    let mut policies = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest {
            after,
            limit: Some(PAGE),
        };
        let asked = ownership::ask::Policies {
            owner: ownership::Party::Account(owner),
            page,
        };
        let held = call::asked(port, ownership::PROGRAM, asked).await?;
        policies.extend(held.items);
        match held.next {
            Some(next) => after = Some(next),
            None => return Ok(policies),
        }
    }
}
