//! The folder the team works in on the node's computer: what the founder is told of it as the model
//! account is asked for, workspace's placement there that takes the team's calls alone, and the
//! tools over it in each member's home, the folder files answers for the member's account.

use halo_contract as halo;

use super::call::{self, Batch};
use super::network::{self, HALO};
use super::team::{self, Member, Team};
use super::{PROGRAMS, entry};
use crate::port::{Port, Refused};
use crate::words::Tongue;

pub const WORKSPACE: &str = halo_extension_workspace_contract::PROGRAM;

pub fn told(tongue: Tongue) -> String {
    tongue.say(
        "Commands run only inside an empty folder and can't see your own files.",
        "명령은 빈 폴더 안에서만 실행하고, 내 파일은 보지 못합니다.",
    )
}

pub async fn given(port: &impl Port, node: &[u8]) -> Result<bool, Refused> {
    if entry(port, WORKSPACE).await?.is_none() {
        return Ok(false);
    }
    if network::placed(port, node, WORKSPACE).await?.is_some() {
        return Ok(true);
    }
    hostable(port, node).await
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
    let missing = |name: &str| {
        port.tongue().say(
            format!("files has no home for {name}."),
            format!("files에 {name}의 폴더가 없습니다."),
        )
    };
    each.map(|(member, home)| home.ok_or_else(|| missing(member.name)))
        .collect()
}
