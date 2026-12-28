//! Where the team runs its commands: what the founder is told, before the team is made, of what they
//! lend it their computers for, workspace working on the node's computer for the founder's agents and
//! the team they lend it to, and the tools over it in each member's home.

use halo_contract as halo;

use super::call::{self, Batch};
use super::entry;
use super::network::{self, HALO};
use super::team::{self, Member, Team};
use crate::port::{Port, Refused};
use crate::words::Tongue;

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

pub fn told(tongue: Tongue, works: Works) -> String {
    let restarts = tongue.say(
        "They can also restart the node on any computer of yours. If that computer alone runs the network, the network stops for those few seconds.",
        "내 컴퓨터에서 도는 노드를 다시 시작할 수도 있습니다. 네트워크를 돌리는 컴퓨터가 그 한 대뿐이면 몇 초 동안 네트워크도 멈춥니다.",
    );
    let limits = tongue.say(
        "They run commands for anyone who can write to them, only inside an empty folder. Those can't see your own files, but can use the network of the computer they run on.",
        "말을 걸 수 있는 사람이면 누가 부탁해도 명령을 실행합니다. 명령은 빈 폴더 안에서만 실행하고 내 파일은 보지 못하지만, 실행하는 컴퓨터의 네트워크는 쓸 수 있습니다.",
    );
    match works {
        Works::Nowhere => restarts,
        Works::Later => {
            let later = tongue.say(
                "This network's computer can't run their commands, so they run them on each computer you add later.",
                "이 네트워크의 컴퓨터에서는 명령을 실행할 수 없어서, 나중에 추가하는 컴퓨터에서 실행합니다.",
            );
            format!("{later} {limits} {restarts}")
        }
        Works::Here => {
            let later = tongue.say(
                "They run them the same way on each computer you add later.",
                "나중에 추가하는 컴퓨터에서도 똑같이 실행합니다.",
            );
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
    let missing = |name: &str| {
        port.tongue().say(
            format!("files has no home for {name}."),
            format!("files에 {name}의 폴더가 없습니다."),
        )
    };
    each.map(|(member, home)| home.ok_or_else(|| missing(member.name)))
        .collect()
}
