//! Reading a graph a node at a time: `search` loads only the distillants a text's words route to
//! (with their leaves and recent episodes) and runs the library's projection over them; `open`
//! loads one node, its leaves and children. Neither reads the whole graph.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{Error, QueryCtx};
use memory::belief;
use memory::model::{Distillant, Episode, Graph, Leaf};
use memory::projection::{self, EPISODE_RECALL_CAP, PER_MIDPOINT_CAP, RULES, TOTAL_LEAF_CAP};
use memory::routing::normalize;

use crate::graph::{
    CHILDREN, DISTILLANTS, EPISODES, LEAVES, ROOTS, RULES as RULE_ROWS, TAGGED, TERMS, UNDER,
    parsed,
};
use crate::{Entry, EpisodeLine, Found, FoundDistillant, LeafLine, Opened};

fn now(ctx: &QueryCtx) -> u64 {
    ctx.env().time / 1000
}

fn distillant(ctx: &QueryCtx, agent: u64, id: &str) -> Result<Option<Distillant>, Error> {
    DISTILLANTS
        .get(ctx, &(agent, id.to_owned()))?
        .map(|row| parsed(&row))
        .transpose()
}

fn leaf(ctx: &QueryCtx, agent: u64, id: &str) -> Result<Option<Leaf>, Error> {
    LEAVES
        .get(ctx, &(agent, id.to_owned()))?
        .map(|row| parsed(&row))
        .transpose()
}

fn leaves_under(ctx: &QueryCtx, agent: u64, id: &str) -> Result<Vec<Leaf>, Error> {
    let mut leaves = Vec::new();
    for (_, _, leaf_id) in UNDER.scan(ctx, UNDER.prefix_of(&(agent, id.to_owned())))? {
        leaves.extend(leaf(ctx, agent, &leaf_id)?);
    }
    Ok(leaves)
}

fn recent(ctx: &QueryCtx, agent: u64, tag: &str, most: u64) -> Result<Vec<Episode>, Error> {
    let mut episodes = Vec::new();
    let tagged = TAGGED
        .prefix_of(&(agent, tag.to_owned()))
        .reverse()
        .limit(most);
    for (_, _, _, id) in TAGGED.scan(ctx, tagged)? {
        if let Some(row) = EPISODES.get(ctx, &(agent, id))? {
            episodes.push(parsed::<Episode>(&row)?);
        }
    }
    Ok(episodes)
}

fn leaf_line(leaf: &Leaf) -> LeafLine {
    let kind = match leaf.is_withdrawn_rule() {
        true => "withdrawn rule".to_owned(),
        false => leaf.species().name().to_owned(),
    };
    LeafLine {
        id: leaf.id.clone(),
        kind,
        text: leaf.text.clone(),
        noted: leaf.occurred_at.unwrap_or(leaf.updated_at),
    }
}

fn episode_line(episode: &Episode) -> EpisodeLine {
    EpisodeLine {
        id: episode.id.clone(),
        text: episode.text.clone(),
        at: episode.event_at(),
    }
}

pub(crate) fn search(
    ctx: &QueryCtx,
    agent: u64,
    text: &str,
    limit: Option<u64>,
    after: Option<u64>,
) -> Result<Found, Error> {
    let words: BTreeSet<String> = normalize(text)
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let mut graph = Graph::default();
    let mut episodes: BTreeMap<(u64, String), Episode> = BTreeMap::new();
    for word in words {
        for (_, _, id) in TERMS.scan(ctx, TERMS.prefix_of(&(agent, word)))? {
            if graph.distillants.contains_key(&id) {
                continue;
            }
            let Some(found) = distillant(ctx, agent, &id)? else {
                continue;
            };
            for leaf in leaves_under(ctx, agent, &id)? {
                graph.leaves.insert(leaf.id.clone(), leaf);
            }
            for episode in recent(ctx, agent, &id, EPISODE_RECALL_CAP as u64)? {
                episodes.insert((episode.at, episode.id.clone()), episode);
            }
            graph.distillants.insert(id, found);
        }
    }
    graph.episodes = episodes.into_values().collect();
    let shown = after.unwrap_or(0);
    let limit = limit.unwrap_or(TOTAL_LEAF_CAP as u64);
    let cap = shown.saturating_add(limit);
    let projected =
        projection::project_with_caps(&graph, text, now(ctx), PER_MIDPOINT_CAP, cap as usize);
    let mut counted = 0u64;
    let mut distillants = Vec::new();
    for opened in &projected.opened {
        let mut leaves = Vec::new();
        for id in &opened.leaf_ids {
            counted += 1;
            let unshown = counted > shown;
            if let Some(leaf) = graph.leaves.get(id).filter(|_| unshown) {
                leaves.push(leaf_line(leaf));
            }
        }
        let headline = graph
            .distillants
            .get(&opened.distillant_id)
            .map(Distillant::headline)
            .unwrap_or_default();
        if !leaves.is_empty() {
            distillants.push(FoundDistillant {
                id: opened.distillant_id.clone(),
                headline,
                leaves,
            });
        }
    }
    let first_page = shown == 0;
    let episodes = match first_page {
        true => projected
            .episodes
            .iter()
            .filter_map(|id| graph.episodes.iter().find(|episode| episode.id == *id))
            .map(episode_line)
            .collect(),
        false => Vec::new(),
    };
    let filled = counted >= cap;
    Ok(Found {
        distillants,
        episodes,
        next: filled.then_some(cap),
    })
}

