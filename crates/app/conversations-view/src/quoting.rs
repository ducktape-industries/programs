//! Message references retain no source text; previews are reader-scoped query results.
use std::collections::{BTreeMap, BTreeSet};

use conversations_contract::{Block, Mark, MsgRow, Span};
use view::FontWeight;
use view::prelude::*;

use crate::links::{self, Rooms};
use crate::pressed_on::opens_the_menu_of;
use crate::ui::full;
use crate::ui::message::Whose;
use crate::{Conversation, Pane, composer::Target, links_shown::LinksShown, words};

#[derive(Default)]
pub(crate) struct Quotes {
    /// The messages the shown rows quote or draw a card of, as the conversation last settled.
    shown: BTreeSet<(String, u64)>,
    wanted: Vec<(String, u64)>,
    rows: BTreeMap<(String, u64), Option<MsgRow>>,
    /// The newest read of these was refused: what is not among the rows is not on its way.
    refused: bool,
    followed: Option<view::Task<()>>,
}

pub(crate) const QUOTED_SOURCE: &str = "-quoted-source";

impl Quotes {
    pub(crate) fn row(&self, source: &(String, u64)) -> Option<Option<&MsgRow>> {
        self.rows.get(source).map(Option::as_ref)
    }

    pub(crate) fn is_coming(&self, source: &(String, u64)) -> bool {
        let is_unread = !self.refused & !self.rows.contains_key(source);
        is_unread && self.wanted.binary_search(source).is_ok()
    }
}

pub(crate) fn block(link: &str) -> Block {
    Block::Quote(vec![Span {
        text: words::QUOTE_MARK.into(),
        marks: vec![Mark::Link(link.into())],
    }])
}

