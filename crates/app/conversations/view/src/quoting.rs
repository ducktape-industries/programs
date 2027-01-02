//! A quote is a reference to its message, and a preview is what its reader may read of that message. Words
//! chosen out of it stand in quote lines of their own under the reference, and its card shows them alone
//! where the message holds them.
use std::collections::{BTreeMap, BTreeSet};

use conversations_contract::{Block, Mark, MsgRow, Span};
use view::FontWeight;
use view::prelude::*;

use crate::links::{self, Rooms};
use crate::markup::Piece;
use crate::message::{chat_message, span_text};
use crate::pressed_on::opens_the_menu_of;
use crate::ui::full;
use crate::ui::message::Whose;
use crate::{Conversation, Pane, composer::Target, links_shown::LinksShown, words};

pub(crate) mod kept;

#[derive(Default)]
pub(crate) struct Quotes {
    /// The messages the shown rows quote or draw a card of, as the conversation last settled.
    shown: BTreeSet<(String, u64)>,
    /// Those of them the rows draw whole, by message id.
    whole: BTreeSet<String>,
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

    /// The messages the shown rows draw whole in their own words' place, as they read now.
    pub(crate) fn drawn_whole(&self) -> impl Iterator<Item = &MsgRow> {
        let rows = self.rows.values().flatten();
        rows.filter(|row| self.whole.contains(&row.message_id))
    }

    pub(crate) fn is_coming(&self, source: &(String, u64)) -> bool {
        let is_unread = !self.refused & !self.rows.contains_key(source);
        is_unread && self.wanted.binary_search(source).is_ok()
    }
}

/// What a draft quotes: a message, or words chosen out of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Quoting {
    Whole(String),
    Part { link: String, words: String },
}

impl Quoting {
    pub(crate) fn link(&self) -> &str {
        match self {
            Quoting::Whole(link) | Quoting::Part { link, .. } => link,
        }
    }

    fn part(&self) -> Option<&str> {
        match self {
            Quoting::Whole(_) => None,
            Quoting::Part { words, .. } => Some(words),
        }
    }

    fn lines(&self) -> impl Iterator<Item = &str> {
        let lines = self.part().unwrap_or_default().lines();
        lines.map(str::trim_end).filter(|line| !line.is_empty())
    }

    pub(crate) fn blocks(&self) -> Vec<Block> {
        let reference = Span {
            text: words::QUOTE_MARK.into(),
            marks: vec![Mark::Link(self.link().into())],
        };
        let lines = self.lines().map(Span::plain);
        let spans = std::iter::once(reference).chain(lines);
        spans.map(|span| Block::Quote(vec![span])).collect()
    }

    pub(crate) fn typed(&self) -> String {
        let reference = format!("[{}]({})", words::QUOTE_MARK, self.link());
        let lines = std::iter::once(reference).chain(self.lines().map(str::to_owned));
        let lines: Vec<String> = lines.map(|line| format!("> {line}")).collect();
        lines.join("\n")
    }
}

/// A message quoted, as its card draws it.
pub(crate) struct Quoted<'a> {
    link: String,
    row: Option<&'a MsgRow>,
    part: Option<Vec<Block>>,
}

impl<'a> Quoted<'a> {
    /// The message, where its card draws all of it.
    pub(crate) fn whole(&self) -> Option<&'a MsgRow> {
        self.row.filter(|_| self.part.is_none())
    }

    pub(crate) fn shown(&self) -> Option<(&MsgRow, &[Block])> {
        let row = self.row?;
        Some((row, self.part.as_deref().unwrap_or(&row.blocks)))
    }
}

fn quote_line<'p>(piece: &Piece<'p>) -> Option<&'p [Span]> {
    match piece {
        Piece::Conversation(Block::Quote(spans)) => Some(spans),
        _ => None,
    }
}

fn closed_up(words: &str) -> String {
    let lines = words.lines().map(str::trim);
    let lines: Vec<&str> = lines.filter(|line| !line.is_empty()).collect();
    lines.join("\n")
}

