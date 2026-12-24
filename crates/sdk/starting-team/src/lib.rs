//! The team a new network starts with: the files its members work from and the one bulk that makes
//! them, all or none. The founding sends it, and so does Agents on a network that has no agent.

mod steps;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::future::Future;

use abi::BlobId;
use abi::bulk::Step;
use conversations_contract::message::Status;
use conversations_contract::{Address, Notice, Resource};
use crosspond_contract as crosspond;
use harness_contract::Thinking;
use harness_contract::config::{Config, Pin, ServerTool};
use identity_contract as identity;
use ownership_contract::{self as ownership, Party, Writers};
use program::Ask;
use valset_contract as valset;

use steps::Steps;

include!(concat!(env!("OUT_DIR"), "/pack.rs"));

pub const POLICY: &str = "Team";
pub const CATALOG_SERVICE: &str = "app-catalog";
const CATALOG: &str = "/shared/tools/app_catalog.toml";
const CATALOG_TOOL: &[u8] = include_bytes!("app_catalog.toml");
const WHERE: &str = "/shared/network/where.md";
const STEP: &str = "[[step]]\n";
const APPROVALS: &str = "ducktape-industries/approvals";
const ROOM: &str = "room";

pub struct Onboarding {
    pub room: &'static str,
    pub rooms: &'static [&'static str],
    pub max_tokens: u32,
    pub members: &'static [Seeded],
    pub tools: &'static [(&'static str, &'static str)],
}

pub struct Seeded {
    pub name: &'static str,
    pub about: &'static str,
    pub prompt: &'static str,
    pub listen: &'static [&'static str],
    pub single_conversation: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    pub provider: String,
    pub id: String,
    pub thinking: Option<Thinking>,
}

pub struct Node {
    pub key: Vec<u8>,
    pub reads: Option<Vec<String>>,
    pub workspace: bool,
}

pub struct Setting<'a> {
    pub network: &'a str,
    pub founder: u64,
    pub key: &'a [u8],
    pub model: &'a Model,
    pub nodes: &'a [Node],
    pub introduction: Option<Introduced<'a>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Introduced<'a> {
    pub network: [u8; 32],
    pub origin: &'a str,
}

pub trait Reader {
    fn asked<A: Ask + 'static>(&self, ask: A) -> impl Future<Output = Result<A::Reply, String>>;
}

pub struct Plan<'a> {
    founder: u64,
    pub files: Vec<(String, Vec<u8>)>,
    rooms: Vec<Step>,
    introduction: Option<Introduced<'a>>,
}

pub async fn plan<'a>(reader: &impl Reader, setting: &Setting<'a>) -> Result<Plan<'a>, String> {
    let mut files = files_of(setting);
    if catalog_answers(reader).await? {
        files.push((CATALOG.to_owned(), CATALOG_TOOL.to_vec()));
    }
    Ok(Plan {
        founder: setting.founder,
        files,
        rooms: opening(reader).await?,
        introduction: introduction(reader, setting).await?,
    })
}

async fn runs(reader: &impl Reader, program: &str) -> Result<bool, String> {
    let asked = programs_contract::ask::Program(program.to_owned());
    let (_, entry) = reader.asked(asked).await?;
    Ok(entry.is_some())
}

async fn catalog_answers(reader: &impl Reader) -> Result<bool, String> {
    if !runs(reader, egress_contract::PROGRAM).await? {
        return Ok(false);
    }
    let named = egress_contract::ask::Service {
        name: CATALOG_SERVICE.to_owned(),
    };
    Ok(reader.asked(named).await?.is_some())
}

pub fn rooms() -> impl Iterator<Item = &'static str> {
    std::iter::once(ONBOARDING.room).chain(ONBOARDING.rooms.iter().copied())
}

