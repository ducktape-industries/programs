//! Destination-owned labels remain local to the current reader and visible references.
use crate::{Chat, Pane};
use chat::{Block, Mark};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use view::Task;
use view::methods::{Call, NamedChanges, NamedQuery};
use view::prelude::*;

type Paths = Vec<Vec<String>>;

#[derive(Default)]
pub(crate) struct Previews {
    sources: BTreeMap<String, Source>,
    following: BTreeMap<String, Task<()>>,
    schemas: crate::program_schema::Schemas,
}

#[derive(Default)]
struct Source {
    paths: Paths,
    labels: BTreeMap<Vec<String>, String>,
    reading: Option<Task<()>>,
    refresh: bool,
    revision: u64,
}

impl Chat {
    pub(crate) fn preview_labels(&self) -> BTreeMap<String, String> {
        self.previews
            .sources
            .iter()
            .flat_map(|(program, source)| {
                source.labels.iter().filter_map(move |(path, label)| {
                    let tail: Vec<_> = path.iter().map(String::as_str).collect();
                    let link = ducklink::mint(&self.session.chain_id, program, &tail)?;
                    Some((link, label.clone()))
                })
            })
            .collect()
    }

    pub(crate) fn settle_previews(&mut self, cx: &mut Context<Self>) {
        let chain = self.session.chain_id.parse::<ducklink::ChainId>().ok();
        let mut wanted: BTreeMap<String, BTreeSet<Vec<String>>> = BTreeMap::new();
        let sealed = self.room.as_ref().is_some_and(|room| self.sealed(&room.id));
        for row in [Pane::Timeline, Pane::Thread]
            .into_iter()
            .filter(|_| !sealed)
            .flat_map(|pane| self.shown(pane))
        {
            for block in &row.blocks {
                let Block::Paragraph(spans) = block else {
                    continue;
                };
                for span in spans {
                    if span.marks.contains(&Mark::Code) {
                        continue;
                    }
                    for mark in &span.marks {
                        let Mark::Link(url) = mark else { continue };
                        if span.text != *url {
                            continue;
                        }
                        let Ok(link) = ducklink::Link::parse(url) else {
                            continue;
                        };
                        if Some(link.chain) != chain {
                            continue;
                        }
                        wanted.entry(link.program).or_default().insert(link.tail);
                    }
                }
            }
        }
        self.previews
            .sources
            .retain(|program, _| wanted.contains_key(program));
        let mut follows: BTreeSet<_> = wanted.keys().cloned().collect();
        if !follows.is_empty() {
            follows.insert(programs::PROGRAM.to_owned());
        }
        self.previews
            .following
            .retain(|program, _| follows.contains(program));
        for (program, paths) in wanted {
            let paths: Paths = paths.into_iter().collect();
            let source = self.previews.sources.entry(program).or_default();
            if source.paths != paths {
                source
                    .labels
                    .retain(|path, _| paths.binary_search(path).is_ok());
                source.paths = paths;
                source.reading = None;
                source.refresh = true;
                source.revision = source.revision.wrapping_add(1);
            }
        }
        for program in follows {
            if self.previews.following.contains_key(&program) {
                continue;
            }
            let each = program.clone();
            let follow = cx.follow::<NamedChanges>(program.clone(), move |chat, change, cx| {
                if change.is_ok() {
                    for (program, source) in &mut chat.previews.sources {
                        let affected = each == programs::PROGRAM || *program == each;
                        if affected {
                            source.refresh = true;
                        }
                    }
                    cx.notify();
                }
            });
            self.previews.following.insert(program, follow);
        }
        let reading: Vec<_> = self
            .previews
            .sources
            .iter()
            .filter(|(_, source)| source.refresh && source.reading.is_none())
            .map(|(program, _)| program.clone())
            .collect();
        for program in reading {
            self.read_previews(program, cx);
        }
    }

    fn read_previews(&mut self, program: String, cx: &mut Context<Self>) {
        let Some(source) = self.previews.sources.get_mut(&program) else {
            return;
        };
        source.refresh = false;
        let paths = source.paths.clone();
        let revision = source.revision;
        let host = cx.host();
        let schemas = self.previews.schemas.clone();
        let target = program.clone();
        let limit = self.screenful() as u64;
        let keeping = program.clone();
        let task = cx.land(
            async move { Ok(read_labels(host, target, schemas, paths, limit).await) },
            move |chat, labels, cx| {
                let Some(source) = chat.previews.sources.get_mut(&program) else {
                    return;
                };
                source.reading = None;
                if source.revision == revision {
                    source.labels = labels.ok().flatten().unwrap_or_default();
                }
                cx.notify();
            },
        );
        if let Some(source) = self.previews.sources.get_mut(&keeping) {
            source.reading = Some(task);
        }
    }
}

async fn read_labels(
    host: view::Host,
    target: String,
    schemas: crate::program_schema::Schemas,
    paths: Paths,
    limit: u64,
) -> Option<BTreeMap<Vec<String>, String>> {
    let interface = crate::program_schema::read(&host, &target, &schemas)
        .await
        .ok()?;
    let mut after = serde_json::Value::Null;
    let mut labels = BTreeMap::new();
    let mut cursors = BTreeSet::new();
    loop {
        let query =
            json!({"link_previews": {"paths": paths, "page": {"after": after, "limit": limit}}});
        let body = interface.encode_query(&query).ok()?;
        let bytes = host
            .ask::<NamedQuery>(Call {
                target: target.clone(),
                body,
            })
            .await
            .ok()?;
        let reply = interface.decode_reply(&bytes).ok()?;
        let page = reply.get("link_previews")?;
        let items: Vec<(Vec<String>, Option<String>)> =
            serde_json::from_value(page.get("items")?.clone()).ok()?;
        labels.extend(
            items
                .into_iter()
                .filter_map(|(path, label)| label.map(|label| (path, label))),
        );
        after = page.get("next")?.clone();
        if after.is_null() {
            return Some(labels);
        }
        if !cursors.insert(after.to_string()) {
            return None;
        }
    }
}
