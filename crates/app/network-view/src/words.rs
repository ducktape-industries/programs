//! What a vote does, in the words the list and its page show (README).
use abi::hex;
use validators_role::protocol::{Platform, Source, Upgrade};
use validators_role::{Motion, Open};
use view::prelude::*;

use crate::network::Network;
use crate::values::{self, Change};
use crate::votes::{Carried, Line, Vote, What};

const NAMED: usize = 2;

pub fn joined(words: &[String]) -> String {
    match words {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => say!(rest_and_last, rest = rest.join(", "), last),
    }
}

fn source(source: &Open<Source>) -> Option<String> {
    let source = source.read()?;
    let commit = design::short_hex(&hex(source.commit.digest()));
    Some(say!(
        built_from_repository_at_commit,
        repository = source.repository,
        commit
    ))
}

fn nodes(built: &[Platform], from: Option<String>) -> Line {
    let named: Vec<String> = built.iter().map(|each| each.name.clone()).collect();
    let runs_on = (!named.is_empty()).then(|| say!(for_named, named = joined(&named)));
    let detail = [from, runs_on].into_iter().flatten();
    let detail = detail.collect::<Vec<_>>().join(" · ");
    Line::of(What::Nodes, say!(new_version_of_core_and), detail)
}

fn begins(network: &Network, change: &Upgrade) -> Line {
    let title = say!(
        rules_of_version_version_begin,
        version = change.next.version
    );
    let at = network.clock.at(change.next.from);
    Line::of(What::Other, title, say!(at_block_at_this_cannot, at))
}

fn web_app(archive: &abi::BlobId) -> Line {
    let code = design::short_hex(&hex(archive.digest()));
    let title = say!(new_version_of_web_app);
    Line::of(What::WebApp, title, say!(code_code, code))
}

fn line(network: &Network, motion: &Motion) -> Line {
    if let Some(change) = values::change(network, motion) {
        let Change {
            setting,
            now,
            proposed,
        } = change;
        let title = format!("{}: {proposed}", setting.title());
        return Line::of(What::Setting, title, say!(now_now, now));
    }
    match motion {
        Motion::CoreUpdate(update) => match update.read() {
            Some(update) => {
                let from = update.source.0.as_ref().and_then(source);
                nodes(&update.platforms, from)
            }
            None => nodes(&[], None),
        },
        Motion::Core(core) => nodes(&core.platforms, None),
        Motion::WebUpdate(update) => web_app(&update.archive),
        Motion::Web { archive } => web_app(archive),
        Motion::Upgrade(change) | Motion::UpgradeVouched(change) => begins(network, change),
        Motion::Begin(begin) => {
            let title = say!(rules_of_version_version_begin, version = begin.version);
            Line::of(What::Other, title, say!(this_cannot_be_undone))
        }
        Motion::ImportProtocol(import) => {
            let title = say!(how_this_network_began_is);
            let starts = say!(
                version_version_starts_from_block,
                version = import.founding.version,
                requested = import.requested,
                import = import.terms()
            );
            Line::of(What::Other, title, starts)
        }
        Motion::End { ended: true } => {
            let title = say!(this_network_ends_for_everyone);
            Line::of(What::Other, title, say!(everyone_here_is_told_who_ended_it))
        }
        Motion::End { ended: false } => {
            Line::of(What::Other, say!(this_network_goes_on_after_all), "")
        }
        _ => Line::of(What::Other, say!(vote_this_page_cannot_read), ""),
    }
}

pub fn of_a_part(network: &Network, part: &Carried) -> Vec<Line> {
    match part.said.as_slice() {
        [] => vec![line(network, &part.motion)],
        said => said.to_vec(),
    }
}

/// Everything a vote does, a line for each.
pub fn lines(network: &Network, vote: &Vote) -> Vec<Line> {
    let parts = vote.parts.iter();
    parts.flat_map(|part| of_a_part(network, part)).collect()
}

fn few(names: Vec<String>) -> Vec<String> {
    match names.len() {
        ..=NAMED => names,
        many => vec![say!(programs, many)],
    }
}

/// What new code goes under, as `Update Core and Halo, the web app and 3 programs`.
fn software(lines: &[Line]) -> Option<String> {
    let has = |what: What| lines.iter().any(|line| line.what == what);
    let nodes = has(What::Nodes).then(|| say!(core_and_halo).to_owned());
    let web = has(What::WebApp).then(|| say!(web_app).to_owned());
    let (mut updated, mut added) = (Vec::new(), Vec::new());
    for line in lines {
        match &line.what {
            What::Version(name) => updated.push(name.clone()),
            What::Added(name) => added.push(name.clone()),
            What::Nodes | What::WebApp | What::Setting | What::Other => {}
        }
    }
    let updated: Vec<String> = nodes.into_iter().chain(web).chain(few(updated)).collect();
    let updates = (!updated.is_empty()).then(|| say!(update_updated, updated = joined(&updated)));
    let adds = (!added.is_empty()).then(|| say!(add_added, added = joined(&few(added))));
    let does: Vec<String> = updates.into_iter().chain(adds).collect();
    (!does.is_empty()).then(|| design::capital(&joined(&does)))
}

/// A vote in one line, which says how much more it does than it names.
pub fn title(lines: &[Line]) -> String {
    let is_software = |line: &&Line| {
        let what = &line.what;
        !matches!(what, What::Setting | What::Other)
    };
    let brought = lines.iter().filter(is_software).count();
    let mut settings = lines.iter().filter(|line| line.what == What::Setting);
    let named = settings.next().or(lines.first());
    let (title, says) = match (software(lines), named) {
        (Some(software), _) => (software, brought),
        (None, Some(named)) => (named.title.clone(), 1),
        (None, None) => return say!(vote_this_page_cannot_read).to_owned(),
    };
    match lines.len() - says {
        0 => title,
        more => {
            let more = say!(other_changes, more);
            say!(title_with_more, title, more)
        }
    }
}