pub async fn opening(reader: &impl Reader) -> Result<Vec<Step>, String> {
    let workspace = runs(reader, hierarchy_contract::PROGRAM).await?;
    let mut unopened = Vec::new();
    for room in rooms() {
        let channel_id = room.to_owned();
        let asked = chat_contract::ask::Channel { channel_id };
        if reader.asked(asked).await?.is_none() {
            unopened.push(room);
        }
    }
    opened(unopened, workspace)
}

fn opened(
    rooms: impl IntoIterator<Item = &'static str>,
    workspace: bool,
) -> Result<Vec<Step>, String> {
    let mut steps = Steps::default();
    for room in rooms {
        steps.add(chat_contract::PROGRAM, &[], |_| open(room))?;
        let filed = ducklink::path(chat_contract::PROGRAM, &[room]);
        if let Some(address) = filed.filter(|_| workspace) {
            steps.add(hierarchy_contract::PROGRAM, &[], |_| at_the_top(&address))?;
        }
    }
    Ok(steps.0)
}

pub fn open(room: &str) -> chat_contract::Op {
    chat_contract::Op::CreateChannel {
        channel_id: room.to_owned(),
        name: room.to_owned(),
        post_policy: chat_contract::PostPolicy::Open,
    }
}

fn at_the_top(address: &str) -> hierarchy_contract::Op {
    hierarchy_contract::Op::FileByPath {
        address: address.to_owned(),
        folders: Vec::new(),
    }
}

async fn introduction<'a>(
    reader: &impl Reader,
    setting: &Setting<'a>,
) -> Result<Option<Introduced<'a>>, String> {
    let Some(introduced) = setting.introduction else {
        return Ok(None);
    };
    for program in [crosspond::PROGRAM, APPROVALS] {
        if !runs(reader, program).await? {
            return Ok(None);
        }
    }
    let voices = valset::ask::Voices {
        key: setting.key.to_vec(),
    };
    if reader.asked(voices).await?.is_empty() {
        return Ok(None);
    }
    let standing = reader.asked(crosspond::ask::Introduction).await?;
    if standing.is_some() {
        return Ok(None);
    }
    let to = crosspond::ask::To {
        network: introduced.network,
        after: None,
        limit: Some(1),
    };
    let (links, _) = reader.asked(to).await?;
    Ok(links.is_empty().then_some(introduced))
}

fn files_of(setting: &Setting<'_>) -> Vec<(String, Vec<u8>)> {
    let members = ONBOARDING.members.iter().map(|member| {
        let written = configuration(member, setting.model).into_bytes();
        (configuration_path(member.name), written)
    });
    let tools = ONBOARDING.tools.iter().map(|(tool, text)| {
        let path = format!("/shared/agents/workspace-tools/{tool}.toml");
        (path, text.as_bytes().to_vec())
    });
    let at = (WHERE.to_owned(), where_things_run(setting).into_bytes());
    members.chain(tools).chain([at]).collect()
}

fn step_on(node: &[u8]) -> String {
    format!("{STEP}workspace = {{ node = \"{}\" }}\n", abi::hex(node))
}

pub fn working_tools(home: &str, node: &[u8]) -> impl Iterator<Item = (String, Vec<u8>)> {
    let step = step_on(node);
    ONBOARDING.tools.iter().map(move |(tool, text)| {
        let path = format!("{home}/tools/{tool}.toml");
        (path, text.replace(STEP, &step).into_bytes())
    })
}

fn configuration_path(name: &str) -> String {
    format!("/shared/agents/{name}/agent.md")
}

fn configuration(member: &Seeded, model: &Model) -> String {
    let listen = member.listen.iter().map(|room| (*room).to_owned());
    let config = Config {
        model: model.id.clone(),
        max_tokens: ONBOARDING.max_tokens,
        wait: None,
        thinking: model.thinking,
        server_tools: ServerTool::ALL.to_vec(),
        listen: listen.collect(),
        compact_at: None,
        system: member.prompt.trim().to_owned(),
        single_conversation: member.single_conversation,
    };
    let pin = Pin {
        provider: Some(model.provider.clone()),
        ..Pin::default()
    };
    config.write(&pin)
}

