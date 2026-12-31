//! Where the team runs its commands: what the founder is told of it before the team is made, workspace on the
//! node's computer answering the team beside its founder, and the tools over it in each member's home.

use halo_contract::{self as halo, Callers, Capability};

use super::call::{self, Batch};
use super::network::{self, HALO};
use super::team::{self, Member, Team};
use super::{entry, older};
use crate::port::{Port, Refused};

pub const WORKSPACE: &str = halo_extension_workspace_contract::PROGRAM;

/// The computers the team runs commands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Works {
    /// None: the pack brings no workspace.
    Nowhere,
    /// Those the founder adds later and lets it in on, since the node's cannot run any or its founder took
    /// workspace off.
    Later,
    Here,
}

pub fn told(works: Works) -> Option<&'static str> {
    match works {
        Works::Nowhere => None,
        Works::Later => Some(say!(they_run_no_commands_here)),
        Works::Here => Some(say!(they_run_commands_here)),
    }
}

pub async fn works(port: &impl Port, node: &[u8]) -> Result<Works, Refused> {
    if entry(port, WORKSPACE).await?.is_none() {
        return Ok(Works::Nowhere);
    }
    let stands = network::placed(port, node, WORKSPACE).await?.is_some();
    let here = stands || runs_by(port, node).await?.is_some();
    Ok(match here {
        true => Works::Here,
        false => Works::Later,
    })
}

/// The power workspace runs commands by on the node's computer, none where it can run none there. It is the shell
/// alone where the workspace an earlier pack brought needs that, and on a core from before `Capability::Confined`,
/// which opens as much by any name. A core that names it and can't do it gives no shell in its place: its founder
/// is asked nothing here, so they say so themselves.
pub(super) async fn runs_by(port: &impl Port, node: &[u8]) -> Result<Option<Capability>, Refused> {
    let row = halo::ask::Grants {
        program: WORKSPACE.to_owned(),
    };
    let Some(needs) = call::asked(port, HALO, row).await? else {
        return Ok(None);
    };
    let machine = || halo::ask::Machine { key: node.to_vec() };
    let able = call::awaited(port, HALO, machine).await?;
    if !needs.grants.iter().all(|need| able.contains(need)) {
        return Ok(None);
    }
    let needs_a_shell = needs.grants.contains(&Capability::Shell);
    let names_each_apart = able.contains(&Capability::Upload);
    let power = match names_each_apart && !needs_a_shell {
        true => Capability::Confined,
        false => Capability::Shell,
    };
    Ok(able.contains(&power).then_some(power))
}

async fn let_in(port: &impl Port, node: &[u8], team: &Team) -> Result<(), Refused> {
    let there = halo::ask::DoesThere {
        node: node.to_vec(),
        program: WORKSPACE.to_owned(),
    };
    let Some(there) = call::asked_where_known(port, HALO, there).await? else {
        return call::send(port, HALO, &older::lends_to(team))
            .await
            .map(drop);
    };
    let there = there.and_then(|there| there.read());
    let listed = there.and_then(|there| there.listed.0).unwrap_or_default();
    let mut members = team.members.iter().map(|member| member.account);
    if members.any(|member| listed.contains(&member)) {
        return Ok(());
    }
    let callers = team.members.iter().map(|member| member.account);
    let place = halo::Op::Place {
        node: node.to_vec(),
        program: WORKSPACE.to_owned(),
        does: Vec::new(),
        callers: Callers::Named(callers.collect()),
    };
    call::send(port, HALO, &place).await.map(drop)
}

pub async fn give(port: &impl Port, node: &[u8], team: &Team) -> Result<(), Refused> {
    let_in(port, node, team).await?;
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
