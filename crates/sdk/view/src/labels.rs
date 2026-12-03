//! The labels of the duck:// links a view shows: each program names its own links
//! (`store::labels`), and a link to a program without that query reads as its program and path.
use std::collections::{BTreeMap, BTreeSet};

use crate::methods::{Call, NamedChanges, NamedQuery};
use crate::schema;
use crate::{Context, Host, Task};

type Path = Vec<String>;

pub type Of<V> = fn(&mut V) -> &mut Labels;

/// What one program's labels read as.
#[derive(Debug, PartialEq, Eq)]
pub enum Read {
    /// The labels its `link_previews` gave.
    Labelled(BTreeMap<Path, String>),
    /// It answers no `link_previews`: each link reads as its program and path.
    Unlabelled,
    /// The read failed; it is asked again once the program changes or the reader does.
    Failed,
}

#[derive(Default)]
struct Source {
    paths: Vec<Path>,
    labels: BTreeMap<Path, String>,
    reading: Option<Task<()>>,
    refresh: bool,
    revision: u64,
}

/// The labels of the links one view shows on one chain, by program.
#[derive(Default)]
pub struct Labels {
    chain: String,
    limit: u64,
    sources: BTreeMap<String, Source>,
    following: BTreeMap<String, Task<()>>,
}

impl Labels {
    pub fn label(&self, link: &str) -> Option<&str> {
        let link = ducklink::Link::parse(link).ok()?;
        let on_this_chain = Some(link.chain) == self.chain.parse::<ducklink::ChainId>().ok();
        if !on_this_chain {
            return None;
        }
        let source = self.sources.get(&link.program)?;
        source.labels.get(&link.tail).map(String::as_str)
    }

    pub fn by_link(&self) -> BTreeMap<String, String> {
        self.sources
            .iter()
            .flat_map(|(program, source)| {
                source.labels.iter().filter_map(move |(path, label)| {
                    let tail: Vec<_> = path.iter().map(String::as_str).collect();
                    let link = ducklink::mint(&self.chain, program, &tail)?;
                    Some((link, label.clone()))
                })
            })
            .collect()
    }

    pub fn shown(&self, link: &str) -> String {
        if let Some(label) = self.label(link) {
            return label.to_owned();
        }
        match ducklink::Link::parse(link) {
            Ok(link) => program_path(&link.program, &link.tail),
            Err(_) => link.to_owned(),
        }
    }

