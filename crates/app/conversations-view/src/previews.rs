//! A bare link, or one in a row the embedder supplies, reads as the label its program gives it
//! (`view::labels`), and what a bare link holds is read once (`link.read`) while it is shown.
use crate::Conversation;
use crate::linking::Drawing;
use conversations_contract::{Block, Mark, bare_links};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use view::Task;
use view::file_preview::{Preview, Shows, of_type};
use view::methods::{LinkAsk, LinkContent, LinkRead};
use view::prelude::*;

#[derive(Default)]
pub(crate) struct Previews {
    labels: view::labels::Labels,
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

impl Conversation {
    pub(crate) fn preview_labels(&self) -> BTreeMap<String, String> {
        self.previews.labels.by_link()
    }

    pub(crate) fn settle_previews(&mut self, cx: &mut Context<Self>) {
        let chain = self.session.chain_id.parse::<ducklink::ChainId>().ok();
        let mut labelled = Vec::new();
        let mut shown_links = BTreeSet::new();
        let mut embedded = BTreeSet::new();
        let mut linking_pages = BTreeSet::new();
        let mut drawing = Drawing::default();
        let unsealed = self.room_unsealed();
        let shown = self.on_screen();
        for row in shown.iter().flat_map(|shown| shown.rows()) {
            let embeds = crate::markup::embedded_in(self, &row.blocks, Some(&row.author));
            drawing.of(row, embeds.iter().map(|link| self.as_named_now(link)));
            if !unsealed {
                continue;
            }
            if crate::web_pages::links_a_page(row) {
                linking_pages.insert(row.seq);
            }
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
                        labelled.push(url.clone());
                    }
                }
            }
            for link in embeds {
                embedded.insert(link.clone());
                if !labelled.contains(&link) {
                    labelled.push(link);
                }
            }
        }
        let messages = self.fold(crate::Pane::Timeline);
        let made = messages
            .iter()
            .flat_map(|message| crate::ui::story::made(self, message));
        for link in made {
            drawing.tells(self.as_named_now(link));
            if !unsealed {
                continue;
            }
            embedded.insert(link.clone());
            if !labelled.contains(link) {
                labelled.push(link.clone());
            }
        }
        drop(shown);
        self.settle_linking(&drawing, cx);
        let mut named: BTreeSet<String> = labelled.iter().cloned().collect();
        let elsewhere = (self.thread_links().into_iter())
            .chain(self.linking_shown())
            .chain(self.hosted.links().map(str::to_owned));
        labelled.extend(elsewhere.filter(|link| named.insert(link.clone())));
        let chain_id = self.session.chain_id.clone();
        let one_read_for_every_link = labelled.len() as u64;
        self.previews.labels.show(
            &chain_id,
            labelled,
            one_read_for_every_link,
            cx,
            |chat: &mut Conversation| &mut chat.previews.labels,
        );
        self.settle_link_reads(shown_links, cx);
        self.settle_web_pages(linking_pages, cx);
        self.settle_linked(embedded, cx);
        self.settle_rooms();
        self.settle_quote_previews();
    }

    pub(crate) fn link_shown(&self, link: &str) -> Option<&LinkShown> {
        match self.previews.reads.get(link)? {
            LinkReading::Shown(_, shown) => Some(shown),
            LinkReading::Asking { .. } | LinkReading::Unread | LinkReading::Refused => None,
        }
    }

    pub(crate) fn preview_label(&self, link: &str) -> Option<&str> {
        self.previews.labels.label(link)
    }

    /// What the card of `link` is titled: none while its name or how it stands is on its way, so
    /// that the card's two lines come at once.
    pub(crate) fn card_title<'a>(&'a self, link: &'a str) -> Option<Cow<'a, str>> {
        let is_coming = self.room_seal_is_coming() || self.standing_is_coming(link);
        self.link_title(link).filter(|_| !is_coming)
    }

    pub(crate) fn link_title<'a>(&'a self, link: &'a str) -> Option<Cow<'a, str>> {
        self.previews.labels.title(link)
    }

    pub(crate) fn link_place(&self, link: &str) -> String {
        self.previews.labels.place(link)
    }

    pub(crate) fn link_reads(&self, link: &str) -> String {
        self.previews.labels.shown(link)
    }

    pub(crate) fn says_only_its_link(&self, said: &str, link: &str) -> bool {
        let is_its_address = said == link;
        is_its_address || said == self.link_reads(link)
    }

    pub(crate) fn bare_links<'a>(&self, blocks: &'a [Block]) -> Vec<&'a str> {
        bare_links(blocks, &|said, link| self.says_only_its_link(said, link))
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
        let shows = self.files().shows.unwrap_or_default();
        cx.land(
            async move { read_content(&host, asked, shows).await },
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

async fn read_content(
    host: &view::Host,
    link: String,
    shows: Shows,
) -> Result<LinkShown, view::host::Error> {
    let first = LinkAsk {
        link: link.clone(),
        offset: 0,
        limit: FIRST_READ,
    };
    let first = host.ask::<LinkRead>(first).await?;
    match probed(first, shows) {
        Probed::Shown(shown) => Ok(shown),
        Probed::Whole(limit) => {
            let whole = LinkAsk {
                link,
                offset: 0,
                limit,
            };
            Ok(shown(host.ask::<LinkRead>(whole).await?, shows))
        }
    }
}

fn probed(content: LinkContent, shows: Shows) -> Probed {
    let answered = (200..300).contains(&content.status);
    let kind = content.content_type.as_deref().unwrap_or_default();
    let picture = answered && of_type(kind, "", shows) == Preview::Picture;
    let fits = content.total.filter(|total| *total <= READ_MOST);
    match (answered, picture && content.next.is_some(), fits) {
        (false, _, _) => Probed::Shown(sized(&content)),
        (true, true, Some(total)) => Probed::Whole(total),
        (true, true, None) => Probed::Shown(sized(&content)),
        (true, false, _) => Probed::Shown(shown(content, shows)),
    }
}

fn shown(content: LinkContent, shows: Shows) -> LinkShown {
    let whole = content.next.is_none();
    let format = view::file_preview::drawn_format(&content.body, shows);
    let size = view::picture::picture_size(&content.body);
    if let (true, Some(format), Some(size)) = (whole, format, size) {
        let image = Arc::new(view::Image::from_bytes(format, content.body));
        return LinkShown::Picture { image, size };
    }
    let kind = content.content_type.as_deref().unwrap_or_default();
    let is_text = of_type(kind, "", shows) == Preview::Text;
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
