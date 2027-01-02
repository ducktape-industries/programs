//! The team a new network starts with: the files its members work from and the one bulk that makes
//! them, all or none. The founding sends it, and so does Agents on a network that has no agent.

#[macro_use(say)]
extern crate design as _;

mod steps;
#[cfg(test)]
mod tests;
mod watched;

use std::collections::BTreeMap;
use std::future::Future;

use abi::BlobId;
use abi::bulk::Step;
use conversations_contract::{Address, Resource};
use harness_contract::Thinking;
use harness_contract::config::{Config, Pin, ServerTool};
use hierarchy_contract::{Op, PageRequest, Parent, Placed, Spot, ask};
use identity_contract as identity;
use ownership_contract::{self as ownership, Party, Writers};
use program::{Ask, ProgramId};

use steps::Steps;
use watched::{Watch, Watched};

include!(concat!(env!("OUT_DIR"), "/pack.rs"));

pub const POLICY: &str = "Team";
pub const PICTURE: &str = "avatar";
const STEP: &str = "[[step]]\n";
const ROOM: &str = "room";

pub struct Onboarding {
    pub folder: &'static str,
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
    pub face: Face,
    pub listen: &'static [&'static str],
    pub single_conversation: bool,
    /// Whether it is woken for what goes wrong on the network.
    pub woken: bool,
}

/// The pictures a member is shown with from its first moment: one for everywhere, and one for each
/// look.
pub struct Face {
    pub avatar: &'static [u8],
    pub looks: &'static [(identity::Look, &'static [u8])],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    pub provider: String,
    pub id: String,
    pub thinking: Option<Thinking>,
}

/// Asks a network. It is asked one question at a time: a founding's port carries one, and its answer,
/// before the next.
pub trait Reader {
    type Refused;

    fn asked<A: Ask + 'static>(
        &self,
        ask: A,
    ) -> impl Future<Output = Result<A::Reply, Self::Refused>>;
}

/// All that is read of a network before its team is made. A page reads it as it opens and plans from it
/// at the press, which then waits for no answer: a press lets the app ask its person for a few seconds
/// only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ground {
    rooms: Unopened,
    /// None where the network reads no figures, or wakes nobody by them.
    watched: Option<Watched>,
}

pub async fn ground<R: Reader>(reader: &R) -> Result<Ground, R::Refused> {
    Ok(Ground {
        rooms: unopened(reader).await?,
        watched: watched::on(reader).await?,
    })
}

impl Ground {
    pub fn plan(&self, model: &Model) -> Plan {
        Plan {
            files: files_of(model),
            ground: self.clone(),
        }
    }
}

pub struct Plan {
    pub files: Vec<(String, Vec<u8>)>,
    ground: Ground,
}

/// The name a program runs under now, which a rename may have given it, and none where it doesn't run.
async fn runs_as<R: Reader>(reader: &R, program: &str) -> Result<Option<ProgramId>, R::Refused> {
    let asked = programs_contract::ask::Program(program.to_owned());
    let (_, entry) = reader.asked(asked).await?;
    Ok(entry.map(|entry| entry.program))
}

async fn runs<R: Reader>(reader: &R, program: &str) -> Result<bool, R::Refused> {
    Ok(runs_as(reader, program).await?.is_some())
}

pub fn rooms() -> impl Iterator<Item = &'static str> {
    std::iter::once(ONBOARDING.room).chain(ONBOARDING.rooms.iter().copied())
}

pub async fn opening(reader: &impl Reader<Refused = String>) -> Result<Vec<Step>, String> {
    unopened(reader).await?.steps()
}

/// The team's rooms that don't stand yet, and where each goes as it opens.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Unopened {
    rooms: Vec<&'static str>,
    filed: Filed,
}

async fn unopened<R: Reader>(reader: &R) -> Result<Unopened, R::Refused> {
    let filed = match runs(reader, hierarchy_contract::PROGRAM).await? {
        false => Filed::Nowhere,
        true => match folder_stands(reader).await? {
            true => Filed::InTheFolder,
            false => Filed::InTheFolderMadeForThem,
        },
    };
    let mut unopened = Unopened {
        rooms: Vec::new(),
        filed,
    };
    for room in rooms() {
        let channel_id = room.to_owned();
        let asked = chat_contract::ask::Channel { channel_id };
        if reader.asked(asked).await?.is_none() {
            unopened.rooms.push(room);
        }
    }
    Ok(unopened)
}

/// Where a room goes in Folders as it opens: nowhere on a network without one, else in the
/// team's folder, which stands already or is made before the first room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Filed {
    Nowhere,
    InTheFolder,
    InTheFolderMadeForThem,
}