    pub fn show<V: 'static>(
        &mut self,
        chain: &str,
        links: impl IntoIterator<Item = String>,
        limit: u64,
        cx: &mut Context<V>,
        of: Of<V>,
    ) {
        if self.chain != chain {
            self.sources.clear();
            self.following.clear();
            self.chain = chain.to_owned();
        }
        self.limit = limit.max(1);
        let on_chain = chain.parse::<ducklink::ChainId>().ok();
        let mut wanted: BTreeMap<String, BTreeSet<Path>> = BTreeMap::new();
        for link in links {
            let Ok(link) = ducklink::Link::parse(&link) else {
                continue;
            };
            let on_this_chain = Some(link.chain) == on_chain;
            if on_this_chain {
                wanted.entry(link.program).or_default().insert(link.tail);
            }
        }
        self.sources
            .retain(|program, _| wanted.contains_key(program));
        let mut follows: BTreeSet<_> = wanted.keys().cloned().collect();
        if !follows.is_empty() {
            follows.insert(programs_contract::PROGRAM.to_owned());
        }
        self.following
            .retain(|program, _| follows.contains(program));
        for (program, paths) in wanted {
            let paths: Vec<Path> = paths.into_iter().collect();
            let source = self.sources.entry(program).or_default();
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
            if self.following.contains_key(&program) {
                continue;
            }
            let each = program.clone();
            let follow = cx.follow::<NamedChanges>(program.clone(), move |view, change, cx| {
                let Ok(change) = change else { return };
                let redeployed = change.is_some() && each == programs_contract::PROGRAM;
                let labels = of(view);
                let affected: Vec<String> = labels
                    .sources
                    .keys()
                    .filter(|program| redeployed || **program == each)
                    .cloned()
                    .collect();
                for program in affected {
                    labels.refresh(program, cx, of);
                }
            });
            self.following.insert(program, follow);
        }
        let unread: Vec<_> = self
            .sources
            .iter()
            .filter(|(_, source)| source.refresh && source.reading.is_none())
            .map(|(program, _)| program.clone())
            .collect();
        for program in unread {
            self.read(program, cx, of);
        }
    }

    fn refresh<V: 'static>(&mut self, program: String, cx: &mut Context<V>, of: Of<V>) {
        let Some(source) = self.sources.get_mut(&program) else {
            return;
        };
        source.refresh = true;
        if source.reading.is_none() {
            self.read(program, cx, of);
        }
    }

    fn read<V: 'static>(&mut self, program: String, cx: &mut Context<V>, of: Of<V>) {
        let Some(source) = self.sources.get_mut(&program) else {
            return;
        };
        source.refresh = false;
        let paths = source.paths.clone();
        let revision = source.revision;
        let host = cx.host();
        let target = program.clone();
        let limit = self.limit;
        let landing = program.clone();
        let task = cx.land(
            async move { Ok(read(host, target, paths, limit).await) },
            move |view, read, cx| of(view).landed(landing, revision, read, cx, of),
        );
        if let Some(source) = self.sources.get_mut(&program) {
            source.reading = Some(task);
        }
    }

    fn landed<V: 'static>(
        &mut self,
        program: String,
        revision: u64,
        read: Result<Read, crate::host::Error>,
        cx: &mut Context<V>,
        of: Of<V>,
    ) {
        let Some(source) = self.sources.get_mut(&program) else {
            return;
        };
        if source.revision != revision {
            return;
        }
        source.reading = None;
        let labels = match read {
            Ok(Read::Labelled(labels)) => labels,
            Ok(Read::Unlabelled) => unlabelled(&program, &source.paths),
            Ok(Read::Failed) | Err(_) => BTreeMap::new(),
        };
        let labels_moved = source.labels != labels;
        source.labels = labels;
        let written_while_reading = source.refresh;
        if written_while_reading {
            self.read(program, cx, of);
        }
        if labels_moved {
            cx.notify();
        }
    }
}

async fn read(host: Host, target: String, paths: Vec<Path>, limit: u64) -> Read {
    let Ok(interface) = schema::read(&host, &target).await else {
        return Read::Failed;
    };
    let mut after = serde_json::Value::Null;
    let mut labels = BTreeMap::new();
    let mut cursors = BTreeSet::new();
    loop {
        let query = ::store::labels::query(&paths, &after, limit);
        let Ok(body) = interface.encode_query(&query) else {
            return Read::Unlabelled;
        };
        let asked = host.ask::<NamedQuery>(Call {
            target: target.clone(),
            body,
        });
        let Ok(bytes) = asked.await else {
            return Read::Failed;
        };
        let Some((items, next)) = interface
            .decode_reply(&bytes)
            .ok()
            .and_then(|reply| ::store::labels::page(&reply))
        else {
            return Read::Failed;
        };
        labels.extend(
            items
                .into_iter()
                .filter_map(|(path, label)| label.map(|label| (path, label))),
        );
        if next.is_null() {
            return Read::Labelled(labels);
        }
        if !cursors.insert(next.to_string()) {
            return Read::Failed;
        }
        after = next;
    }
}

fn unlabelled(program: &str, paths: &[Path]) -> BTreeMap<Path, String> {
    paths
        .iter()
        .map(|path| (path.clone(), program_path(program, path)))
        .collect()
}

fn program_path(program: &str, path: &[String]) -> String {
    format!("{program} · {}", path.join("/"))
}

#[cfg(test)]
pub(crate) mod tests;