fn where_things_run(setting: &Setting<'_>) -> String {
    let nodes: String = setting
        .nodes
        .iter()
        .map(|node| {
            let reads = match node.reads.as_deref() {
                None => String::new(),
                Some([]) => " Folders it reads: none.".to_owned(),
                Some(reads) => format!(" Folders it reads: {}.", reads.join(", ")),
            };
            let runs = match node.workspace {
                true => {
                    "model and the agents' workspace, which takes the calls of the founding team alone"
                }
                false => "model",
            };
            format!("- Node {}: {runs}.{reads}\n", abi::hex(&node.key))
        })
        .collect();
    format!(
        "# Where things run on {}\n\n{nodes}\nWritten as the team was set up. halo's `placements` says what a node runs now.\n",
        setting.network,
    )
}

fn pieces(bytes: &[u8]) -> std::slice::Chunks<'_, u8> {
    bytes.chunks(files_contract::CHUNK_SIZE as usize)
}

pub fn chunks(files: &[(String, Vec<u8>)]) -> Vec<Vec<u8>> {
    let every = files.iter().flat_map(|(_, bytes)| pieces(bytes));
    every.map(<[u8]>::to_vec).collect()
}

fn commit(
    files: &[(String, Vec<u8>)],
    chunks: Vec<BlobId>,
    base: Option<BlobId>,
) -> Result<files_contract::Op, String> {
    let mut chunks = chunks.into_iter();
    let mut changes = Vec::new();
    for (path, bytes) in files {
        let wanted = pieces(bytes).count();
        let held: Vec<BlobId> = chunks.by_ref().take(wanted).collect();
        if held.len() != wanted {
            return Err("fewer blobs were put than were given".to_owned());
        }
        changes.push(files_contract::Change::Put {
            path: path.clone(),
            exec: false,
            meta: BTreeMap::new(),
            content: files_contract::Content::Chunks {
                size: bytes.len() as u64,
                chunks: held,
            },
        });
    }
    Ok(files_contract::Op::Commit {
        base,
        message: "Set up the team".to_owned(),
        changes,
    })
}

pub fn rewriting(
    files: &[(String, Vec<u8>)],
    chunks: Vec<BlobId>,
    base: Option<BlobId>,
    unguarded: &[String],
    policy: u64,
) -> Result<Vec<Step>, String> {
    let mut steps = Steps::default();
    let commit = commit(files, chunks, base)?;
    steps.add(files_contract::PROGRAM, &[], |_| commit.clone())?;
    for path in unguarded {
        guard(&mut steps, path)?;
        steps.add(ownership::PROGRAM, &[], |_| relinked(path, policy))?;
    }
    Ok(steps.0)
}

fn guard(steps: &mut Steps, path: &str) -> Result<u32, String> {
    steps.add(files_contract::PROGRAM, &[], |_| {
        files_contract::Op::Guard {
            path: path.to_owned(),
        }
    })
}

fn relinked(path: &str, policy: u64) -> ownership::Op {
    ownership::Op::Relink {
        program: files_contract::PROGRAM.to_owned(),
        key: files_contract::guard_key(path),
        policy,
    }
}