fn page(entries: Vec<Entry>, shown: u64, limit: u64) -> (Vec<Entry>, Option<u64>) {
    let total = entries.len() as u64;
    let end = shown.saturating_add(limit);
    let paged = entries
        .into_iter()
        .skip(shown as usize)
        .take(limit as usize)
        .collect();
    (paged, (end < total).then_some(end))
}

fn child(ctx: &QueryCtx, agent: u64, id: &str) -> Result<Option<Entry>, Error> {
    Ok(distillant(ctx, agent, id)?.map(|found| Entry::Child {
        id: found.id.clone(),
        headline: found.headline(),
    }))
}

pub(crate) fn open(
    ctx: &QueryCtx,
    agent: u64,
    id: &str,
    limit: Option<u64>,
    after: Option<u64>,
) -> Result<Option<Opened>, Error> {
    let shown = after.unwrap_or(0);
    let limit = limit.unwrap_or(TOTAL_LEAF_CAP as u64);
    if id.is_empty() {
        let mut entries = Vec::new();
        for (_, root) in ROOTS.scan(ctx, ROOTS.prefix_of(&agent))? {
            entries.extend(child(ctx, agent, &root)?);
        }
        entries.push(Entry::Child {
            id: RULES.to_owned(),
            headline: projection::RULES_FRAMING.to_owned(),
        });
        let (entries, next) = page(entries, shown, limit);
        return Ok(Some(Opened {
            id: String::new(),
            headline: "the roots of this memory".to_owned(),
            parents: Vec::new(),
            entries,
            events: Vec::new(),
            next,
        }));
    }
    if id == RULES {
        let mut entries = Vec::new();
        for (_, rule) in RULE_ROWS.scan(ctx, RULE_ROWS.prefix_of(&agent))? {
            entries.extend(leaf(ctx, agent, &rule)?.map(|rule| Entry::Leaf(leaf_line(&rule))));
        }
        let (entries, next) = page(entries, shown, limit);
        return Ok(Some(Opened {
            id: RULES.to_owned(),
            headline: projection::RULES_FRAMING.to_owned(),
            parents: Vec::new(),
            entries,
            events: Vec::new(),
            next,
        }));
    }
    let Some(node) = distillant(ctx, agent, id)? else {
        return Ok(None);
    };
    let at = now(ctx);
    let mut leaves = leaves_under(ctx, agent, id)?;
    leaves.sort_by(|a, b| {
        belief::score(b, at)
            .partial_cmp(&belief::score(a, at))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut entries: Vec<Entry> = leaves
        .iter()
        .map(|leaf| Entry::Leaf(leaf_line(leaf)))
        .collect();
    for (_, _, child_id) in CHILDREN.scan(ctx, CHILDREN.prefix_of(&(agent, id.to_owned())))? {
        entries.extend(child(ctx, agent, &child_id)?);
    }
    let events = match shown == 0 {
        true => recent(ctx, agent, id, limit)?
            .iter()
            .rev()
            .map(episode_line)
            .collect(),
        false => Vec::new(),
    };
    let (entries, next) = page(entries, shown, limit);
    Ok(Some(Opened {
        id: node.id.clone(),
        headline: node.headline(),
        parents: node.parents.clone(),
        entries,
        events,
        next,
    }))
}
