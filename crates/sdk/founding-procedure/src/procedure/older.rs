//! The founding of a network that an earlier pack founded, as this one goes on with it: halo there knows no
//! `Place`, so its owner's yes, the network's placement and whom it answers are said one by one. It goes with
//! the ops it sends.

use abi::open::Open;
use halo_contract::{self as halo, Capability, Does};

use super::call;
use super::folder::WORKSPACE;
use super::network::{self, HALO};
use super::placing::{Placing, powers};
use super::team::Team;
use crate::port::{Port, Refused};

pub async fn placing(
    port: &impl Port,
    node: &[u8],
    missing: &[&'static str],
    started_before: bool,
) -> Result<Placing, Refused> {
    let mut placing = Placing::default();
    let there = does(port, node).await?;
    for program in missing.iter().copied() {
        let powers = powers(port, node, program).await?;
        let there = there.iter().find(|does| does.program == program);
        match there.and_then(|does| unsaid(does, &powers)) {
            Some(Unsaid { by_name: true, .. }) if started_before => {
                placing.kept_off.push(program);
                continue;
            }
            Some(unsaid) => placing.by_the_founder.push(unsaid.yes(node, program)),
            None => {}
        }
        if program == WORKSPACE {
            placing.by_the_founder.push(halo::Op::PlaceFor {
                node: node.to_vec(),
                program: program.to_owned(),
                callers: None,
            });
            continue;
        }
        let placed = halo::Op::PlaceOn {
            node: node.to_vec(),
            program: program.to_owned(),
            folder: None,
        };
        placing.by_the_vote.push((program, placed));
    }
    let network_places = !placing.by_the_vote.is_empty();
    if network_places && !network::hosting(port, node).await?.chain_places {
        let attach = halo::Op::Attach {
            node: node.to_vec(),
            attached: true,
        };
        placing.by_the_founder.push(attach);
    }
    Ok(placing)
}

/// The founder's computers answer the first member and the agents it manages, which are the others.
pub fn lends_to(team: &Team) -> halo::Op {
    let lead = team.members.iter().take(1);
    halo::Op::LendTo {
        add: lead.map(|member| member.account).collect(),
        remove: Vec::new(),
    }
}

struct Unsaid {
    powers: Vec<Capability>,
    /// Not so of a halo that keeps one list for all a computer's programs.
    by_name: bool,
}

impl Unsaid {
    fn yes(self, node: &[u8], program: &str) -> halo::Op {
        let (node, add, remove) = (node.to_vec(), self.powers, Vec::new());
        match self.by_name {
            true => halo::Op::AllowProgram {
                node,
                program: program.to_owned(),
                add,
                remove,
            },
            false => halo::Op::ChangeAllowed { node, add, remove },
        }
    }
}

fn unsaid(there: &Does, powers: &[Capability]) -> Option<Unsaid> {
    let by_name = !there.asks.0.is_empty();
    let unsaid = match by_name {
        true => &there.asks.0,
        false => &there.kept_back,
    };
    let powers = powers.iter().copied();
    let powers: Vec<Capability> = powers.filter(|power| unsaid.contains(power)).collect();
    (!powers.is_empty()).then_some(Unsaid { powers, by_name })
}

async fn does(port: &impl Port, node: &[u8]) -> Result<Vec<Does>, Refused> {
    let (mut held, mut after) = (Vec::new(), None);
    loop {
        let does = halo::ask::Does {
            node: node.to_vec(),
            after,
            limit: Some(halo::MAX_PAGE),
        };
        let (_, page, next) = call::asked(port, HALO, does).await?;
        held.extend(page.iter().filter_map(Open::read));
        match next {
            Some(next) => after = Some(next),
            None => return Ok(held),
        }
    }
}
