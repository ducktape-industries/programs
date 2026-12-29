//! The `forge-sync` program: this network mirrors a repository of a linked network's forge, walking
//! its proven refs and the mirror's a page at a time, each page pushed with one pack carried in parts;
//! and it builds the same packs for the networks that mirror its own (README: a sync's states).
mod by_trait;
mod program;
mod rules;
mod state;
#[cfg(test)]
mod tests;

pub use forge_sync_contract::*;
pub use program::ForgeSync;
pub use state::{OPEN, PACKS};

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
    };
    describe::Description {
        title,
        fields: Vec::new(),
    }
}
