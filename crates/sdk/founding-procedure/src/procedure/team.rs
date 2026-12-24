//! The founder's rooms, the first of them the one each newcomer is seated in, and their team: found
//! standing from a founding that stopped, or made by starting-team's one bulk, then its chief's
//! first message in that room.

use abi::bulk::Step;
use abi::founding::{Action, Blob};
use conversations_contract::Resource;
use identity_contract::PageRequest;
use ownership_contract::{self as ownership, Policy, Writers};
use program::{Ask, Interface};
use starting_team::{ONBOARDING, Reader, Setting};

use super::call::{self, Batch};
use super::network;
use crate::port::{Port, Refused};
use crate::words::Tongue;

const FILES: &str = files_contract::PROGRAM;
const CHAT: &str = chat_contract::PROGRAM;
const ROOM: &str = "room";
const CONVERSATIONS: &str = "ducktape-industries/conversations";
const HARNESS: &str = harness_contract::PROGRAM;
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

pub fn lead(tongue: Tongue) -> String {
    match names().first() {
        Some(lead) => (*lead).to_owned(),
        None => tongue.say("Your team", "팀"),
    }
}

fn unmade(port: &impl Port, why: String) -> Refused {
    port.tongue().fault("팀을 만들지 못했습니다", why)
}

pub async fn open_rooms(port: &impl Port) -> Result<(), Refused> {
    let mut batch = Batch::default();
    for room in starting_team::unopened(&Network(port)).await? {
        batch.add(CHAT, &starting_team::open(room));
    }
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

pub async fn set_up(port: &impl Port, setting: &Setting<'_>) -> Result<Team, Refused> {
    let plan = starting_team::plan(&Network(port), setting).await?;
    if let Some(team) = standing(port, setting.founder).await? {
        let mut batch = Batch::default();
        batch.extend(rewriting(port, &plan.files, team.policy).await?);
        seat_newcomers(port, &mut batch).await?;
        batch.send(port).await?;
        return Ok(team);
    }
    let chunks = put(port, &plan.files).await?;
    let steps = plan.steps(chunks).map_err(|why| unmade(port, why))?;
    let planned = steps.len();
    let mut batch = Batch::default();
    batch.extend(steps);
    seat_newcomers(port, &mut batch).await?;
    let outputs = batch.send(port).await?;
    let vote = plan
        .introduction_vote(&outputs[..planned])
        .map_err(|why| unmade(port, why))?;
    let introduced = vote.map(|(step, motion)| {
        let about = port.tongue().say(
            "introduce this network to the one its pack names",
            "팩이 정한 네트워크에 이 네트워크 소개하기",
        );
        network::cast(step, about, motion)
    });
    network::passed(port, &outputs, introduced).await?;
    let made = standing(port, setting.founder).await?;
    made.ok_or_else(|| {
        port.tongue().say(
            "The team was made, but the network does not show it.",
            "팀을 만들었지만 네트워크에 보이지 않습니다.",
        )
    })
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
    steps.map_err(|why| unmade(port, why))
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

pub async fn greet(
    port: &impl Port,
    founder: u64,
    chief: &Member,
    action: &Action,
) -> Result<(), Refused> {
    let agent = chief.account;
    let languages = port.tongue().languages();
    let current = greeting(port, agent).await?;
    let previous = match (&current, action) {
        (Greeting::New { .. }, _) => {
            let first = starting_team::first_greeting(agent, founder, &languages);
            notify(port, first).await?;
            None
        }
        (Greeting::Failed { thread, .. }, Action::Retry | Action::AddModel(_)) => {
            call::send(
                port,
                HARNESS,
                &harness_contract::Op::Retry { thread: *thread },
            )
            .await?;
            None
        }
        (Greeting::Silent { thread, turn, .. }, Action::Retry | Action::AddModel(_)) => {
            let message_id = format!("founded-{founder}-{thread}-{turn}");
            let again = starting_team::greeting(agent, message_id, &languages);
            notify(port, again).await?;
            Some((*thread, *turn))
        }
        _ => return finish(port, agent, current, None).await,
    };
    finish(port, agent, greeting(port, agent).await?, previous).await
}

async fn notify(port: &impl Port, greeting: conversations_contract::Op) -> Result<(), Refused> {
    match call::sent(port, CONVERSATIONS, &greeting).await? {
        Err(refusal) if refusal.reason != abi::reason::ALREADY_EXISTS => {
            Err(call::refused(port, CONVERSATIONS, refusal))
        }
        _ => Ok(()),
    }
}

enum Greeting {
    New { after: u64 },
    Working { after: u64 },
    Posted,
    Failed { thread: u64, why: String },
    Silent { thread: u64, turn: u64, after: u64 },
}

async fn finish(
    port: &impl Port,
    agent: u64,
    mut status: Greeting,
    previous: Option<(u64, u64)>,
) -> Result<(), Refused> {
    loop {
        let after = match status {
            Greeting::New { after } | Greeting::Working { after } => after,
            Greeting::Posted => return Ok(()),
            Greeting::Failed { why, .. } => {
                return Err(port.tongue().fault("AI의 답을 받지 못했습니다", why));
            }
            Greeting::Silent {
                thread,
                turn,
                after,
            } if previous == Some((thread, turn)) => after,
            Greeting::Silent { .. } => {
                return Err(port.tongue().say(
                    format!("The team did not post a welcome in #{}.", room()),
                    format!("팀이 #{}에 인사를 올리지 않았습니다.", room()),
                ));
            }
        };
        call::written(port, HARNESS, after).await?;
        status = greeting(port, agent).await?;
    }
}

async fn greeting(port: &impl Port, agent: u64) -> Result<Greeting, Refused> {
    let place = harness_contract::Place::Channel {
        channel: room().to_owned(),
    }
    .key();
    let page = PageRequest {
        after: None,
        limit: None,
    };
    let errors = call::asked(
        port,
        HARNESS,
        harness_contract::ask::FinalErrors { agent, page },
    )
    .await?;
    let after = errors.height;
    let reached = harness_contract::ask::ThreadAt { agent, place };
    let Some(row) = call::asked(port, HARNESS, reached).await? else {
        return Ok(Greeting::New { after });
    };
    let thread = row.id;
    let turn = call::asked(port, HARNESS, harness_contract::ask::LastTurn { thread }).await?;
    let wakes = call::asked(port, HARNESS, harness_contract::ask::Wakes { thread }).await?;
    if welcomed(port, agent).await? {
        return Ok(Greeting::Posted);
    }
    if row.closed {
        return Err(port.tongue().say(
            format!("The team's conversation in #{} closed.", room()),
            format!("#{}에서 팀의 대화가 닫혔습니다.", room()),
        ));
    }
    if row.last_height > after {
        return Ok(Greeting::Working { after });
    }
    if turn.is_some_and(|height| height > after) {
        return Ok(Greeting::Working { after });
    }
    if !wakes.is_empty() {
        return Ok(Greeting::Working { after });
    }
    let failure = errors
        .items
        .into_iter()
        .find(|error| error.thread == thread);
    if let Some(error) = failure {
        return Ok(Greeting::Failed {
            thread,
            why: error.text,
        });
    }
    match turn {
        Some(turn) => Ok(Greeting::Silent {
            thread,
            turn,
            after,
        }),
        _ => Ok(Greeting::Working { after }),
    }
}

async fn welcomed(port: &impl Port, account: u64) -> Result<bool, Refused> {
    let resource = Resource::new(CHAT, ROOM, room());
    let asked = conversations_contract::ask::HasPosted { account, resource };
    call::asked(port, CONVERSATIONS, asked).await
}
