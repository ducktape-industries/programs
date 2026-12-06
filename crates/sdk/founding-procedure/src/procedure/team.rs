//! The team a new network starts with: its agents, each one's configuration and tools, the policy
//! its chief writes them under, the rooms it opens and the room the chief greets the founder in.

use std::collections::BTreeMap;

use abi::founding::Blob;
use access_contract::{Ownership, Party};
use conversations::message::Status;
use conversations::{Address, Notice, Resource};
use harness::config::{Config, Pin};
use identity_contract::{self as identity, PageRequest};
use ownership_contract::{self as ownership, Policy, Writers};

use super::call;
use super::models::Offered;
use super::network::{self, IDENTITY};
use super::pack::{ONBOARDING, Seeded};
use crate::port::{Port, Refused};

const OWNERSHIP: &str = ownership::PROGRAM;
const ACCESS: &str = access_contract::PROGRAM;
const FILES: &str = files::PROGRAM;
const CHAT: &str = "chat";
const ROOM: &str = "room";
const CONVERSATIONS: &str = "ducktape-industries/conversations";
const HARNESS: &str = "harness";
const TEAM_POLICY: &str = "Team";
const WHERE: &str = "/shared/network/where.md";
const PAGE: u64 = 100;

/// One agent of the team: its name, its account and the account that manages it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    pub account: u64,
    pub manager: u64,
}

/// Where the network runs, as the team's where.md says it.
pub struct Where<'a> {
    pub network: &'a str,
    pub node: &'a [u8],
    pub reached: &'a str,
    pub read: &'a [String],
}

pub fn names() -> Vec<&'static str> {
    ONBOARDING
        .members
        .iter()
        .map(|member| member.name)
        .collect()
}

pub fn room() -> &'static str {
    ONBOARDING.room
}

pub fn rooms() -> String {
    let rooms: Vec<String> = ONBOARDING
        .rooms
        .iter()
        .map(|room| format!("#{room}"))
        .collect();
    rooms.join(", ")
}

pub fn hello() -> String {
    match names().first() {
        Some(first) => format!("{first} says hello"),
        None => "Hello".to_owned(),
    }
}

pub async fn accounts(port: &impl Port, founder: u64) -> Result<Vec<Member>, Refused> {
    let names = names();
    let Some((root, rest)) = names.split_first() else {
        return Ok(Vec::new());
    };
    let held = network::managed(port, founder).await?;
    let (root_account, root_manager) = match network::named(&held, root) {
        Some(account) => (account, founder),
        None => match self_rooted(port, founder, root).await? {
            Some(account) => (account, account),
            None => (network::created(port, root).await?, founder),
        },
    };
    let rooted = network::managed(port, root_account).await?;
    let mut team = vec![Member {
        name: (*root).to_owned(),
        account: root_account,
        manager: root_manager,
    }];
    for name in rest {
        let (account, manager) = match (network::named(&held, name), network::named(&rooted, name))
        {
            (Some(account), _) => (account, founder),
            (None, Some(account)) => (account, root_account),
            (None, None) => (network::created(port, name).await?, founder),
        };
        team.push(Member {
            name: (*name).to_owned(),
            account,
            manager,
        });
    }
    Ok(team)
}

async fn self_rooted(port: &impl Port, founder: u64, root: &str) -> Result<Option<u64>, Refused> {
    let policies = policies_of(port, founder).await?;
    for account in listed_roots(&policies) {
        let rooted = network::managed(port, account).await?;
        if network::named(&rooted, root) == Some(account) {
            return Ok(Some(account));
        }
    }
    Ok(None)
}

pub fn files(members: &[Member], model: &Offered, at: &Where<'_>) -> Vec<(String, Vec<u8>)> {
    let mut wanted = Vec::new();
    for Member { name, .. } in members {
        let seeded = (ONBOARDING.members.iter()).find(|seeded| seeded.name == name);
        let Some(seeded) = seeded else {
            continue;
        };
        let configuration = configuration(seeded, model);
        wanted.push((configuration_path(name), configuration.into_bytes()));
    }
    for (tool, text) in ONBOARDING.tools {
        wanted.push((template_path(tool), text.as_bytes().to_vec()));
    }
    wanted.push((WHERE.to_owned(), where_things_run(at).into_bytes()));
    wanted
}

