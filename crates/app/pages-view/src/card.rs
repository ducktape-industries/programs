//! A page in a link's card, whose own line says its title and whose press opens it: its words to read,
//! drawn as a version's are and as tall as they are up to what the card gives, where they scroll, with
//! nothing of the screen around them. The last of what shows fades into the ground while more comes
//! after it, and the lines end in room of their own under the fade. Nothing is written in a card, and
//! whatever is pressed there opens in the app, since nothing here leads back. The link of a comment
//! shows that comment alone, as conversations draws it, and the link of a version or an edit the page's
//! history.
use std::rc::Rc;

use conversations_contract::frame::{self, Given};
use pages_contract::{Kind, TITLE};
use view::design::{self, Ladder, space};
use view::prelude::*;
use view::wire::gpui::{linear_color_stop, linear_gradient};
use view::{CardOpens, Div, Linked, ListOffset, ListSizingBehavior, Stateful, fitted};

use crate::edit::Target;
use crate::open_page::Unopened;
use crate::rows::Rows;
use crate::sync::Tree;
use crate::ui::{self, blocks, history, unread};
use crate::{Cx, Kit, Pages, Side, frozen, words};

const FADES_OVER: view::Rems = space::XL;

/// The page's words as the card draws them, and the page they were read from.
#[derive(Default)]
pub(crate) struct Card {
    opens: CardOpens,
    read: Option<Rc<Tree>>,
    pub(crate) lines: Rows<frozen::Line>,
}

impl Pages {
    pub(crate) fn hear_what_frames_it(&mut self, cx: &mut Context<Self>) {
        cx.follow_framing(|view, framing, cx| {
            match framing {
                Ok(framing) => view.in_a_card = view::Given::of(&framing.given).inline,
                Err(refused) => cx.log_refused("what the embed hands", &refused),
            }
            view.framing_heard = true;
            cx.notify();
        })
        .detach();
    }

    /// Brings the card to the page as it stands, and at first to what its link names: the block, or the
    /// history a version or an edit is in, whose side is not kept for the code that takes the view over.
    pub(crate) fn settle_card(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.doc.as_ref().filter(|_| self.in_a_card) else {
            return;
        };
        let page = Rc::clone(&doc.sync.heard);
        if (self.card.read.as_ref()).is_some_and(|read| Rc::ptr_eq(read, &page)) {
            return;
        }
        let lines = frozen::lines(&page);
        let named = self.routed.filter(|_| self.card.read.is_none());
        let line = match named {
            Some(Target::Block(_, block) | Target::Comments(_, block)) => {
                frozen::line_with(block, &page, &lines)
            }
            Some(target @ (Target::Version(..) | Target::Run(..)))
                if self.side != Side::History =>
            {
                self.arrive(target, cx);
                None
            }
            _ => None,
        };
        self.card.lines.bring(lines);
        self.card.read = Some(page);
        if let Some(item_ix) = line {
            self.card.lines.list.scroll_to(ListOffset {
                item_ix,
                offset_in_item: px(0.),
            });
        }
        self.settle_labels(cx);
    }

    pub(crate) fn settle_opening(&mut self, cx: &mut Context<Self>) {
        let has_a_note = self.said_last().is_some() & self.opening.is_none();
        let linked = match &self.doc {
            _ if !self.in_a_card => return,
            Some(_) => Linked::Read,
            None if has_a_note | self.unopened().is_some() => Linked::Missing,
            None => Linked::ToBeRead,
        };
        (self.card.opens).settle(linked, |view: &mut Self| Some(&mut view.card.opens), cx);
    }

    /// What is drawn in a card, and nothing at all until the host has said whether one frames this: the
    /// screen would show in the card for a moment and take all the height a card may have.
    pub(crate) fn in_its_card(&self, ladder: Ladder, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.framing_heard {
            let unframed = div().id("pages-unframed").w_full();
            return Some(unframed.into_any_element());
        }
        let names_a_page = self.doc.is_some() | self.opening.is_some() | self.said_last().is_some();
        if !(self.in_a_card & names_a_page) {
            return None;
        }
        if let Some(message) = self.message_card() {
            return Some(message.into_any_element());
        }
        let k = &ui::kit(self, ladder, cx);
        let shows_history = self.doc.is_some() & (self.side == Side::History);
        let note = self.said_last().filter(|_| self.opening.is_none());
        let shown = match (&self.doc, note) {
            (Some(_), _) if shows_history => history::panel(self, cx, k, None).into_any_element(),
            (Some(_), _) => self.words_to_read(cx, k),
            (None, Some(why)) => design::quiet(why, &k.theme).into_any_element(),
            (None, None) => self.not_here(cx, k),
        };
        let shows_lines = self.doc.is_some() & !(shows_history | self.is_blank());
        let card = div()
            .id("pages-card")
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .bg(k.theme.background)
            .text_color(k.theme.foreground)
            .map(|card| match ladder.touch {
                true => card.text_type(ladder.body),
                false => card.text_size(design::text::BODY),
            })
            .child(shown)
            .when(shows_lines, |card| card.child(fade(k.theme.background)));
        let card = fitted(card, move |size, style| match shows_history {
            true => style.h(size.height),
            false => style.max_h(size.height),
        });
        Some(self.card.opens.shows("pages-card", card))
    }

