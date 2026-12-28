//! Where the team runs its commands: what the founder is told, before the team is made, of what they
//! lend it their computers for, workspace working on the node's computer for the founder's agents and
//! the team they lend it to, and the tools over it in each member's home.

use halo_contract as halo;

use super::call::{self, Batch};
use super::entry;
use super::network::{self, HALO};
use super::team::{self, Member, Team};
use crate::port::{Port, Refused};

pub const WORKSPACE: &str = halo_extension_workspace_contract::PROGRAM;

/// The computers the team runs commands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Works {
    /// None: the pack brings no workspace.
    Nowhere,
    /// Those the founder adds later, since the node's cannot run any.
    Later,
    /// The node's, and those the founder adds later.
    Here,
}

pub fn told(works: Works) -> String {
    let restarts = say!(they_can_restart_your_nodes);
    let limits = say!(they_run_commands_for_anyone);
    match works {
        Works::Nowhere => restarts.to_owned(),
        Works::Later => {
            let later = say!(this_computer_runs_no_commands);
            format!("{later} {limits} {restarts}")
        }
        Works::Here => {
            let later = say!(they_run_them_the_same_way);
            format!("{limits} {later} {restarts}")
        }
    }
}

pub async fn works(port: &impl Port, node: &[u8]) -> Result<Works, Refused> {
    if entry(port, WORKSPACE).await?.is_none() {
        return Ok(Works::Nowhere);
    }
    let stands = network::placed(port, node, WORKSPACE).await?.is_some();
    let here = stands || hostable(port, node).await?;
    Ok(match here {
        true => Works::Here,
        false => Works::Later,
    })
}

async fn hostable(port: &impl Port, node: &[u8]) -> Result<bool, Refused> {
    let row = halo::ask::Grants {
        program: WORKSPACE.to_owned(),
    };
    let Some(needs) = call::asked(port, HALO, row).await? else {
        return Ok(false);
    };
    let machine = || halo::ask::Machine { key: node.to_vec() };
    let able = call::awaited(port, HALO, machine, |held| held).await?;
    Ok(needs.grants.iter().all(|need| able.contains(need)))
}

pub async fn open(port: &impl Port, node: &[u8]) -> Result<(), Refused> {
    if network::placed(port, node, WORKSPACE).await?.is_some() {
        return Ok(());
    }
    let mut batch = Batch::default();
    network::claimed(port, node, &mut batch).await?;
    let works = halo::Op::PlaceFor {
        node: node.to_vec(),
        program: WORKSPACE.to_owned(),
        callers: None,
    };
    batch.add(HALO, &works);
    batch.send(port).await.map(drop)
}

pub async fn give(port: &impl Port, node: &[u8], team: &Team) -> Result<(), Refused> {
    let mut asked = homes(port, &team.members).await?;
    loop {
        let tools: Vec<(String, Vec<u8>)> = asked
            .iter()
            .flat_map(|home| starting_team::working_tools(home, node))
            .collect();
        let mut batch = Batch::default();
        batch.extend(team::rewriting(port, &tools, team.policy).await?);
        batch.send(port).await?;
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
    let missing = |name: &str| say!(files_has_no_home_for, name);
    each.map(|(member, home)| home.ok_or_else(|| missing(member.name)))
        .collect()
}