impl Plan<'_> {
    pub fn steps(&self, chunks: Vec<BlobId>) -> Result<Vec<Step>, String> {
        let mut steps = Steps::default();
        let mut accounts = Vec::new();
        for member in ONBOARDING.members {
            let create = |_: &[u64]| identity::Op::CreateAgent {
                name: member.name.to_owned(),
            };
            accounts.push(steps.add(identity::PROGRAM, &[], create)?);
        }
        let Some(&chief) = accounts.first() else {
            return Err("The pack's onboarding names no team.".to_owned());
        };
        let commit = commit(&self.files, chunks, None)?;
        steps.add(files_contract::PROGRAM, &[], |_| commit.clone())?;
        let policy = steps.add(ownership::PROGRAM, &[chief], |of| ownership::Op::Create {
            name: POLICY.to_owned(),
            write: Writers::Listed(vec![Party::Account(of[0])]),
        })?;
        for (path, _) in &self.files {
            guard(&mut steps, path)?;
            steps.add(ownership::PROGRAM, &[policy], |of| relinked(path, of[0]))?;
        }
        for (member, account) in ONBOARDING.members.iter().zip(&accounts) {
            steps.add(identity::PROGRAM, &[*account], |of| {
                identity::Op::SetScript {
                    account: of[0],
                    script: Some(identity::Script {
                        calls: harness_contract::PROGRAM.to_owned(),
                        config: configuration_path(member.name),
                    }),
                }
            })?;
        }
        for account in accounts.iter().rev() {
            steps.add(identity::PROGRAM, &[*account, chief], |of| {
                identity::Op::SetManager {
                    account: of[0],
                    manager: of[1],
                }
            })?;
        }
        steps.0.extend(self.rooms.iter().cloned());
        if let Some(introduced) = self.introduction {
            steps.add(valset::PROGRAM, &[chief], |of| {
                valset::Op::Vote(self.introducing(introduced, of[0]))
            })?;
        }
        Ok(steps.0)
    }

    fn introducing(&self, introduced: Introduced<'_>, chief: u64) -> valset::Motion {
        let invitation = crosspond::Invitation {
            network: introduced.network,
            origin: introduced.origin.to_owned(),
            asker: chief,
            signer: self.founder,
        };
        valset::Motion::Role {
            role: abi::role::CROSSPOND.to_owned(),
            op: abi::encode(&crosspond::Op::Introduce { invitation }),
        }
    }

    pub fn introduction_vote(
        &self,
        outputs: &[Vec<u8>],
    ) -> Result<Option<(usize, valset::Motion)>, String> {
        let team = made(outputs)?;
        let (Some(introduced), Some((_, chief))) = (self.introduction, team.first()) else {
            return Ok(None);
        };
        let its_step = outputs.len() - 1;
        Ok(Some((its_step, self.introducing(introduced, *chief))))
    }
}

pub fn made(outputs: &[Vec<u8>]) -> Result<Vec<(&'static str, u64)>, String> {
    let members = ONBOARDING.members.iter().enumerate();
    members
        .map(|(nth, member)| {
            let output = outputs.get(nth);
            let output =
                output.ok_or_else(|| format!("No account came back for {}.", member.name))?;
            let account = abi::decode(output).map_err(|refusal| refusal.sentence)?;
            Ok((member.name, account))
        })
        .collect()
}

pub fn greeting(
    chief: u64,
    message_id: String,
    languages: &[String],
) -> conversations_contract::Op {
    let (subject, detail) = match abi::locale::pick(languages, "en", &["ko"]) {
        "ko" => (
            "이 네트워크의 팀이 방금 만들어졌습니다",
            "아직 아무도 일을 맡기지 않았습니다. 네트워크를 만든 사람은 한국어를 읽습니다.",
        ),
        _ => (
            "This network's team was just set up",
            "Nobody has asked it for anything yet.",
        ),
    };
    conversations_contract::Op::Notify {
        at: Address {
            resource: Resource::new(chat_contract::PROGRAM, ROOM, ONBOARDING.room),
            anchor: Vec::new(),
        },
        message_id,
        notice: Notice {
            kind: "network".to_owned(),
            group: "founded".to_owned(),
            subject: subject.to_owned(),
            link: None,
            status: Status::Note,
            detail: detail.to_owned(),
            concerns: vec![chief],
        },
        by: None,
        text: Some(format!("<@{chief}>")),
    }
}

pub fn first_greeting(
    chief: u64,
    founder: u64,
    languages: &[String],
) -> conversations_contract::Op {
    greeting(chief, format!("founded-{founder}"), languages)
}
