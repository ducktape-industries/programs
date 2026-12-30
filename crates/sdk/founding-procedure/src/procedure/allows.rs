//! What the apps that work from the start may do on the computer their network is founded on. Its founder is
//! asked nothing, so a power stands here only once a person has said yes to that app and that power by name.
//! An app the founder left out, as an earlier pack asked them, stays out as the founding goes on.

use abi::open::Open;
use halo_contract::{self as halo, Capability, Does};

use super::call::{self, Batch};
use super::folder::WORKSPACE;
use super::network::HALO;
use super::{EGRESS, MODEL};
use crate::port::{Port, Refused};

pub const FROM_THE_START: [(&str, &[Capability]); 3] = [
    (MODEL, &[Capability::Http, Capability::Secrets]),
    (WORKSPACE, &[Capability::Workdir, Capability::Shell]),
    (EGRESS, &[Capability::Http]),
];

#[derive(Default)]
pub struct LetIn {
    yeses: Vec<halo::Op>,
    kept_off: Vec<String>,
}

impl LetIn {
    pub fn keeps_off(&self, program: &str) -> bool {
        self.kept_off.iter().any(|kept| kept == program)
    }

    pub fn say(&self, batch: &mut Batch) {
        for yes in &self.yeses {
            batch.add(HALO, yes);
        }
    }
}

pub async fn let_in(
    port: &impl Port,
    node: &[u8],
    programs: &[&str],
    started_before: bool,
) -> Result<LetIn, Refused> {
    let mut let_in = LetIn::default();
    for Does {
        program,
        asks,
        kept_back,
        ..
    } in does(port, node).await?
    {
        let named = FROM_THE_START.iter().find(|(app, _)| *app == program);
        let Some((_, powers)) = named.filter(|(app, _)| programs.contains(app)) else {
            continue;
        };
        let keeps_a_yes_for_each_app = !asks.0.is_empty();
        let unsaid = match keeps_a_yes_for_each_app {
            true => asks.0,
            false => kept_back,
        };
        let powers = powers.iter().copied();
        let add: Vec<Capability> = powers.filter(|power| unsaid.contains(power)).collect();
        if add.is_empty() {
            continue;
        }
        let left_out = started_before && keeps_a_yes_for_each_app;
        if left_out {
            let_in.kept_off.push(program);
            continue;
        }
        let (node, remove) = (node.to_vec(), Vec::new());
        let_in.yeses.push(match keeps_a_yes_for_each_app {
            true => halo::Op::AllowProgram {
                node,
                program,
                add,
                remove,
            },
            false => halo::Op::ChangeAllowed { node, add, remove },
        });
    }
    Ok(let_in)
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
