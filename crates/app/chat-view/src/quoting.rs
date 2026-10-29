//! Message references retain no source text; previews are reader-scoped query results.
use std::collections::{BTreeMap, BTreeSet};

use chat::{Block, Mark, MsgRow, Span, ask};
use view::design::Ladder;
use view::methods::Change;
use view::prelude::*;
use view::{FontWeight, Rems};

use crate::{Chat, Pane, composer::Target, links};

#[derive(Default)]
pub(crate) struct Quotes {
    wanted: Vec<(String, u64)>,
    rows: BTreeMap<(String, u64), Option<MsgRow>>,
    generation: u64,
    pending: bool,
    refresh: bool,
    open: BTreeSet<String>,
}

const QUOTE_SHUT_THREE_LINES: Rems = design::rem(64.);

pub(crate) const QUOTED_SOURCE: &str = "-quoted-source";

impl Quotes {
    pub(crate) fn clear(&mut self) {
        self.invalidate();
        self.rows.clear();
        self.wanted.clear();
    }

    fn invalidate(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.pending = false;
        self.refresh = true;
    }
}

pub(crate) fn block(link: &str) -> Block {
    Block::Quote(vec![Span {
        text: "Quoted message".into(),
        marks: vec![Mark::Link(link.into())],
    }])
}

pub(crate) fn card(
    chat: &Chat,
    key: &str,
    quoted: (String, Option<&MsgRow>),
    body: Vec<AnyElement>,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let (link, row) = quoted;
    let source = match row {
        Some(row) => chat
            .names
            .ready()
            .map(|names| names.author(&row.author).to_string())
            .unwrap_or_default(),
        None => "Quoted message · unavailable".to_owned(),
    };
    let open = chat.quote_open(key);
    let opens = cx.listener(move |chat, _: &ClickEvent, _, cx| chat.open_pressed(link.clone(), cx));
    let toggled = key.to_owned();
    let toggle =
        cx.listener(move |chat, _: &ClickEvent, _, cx| chat.toggle_quote(toggled.clone(), cx));
    let said = match open {
        true => "Show less",
        false => "Show all",
    };
    let more = (!body.is_empty()).then(|| {
        design::button(format!("{key}-more"), said, ladder, theme, toggle)
            .kind(design::Kind::Quiet)
            .small()
    });
    let header = div()
        .id(format!("{key}-source"))
        .role(view::Role::Link)
        .aria_label(format!("Open the quoted message by {source}"))
        .focusable()
        .consumes_keys(["enter", "space"])
        .cursor_pointer()
        .font_weight(FontWeight::MEDIUM)
        .underline()
        .child(source)
        .on_click(opens)
        .consumes_click();
    let body = div()
        .id(format!("{key}-quoted"))
        .flex()
        .flex_col()
        .gap_1()
        .when(!open, |body| {
            body.max_h(QUOTE_SHUT_THREE_LINES).overflow_hidden()
        })
        .children(body);
    div()
        .id(key.to_owned())
        .flex()
        .flex_col()
        .gap_1()
        .border_l_2()
        .border_color(theme.border_strong)
        .pl_2()
        .text_color(theme.muted)
        .child(header)
        .child(body)
        .children(more)
        .into_any_element()
}

impl Chat {
    pub(crate) fn quoted(&self, within: &str, spans: &[Span]) -> Option<(String, Option<&MsgRow>)> {
        if within.contains(QUOTED_SOURCE) {
            return None;
        }
        let [Span { marks, .. }] = spans else {
            return None;
        };
        let [Mark::Link(link)] = marks.as_slice() else {
            return None;
        };
        let source = links::room_route(&self.session.chain_id, link)?;
        let row = self.quotes.rows.get(&source)?;
        Some((link.clone(), row.as_ref()))
    }

    pub(crate) fn quote_open(&self, key: &str) -> bool {
        self.quotes.open.contains(key)
    }

    pub(crate) fn quotes_seen(
        &self,
        message_id: &str,
        blocks: &[Block],
    ) -> (Vec<Option<MsgRow>>, Vec<String>) {
        let rows = blocks
            .iter()
            .filter_map(|block| match block {
                Block::Quote(spans) => self.quoted("", spans),
                _ => None,
            })
            .map(|(_, row)| row.cloned())
            .collect();
        let under = format!("chat-message-{message_id}-");
        let open = self
            .quotes
            .open
            .iter()
            .filter(|key| key.starts_with(&under))
            .cloned()
            .collect();
        (rows, open)
    }

    pub(crate) fn toggle_quote(&mut self, key: String, cx: &mut Context<Self>) {
        if !self.quotes.open.remove(&key) {
            self.quotes.open.insert(key);
        }
        cx.notify();
    }

    pub(crate) fn copy_quote(&mut self, seq: u64, cx: &mut Context<Self>) {
        if let Some(link) = self.message_link(seq) {
            self.close_menu();
            self.copy_text(format!("> [Quoted message]({link})"), "message quote", cx);
        }
    }

    pub(crate) fn may_quote(&self, pane: Pane, seq: u64) -> bool {
        self.shown(pane)
            .any(|row| row.seq == seq && !row.deleted && row.seq != 0)
    }