fn where_things_run(at: &Where<'_>) -> String {
    let read = match at.read {
        [] => "none".to_owned(),
        read => read.join(", "),
    };
    format!(
        "# Where things run on {}\n\n- Node {}, reached at {}: the founder halo and model. Folders it reads: {read}.\n\nNo node runs compute or the agents' workspace yet.\n",
        at.network,
        abi::hex(at.node),
        at.reached,
    )
}

fn configuration(seeded: &Seeded, model: &Offered) -> String {
    let config = Config {
        model: model.id.clone(),
        max_tokens: ONBOARDING.max_tokens,
        wait: None,
        thinking: None,
        server_tools: Vec::new(),
        listen: seeded
            .listen
            .iter()
            .map(|room| (*room).to_owned())
            .collect(),
        compact_at: None,
        system: seeded.prompt.trim().to_owned(),
        single_conversation: seeded.single_conversation,
    };
    let pin = Pin {
        provider: Some(model.provider.clone()),
        ..Pin::default()
    };
    config.write(&pin)
}

fn configuration_path(name: &str) -> String {
    format!("/shared/agents/{name}/agent.md")
}

fn template_path(tool: &str) -> String {
    format!("/shared/agents/workspace-tools/{tool}.toml")
}

fn live(policies: &[Policy]) -> impl Iterator<Item = &Policy> + '_ {
    let live = |policy: &&Policy| !policy.retired & policy.switched_to.is_none();
    policies.iter().filter(live)
}

fn listing(policies: &[Policy], root: u64) -> Option<u64> {
    let write = Writers::Listed(vec![ownership::Party::Account(root)]);
    live(policies)
        .find(|policy| policy.write == write)
        .map(|policy| policy.id)
}

fn listed_roots(policies: &[Policy]) -> Vec<u64> {
    let alone = |policy: &Policy| match &policy.write {
        Writers::Listed(listed) => match listed.as_slice() {
            [ownership::Party::Account(account)] => Some(*account),
            _ => None,
        },
        _ => None,
    };
    (live(policies))
        .filter(|policy| policy.name == TEAM_POLICY)
        .filter_map(alone)
        .collect()
}

pub async fn configure(
    port: &impl Port,
    founder: u64,
    members: &[Member],
    wanted: &[(String, Vec<u8>)],
) -> Result<(), Refused> {
    let Some(root) = members.first().map(|member| member.account) else {
        return Ok(());
    };
    write_files(port, wanted).await?;
    let policy = team_policy(port, founder, root).await?;
    let mut guarded: Vec<String> = (members.iter())
        .map(|member| configuration_path(&member.name))
        .collect();
    for (path, _) in wanted {
        if !guarded.contains(path) {
            guarded.push(path.clone());
        }
    }
    for path in guarded {
        let list = access_contract::Op::Set {
            program: FILES.to_owned(),
            key: path.clone(),
            list: Some(Ownership::Listed(vec![Party::Account(root)])),
        };
        call::send(port, ACCESS, &list).await?;
        let asked = files::ask::Guarded { path: path.clone() };
        if call::asked(port, FILES, asked).await?.as_deref() != Some(path.as_str()) {
            let guard = files::Op::Guard { path: path.clone() };
            call::send(port, FILES, &guard).await?;
        }
        let relink = ownership::Op::Relink {
            program: FILES.to_owned(),
            key: files::guard_key(&path),
            policy,
        };
        call::send(port, OWNERSHIP, &relink).await?;
    }
    for member in members.iter().filter(|member| member.manager == founder) {
        let script = identity::Op::SetScript {
            account: member.account,
            script: Some(identity::Script {
                calls: HARNESS.to_owned(),
                config: configuration_path(&member.name),
            }),
        };
        call::send(port, IDENTITY, &script).await?;
    }
    for handed in handed_over(members, founder) {
        call::send(port, IDENTITY, &handed).await?;
    }
    Ok(())
}

fn handed_over(members: &[Member], founder: u64) -> Vec<identity::Op> {
    let Some(root) = members.first() else {
        return Vec::new();
    };
    (members.iter().rev())
        .filter(|member| member.manager == founder)
        .map(|member| identity::Op::SetManager {
            account: member.account,
            manager: root.account,
        })
        .collect()
}