async fn folder_stands<R: Reader>(reader: &R) -> Result<bool, R::Refused> {
    let mut page = PageRequest::every();
    loop {
        let parent = Parent::Top;
        let level = reader.asked(ask::Level { parent, page }).await?;
        let mut placed = level.items.iter();
        if placed
            .any(|placed| matches!(placed, Placed::Folder(held) if held.name == ONBOARDING.folder))
        {
            return Ok(true);
        }
        match level.next {
            Some(next) => page = PageRequest::resume(Some(next), u64::MAX),
            None => return Ok(false),
        }
    }
}

impl Unopened {
    fn steps(&self) -> Result<Vec<Step>, String> {
        let mut steps = Steps::default();
        let makes_the_folder =
            !self.rooms.is_empty() & (self.filed == Filed::InTheFolderMadeForThem);
        if makes_the_folder {
            steps.add::<hierarchy_contract::Contract>(&[], |_| Op::CreateFolder {
                name: ONBOARDING.folder.to_owned(),
                description: say!(folder_of_the_first_rooms).to_owned(),
                parent: None,
                spot: Spot::Last,
            })?;
        }
        for room in &self.rooms {
            steps.add::<chat_contract::Contract>(&[], |_| open(room))?;
            let address = ducklink::path(chat_contract::PROGRAM, &[room]);
            if let Some(address) = address.filter(|_| self.filed != Filed::Nowhere) {
                let into = |_: &[u64]| in_the_folder(&address);
                steps.add::<hierarchy_contract::Contract>(&[], into)?;
            }
        }
        Ok(steps.0)
    }
}

pub fn open(room: &str) -> chat_contract::Op {
    chat_contract::Op::CreateChannel {
        channel_id: room.to_owned(),
        name: room.to_owned(),
        post_policy: chat_contract::PostPolicy::Open,
    }
}

fn in_the_folder(address: &str) -> Op {
    Op::FileByPath {
        address: address.to_owned(),
        folders: vec![ONBOARDING.folder.to_owned()],
    }
}

fn files_of(model: &Model) -> Vec<(String, Vec<u8>)> {
    let members = ONBOARDING.members.iter().map(|member| {
        let written = configuration(member, model).into_bytes();
        (configuration_path(member.name), written)
    });
    let tools = ONBOARDING.tools.iter().map(|(tool, text)| {
        let path = format!("/shared/agents/workspace-tools/{tool}.toml");
        (path, text.as_bytes().to_vec())
    });
    members.chain(tools).collect()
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

fn pieces(bytes: &[u8]) -> std::slice::Chunks<'_, u8> {
    bytes.chunks(files_contract::CHUNK_SIZE as usize)
}

pub fn chunks(files: &[(String, Vec<u8>)]) -> Vec<Vec<u8>> {
    let every = files.iter().flat_map(|(_, bytes)| pieces(bytes));
    every.map(<[u8]>::to_vec).collect()
}