    pub(crate) fn quote_message(
        &mut self,
        pane: Pane,
        seq: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.may_quote(pane, seq) {
            return;
        }
        let channel = self.room_id();
        let Some(link) = links::channel_link(&self.session.chain_id, &channel, Some(seq)) else {
            return;
        };
        let thread = match pane {
            Pane::Timeline => None,
            Pane::Thread => self
                .room
                .as_ref()
                .and_then(|room| room.thread.as_ref())
                .map(|thread| thread.root),
        };
        let key = Target::Post { channel, thread }.key();
        let draft = self.drafts.entry(key.clone()).or_default();
        draft.quote = Some(link);
        draft.quote_preview = None;
        self.close_menu();
        crate::composer::focus(window, &key);
        cx.notify();
    }

    pub(crate) fn quotes_changed(&mut self, change: Option<&Change>, cx: &mut Context<Self>) {
        let ask = ask::Quotes {
            sources: self.quotes.wanted.clone(),
            page: chat::PageRequest::first(1),
        };
        if change.is_none_or(|change| change.touches::<chat::Chat, _>(&ask)) {
            self.quotes.invalidate();
            if !self.quotes.wanted.is_empty() {
                cx.notify();
            }
        }
    }

    pub(crate) fn quote_spans(&self) -> BTreeMap<String, Vec<Span>> {
        self.quotes
            .rows
            .iter()
            .filter_map(|(source, row)| {
                let link = links::channel_link(&self.session.chain_id, &source.0, Some(source.1))?;
                let text = self.quote_label(row.as_ref());
                Some((
                    link.clone(),
                    vec![Span {
                        text,
                        marks: vec![Mark::Link(link)],
                    }],
                ))
            })
            .collect()
    }

    fn quote_label(&self, row: Option<&MsgRow>) -> String {
        match row.zip(self.names.ready()) {
            Some((row, names)) => format!(
                "{} · {}",
                names.author(&row.author),
                crate::message::message_body(&row.blocks, names)
            ),
            None => "Quoted message · unavailable".into(),
        }
    }

    pub(crate) fn settle_quotes(&mut self, cx: &mut Context<Self>) {
        let shown: Vec<String> = [Pane::Timeline, Pane::Thread]
            .into_iter()
            .flat_map(|pane| self.shown(pane))
            .map(|row| format!("chat-message-{}-", row.message_id))
            .collect();
        self.quotes
            .open
            .retain(|key| shown.iter().any(|under| key.starts_with(under)));
        let chain = &self.session.chain_id;
        let sealed = self.room.as_ref().is_some_and(|room| self.sealed(&room.id));
        let unsealed = |key: &String| {
            let channel = key.strip_prefix("draft-").unwrap_or(key);
            let channel = channel.split('/').next().unwrap_or(channel);
            !self.sealed(channel)
        };
        let mut wanted: Vec<_> = [Pane::Timeline, Pane::Thread]
            .into_iter()
            .filter(|_| !sealed)
            .flat_map(|pane| self.shown(pane))
            .flat_map(|row| &row.blocks)
            .filter_map(|block| links::quoted_reference(chain, block).map(|(_, source)| source))
            .chain(
                self.drafts
                    .iter()
                    .filter(|(key, _)| unsealed(key))
                    .filter_map(|(_, draft)| draft.quote.as_deref())
                    .filter_map(|link| links::room_route(chain, link)),
            )
            .collect();
        wanted.sort();
        wanted.dedup();
        if wanted != self.quotes.wanted {
            self.quotes.clear();
            self.quotes.wanted = wanted.clone();
        }
        for draft in self.drafts.values_mut() {
            draft.quote_preview = draft
                .quote
                .as_deref()
                .and_then(|link| links::room_route(chain, link))
                .and_then(|source| self.quotes.rows.get(&source))
                .and_then(|row| row.as_ref())
                .zip(self.names.ready())
                .map(|(row, names)| {
                    format!(
                        "{} · {}",
                        names.author(&row.author),
                        crate::message::message_body(&row.blocks, names)
                    )
                });
        }
        let settled = wanted.is_empty()
            || self.quotes.pending
            || (!self.quotes.refresh
                && wanted
                    .iter()
                    .all(|source| self.quotes.rows.contains_key(source)));
        if settled {
            return;
        }
        self.quotes.refresh = false;
        self.quotes.pending = true;
        let generation = self.quotes.generation;
        let host = cx.host();
        let limit = self.screenful() as u64;
        cx.land(
            async move {
                host.query_all(move |after| ask::Quotes {
                    sources: wanted.clone(),
                    page: chat::PageRequest::resume(after, limit),
                })
                .await
            },
            move |chat, read, cx| {
                if chat.quotes.generation != generation {
                    return;
                }
                chat.quotes.pending = false;
                match read {
                    Ok(rows) => {
                        chat.quotes.rows = rows.into_iter().collect();
                    }
                    Err(_) => {
                        chat.quotes.rows = chat
                            .quotes
                            .wanted
                            .iter()
                            .cloned()
                            .map(|source| (source, None))
                            .collect();
                    }
                }
                cx.notify();
            },
        )
        .detach();
    }
}
