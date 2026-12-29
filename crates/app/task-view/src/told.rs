//! What a linked change's steps said, read from forge, which keeps it: a pushed commit's message
//! and a review's words never change, so the opened task holds them; a change's body can be
//! edited, so it is read again each time the rows are answered.
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use ::task_contract::{Happened, Step, What};
use view::prelude::*;
use view::renamed::Names;

use crate::via::Via;
use crate::words::on_this_chain;

type Forge = Query<forge_contract::Contract>;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Fact {
    Opened(String),
    Commit(String, String),
    Review(String, u64),
}

impl Fact {
    fn link(&self) -> &str {
        match self {
            Fact::Opened(link) | Fact::Commit(link, _) | Fact::Review(link, _) => link,
        }
    }

    fn settled(&self) -> bool {
        !matches!(self, Fact::Opened(_))
    }
}

fn fact(what: &What) -> Option<Fact> {
    let What::Happened {
        link: Some(link),
        happened,
    } = what
    else {
        return None;
    };
    match happened {
        Happened::Opened { .. } => Some(Fact::Opened(link.clone())),
        Happened::Pushed { head } => Some(Fact::Commit(link.clone(), head.clone())),
        Happened::Review { id, .. } => Some(Fact::Review(link.clone(), *id)),
        _ => None,
    }
}

pub(crate) fn gist(words: &str) -> Option<String> {
    let mut lines = words
        .lines()
        .map(|line| line.trim_start_matches('#').trim());
    lines.find(|line| !line.is_empty()).map(str::to_owned)
}

#[derive(Clone, Default)]
pub struct Told {
    words: Rc<HashMap<Fact, String>>,
    via: Rc<Via>,
    times_kept: u32,
}

impl Told {
    pub fn of(&self, what: &What) -> Option<&str> {
        let fact = fact(what)?;
        self.words.get(&fact).map(String::as_str)
    }

    pub(crate) fn via(&self, seq: u32) -> Option<u64> {
        self.via.get(&seq).copied()
    }

    pub fn wanted(&self, steps: &[Step]) -> Vec<Fact> {
        let mut seen = HashSet::new();
        (steps.iter())
            .filter_map(|step| fact(&step.what))
            .filter(|fact| !(fact.settled() && self.words.contains_key(fact)))
            .filter(|fact| seen.insert(fact.clone()))
            .collect()
    }

    pub(crate) fn keep(&mut self, found: Vec<(Fact, String)>, via: Via) {
        Rc::make_mut(&mut self.words).extend(found);
        Rc::make_mut(&mut self.via).extend(via);
        self.times_kept += 1;
    }

    pub(crate) fn times_kept(&self) -> u32 {
        self.times_kept
    }
}

pub(crate) fn change_of(link: &str, chain: &str) -> Option<(String, String, u64)> {
    let link = on_this_chain(link, chain)?;
    let (repo, n) = forge_contract::change_link(&link.tail)?;
    Some((link.program, repo, n))
}

async fn forge_change(
    host: &Host,
    names: &mut Names,
    link: &str,
    chain: &str,
) -> Option<(String, u64)> {
    let (program, repo, n) = change_of(link, chain)?;
    let names_forge = names.same(host, &program, forge_contract::PROGRAM);
    names_forge.await.ok()?.then_some((repo, n))
}

fn first() -> forge_contract::PageRequest {
    forge_contract::PageRequest {
        after: None,
        limit: Some(1),
    }
}

async fn read(host: &Host, (repo, n): (String, u64), fact: Fact) -> Option<(Fact, String)> {
    let words = match &fact {
        Fact::Opened(_) => {
            let asked = forge_contract::Query::Change {
                repo,
                n,
                page: first(),
            };
            match host.ask::<Forge>(asked).await.ok()? {
                forge_contract::Reply::Change { change, .. } => change.body,
                _ => return None,
            }
        }
        Fact::Commit(_, head) => {
            let asked = forge_contract::Query::Log {
                repo,
                from: forge_contract::Revision::Oid(head.clone()),
                exclude: None,
                page: first(),
            };
            match host.ask::<Forge>(asked).await.ok()? {
                forge_contract::Reply::Log { page, .. } => {
                    let commit = page.items.into_iter().next()?;
                    String::from_utf8_lossy(&commit.message).into_owned()
                }
                _ => return None,
            }
        }
        Fact::Review(_, id) => {
            let asked = forge_contract::Query::Review { repo, n, id: *id };
            match host.ask::<Forge>(asked).await.ok()? {
                forge_contract::Reply::Review { review, .. } => review.draft.body,
                _ => return None,
            }
        }
    };
    Some((fact, words))
}

pub async fn read_all(
    host: &Host,
    names: &mut Names,
    chain: &str,
    wanted: Vec<Fact>,
) -> Vec<(Fact, String)> {
    let mut changes: HashMap<String, Option<(String, u64)>> = HashMap::new();
    for fact in &wanted {
        if !changes.contains_key(fact.link()) {
            let change = forge_change(host, names, fact.link(), chain).await;
            changes.insert(fact.link().to_owned(), change);
        }
    }
    let reads = wanted.into_iter().filter_map(|fact| {
        let change = changes.get(fact.link())?.clone()?;
        Some(read(host, change, fact))
    });
    let found = futures::future::join_all(reads).await;
    found.into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    const CHANGE: &str = "duck://duckpond-725bcad1/@ducktape-industries/forge/programs/change/1490";
    const FORMER: &str = "duck://duckpond-725bcad1/forge/programs/change/1490";

    #[test]
    fn a_change_link_on_this_chain_names_the_program_it_spells_its_repo_and_number() {
        let here = |link| super::change_of(link, "duckpond-725bcad1");
        let change = |program: &str| Some((program.to_owned(), "programs".to_owned(), 1490));
        assert_eq!(here(CHANGE), change(forge::PROGRAM));
        assert_eq!(here(FORMER), change("forge"));
        assert_eq!(super::change_of(CHANGE, "elsewhere-00000000"), None);
    }
}