    fn not_here(&self, cx: Cx, k: &Kit) -> AnyElement {
        match self.unopened() {
            None => {
                let (ladder, theme) = (&k.ladder, &k.theme);
                let words = words::READING_PAGE;
                let page = design::coming("pages-card-reading", words, ladder, theme);
                let page = page.inset().said(design::placeholder::ROWS);
                page.build().into_any_element()
            }
            Some(Unopened::Gone) => design::quiet(words::GONE, &k.theme).into_any_element(),
            Some(Unopened::Refused(why)) => unread::refused(why, cx, k).into_any_element(),
        }
    }

    fn is_blank(&self) -> bool {
        self.card.lines.held().iter().all(is_empty)
    }

    fn words_to_read(&self, cx: Cx, k: &Kit) -> AnyElement {
        if self.is_blank() {
            let blank = design::quiet(words::NOTHING_WRITTEN, &k.theme);
            return blank.id("pages-card-blank").into_any_element();
        }
        let kit = *k;
        view::list(
            "pages-card-lines",
            self.card.lines.list.clone(),
            cx.processor(move |view: &mut Pages, at: usize, _, cx| view.line_to_read(at, cx, &kit)),
        )
        .with_sizing_behavior(ListSizingBehavior::Infer)
        .w_full()
        .flex_initial()
        .min_h(px(0.))
        .into_any_element()
    }

    fn line_to_read(&self, at: usize, cx: Cx, k: &Kit) -> AnyElement {
        let Some((block, line)) = self.card.lines.at(at) else {
            return div().into_any_element();
        };
        let row = self.doc.as_ref().and_then(|doc| doc.row(*block));
        let picture = row.and_then(|row| match &row.block.kind {
            Kind::Image { url } if !url.is_empty() => {
                Some(blocks::picture_in_files(self, row, url, None, cx, k))
            }
            _ => None,
        });
        let document = format!("pages-{}-card", self.shown_page().unwrap_or_default());
        let drawn = picture.unwrap_or_else(|| history::to_read(self, (document, at), line, cx, k));
        let is_last = at + 1 == self.card.lines.held().len();
        div()
            .id(ElementId::Name(format!("pages-card-line-{at}").into()))
            .when(at > 0, |line| line.pt(space::SM))
            .when(is_last, |line| line.pb(FADES_OVER))
            .child(drawn)
            .into_any_element()
    }

    fn message_card(&self) -> Option<Stateful<Div>> {
        let Some(Target::Message(page, block, seq)) = self.routed else {
            return None;
        };
        let at = pages_contract::discussed::block_address(page, block.unwrap_or(TITLE));
        let path = conversations_contract::link::path(&at, Some(seq));
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        let link = ducklink::mint(&self.chain, conversations_contract::PROGRAM, &path);
        let message = link.map(|link| {
            view::embed("pages-card-message", link)
                .body()
                .given(frame::encode(&Given::a_cards_message()))
                .flows()
                .w_full()
        });
        Some(div().id("pages-card").w_full().children(message))
    }
}

fn fade(ground: Hsla) -> Stateful<Div> {
    let (none, whole) = (
        linear_color_stop(ground.opacity(0.), 0.),
        linear_color_stop(ground, 1.),
    );
    div()
        .id("pages-card-fade")
        .absolute()
        .bottom_0()
        .left_0()
        .right_0()
        .h(FADES_OVER)
        .bg(linear_gradient(180., none, whole))
}

fn is_empty((_, line): &frozen::Line) -> bool {
    match line {
        markdown::Block::Paragraph(words) => words.text.trim().is_empty(),
        _ => false,
    }
}
