//! Destination-owned labels remain local to the current reader and visible references, and what
//! a bare link holds is read once (`link.read`) for as long as it is shown.
use crate::{Chat, Pane};
use conversations::{Block, Mark};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use view::Task;
use view::methods::{Call, LinkAsk, LinkContent, LinkRead, NamedChanges, NamedQuery};
use view::prelude::*;

type Paths = Vec<Vec<String>>;

#[derive(Default)]
pub(crate) struct Previews {
    sources: BTreeMap<String, Source>,
    following: BTreeMap<String, Task<()>>,
    schemas: crate::program_schema::Schemas,
    reads: BTreeMap<String, LinkReading>,
    reads_landed: u64,
}

/// Where the read of one shown link stands.
enum LinkReading {
    /// Its read is out.
    Asking { _read: Task<()> },
    /// It read as the `reads_landed`th read to land, and this is what it shows.
    Shown(u64, LinkShown),
    /// It names nothing the host reads off chain.
    Unread,
    /// Its read was refused for now; it is asked again once the session changes.
    Refused,
}

/// What a link's content shows under its message.
#[derive(Clone)]
pub(crate) enum LinkShown {
    /// A picture, whole, at its natural size.
    Picture {
        image: Arc<view::Image>,
        size: (u32, u32),
    },
    /// Text, whole or as far as one read went.
    Text(String),
    /// Anything else: how it answered, its type and its size.
    Sized {
        status: u16,
        content_type: Option<String>,
        total: Option<u64>,
    },
}

const FIRST_READ: u64 = 4096;
const READ_MOST: u64 = 16 << 20;

/// What a link's first read says to do next.
enum Probed {
    /// Read the picture whole: this many bytes.
    Whole(u64),
    /// Show this; nothing more is read.
    Shown(LinkShown),
}

