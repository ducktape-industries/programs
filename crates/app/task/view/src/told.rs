//! What was written with a linked change's steps, as the program that keeps the code describes a pushed
//! commit and a review. Neither ever changes, so the opened task holds it.
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use ::task_contract::{Happened, Step, What};
use forge_trait::{CHANGE_KIND, COMMIT_KIND, REVIEW_KIND, change_id, change_link, commit_id};
use resource_trait::{Part, What as Thing};
use view::prelude::*;
use view::renamed::Names;
use view::talk;

use crate::via::Via;
use crate::words::on_this_chain;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Fact {
    Commit(String, String),
    Review(String, u64),
}

impl Fact {
    fn link(&self) -> &str {
        match self {
            Fact::Commit(link, _) | Fact::Review(link, _) => link,
        }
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
        Happened::Pushed { head } => Some(Fact::Commit(link.clone(), head.clone())),
        Happened::Review { id, .. } => Some(Fact::Review(link.clone(), *id)),
        _ => None,
    }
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
            .filter(|fact| !self.words.contains_key(fact))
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

/// The change a link leads to, where `code` keeps it.
async fn change_there(
    host: &Host,
    names: &mut Names,
    (link, chain): (&str, &str),
    code: &str,
) -> Option<(String, u64)> {
    let link = on_this_chain(link, chain)?;
    let change = change_link(&link.tail)?;
    let is_there = names.same(host, &link.program, code).await.ok()?;
    is_there.then_some(change)
}

fn thing((repo, n): (String, u64), fact: &Fact) -> Thing {
    match fact {
        Fact::Commit(_, head) => Thing::Object {
            kind: COMMIT_KIND.to_owned(),
            id: commit_id(&repo, head),
            part: Vec::new(),
        },
        Fact::Review(_, id) => Thing::Object {
            kind: CHANGE_KIND.to_owned(),
            id: change_id(&repo, n),
            part: vec![Part {
                kind: REVIEW_KIND.to_owned(),
                id: id.to_string(),
            }],
        },
    }
}

async fn read(
    host: &Host,
    code: &str,
    change: (String, u64),
    fact: Fact,
) -> Option<(Fact, String)> {
    let described = talk::described(host, code, thing(change, &fact)).await;
    let label = described.ok()??.label?;
    Some((fact, label.title))
}

pub async fn read_all(
    host: &Host,
    names: &mut Names,
    chain: &str,
    wanted: Vec<Fact>,
) -> Vec<(Fact, String)> {
    let seated = host.seated(forge_trait::NAME).await;
    let Some(code) = seated.ok().flatten() else {
        return Vec::new();
    };
    let mut changes: HashMap<String, Option<(String, u64)>> = HashMap::new();
    for fact in &wanted {
        if !changes.contains_key(fact.link()) {
            let change = change_there(host, names, (fact.link(), chain), &code).await;
            changes.insert(fact.link().to_owned(), change);
        }
    }
    let reads = wanted.into_iter().filter_map(|fact| {
        let change = changes.get(fact.link())?.clone()?;
        Some(read(host, &code, change, fact))
    });
    let found = futures::future::join_all(reads).await;
    found.into_iter().flatten().collect()
}