async fn write_files(port: &impl Port, wanted: &[(String, Vec<u8>)]) -> Result<(), Refused> {
    let (mut first, mut base, mut writes) = (None, None, Vec::new());
    for (path, bytes) in wanted {
        let stat = files::ask::Stat {
            path: path.clone(),
            at: None,
        };
        let (snapshot, entry) = call::asked(port, FILES, stat).await?;
        first = first.or(snapshot);
        if entry.is_none() {
            writes.push((path, bytes));
            continue;
        }
        let read = files::ask::Read {
            path: path.clone(),
            at: None,
            offset: 0,
            len: bytes.len() as u64 + 1,
        };
        if call::asked(port, FILES, read).await?.bytes != *bytes {
            base = first;
            writes.push((path, bytes));
        }
    }
    if writes.is_empty() {
        return Ok(());
    }
    let (mut blobs, mut spans) = (Vec::new(), Vec::new());
    for (_, bytes) in &writes {
        let start = blobs.len();
        let chunks = bytes.chunks(files::CHUNK_SIZE as usize);
        blobs.extend(chunks.map(|chunk| Blob::Bytes(chunk.to_vec())));
        spans.push(start..blobs.len());
    }
    let ids = call::put(port, files::CHUNK, blobs).await?;
    let mut changes = Vec::new();
    for ((path, bytes), span) in writes.iter().zip(spans) {
        let chunks = (ids.get(span)).ok_or("the node put fewer blobs than it was given")?;
        changes.push(files::Change::Put {
            path: (*path).clone(),
            exec: false,
            meta: BTreeMap::new(),
            content: files::Content::Chunks {
                size: bytes.len() as u64,
                chunks: chunks.to_vec(),
            },
        });
    }
    let commit = files::Op::Commit {
        base,
        message: "Set up the team".to_owned(),
        changes,
    };
    call::send(port, FILES, &commit).await.map(drop)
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
        let held = call::asked(port, OWNERSHIP, asked).await?;
        policies.extend(held.items);
        match held.next {
            Some(next) => after = Some(next),
            None => return Ok(policies),
        }
    }
}

async fn team_policy(port: &impl Port, founder: u64, root: u64) -> Result<u64, Refused> {
    if let Some(policy) = listing(&policies_of(port, founder).await?, root) {
        return Ok(policy);
    }
    let create = ownership::Op::Create {
        name: TEAM_POLICY.to_owned(),
        write: Writers::Listed(vec![ownership::Party::Account(root)]),
    };
    call::made(port, OWNERSHIP, &create).await
}

async fn open_room(port: &impl Port, room: &str) -> Result<(), Refused> {
    let open = chat::Op::CreateChannel {
        channel_id: room.to_owned(),
        name: room.to_owned(),
        post_policy: chat::PostPolicy::Open,
    };
    once(call::sent(port, CHAT, &open).await)
}

pub async fn open_rooms(port: &impl Port) -> Result<(), Refused> {
    for room in ONBOARDING.rooms {
        open_room(port, room).await?;
    }
    Ok(())
}

fn once(sent: Result<Vec<u8>, abi::Refusal>) -> Result<(), Refused> {
    match sent {
        Err(refusal) if refusal.reason != abi::reason::ALREADY_EXISTS => Err(refusal.sentence),
        _ => Ok(()),
    }
}

pub async fn greet(port: &impl Port, founder: u64, chief: &Member) -> Result<(), Refused> {
    open_room(port, ONBOARDING.room).await?;
    let notify = conversations::Op::Notify {
        at: Address {
            resource: Resource::new(CHAT, ROOM, ONBOARDING.room),
            anchor: Vec::new(),
        },
        message_id: format!("founded-{founder}"),
        notice: Notice {
            kind: "network".to_owned(),
            group: "founded".to_owned(),
            subject: "This network was just founded".to_owned(),
            link: None,
            status: Status::Note,
            detail: "Nobody has asked for anything yet.".to_owned(),
            concerns: vec![chief.account],
        },
        by: None,
        text: None,
    };
    once(call::sent(port, CONVERSATIONS, &notify).await)
}