/// What a program's labels read as.
enum Labels {
    /// The labels its `link_previews` gave.
    Read(BTreeMap<Vec<String>, String>),
    /// It has no `link_previews`: each link is labelled by the program and its path.
    Unlabelled,
    /// The read failed.
    Failed,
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
        let mut shown_links = BTreeSet::new();
        let sealed = self.room.as_ref().is_some_and(|room| self.sealed(&room.id));
        for row in [Pane::Timeline, Pane::Thread]
            .into_iter()
            .filter(|_| !sealed)
            .flat_map(|pane| self.shown(pane))
        {
            let carded = !crate::markup::embeds_links(Some(&row.author), self.host_draws_embeds);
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
                        if carded {
                            shown_links.insert(url.clone());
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
                let Ok(change) = change else { return };
                let deployed = change.is_some() && each == programs::PROGRAM;
                let affected: Vec<String> = chat
                    .previews
                    .sources
                    .keys()
                    .filter(|program| deployed || **program == each)
                    .cloned()
                    .collect();
                for program in affected {
                    chat.refresh_previews(program, cx);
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
        self.settle_link_reads(shown_links, cx);
    }

    pub(crate) fn link_shown(&self, link: &str) -> Option<&LinkShown> {
        match self.previews.reads.get(link)? {
            LinkReading::Shown(_, shown) => Some(shown),
            LinkReading::Asking { .. } | LinkReading::Unread | LinkReading::Refused => None,
        }
    }

    pub(crate) fn link_seen(&self, link: &str) -> Option<u64> {
        match self.previews.reads.get(link)? {
            LinkReading::Shown(landed, _) => Some(*landed),
            LinkReading::Asking { .. } | LinkReading::Unread | LinkReading::Refused => None,
        }
    }

    fn settle_link_reads(&mut self, links: BTreeSet<String>, cx: &mut Context<Self>) {
        self.previews.reads.retain(|link, _| links.contains(link));
        if !self.host_reads_links {
            return;
        }
        for link in links {
            let read_or_reading = self.previews.reads.contains_key(&link);
            if read_or_reading {
                continue;
            }
            let task = self.read_link(link.clone(), cx);
            self.previews
                .reads
                .insert(link, LinkReading::Asking { _read: task });
        }
    }

    fn read_link(&self, link: String, cx: &mut Context<Self>) -> Task<()> {
        let host = cx.host();
        let asked = link.clone();
        cx.land(
            async move { read_content(&host, asked).await },
            move |chat, read, cx| {
                chat.previews.reads_landed += 1;
                let reading = match read {
                    Ok(shown) => LinkReading::Shown(chat.previews.reads_landed, shown),
                    Err(refusal) if lasting(&refusal) => LinkReading::Unread,
                    Err(_) => LinkReading::Refused,
                };
                if let Some(held) = chat.previews.reads.get_mut(&link) {
                    *held = reading;
                }
                cx.notify();
            },
        )
    }

    fn refresh_previews(&mut self, program: String, cx: &mut Context<Self>) {
        let Some(source) = self.previews.sources.get_mut(&program) else {
            return;
        };
        source.refresh = true;
        if source.reading.is_none() {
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
                if source.revision != revision {
                    return;
                }
                source.reading = None;
                let labels = match labels {
                    Ok(Labels::Read(labels)) => labels,
                    Ok(Labels::Unlabelled) => unlabelled(&program, &source.paths),
                    Ok(Labels::Failed) | Err(_) => BTreeMap::new(),
                };
                let labels_moved = source.labels != labels;
                source.labels = labels;
                let written_while_reading = source.refresh;
                if written_while_reading {
                    chat.read_previews(program, cx);
                }
                if labels_moved {
                    cx.notify();
                }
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
) -> Labels {
    let Ok(interface) = crate::program_schema::read(&host, &target, &schemas).await else {
        return Labels::Failed;
    };
    let mut after = serde_json::Value::Null;
    let mut labels = BTreeMap::new();
    let mut cursors = BTreeSet::new();
    loop {
        let query =
            json!({"link_previews": {"paths": paths, "page": {"after": after, "limit": limit}}});
        let Ok(body) = interface.encode_query(&query) else {
            return Labels::Unlabelled;
        };
        let Some((items, next)) = labels_page(&host, &target, &interface, body).await else {
            return Labels::Failed;
        };
        labels.extend(
            items
                .into_iter()
                .filter_map(|(path, label)| label.map(|label| (path, label))),
        );
        after = next;
        if after.is_null() {
            return Labels::Read(labels);
        }
        if !cursors.insert(after.to_string()) {
            return Labels::Failed;
        }
    }
}

type LabelsPage = (Vec<(Vec<String>, Option<String>)>, serde_json::Value);

async fn labels_page(
    host: &view::Host,
    target: &str,
    interface: &borsh_json::Interface,
    body: Vec<u8>,
) -> Option<LabelsPage> {
    let bytes = host
        .ask::<NamedQuery>(Call {
            target: target.to_owned(),
            body,
        })
        .await
        .ok()?;
    let reply = interface.decode_reply(&bytes).ok()?;
    let page = reply.get("link_previews")?;
    let items = serde_json::from_value(page.get("items")?.clone()).ok()?;
    Some((items, page.get("next")?.clone()))
}

fn unlabelled(program: &str, paths: &Paths) -> BTreeMap<Vec<String>, String> {
    paths
        .iter()
        .map(|path| (path.clone(), format!("{program} · {}", path.join("/"))))
        .collect()
}

pub(crate) fn bare_links(blocks: &[Block]) -> Vec<&str> {
    let mut links: Vec<&str> = Vec::new();
    for block in blocks {
        let Block::Paragraph(spans) = block else {
            continue;
        };
        for span in spans
            .iter()
            .filter(|span| !span.marks.contains(&Mark::Code))
        {
            for mark in &span.marks {
                let Mark::Link(url) = mark else { continue };
                let bare = span.text == *url;
                let first = !links.contains(&url.as_str());
                if bare && first {
                    links.push(url);
                }
            }
        }
    }
    links
}

impl Previews {
    pub(crate) fn forget_refused(&mut self) {
        self.reads
            .retain(|_, reading| !matches!(reading, LinkReading::Refused));
    }
}

fn lasting(refusal: &view::host::Error) -> bool {
    use view::methods::refusal::{MALFORMED_REQUEST, UNKNOWN_REQUEST};
    [MALFORMED_REQUEST, UNKNOWN_REQUEST].contains(&refusal.code.as_str())
}

async fn read_content(host: &view::Host, link: String) -> Result<LinkShown, view::host::Error> {
    let first = LinkAsk {
        link: link.clone(),
        offset: 0,
        limit: FIRST_READ,
    };
    let first = host.ask::<LinkRead>(first).await?;
    match probed(first) {
        Probed::Shown(shown) => Ok(shown),
        Probed::Whole(limit) => {
            let whole = LinkAsk {
                link,
                offset: 0,
                limit,
            };
            Ok(shown(host.ask::<LinkRead>(whole).await?))
        }
    }
}

fn probed(content: LinkContent) -> Probed {
    let answered = (200..300).contains(&content.status);
    let kind = content.content_type.as_deref().unwrap_or_default();
    let picture = answered && kind.starts_with("image/");
    let fits = content.total.filter(|total| *total <= READ_MOST);
    match (answered, picture && content.next.is_some(), fits) {
        (false, _, _) => Probed::Shown(sized(&content)),
        (true, true, Some(total)) => Probed::Whole(total),
        (true, true, None) => Probed::Shown(sized(&content)),
        (true, false, _) => Probed::Shown(shown(content)),
    }
}

fn shown(content: LinkContent) -> LinkShown {
    let whole = content.next.is_none();
    let format = view::picture::picture_format(&content.body);
    let size = view::picture::picture_size(&content.body);
    if let (true, Some(format), Some(size)) = (whole, format, size) {
        let image = Arc::new(view::Image::from_bytes(format, content.body));
        return LinkShown::Picture { image, size };
    }
    let is_text = content
        .content_type
        .as_deref()
        .is_some_and(|kind| kind.starts_with("text/"));
    let text = is_text
        .then(|| crate::snippets::text(&content.body))
        .flatten();
    match text {
        Some(text) => LinkShown::Text(crate::snippets::preview(&text)),
        None => sized(&content),
    }
}

fn sized(content: &LinkContent) -> LinkShown {
    LinkShown::Sized {
        status: content.status,
        content_type: content.content_type.clone(),
        total: content.total,
    }
}

#[cfg(test)]
mod tests;