pub(crate) fn card(
    chat: &Conversation,
    key: &str,
    quoted: &Quoted<'_>,
    body: Vec<AnyElement>,
    whose: Whose<'_>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> AnyElement {
    let link = quoted.link.clone();
    let source = match quoted.row {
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
    let card = full::quote_on_its_side(chat, key.to_owned(), quoted.shown(), whose.at_the_right);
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
        let (link, source) = self.referred(spans)?;
        let row = self.quotes.rows.get(&source)?;
        Some((link, row.as_ref()))
    }

    fn referred(&self, spans: &[Span]) -> Option<(String, (String, u64))> {
        let [Span { marks, .. }] = spans else {
            return None;
        };
        let [Mark::Link(link)] = marks.as_slice() else {
            return None;
        };
        let source = links::link_target(&self.session.chain_id, &self.stored, link)?;
        Some((link.clone(), source))
    }

    pub(crate) fn with_their_quotes<'p>(
        &'p self,
        within: &str,
        pieces: Vec<(usize, Piece<'p>)>,
    ) -> Vec<(usize, Piece<'p>)> {
        let mut pieces = pieces.into_iter().peekable();
        let mut together = Vec::with_capacity(pieces.len());
        while let Some((at, piece)) = pieces.next() {
            let quoted = quote_line(&piece).and_then(|line| self.quoted(within, line));
            let Some((link, row)) = quoted else {
                together.push((at, piece));
                continue;
            };
            let goes_on = |(_, piece): &(usize, Piece<'_>)| {
                quote_line(piece).is_some_and(|line| self.referred(line).is_none())
            };
            let under = std::iter::from_fn(|| pieces.next_if(goes_on));
            let mut under: Vec<_> = under.collect();
            let lines = under.iter().filter_map(|(_, piece)| quote_line(piece));
            let lines: Vec<String> = lines.map(|line| span_text(line, self.names())).collect();
            let held = row.map_or(0, |row| self.held_of(row, &lines));
            let own = under.split_off(held);
            let part = lines.into_iter().take(held);
            let part: Vec<Block> = part.map(Block::paragraph).collect();
            let part = Some(part).filter(|part| !part.is_empty());
            together.push((at, Piece::Quoted(Quoted { link, row, part })));
            together.extend(own);
        }
        together
    }

    fn held_of(&self, row: &MsgRow, lines: &[String]) -> usize {
        if lines.is_empty() {
            return 0;
        }
        let rooms = Rooms::default();
        let source = chat_message(row.clone(), self.names(), &rooms, &self.stored);
        let source = closed_up(&self.text_of(&source));
        let mut said = String::new();
        let mut ends = Vec::with_capacity(lines.len());
        for line in lines {
            let line = line.trim();
            if line.is_empty() {
                break;
            }
            if !said.is_empty() {
                said.push('\n');
            }
            said.push_str(line);
            ends.push(said.len());
        }
        if source.contains(&said) {
            return ends.len();
        }
        ends.partition_point(|end| source.contains(&said[..*end]))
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
            self.copy_text(Quoting::Whole(link).typed(), say!(message_quote), cx);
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
        self.quote((pane, seq), None, window, cx);
    }

    pub(crate) fn quote_words(
        &mut self,
        of: (Pane, u64),
        (words, all): (String, &str),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_part = closed_up(&words) != closed_up(all);
        self.quote(of, is_part.then_some(words), window, cx);
    }

    fn quote(
        &mut self,
        (pane, seq): (Pane, u64),
        part: Option<String>,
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
        draft.quote = Some(match part {
            Some(words) => Quoting::Part { link, words },
            None => Quoting::Whole(link),
        });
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
                let text = self.quote_label(row.as_ref(), None, rooms);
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

    fn quote_label(&self, row: Option<&MsgRow>, part: Option<&str>, rooms: &Rooms) -> String {
        let label = row.map(|row| {
            let (author, words) = self.words_quoted(row, rooms);
            format!("{author} · {}", part.unwrap_or(&words))
        });
        label.unwrap_or_else(|| words::QUOTED_IS_GONE.into())
    }

    /// Who said a message and what, in the words it is drawn in.
    pub(crate) fn words_quoted(&self, row: &MsgRow, rooms: &Rooms) -> (String, String) {
        let names = self.names();
        let message = chat_message(row.clone(), names, rooms, &self.stored);
        let words = crate::message::quoted(&message, names);
        (message.author, words)
    }

    /// What each composer says of the message it quotes: a message on the screen says itself at
    /// once, and one not read yet is not called unavailable.
    pub(crate) fn settle_quote_previews(&self) {
        for (_, draft) in self.drafts.entities() {
            let preview = (draft.get().quote.as_ref()).and_then(|quote| self.preview_of(quote));
            if draft.get().quote_preview != preview {
                draft.as_mut().quote_preview = preview;
            }
        }
    }

    fn preview_of(&self, quote: &Quoting) -> Option<String> {
        let source = links::link_target(&self.session.chain_id, &self.stored, quote.link())?;
        let read = self.quotes.row(&source).map(|row| row.cloned());
        let row = read.or_else(|| self.row_on_screen(&source).map(Some))?;
        Some(self.quote_label(row.as_ref(), quote.part(), &self.rooms_shown))
    }

    fn row_on_screen(&self, (place, seq): &(String, u64)) -> Option<MsgRow> {
        if *place != self.room_id() {
            return None;
        }
        (self.on_screen().iter()).find_map(|shown| shown.row(*seq).map(|row| self.opened_row(row)))
    }

    pub(crate) fn settle_quotes(&mut self, links: &LinksShown, cx: &mut Context<Self>) {
        self.quotes.shown = links.messages.union(&links.quoted).cloned().collect();
        self.quotes.whole.clone_from(&links.whole);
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
            .filter_map(|quote| links::link_target(chain, stored, quote.link()));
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
