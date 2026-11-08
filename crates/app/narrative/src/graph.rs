//! A graph kept as rows: each distillant, leaf and episode its own row, beside the indexes a read
//! walks (terms, leaves under a distillant, children, roots, rules, tagged episodes). `Rows::of`
//! derives every row from a graph, so a save writes only the rows that changed.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{Error, ExecCtx, QueryCtx, wrong_state};
use memory::model::{Distillant, Episode, Graph, Leaf};
use memory::routing::RoutingTable;
use serde::Serialize;
use serde::de::DeserializeOwned;
use store::{Map, Set};

pub(crate) const DISTILLANTS: Map<(u64, String), String> = Map::new("d/");
pub(crate) const LEAVES: Map<(u64, String), String> = Map::new("l/");
pub(crate) const EPISODES: Map<(u64, String), String> = Map::new("e/");
pub(crate) const STREAM: Map<u64, Vec<String>> = Map::new("s/");
pub(crate) const TERMS: Set<(u64, String, String)> = Set::new("w/");
pub(crate) const UNDER: Set<(u64, String, String)> = Set::new("u/");
pub(crate) const CHILDREN: Set<(u64, String, String)> = Set::new("c/");
pub(crate) const ROOTS: Set<(u64, String)> = Set::new("r/");
pub(crate) const RULES: Set<(u64, String)> = Set::new("n/");
pub(crate) const TAGGED: Set<(u64, String, u64, String)> = Set::new("t/");

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Rows {
    pub(crate) distillants: BTreeMap<String, String>,
    pub(crate) leaves: BTreeMap<String, String>,
    pub(crate) episodes: BTreeMap<String, String>,
    pub(crate) stream: Vec<String>,
    pub(crate) terms: BTreeSet<(String, String)>,
    pub(crate) under: BTreeSet<(String, String)>,
    pub(crate) children: BTreeSet<(String, String)>,
    pub(crate) roots: BTreeSet<String>,
    pub(crate) rules: BTreeSet<String>,
    pub(crate) tagged: BTreeSet<(String, u64, String)>,
}

fn json<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value).expect("a graph's row is JSON")
}

pub(crate) fn parsed<T: DeserializeOwned>(row: &str) -> Result<T, Error> {
    serde_json::from_str(row)
        .map_err(|error| wrong_state(format!("a stored row is not the library's: {error}")))
}

impl Rows {
    pub(crate) fn of(graph: &Graph) -> Rows {
        let mut rows = Rows::default();
        for (id, distillant) in &graph.distillants {
            rows.distillants.insert(id.clone(), json(distillant));
            for parent in &distillant.parents {
                rows.children.insert((parent.clone(), id.clone()));
            }
            if distillant.parents.is_empty() {
                rows.roots.insert(id.clone());
            }
        }
        for (term, id) in RoutingTable::build(graph).entries() {
            if let Some(first) = term.split_whitespace().next() {
                rows.terms.insert((first.to_owned(), id.clone()));
            }
        }
        for (id, leaf) in &graph.leaves {
            rows.leaves.insert(id.clone(), json(leaf));
            for parent in &leaf.parents {
                rows.under.insert((parent.clone(), id.clone()));
            }
            if leaf.is_rule() {
                rows.rules.insert(id.clone());
            }
        }
        for episode in &graph.episodes {
            rows.episodes.insert(episode.id.clone(), json(episode));
            rows.stream.push(episode.id.clone());
            for tag in &episode.tags {
                rows.tagged
                    .insert((tag.clone(), episode.at, episode.id.clone()));
            }
        }
        rows
    }
}