/// The pictures of every member's face, to be put as blobs of kind [`PICTURE`].
pub fn pictures() -> Vec<Vec<u8>> {
    let faces = ONBOARDING.members.iter().map(|member| &member.face);
    let each = faces.flat_map(|face| {
        let looks = face.looks.iter().map(|(_, picture)| *picture);
        std::iter::once(face.avatar).chain(looks)
    });
    each.map(<[u8]>::to_vec).collect()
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
            return Err(fewer_blobs());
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

fn fewer_blobs() -> String {
    "fewer blobs were put than were given".to_owned()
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
    steps.add::<files_contract::Contract>(&[], |_| commit.clone())?;
    for path in unguarded {
        guard(&mut steps, path)?;
        steps.add::<ownership::Contract>(&[], |_| relinked(path, policy))?;
    }
    Ok(steps.0)
}

fn guard(steps: &mut Steps, path: &str) -> Result<u32, String> {
    steps.add::<files_contract::Contract>(&[], |_| files_contract::Op::Guard {
        path: path.to_owned(),
    })
}

fn relinked(path: &str, policy: u64) -> ownership::Op {
    ownership::Op::Relink {
        program: files_contract::PROGRAM.to_owned(),
        key: files_contract::guard_key(path),
        policy,
    }
}

impl Plan {
    /// The bulk's steps, over what was put of [`chunks`] and of [`pictures`]. chief says `words` while
    /// whoever makes it still manages it, and manages itself from there on. It is given the others before
    /// that: then whoever gives them speaks for chief too, so identity takes them as wanted, they act for
    /// chief, and harness tells chief their numbers.
    pub fn steps(
        &self,
        chunks: Vec<BlobId>,
        pictures: Vec<BlobId>,
        words: &str,
    ) -> Result<Vec<Step>, String> {
        let mut steps = Steps::default();
        let mut accounts = Vec::new();
        for member in ONBOARDING.members {
            let create = |_: &[u64]| identity::Op::CreateAgent {
                name: member.name.to_owned(),
            };
            accounts.push(steps.add::<identity::Contract>(&[], create)?);
        }
        let Some(&chief) = accounts.first() else {
            return Err(say!(pack_names_no_team).to_owned());
        };
        let commit = commit(&self.files, chunks, None)?;
        steps.add::<files_contract::Contract>(&[], |_| commit.clone())?;
        let policy = steps.add::<ownership::Contract>(&[chief], |of| ownership::Op::Create {
            name: POLICY.to_owned(),
            write: Writers::Listed(vec![Party::Account(of[0])]),
        })?;
        for (path, _) in &self.files {
            guard(&mut steps, path)?;
            steps.add::<ownership::Contract>(&[policy], |of| relinked(path, of[0]))?;
        }
        for (member, account) in ONBOARDING.members.iter().zip(&accounts) {
            steps.add::<identity::Contract>(&[*account], |of| identity::Op::SetScript {
                account: of[0],
                script: Some(identity::Script {
                    calls: harness_contract::PROGRAM.to_owned(),
                    config: configuration_path(member.name),
                }),
            })?;
        }
        let mut pictures = pictures.into_iter();
        for (member, account) in ONBOARDING.members.iter().zip(&accounts) {
            wears(&mut steps, &member.face, *account, &mut pictures)?;
        }
        steps.0.extend(self.ground.rooms.steps()?);
        let mut members = ONBOARDING.members.iter().zip(&accounts);
        let woken = members.find(|(member, _)| member.woken);
        if let (Some(watched), Some((_, account))) = (&self.ground.watched, woken) {
            wakes(&mut steps, watched, *account)?;
        }
        steps.add::<harness_contract::Contract>(&[chief], |of| says(of[0], words))?;
        for account in accounts.iter().rev() {
            steps.add::<identity::Contract>(&[*account, chief], |of| identity::Op::SetManager {
                account: of[0],
                manager: of[1],
            })?;
        }
        Ok(steps.0)
    }
}

fn wears(
    steps: &mut Steps,
    face: &Face,
    account: u32,
    pictures: &mut impl Iterator<Item = BlobId>,
) -> Result<(), String> {
    let avatar = pictures.next().ok_or_else(fewer_blobs)?;
    steps.add::<identity::Contract>(&[account], |of| identity::Op::SetAvatar {
        account: of[0],
        avatar: Some(avatar),
    })?;
    for (look, _) in face.looks {
        let picture = pictures.next().ok_or_else(fewer_blobs)?;
        steps.add::<identity::Contract>(&[account], |of| identity::Op::SetLook {
            account: of[0],
            look: *look,
            picture: Some(picture),
        })?;
    }
    Ok(())
}

fn wakes(steps: &mut Steps, watched: &Watched, account: u32) -> Result<(), String> {
    for Watch { question, terms } in watched.each() {
        steps.add::<triggers_contract::Contract>(&[account], |of| {
            triggers_contract::Op::SetFor {
                question,
                terms: triggers_contract::Terms {
                    wake: of.to_vec(),
                    ..terms.clone()
                },
                in_place_of: None,
            }
        })?;
    }
    Ok(())
}

fn says(chief: u64, words: &str) -> harness_contract::Op {
    harness_contract::Op::SpeakFor {
        agent: chief,
        at: Address::of(Resource::new(chat_contract::PROGRAM, ROOM, ONBOARDING.room)),
        id: "first-words".to_owned(),
        text: words.to_owned(),
    }
}

/// chief's first message, written beforehand so that it stands before any model is asked. It calls
/// `founder`, whoever makes the team, by name, and says only what holds on every network: `list` is the
/// page of things to set up, where the founding left one, and `builds` whether the team has a computer
/// to build an app on.
pub fn first_words(founder: u64, list: Option<String>, builds: bool) -> String {
    let list = match list {
        Some(link) => format!(
            "I also left you a short list of things worth setting up. Start with whichever you like, \
             whenever you have time:\n\n{link}\n\n"
        ),
        None => String::new(),
    };
    let ideas = [
        Some("a shared page for notes or a plan"),
        builds.then_some("a small app of your own, built right here"),
        Some("a channel for a friend you invite, so we work on something together"),
    ];
    let ideas = ideas.into_iter().flatten().enumerate();
    let ideas = ideas.map(|(nth, idea)| format!("{}. {idea}", nth + 1));
    let ideas = ideas.collect::<Vec<_>>().join("\n");
    format!(
        "Hi <@{founder}>, I'm chief, the one you talk to here. Write what you want to make in this \
         channel, even if it's just an idea, or ask me anything. I answer in the thread of your message.\n\n\
         tech builds what you ask for and tells you there how it goes. reviewer gives each change a \
         second look before it goes live. You can mention any of us in any channel.\n\n\
         {list}What would you like to make first? For example:\n\n{ideas}\n\n\
         Or tell me a little about what you do and what you use now, like a spreadsheet, Notion or a \
         group chat. If you'd like to bring your work over, I can help with that too."
    )
}

design::sentences!();
