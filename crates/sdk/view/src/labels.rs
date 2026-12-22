//! What each program says of its own duck:// links a view shows: their labels (`store::labels`), a
//! link to a program without that query reading as its program and path, and how the things they
//! name stand (`store::standings`), where a program without that query says nothing.
use std::collections::{BTreeMap, BTreeSet};

use serde::de::DeserializeOwned;

use crate::methods::{Call, NamedChanges, NamedQuery};
use crate::schema;
use crate::{Context, Host, Task};

type Path = Vec<String>;

pub type Of<V, Q = Named> = fn(&mut V) -> &mut Links<Q>;

pub type Labels = Links<Named>;

pub type Standings = Links<Stands>;

/// One question every program answers of its own links, a page at a time.
pub trait Question: 'static {
    type Answer: Clone + PartialEq + DeserializeOwned + 'static;

    const QUERY: &'static str;

    fn unasked(program: &str, path: &[String]) -> Option<Self::Answer>;
}

/// What a link reads as: `link_previews`.
pub enum Named {}

impl Question for Named {
    type Answer = String;

    const QUERY: &'static str = ::store::labels::QUERY;

    fn unasked(program: &str, path: &[String]) -> Option<String> {
        Some(program_path(program, path))
    }
}

/// How what a link names stands now: `link_standings`.
pub enum Stands {}

impl Question for Stands {
    type Answer = ::store::standings::Standing;

    const QUERY: &'static str = ::store::standings::QUERY;

    fn unasked(_: &str, _: &[String]) -> Option<Self::Answer> {
        None
    }
}

/// What one program's links read as.
#[derive(Debug, PartialEq, Eq)]
pub enum Read<T> {
    /// What its answers gave.
    Answered(BTreeMap<Path, T>),
    /// It has no such query.
    Unasked,
    /// The read failed; it is asked again once the program changes or the reader does.
    Failed,
}

struct Source<T> {
    paths: Vec<Path>,
    answers: BTreeMap<Path, T>,
    reading: Option<Task<()>>,
    refresh: bool,
    revision: u64,
}

impl<T> Default for Source<T> {
    fn default() -> Self {
        Source {
            paths: Vec::new(),
            answers: BTreeMap::new(),
            reading: None,
            refresh: false,
            revision: 0,
        }
    }
}

/// What the links one view shows on one chain read as, by program.
pub struct Links<Q: Question> {
    chain: String,
    limit: u64,
    sources: BTreeMap<String, Source<Q::Answer>>,
    following: BTreeMap<String, Task<()>>,
}

impl<Q: Question> Default for Links<Q> {
    fn default() -> Self {
        Links {
            chain: String::new(),
            limit: 0,
            sources: BTreeMap::new(),
            following: BTreeMap::new(),
        }
    }
}

impl Links<Named> {
    pub fn label(&self, link: &str) -> Option<&str> {
        self.answer(link).map(String::as_str)
    }

    pub fn by_link(&self) -> BTreeMap<String, String> {
        self.sources
            .iter()
            .flat_map(|(program, source)| {
                source.answers.iter().filter_map(move |(path, label)| {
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
}

impl<Q: Question> Links<Q> {
    pub fn answer(&self, link: &str) -> Option<&Q::Answer> {
        let link = ducklink::Link::parse(link).ok()?;
        let on_this_chain = Some(link.chain) == self.chain.parse::<ducklink::ChainId>().ok();
        if !on_this_chain {
            return None;
        }
        let source = self.sources.get(&link.program)?;
        source.answers.get(&link.tail)
    }

    pub fn show<V: 'static>(
        &mut self,
        chain: &str,
        links: impl IntoIterator<Item = String>,
        limit: u64,
        cx: &mut Context<V>,
        of: Of<V, Q>,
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
                    .answers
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
                let links = of(view);
                let affected: Vec<String> = links
                    .sources
                    .keys()
                    .filter(|program| redeployed || **program == each)
                    .cloned()
                    .collect();
                for program in affected {
                    links.refresh(program, cx, of);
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

    fn refresh<V: 'static>(&mut self, program: String, cx: &mut Context<V>, of: Of<V, Q>) {
        let Some(source) = self.sources.get_mut(&program) else {
            return;
        };
        source.refresh = true;
        if source.reading.is_none() {
            self.read(program, cx, of);
        }
    }

    fn read<V: 'static>(&mut self, program: String, cx: &mut Context<V>, of: Of<V, Q>) {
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
            async move { Ok(read::<Q>(host, target, paths, limit).await) },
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
        read: Result<Read<Q::Answer>, crate::host::Error>,
        cx: &mut Context<V>,
        of: Of<V, Q>,
    ) {
        let Some(source) = self.sources.get_mut(&program) else {
            return;
        };
        if source.revision != revision {
            return;
        }
        source.reading = None;
        let answers = match read {
            Ok(Read::Answered(answers)) => Some(answers),
            Ok(Read::Unasked) => Some(unasked::<Q>(&program, &source.paths)),
            Ok(Read::Failed) | Err(_) => None,
        };
        let answers_moved = (answers.as_ref()).is_some_and(|answers| source.answers != *answers);
        if let Some(answers) = answers {
            source.answers = answers;
        }
        let written_while_reading = source.refresh;
        if written_while_reading {
            self.read(program, cx, of);
        }
        if answers_moved {
            cx.notify();
        }
    }
}

async fn read<Q: Question>(
    host: Host,
    target: String,
    paths: Vec<Path>,
    limit: u64,
) -> Read<Q::Answer> {
    let Ok(interface) = schema::read(&host, &target).await else {
        return Read::Failed;
    };
    let mut after = serde_json::Value::Null;
    let mut answers = BTreeMap::new();
    let mut cursors = BTreeSet::new();
    loop {
        let query = ::store::labels::query(Q::QUERY, &paths, &after, limit);
        let Ok(body) = interface.encode_query(&query) else {
            return Read::Unasked;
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
            .and_then(|reply| ::store::labels::page::<Q::Answer>(Q::QUERY, &reply))
        else {
            return Read::Failed;
        };
        answers.extend(
            items
                .into_iter()
                .filter_map(|(path, answer)| answer.map(|answer| (path, answer))),
        );
        if next.is_null() {
            return Read::Answered(answers);
        }
        if !cursors.insert(next.to_string()) {
            return Read::Failed;
        }
        after = next;
    }
}

fn unasked<Q: Question>(program: &str, paths: &[Path]) -> BTreeMap<Path, Q::Answer> {
    paths
        .iter()
        .filter_map(|path| Some((path.clone(), Q::unasked(program, path)?)))
        .collect()
}

fn program_path(program: &str, path: &[String]) -> String {
    format!("{program} · {}", path.join("/"))
}

#[cfg(test)]
pub(crate) mod tests;
