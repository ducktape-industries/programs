//! The folder the founder gives the team on the node's computer: the question, workspace's
//! placement there that takes the team's calls alone, and each member's tools over it.

use abi::founding::{Choice, Input, InputKind, Reply};
use halo_contract as halo;

use super::network::{self, HALO};
use super::pack::ONBOARDING;
use super::team::Member;
use super::{PROGRAMS, call, entry};
use crate::port::{Port, Refused};

pub const WORKSPACE: &str = halo_extension_workspace_contract::PROGRAM;
pub const TITLE: &str = "A place for your agents to work";
pub const GIVE: &str = "give";
pub const LATER: &str = "later";
const STEP: &str = "[[step]]\n";
const STEP_ON_A_NODE: &str = "[[step]]\nworkspace = {}\n";

pub async fn wanted(port: &impl Port, node: &[u8]) -> Result<bool, Refused> {
    if entry(port, WORKSPACE).await?.is_none() {
        return Ok(false);
    }
    if network::placed(port, node, WORKSPACE).await?.is_some() {
        return Ok(true);
    }
    if !hostable(port, node).await? {
        return Ok(false);
    }
    let Reply::Chosen(ids) = call::answered(port, question()).await? else {
        return Err("Choose one of the two answers.".to_owned());
    };
    Ok(ids.first().is_some_and(|id| id == GIVE))
}

async fn hostable(port: &impl Port, node: &[u8]) -> Result<bool, Refused> {
    let row = halo::ask::Grants {
        program: WORKSPACE.to_owned(),
    };
    let Some(needs) = call::asked(port, HALO, row).await? else {
        return Ok(false);
    };
    let able = machine(port, node).await?;
    Ok(needs.grants.iter().all(|need| able.contains(need)))
}

async fn machine(port: &impl Port, node: &[u8]) -> Result<Vec<halo::Capability>, Refused> {
    let head = programs_contract::ask::Program(HALO.to_owned());
    let (mut after, _) = call::asked(port, PROGRAMS, head).await?;
    loop {
        let machine = halo::ask::Machine { key: node.to_vec() };
        if let Some(able) = call::asked(port, HALO, machine).await? {
            return Ok(able);
        }
        after = call::written(port, HALO, after).await?;
    }
}

fn question() -> Input {
    let choice = |id: &str, title: &str, caption: &str| Choice {
        id: id.to_owned(),
        title: title.to_owned(),
        caption: caption.to_owned(),
        chosen: id == GIVE,
    };
    Input {
        title: TITLE.to_owned(),
        caption: "To open the spreadsheets and archives you send them, run scripts and build things, your agents need a place to work on the computer that runs your network.".to_owned(),
        kind: InputKind::Choose {
            choices: vec![
                choice(
                    GIVE,
                    "Make each agent a new, empty folder",
                    "It sits inside the network's own data, apart from your folders. They run commands there and can use the internet, but can't read or change your own files.",
                ),
                choice(
                    LATER,
                    "Not now",
                    "chief asks you when a task first needs one.",
                ),
            ],
            many: false,
        },
    }
}

pub async fn give(port: &impl Port, node: &[u8], team: &[Member]) -> Result<(), Refused> {
    let id = network::host(port, node, WORKSPACE).await?;
    let ruled = call::asked(port, HALO, halo::ask::Terms { id }).await?;
    if ruled.is_some() {
        return Ok(());
    }
    let terms = halo::Op::Terms {
        id,
        terms: Some(halo::Terms {
            callers: Some(team.iter().map(|member| member.account).collect()),
            ..halo::Terms::default()
        }),
    };
    call::send(port, HALO, &terms).await.map(drop)
}

pub fn tools(team: &[Member]) -> Vec<(String, Vec<u8>)> {
    let of = |member: &Member| {
        let name = member.name.clone();
        ONBOARDING.tools.iter().map(move |(tool, text)| {
            let path = format!("/home/{name}/tools/{tool}.toml");
            (path, text.replace(STEP, STEP_ON_A_NODE).into_bytes())
        })
    };
    team.iter().flat_map(of).collect()
}
