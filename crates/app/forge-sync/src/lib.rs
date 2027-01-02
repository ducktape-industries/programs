//! The `forge-sync` program: this network mirrors a repository of a linked network's forge, walking
//! its proven refs and the mirror's a page at a time, each page pushed with one pack carried in parts;
//! and it builds the same packs for the networks that mirror its own (README: a sync's states).
mod by_trait;
mod offered;
mod program;
mod rules;
mod state;
#[cfg(test)]
mod tests;
mod upgrade;

pub use forge_sync_contract::*;
pub use program::ForgeSync;
pub use state::{NEWEST, OPEN, PACKS};

pub fn describe(op: &Op) -> describe::Description {
    let title = match op {
        Op::Mirror { local, link, repo } => format!("Mirror {repo} of link {link} in {local}"),
        Op::Repoint { local, link, repo } => {
            format!("Point mirror {local} at {repo} of link {link}")
        }
        Op::End { local } => format!("End mirror {local}"),
        Op::Sync { local } => format!("Sync mirror {local}"),
        Op::Compare { local } => format!("Compare a page of mirror {local}'s refs"),
        Op::Take { local } => format!("Have forge take the next run of mirror {local}'s sync"),
        Op::Unstage { local } => format!("Give up what mirror {local}'s ended sync left in forge"),
        Op::Begin { n } => format!("Begin building pack {n}"),
        Op::Part { n, .. } => format!("Add a part to pack {n}"),
        Op::Built { n } => format!("Pack {n} is built"),
        Op::Unpackable { n, .. } => format!("Pack {n} cannot be built"),
        Op::Closed { link } => format!("End what waits on closed link {link}"),
        Op::Answered { local, .. } => format!("Answer to mirror {local}"),
        Op::Carried { local, .. } => format!("Part of mirror {local}'s pack fetched"),
        Op::Share { network, repos, .. } => {
            let which = match repos {
                Shared::All => "every repository".to_owned(),
                Shared::These(names) if names.is_empty() => "no repository".to_owned(),
                Shared::These(names) => names.join(", "),
            };
            format!("Let the workspace {} copy {which}", first_digits(network))
        }
        Op::Decline { network, .. } => format!(
            "Turn down the repository the workspace {} asked for",
            first_digits(network)
        ),
        Op::AskOwners { network, .. } => format!(
            "Ask whoever holds this workspace's links about a repository the workspace {} asked for",
            first_digits(network)
        ),
        Op::Voted { network, .. } => format!(
            "Take how the vote on a repository for the workspace {} ended",
            first_digits(network)
        ),
        Op::Unshared { link, .. } => {
            format!("End what link {link} copies that is shared with it no longer")
        }
        Op::Copy {
            network,
            repo,
            local,
        } => format!(
            "Copy the newest {repo} of the workspace {} in {local}",
            first_digits(network)
        ),
        Op::EndCopy { network, repo } => format!(
            "End the copy of {repo} of the workspace {}",
            first_digits(network)
        ),
        Op::Publish {
            repo,
            branch: Some(branch),
        } => format!("Let every linked workspace copy {branch} of {repo} as it stands"),
        Op::Publish { repo, branch: None } => {
            format!("Let linked workspaces no longer copy {repo}, but for those it is shared with")
        }
        Op::Unpublished { .. } => {
            "End what linked workspaces copy that is published no longer".to_owned()
        }
        Op::BuiltCut { n, .. } => format!("Pack {n} is built"),
        Op::CarryOn => "Take forge-sync's older rows over by a page".to_owned(),
    };
    describe::Description {
        title,
        fields: Vec::new(),
    }
}

pub(crate) fn first_digits(network: &NetworkId) -> String {
    network[..4]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
