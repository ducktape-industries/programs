//! Message references retain no source text; previews are reader-scoped query results.
use std::collections::BTreeMap;

use crate::heard::Heard;
use conversations::{Block, Mark, MsgRow, Span};
use view::FontWeight;
use view::prelude::*;

use crate::{Conversation, Pane, composer::Target, links};

#[derive(Default)]
pub(crate) struct Quotes {
    wanted: Vec<(String, u64)>,
    rows: BTreeMap<(String, u64), Option<MsgRow>>,
    generation: u64,
    pending: bool,
    refresh: bool,
}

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

    pub(crate) fn row(&self, source: &(String, u64)) -> Option<Option<&MsgRow>> {
        self.rows.get(source).map(Option::as_ref)
    }
}

pub(crate) fn block(link: &str) -> Block {
    Block::Quote(vec![Span {
        text: "Quoted message".into(),
        marks: vec![Mark::Link(link.into())],
    }])
}

pub(crate) fn card(
    chat: &Conversation,
    key: &str,
    quoted: (String, Option<&MsgRow>),
    landed: Option<&crate::parts::Landed>,
    body: Vec<AnyElement>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> AnyElement {
    let (link, row) = quoted;
    let author = match row {
        Some(row) => chat
            .names
            .ready()
            .map(|names| names.author(&row.author).to_string())
            .unwrap_or_default(),
        None => "Quoted message · unavailable".to_owned(),
    };
    let part = (landed.and_then(|landed| chat.part_name(&landed.place))).map(|part| {
        div()
            .id(format!("{key}-part"))
            .truncate()
            .child(part.to_owned())
    });
    let source = author;
    let landed = landed.cloned();
    let opens = cx.listener(move |chat, _: &ClickEvent, _, cx| match &landed {
        Some(landed) => chat.open_landed(landed.clone(), cx),
        None => chat.open_link(link.clone(), cx),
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
        .children(part)
        .child(header)
        .child(body)
        .into_any_element()
}

impl Conversation {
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
        let source = links::link_target(&self.session.chain_id, link)?;
        let row = self.quotes.rows.get(&source)?;
        Some((link.clone(), row.as_ref()))
    }

    pub(crate) fn quotes_seen(&self, blocks: &[Block]) -> Vec<(Option<MsgRow>, Option<String>)> {
        blocks
            .iter()
            .filter_map(|block| match block {
                Block::Quote(spans) => self.quoted("", spans).map(|(_, row)| (row.cloned(), None)),
                Block::Notice(notice) => self.landed_quote(notice).map(|(landed, row)| {
                    let part = self.part_name(&landed.place).map(str::to_owned);
                    (row.cloned(), part)
                }),
                _ => None,
            })
            .collect()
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
        let Some(link) = links::message_link(&self.session.chain_id, &channel, seq) else {
            return;
        };
        let thread = pane.root();
        let key = Target::Post { channel, thread }.key();
        let draft = self.drafts.entry(key.clone()).or_default();
        draft.quote = Some(link);
        draft.quote_preview = None;
        self.close_menu();
        crate::composer::focus(window, &key);
        cx.notify();
    }

    pub(crate) fn quotes_changed(&mut self, heard: Heard<'_>, cx: &mut Context<Self>) {
        let ask = conversations::ask::Quotes {
            sources: quoted(&self.quotes.wanted),
            page: chat::PageRequest::first(1),
        };
        if heard.touches(&ask) {
            self.quotes.refresh = true;
            if !self.quotes.wanted.is_empty() {
                self.read_quotes(cx);
            }
        }
    }

    pub(crate) fn quote_spans(&self) -> BTreeMap<(String, u64), Vec<Span>> {
        self.quotes
            .rows
            .iter()
            .filter_map(|(source, row)| {
                let link = links::message_link(&self.session.chain_id, &source.0, source.1)?;
                let text = self.quote_label(row.as_ref());
                Some((
                    source.clone(),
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
        let chain = &self.session.chain_id;
        let sealed = self.room.as_ref().is_some_and(|room| self.sealed(&room.id));
        let unsealed = |key: &String| {
            let channel = key.strip_prefix("draft-").unwrap_or(key);
            let channel = channel.split('/').next().unwrap_or(channel);
            !self.sealed(channel)
        };
        let mut wanted: Vec<_> = (self.panes().into_iter())
            .filter(|_| !sealed)
            .flat_map(|pane| self.shown(pane))
            .flat_map(|row| &row.blocks)
            .filter_map(|block| {
                let quoted = links::quoted_reference(chain, block).map(|(_, source)| source);
                quoted.or_else(|| self.landed_in(block))
            })
            .chain(
                self.drafts
                    .iter()
                    .filter(|(key, _)| unsealed(key))
                    .filter_map(|(_, draft)| draft.quote.as_deref())
                    .filter_map(|link| links::link_target(chain, link)),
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
                .and_then(|link| links::link_target(chain, link))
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
        self.read_quotes(cx);
    }

    fn read_quotes(&mut self, cx: &mut Context<Self>) {
        if self.quotes.pending {
            return;
        }
        self.quotes.refresh = false;
        self.quotes.pending = true;
        let wanted = self.quotes.wanted.clone();
        let generation = self.quotes.generation;
        let host = cx.host();
        let limit = self.screenful() as u64;
        cx.land(
            async move {
                host.query_all(move |after| conversations::ask::Quotes {
                    sources: quoted(&wanted),
                    page: chat::PageRequest::resume(after, limit),
                })
                .await
            },
            move |chat, read, cx| {
                if chat.quotes.generation != generation {
                    return;
                }
                chat.quotes.pending = false;
                let rows: BTreeMap<_, _> = match read {
                    Ok(rows) => (chat.quotes.wanted.iter())
                        .map(|source| {
                            let resource = crate::place::resource(&source.0);
                            let answered = (rows.iter()).find(|((quoted, seq), _)| {
                                (*quoted == resource) & (*seq == source.1)
                            });
                            (source.clone(), answered.and_then(|(_, row)| row.clone()))
                        })
                        .collect(),
                    Err(_) => (chat.quotes.wanted.iter().cloned())
                        .map(|source| (source, None))
                        .collect(),
                };
                let rows_moved = chat.quotes.rows != rows;
                chat.quotes.rows = rows;
                let written_while_reading = chat.quotes.refresh;
                if written_while_reading {
                    chat.read_quotes(cx);
                }
                if rows_moved {
                    cx.notify();
                }
            },
        )
        .detach();
    }
}

fn quoted(wanted: &[(String, u64)]) -> Vec<(conversations::Resource, u64)> {
    (wanted.iter())
        .map(|(room, seq)| (crate::place::resource(room), *seq))
        .collect()
}