pub(crate) fn card(
    chat: &Conversation,
    key: &str,
    quoted: (String, Option<&MsgRow>),
    body: Vec<AnyElement>,
    whose: Whose<'_>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> AnyElement {
    let (link, row) = quoted;
    let source = match row {
        Some(row) => chat.names().author(&row.author),
        None => words::QUOTED_IS_GONE.to_owned(),
    };
    let address = link.clone();
    let opens = cx.listener(move |chat, _: &ClickEvent, _, cx| chat.open_link(link.clone(), cx));
    let header = div().id(format!("{key}-source"));
    let header = opens_the_menu_of(header, &address, whose.menu_of, cx)
        .resource(address)
        .role(view::Role::Link)
        .aria_label(say!(open_quoted_message_by_source, source))
        .focusable()
        .consumes_keys(["enter", "space"])
        .font_weight(FontWeight::MEDIUM)
        .underline()
        .child(source)
        .on_click(opens)
        .consumes_click();
    let card = full::quote_on_its_side(chat, key.to_owned(), row, whose.at_the_right);
    let body = div()
        .id(format!("{key}-quoted"))
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .children(body);
    card.flex()
        .flex_col()
        .gap(design::space::XXS)
        .border_l_2()
        .border_color(theme.border_strong)
        .pl(design::space::SM)
        .text_color(theme.muted)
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
        let source = links::link_target(&self.session.chain_id, &self.stored, link)?;
        let row = self.quotes.rows.get(&source)?;
        Some((link.clone(), row.as_ref()))
    }

    pub(crate) fn quotes_seen(&self, blocks: &[Block]) -> Vec<Option<MsgRow>> {
        blocks
            .iter()
            .filter_map(|block| match block {
                Block::Quote(spans) => self.quoted("", spans),
                _ => None,
            })
            .map(|(_, row)| row.cloned())
            .collect()
    }

    pub(crate) fn copy_quote(&mut self, seq: u64, cx: &mut Context<Self>) {
        if let Some(link) = self.message_link(seq) {
            self.close_menu();
            self.copy_text(
                format!("> [{}]({link})", words::QUOTE_MARK),
                say!(message_quote),
                cx,
            );
        }
    }

    pub(crate) fn is_quotable(&self, pane: Pane, seq: u64) -> bool {
        (self.shown(pane).row(seq)).is_some_and(|row| !row.deleted && row.seq != 0)
    }

    pub(crate) fn may_quote(&self, pane: Pane, seq: u64) -> bool {
        self.writes_here() & self.is_quotable(pane, seq)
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
        let mut draft = self.drafts.entry(&key, cx);
        draft.quote = Some(link);
        draft.quote_preview = None;
        drop(draft);
        self.close_menu();
        crate::composer::focus(window, &key);
        cx.notify();
    }

    pub(crate) fn quote_spans(&self, rooms: &Rooms) -> BTreeMap<(String, u64), Vec<Span>> {
        self.quotes
            .rows
            .iter()
            .filter_map(|(source, row)| {
                let link = links::message_link(&self.session.chain_id, &source.0, source.1)?;
                let text = self.quote_label(row.as_ref(), rooms);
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

    fn quote_label(&self, row: Option<&MsgRow>, rooms: &Rooms) -> String {
        let label = row.map(|row| {
            let (author, words) = self.words_quoted(row, rooms);
            format!("{author} · {words}")
        });
        label.unwrap_or_else(|| words::QUOTED_IS_GONE.into())
    }

    /// Who said a message and what, in the words it is drawn in.
    pub(crate) fn words_quoted(&self, row: &MsgRow, rooms: &Rooms) -> (String, String) {
        let names = self.names();
        let message = crate::message::chat_message(row.clone(), names, rooms, &self.stored);
        let words = crate::message::quoted(&message, names);
        (message.author, words)
    }

    /// What each composer says of the message it quotes: a message on the screen says itself at
    /// once, and one not read yet is not called unavailable.
    pub(crate) fn settle_quote_previews(&self) {
        for (_, draft) in self.drafts.entities() {
            let source = (draft.get().quote.as_deref())
                .and_then(|link| links::link_target(&self.session.chain_id, &self.stored, link));
            let preview = source.and_then(|source| self.preview_of(&source));
            if draft.get().quote_preview != preview {
                draft.as_mut().quote_preview = preview;
            }
        }
    }

    fn preview_of(&self, source: &(String, u64)) -> Option<String> {
        let read = self.quotes.row(source).map(|row| row.cloned());
        let row = read.or_else(|| self.row_on_screen(source).map(Some))?;
        Some(self.quote_label(row.as_ref(), &self.rooms_shown))
    }

    fn row_on_screen(&self, (place, seq): &(String, u64)) -> Option<MsgRow> {
        if *place != self.room_id() {
            return None;
        }
        (self.on_screen().iter()).find_map(|shown| shown.row(*seq).map(|row| self.opened_row(row)))
    }

    pub(crate) fn settle_quotes(&mut self, links: &LinksShown, cx: &mut Context<Self>) {
        self.quotes.shown = links.messages.union(&links.quoted).cloned().collect();
        self.settle_quoted(cx);
    }

    /// Reads the messages quoted: those the rows quote, and those a draft does.
    pub(crate) fn settle_quoted(&mut self, cx: &mut Context<Self>) {
        let chain = &self.session.chain_id;
        let stored = &self.stored;
        let unsealed = self.unsealed(&self.room_id());
        let composing = self.composing();
        let composed = (composing.iter())
            .filter(|_| unsealed)
            .filter_map(|target| self.drafts.get(&target.key())?.quote.clone())
            .filter_map(|link| links::link_target(chain, stored, &link));
        let mut wanted: Vec<_> = self.quotes.shown.iter().cloned().chain(composed).collect();
        wanted.sort();
        wanted.dedup();
        if wanted != self.quotes.wanted {
            self.quotes.rows.retain(|source, _| wanted.contains(source));
            self.quotes.wanted = wanted;
            self.quotes.refused = false;
            self.quotes.followed = None;
        }
        let settled = self.quotes.wanted.is_empty() || self.quotes.followed.is_some();
        if !settled {
            self.follow_quotes(cx);
        }
    }

    fn follow_quotes(&mut self, cx: &mut Context<Self>) {
        let wanted = self.quotes.wanted.clone();
        let sources = quoted(&wanted);
        let read = cx.keep(
            move |_, reading| {
                let (host, sources) = (reading.host(), sources.clone());
                async move {
                    host.query_all(move |page| conversations_contract::ask::Quotes {
                        sources: sources.clone(),
                        page,
                    })
                    .await
                }
            },
            move |chat, read, cx| {
                let is_refused = read.is_err();
                if chat.quotes.refused != is_refused {
                    chat.quotes.refused = is_refused;
                    cx.notify();
                }
                let read = match read {
                    Ok(read) => read,
                    Err(refusal) => {
                        cx.log_refused("the quoted messages", &refusal);
                        return;
                    }
                };
                let row = |(room, seq): &(String, u64)| {
                    let resource = crate::place::resource(room);
                    let answered =
                        (read.iter()).find(|((quoted, at), _)| *quoted == resource && at == seq);
                    answered.and_then(|(_, row)| row.clone())
                };
                let rows: BTreeMap<_, _> = (wanted.iter())
                    .map(|source| (source.clone(), row(source)))
                    .collect();
                if chat.quotes.rows != rows {
                    chat.quotes.rows = rows;
                    cx.notify();
                }
            },
        );
        self.quotes.followed = Some(read);
    }
}

fn quoted(wanted: &[(String, u64)]) -> Vec<(conversations_contract::Resource, u64)> {
    (wanted.iter())
        .map(|(room, seq)| (crate::place::resource(room), *seq))
        .collect()
}