/// An agent's whole graph and the rows it was read from; a graph never stored is the library's
/// seed, read from no rows.
pub(crate) fn load(ctx: &QueryCtx, agent: u64) -> Result<(Graph, Rows), Error> {
    let distillants = DISTILLANTS.scan(ctx, DISTILLANTS.prefix_of(&agent))?;
    if distillants.is_empty() {
        return Ok((Graph::seed(), Rows::default()));
    }
    let mut graph = Graph::default();
    for ((_, id), row) in distillants {
        graph.distillants.insert(id, parsed::<Distillant>(&row)?);
    }
    for ((_, id), row) in LEAVES.scan(ctx, LEAVES.prefix_of(&agent))? {
        graph.leaves.insert(id, parsed::<Leaf>(&row)?);
    }
    for id in STREAM.get(ctx, &agent)?.unwrap_or_default() {
        if let Some(row) = EPISODES.get(ctx, &(agent, id))? {
            graph.episodes.push(parsed::<Episode>(&row)?);
        }
    }
    let rows = Rows::of(&graph);
    Ok((graph, rows))
}

fn rows<K: Ord>(
    before: &BTreeMap<K, String>,
    after: &BTreeMap<K, String>,
    mut put: impl FnMut(&K, &String),
    mut remove: impl FnMut(&K),
) {
    for (key, row) in after {
        if before.get(key) != Some(row) {
            put(key, row);
        }
    }
    for key in before.keys() {
        if !after.contains_key(key) {
            remove(key);
        }
    }
}

fn members<K: Ord>(
    before: &BTreeSet<K>,
    after: &BTreeSet<K>,
    mut insert: impl FnMut(&K),
    mut remove: impl FnMut(&K),
) {
    for key in after.difference(before) {
        insert(key);
    }
    for key in before.difference(after) {
        remove(key);
    }
}

pub(crate) fn save(ctx: &ExecCtx, agent: u64, before: &Rows, graph: &Graph) {
    let after = Rows::of(graph);
    rows(
        &before.distillants,
        &after.distillants,
        |id, row| DISTILLANTS.put(ctx, &(agent, id.clone()), row),
        |id| DISTILLANTS.remove(ctx, &(agent, id.clone())),
    );
    rows(
        &before.leaves,
        &after.leaves,
        |id, row| LEAVES.put(ctx, &(agent, id.clone()), row),
        |id| LEAVES.remove(ctx, &(agent, id.clone())),
    );
    rows(
        &before.episodes,
        &after.episodes,
        |id, row| EPISODES.put(ctx, &(agent, id.clone()), row),
        |id| EPISODES.remove(ctx, &(agent, id.clone())),
    );
    if before.stream != after.stream {
        STREAM.put(ctx, &agent, &after.stream);
    }
    members(
        &before.terms,
        &after.terms,
        |(word, id)| TERMS.insert(ctx, &(agent, word.clone(), id.clone())),
        |(word, id)| TERMS.remove(ctx, &(agent, word.clone(), id.clone())),
    );
    members(
        &before.under,
        &after.under,
        |(parent, leaf)| UNDER.insert(ctx, &(agent, parent.clone(), leaf.clone())),
        |(parent, leaf)| UNDER.remove(ctx, &(agent, parent.clone(), leaf.clone())),
    );
    members(
        &before.children,
        &after.children,
        |(parent, child)| CHILDREN.insert(ctx, &(agent, parent.clone(), child.clone())),
        |(parent, child)| CHILDREN.remove(ctx, &(agent, parent.clone(), child.clone())),
    );
    members(
        &before.roots,
        &after.roots,
        |id| ROOTS.insert(ctx, &(agent, id.clone())),
        |id| ROOTS.remove(ctx, &(agent, id.clone())),
    );
    members(
        &before.rules,
        &after.rules,
        |id| RULES.insert(ctx, &(agent, id.clone())),
        |id| RULES.remove(ctx, &(agent, id.clone())),
    );
    members(
        &before.tagged,
        &after.tagged,
        |(tag, at, id)| TAGGED.insert(ctx, &(agent, tag.clone(), *at, id.clone())),
        |(tag, at, id)| TAGGED.remove(ctx, &(agent, tag.clone(), *at, id.clone())),
    );
}
