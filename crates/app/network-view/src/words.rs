//! What a vote does, in the words the list and its page show (README).
use abi::hex;
use valset_contract::protocol::{Platform, Source, Upgrade};
use valset_contract::{Motion, Open};
use view::prelude::*;

use crate::network::Network;
use crate::values::{self, Change};
use crate::votes::{Carried, Line, Vote, What};

pub const UNREAD: &str = "A vote this page cannot read";
const NO_WAY_BACK: &str = "This cannot be undone.";
const NAMED: usize = 2;

pub fn joined(words: &[String]) -> String {
    match words {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn source(source: &Open<Source>) -> Option<String> {
    let source = source.read()?;
    let commit = design::short_hex(&hex(source.commit.digest()));
    Some(format!("Built from {} at {commit}", source.repository))
}

fn nodes(built: &[Platform], from: Option<String>) -> Line {
    let named: Vec<String> = built.iter().map(|each| each.name.clone()).collect();
    let runs_on = (!named.is_empty()).then(|| format!("For {}", joined(&named)));
    let detail = [from, runs_on].into_iter().flatten();
    let detail = detail.collect::<Vec<_>>().join(" · ");
    Line::of(What::Nodes, "New version of Core and Halo", detail)
}

fn begins(change: &Upgrade) -> Line {
    let title = format!("The rules of version {} begin", change.next.version);
    let at = design::grouped(change.next.from);
    Line::of(What::Other, title, format!("At block {at}. {NO_WAY_BACK}"))
}

fn web_app(archive: &abi::BlobId) -> Line {
    let code = design::short_hex(&hex(archive.digest()));
    let title = "New version of the web app";
    Line::of(What::WebApp, title, format!("Code {code}"))
}

fn line(network: &Network, motion: &Motion) -> Line {
    if let Some(change) = values::change(network, motion) {
        let Change {
            setting,
            now,
            proposed,
        } = change;
        let title = format!("{}: {proposed}", setting.title());
        return Line::of(What::Setting, title, format!("Now: {now}"));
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
        Motion::Upgrade(change) | Motion::UpgradeVouched(change) => begins(change),
        Motion::Begin(begin) => {
            let title = format!("The rules of version {} begin", begin.version);
            Line::of(What::Other, title, NO_WAY_BACK)
        }
        Motion::ImportProtocol(import) => {
            let title = "How this network began is recorded";
            let starts = format!(
                "Version {} starts from block {}. {}",
                import.founding.version,
                design::grouped(import.requested),
                import.terms()
            );
            Line::of(What::Other, title, starts)
        }
        _ => Line::of(What::Other, UNREAD, ""),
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
        many => vec![design::plural(many as u64, "program", "programs")],
    }
}

/// What new code goes under, as `Update Core and Halo, the web app and 3 programs`.
fn software(lines: &[Line]) -> Option<String> {
    let has = |what: What| lines.iter().any(|line| line.what == what);
    let nodes = has(What::Nodes).then(|| "Core and Halo".to_owned());
    let web = has(What::WebApp).then(|| "the web app".to_owned());
    let (mut updated, mut added) = (Vec::new(), Vec::new());
    for line in lines {
        match &line.what {
            What::Version(name) => updated.push(name.clone()),
            What::Added(name) => added.push(name.clone()),
            What::Nodes | What::WebApp | What::Setting | What::Other => {}
        }
    }
    let updated: Vec<String> = nodes.into_iter().chain(web).chain(few(updated)).collect();
    let updates = (!updated.is_empty()).then(|| format!("update {}", joined(&updated)));
    let adds = (!added.is_empty()).then(|| format!("add {}", joined(&few(added))));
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
        (None, None) => return UNREAD.to_owned(),
    };
    match lines.len() - says {
        0 => title,
        more => {
            let more = design::plural(more as u64, "other change", "other changes");
            format!("{title}, with {more}")
        }
    }
}
