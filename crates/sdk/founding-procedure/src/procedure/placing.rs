//! What works on the computer its network is founded on from the start: by which powers, and for whom. Its
//! founder is asked nothing, so a power stands here only once a person has said yes to that program and that
//! power by name. What stands there no more once the founding started it, its founder took off, and it stays off
//! as the founding goes on.

use halo_contract::{self as halo, Callers, Capability};

use super::call::{self, Batch};
use super::folder::{self, WORKSPACE};
use super::network::{self, HALO, Vote};
use super::{EGRESS, METRICS, MODEL};
use crate::port::{Port, Refused};

pub const FROM_THE_START: [(&str, &[Capability]); 4] = [
    (MODEL, &[Capability::Http, Capability::Secrets]),
    (WORKSPACE, &[Capability::Workdir, Capability::Confined]),
    (EGRESS, &[Capability::Http]),
    (METRICS, &[Capability::Counts]),
];

/// Whose work names no computer: every agent's call of a model, and each page and update the network fetches.
const FOR_THE_NETWORK: [&str; 2] = [MODEL, EGRESS];

#[derive(Default)]
pub struct Placing {
    pub by_the_founder: Vec<halo::Op>,
    /// Each with the program it is about.
    pub by_the_vote: Vec<(&'static str, halo::Op)>,
    pub kept_off: Vec<&'static str>,
}

impl Placing {
    pub fn keeps_off(&self, program: &str) -> bool {
        self.kept_off.contains(&program)
    }

    pub fn put(&self, batch: &mut Batch) -> Vec<Vote> {
        for op in &self.by_the_founder {
            batch.add(HALO, op);
        }
        let votes = self.by_the_vote.iter().map(|&(program, ref op)| {
            let about = say!(have_it_work_for_the_network, program);
            network::voted(batch, network::moved(abi::role::HALO, op), about)
        });
        votes.collect()
    }

    fn place(&mut self, node: &[u8], program: &'static str, does: Vec<Capability>) {
        let for_the_network = FOR_THE_NETWORK.contains(&program);
        self.by_the_founder.push(halo::Op::Place {
            node: node.to_vec(),
            program: program.to_owned(),
            does,
            callers: match for_the_network {
                true => Callers::Everyone,
                false => Callers::Named(Vec::new()),
            },
        });
        if for_the_network {
            let sent = halo::Op::SendWork {
                node: node.to_vec(),
                program: program.to_owned(),
                sends: true,
            };
            self.by_the_vote.push((program, sent));
        }
    }
}

/// The powers named for `program`, as the node's computer knows them.
pub async fn powers(
    port: &impl Port,
    node: &[u8],
    program: &str,
) -> Result<Vec<Capability>, Refused> {
    let mut named = FROM_THE_START.into_iter();
    let named = named.find(|(app, _)| *app == program);
    let mut powers = named.map_or_else(Vec::new, |(_, powers)| powers.to_vec());
    let confined = powers
        .iter_mut()
        .find(|power| **power == Capability::Confined);
    if let Some(confined) = confined
        && let Some(by) = folder::runs_by(port, node).await?
    {
        *confined = by;
    }
    Ok(powers)
}

pub async fn placing(
    port: &impl Port,
    node: &[u8],
    programs: &[&'static str],
    started_before: bool,
) -> Result<Placing, Refused> {
    takes_place(port, node).await?;
    let held = network::placements(port, node).await?;
    let stands = |program: &str| held.iter().any(|placement| placement.program == program);
    let missing: Vec<&'static str> = (programs.iter().copied())
        .filter(|program| !stands(program))
        .collect();
    let mut placing = Placing::default();
    for program in missing {
        match started_before {
            true => placing.kept_off.push(program),
            false => placing.place(node, program, powers(port, node, program).await?),
        }
    }
    Ok(placing)
}

/// Refused on a network that an earlier pack founded and nobody has updated since, as this founding goes on
/// with it: halo there is from before `Place`.
async fn takes_place(port: &impl Port, node: &[u8]) -> Result<(), Refused> {
    let asked = halo::ask::DoesThere {
        node: node.to_vec(),
        program: WORKSPACE.to_owned(),
    };
    match call::asked_where_known(port, HALO, asked).await? {
        Some(_) => Ok(()),
        None => Err(say!(workspace_needs_its_updates_first).to_owned()),
    }
}
