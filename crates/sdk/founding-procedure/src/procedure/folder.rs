//! The folder the founder gives the team on the node's computer: the question, workspace's
//! placement there that takes the team's calls alone, and the tools over it in each member's home,
//! the folder files answers for the member's account.

use abi::founding::{Choice, Input, InputKind, Reply};
use halo_contract as halo;

use super::call::{self, Batch};
use super::network::{self, HALO};
use super::team::{self, Member, Team};
use super::{PROGRAMS, entry};
use crate::port::{Port, Refused};

pub const WORKSPACE: &str = halo_extension_workspace_contract::PROGRAM;
pub const TITLE: &str = "A place for your agents to work";
pub const GIVE: &str = "give";
pub const LATER: &str = "later";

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

pub async fn give(port: &impl Port, node: &[u8], team: &Team) -> Result<(), Refused> {
    let id = network::host(port, node, WORKSPACE).await?;
    let mut batch = Batch::default();
    let ruled = call::asked(port, HALO, halo::ask::Terms { id }).await?;
    if ruled.is_none() {
        let callers = team.members.iter().map(|member| member.account).collect();
        let terms = halo::Op::Terms {
            id,
            terms: Some(halo::Terms {
                callers: Some(callers),
                ..halo::Terms::default()
            }),
        };
        batch.add(HALO, &terms);
    }
    let mut asked = homes(port, &team.members).await?;
    loop {
        let tools: Vec<(String, Vec<u8>)> = asked
            .iter()
            .flat_map(|home| starting_team::working_tools(home, node))
            .collect();
        batch.extend(team::rewriting(port, &tools, team.policy).await?);
        std::mem::take(&mut batch).send(port).await?;
        let kept = homes(port, &team.members).await?;
        if kept == asked {
            return Ok(());
        }
        asked = kept;
    }
}

async fn homes(port: &impl Port, members: &[Member]) -> Result<Vec<String>, Refused> {
    let accounts = members.iter().map(|member| member.account).collect();
    let asked = files_contract::ask::Homes { accounts };
    let homes = call::asked(port, files_contract::PROGRAM, asked).await?;
    let each = members.iter().zip(homes);
    each.map(|(member, home)| home.ok_or_else(|| format!("files has no home for {}.", member.name)))
        .collect()
}
