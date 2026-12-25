//! What a vote does, in the words the list and its pane show, for the votes no setting words by a
//! value of its own (README).
use abi::hex;
use valset_contract::protocol::{Platform, Source, Upgrade};
use valset_contract::{Motion, Open};
use view::prelude::*;

use crate::network::Network;
use crate::values;
use crate::votes::Vote;

pub const UNREAD: &str = "A vote this page cannot read";

pub fn joined(words: &[String]) -> String {
    match words {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

pub fn counted(votes: u64, needed: u64) -> String {
    let so_far = match votes {
        0 => "No votes yet".to_owned(),
        votes => format!("{} in", design::plural(votes, "vote", "votes")),
    };
    match (votes, needed.saturating_sub(votes)) {
        (_, 0) => so_far,
        (0, needed) => format!("{so_far}, {} needed", design::grouped(needed)),
        (_, more) => format!("{so_far}, {} more needed", design::grouped(more)),
    }
}

pub fn of_needed(votes: usize, needed: u64) -> String {
    let needed_votes = design::plural(needed, "vote", "votes");
    format!("{} of {needed_votes}", design::grouped(votes as u64))
}

fn node(network: &Network, key: &[u8]) -> String {
    let who = network.who(key);
    who.map_or_else(|| design::short_hex(&hex(key)), |who| who.in_full())
}

fn code(blob: &abi::BlobId) -> String {
    design::short_hex(&hex(blob.digest()))
}

fn upgrade(change: &Upgrade) -> String {
    format!(
        "Begin the rules of version {} at block {}",
        change.next.version,
        design::grouped(change.next.from)
    )
}

fn source(source: &Open<Source>) -> Option<String> {
    let source = source.read()?;
    let commit = hex(source.commit.digest());
    Some(format!("built from {} at {commit}", source.repository))
}

fn files(platforms: &[Platform]) -> String {
    let each = platforms.iter().map(|platform| {
        let (node, halo) = (code(&platform.node.blob), code(&platform.halo.blob));
        format!("{} (node {node}, halo {halo})", platform.name)
    });
    let each: Vec<String> = each.collect();
    joined(&each)
}

fn software(motion: &Motion) -> Option<String> {
    Some(match motion {
        Motion::CoreUpdate(update) => {
            let update = update.read()?;
            let source = update.source.0.as_ref().and_then(source);
            let source = source.map_or_else(String::new, |source| format!(", {source}"));
            format!("Run {}{source}", files(&update.platforms))
        }
        Motion::Core(core) => format!("Run {}", files(&core.platforms)),
        Motion::Upgrade(change) | Motion::UpgradeVouched(change) => upgrade(change),
        Motion::Begin(begin) => format!("Begin the rules of version {}", begin.version),
        Motion::ImportProtocol(import) => format!(
            "Record how this network began, and start version {} from block {}. {}",
            import.founding.version,
            design::grouped(import.requested),
            import.terms()
        ),
        _ => return None,
    })
}

fn by_itself(network: &Network, motion: &Motion) -> Option<String> {
    Some(match motion {
        Motion::Promote { key } => format!("Make {} a validator", node(network, key)),
        Motion::Demote { key } => format!("{} stops being a validator", node(network, key)),
        Motion::Remove { key } => format!("Remove {} from the network", node(network, key)),
        Motion::Web { archive } => format!("Serve the web app {}", code(archive)),
        Motion::Role { role, .. } => format!("A change for {role}"),
        _ => return None,
    })
}

pub fn title(network: &Network, vote: &Vote) -> String {
    let Some(motion) = &vote.motion else {
        return UNREAD.to_owned();
    };
    if let Some(said) = &vote.said {
        return said.clone();
    }
    let change = values::change(network, motion);
    let change = change.map(|change| format!("{} instead of {}", change.proposed, change.now));
    let words = change.or_else(|| software(motion));
    let words = words.or_else(|| by_itself(network, motion));
    words.unwrap_or_else(|| UNREAD.to_owned())
}
