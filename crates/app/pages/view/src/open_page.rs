//! All that is of the page on the screen beside its words (`doc.rs`): who edits and works in it, what
//! is said on it, its history, what the reader has open and in hand there, and each read begun for
//! it. It goes whole as the page leaves the screen (`Pages::put_by`), its reads with it.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use pages_contract::BlockId;
use resource_trait::Readers;
use resource_trait::before::Access;
use view::design::{PlayAct, PlayTold, Played};
use view::prelude::*;

use crate::edit::Landing;
use crate::pointer::{Pointer, Selection};
use crate::{
    Menu, byline, columns, discussion, find, focus, fresh, history, languages, linking, more,
    page_lines,
};
use crate::{Pages, offer, present, sections, sight, store};

#[derive(Default)]
pub(crate) struct OpenPage {
    pub(crate) said: Option<String>,
    /// Asks, once the page is gone, whether its reader deleted it.
    pub(crate) went: Option<Task<()>>,
    pub(crate) present: present::Present,
    pub(crate) working: Reread<Vec<agents_trait::Work>>,
    pub(crate) turns: working_view::Turns,
    pub(crate) days: days_view::OnDays,
    pub(crate) talk: discussion::Talk,
    pub(crate) fresh: fresh::Fresh,
    pub(crate) contents: sections::Contents,
    pub(crate) headings: Rc<Vec<sections::Entry>>,
    pub(crate) history: history::History,
    pub(crate) cursor: Option<view::Standing>,
    pub(crate) pictures: BTreeMap<String, Picture>,
    pub(crate) find: Option<find::PageFind>,
    pub(crate) focus: focus::Focus,
    pub(crate) selected: Selection,
    pub(crate) pointer: Pointer,
    pub(crate) in_hand: Option<BlockId>,
    pub(crate) sizing: Option<columns::Sizing>,
    pub(crate) menu: Option<Menu>,
    pub(crate) page_menu: Option<more::PageMenu>,
    pub(crate) answers: design::Answers,
    pub(crate) asks_to_remove: bool,
    pub(crate) slid: view::design::Slid,
    pub(crate) reveal: Option<(BlockId, u64)>,
    pub(crate) reveals: u64,
    pub(crate) listed: page_lines::Listed,
    pub(crate) bylines: byline::Bylines,
    pub(crate) folding: Option<BlockId>,
    pub(crate) table_x: BTreeMap<BlockId, f32>,
    pub(crate) table_shows: BTreeMap<BlockId, usize>,
    pub(crate) cell_under: Option<find::Place>,
    pub(crate) comments_drawn_h: Option<f32>,
    pub(crate) sight: sight::Sight,
    pub(crate) link_under: Option<(find::Place, String)>,
    pub(crate) linking: Option<linking::Linking>,
    pub(crate) copied: Option<BlockId>,
    pub(crate) pending: Vec<(BlockId, view::wire::WidgetCommand)>,
    pub(crate) pending_focus: Option<find::Place>,
    pub(crate) struck: BTreeSet<BlockId>,
    pub(crate) offer: offer::Offer,
    pub(crate) access: Reread<Option<Access>>,
    pub(crate) language: languages::Language,
    pub(crate) is_just_made: bool,
}

impl Pages {
    /// Says `said` of the page open, in place of whatever was said. What is said of anything else is a
    /// `note`, so one that stands was said later.
    pub(crate) fn says_of_the_page(&mut self, said: String) {
        self.note = None;
        self.open_page.said = Some(said);
    }

    /// What was said last, of the page open or of anything else, until it was read.
    pub(crate) fn said_once(&self) -> Option<String> {
        self.note.clone().or_else(|| self.open_page.said.clone())
    }

    /// What there is to say: what was said last, else the words that lie unsaved on another page.
    pub(crate) fn said_last(&self) -> Option<String> {
        self.said_once().or_else(|| self.left_unsaved())
    }

    pub(crate) fn dismisses_what_was_said(&mut self) {
        if self.said_once().is_none() {
            self.says_unsaved = None;
        }
        self.note = None;
        self.open_page.said = None;
    }

    pub(crate) fn settle_access(&mut self, cx: &mut Context<Self>) {
        let Some((page, _)) = self.shown_page().zip(self.me) else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.open_page.access,
            store::who_reads(page),
            |access| access,
            |_, _| {},
        );
    }

    /// Reads on which days the page stands, but for one kept from others: whoever plans with it would
    /// tell them of it.
    pub(crate) fn settle_days(&mut self, cx: &mut Context<Self>) {
        let read = (self.open_page.access.ready()).is_some() || self.me.is_none();
        let Some(page) = self.shown_page().filter(|_| read) else {
            return;
        };
        if self.is_kept_from_others() {
            return;
        }
        let page = page.to_string();
        let link = ducklink::mint(&self.chain, pages_contract::PROGRAM, &[&page]);
        if let Some(link) = link {
            days_view::read(self, link, self.me, cx);
        }
    }

    /// Whether the page is known to be kept from others, as one in a personal folder is.
    pub(crate) fn is_kept_from_others(&self) -> bool {
        let access = self.open_page.access.ready().and_then(Option::as_ref);
        access.is_some_and(|access| access.readers != Readers::Anyone)
    }
}

impl days_view::HasDays for Pages {
    fn on_days(&mut self) -> &mut days_view::OnDays {
        &mut self.open_page.days
    }
}

/// A page asked for: still being read, or why it is not here, until it is.
pub(crate) struct Opening {
    pub(crate) page: pages_contract::PageId,
    pub(crate) landing: Option<Landing>,
    pub(crate) unopened: Option<Unopened>,
    /// Hears a page that is gone come back.
    pub(crate) returns: Option<view::Standing>,
    pub(crate) _read: Task<()>,
}

/// Why a page asked for is not here.
pub(crate) enum Unopened {
    Gone,
    Refused(String),
}

/// A picture of the page, by the address written for it, shown once its file is read and is one: it
/// stands on the file, so one replaced is read again, and one that could not be read is asked for
/// again as the file moves. One that moves is at one moment wherever the page shows it.
pub(crate) struct Picture {
    pub(crate) shown: Option<store::Picture>,
    pub(crate) is_read: bool,
    pub(crate) played: Played,
    _kept: Task<()>,
}

impl Picture {
    pub(crate) fn read(url: String, path: String, cx: &mut Context<Pages>) -> Self {
        let kept = cx.keep(
            move |_, reading| store::picture(reading.host(), path.clone()),
            move |view, read, cx| {
                let Some(picture) = view.open_page.pictures.get_mut(&url) else {
                    return;
                };
                picture.is_read = true;
                match read {
                    Ok(shown) if shown == picture.shown => {}
                    Ok(shown) => {
                        picture.shown = shown;
                        picture.played = Played::default();
                    }
                    Err(refusal) => cx.log_refused("a picture of the page", &refusal),
                }
                cx.notify();
            },
        );
        Self {
            shown: None,
            is_read: false,
            played: Played::default(),
            _kept: kept,
        }
    }
}

impl Pages {
    pub(crate) fn picture_told(&mut self, url: &str, state: &MediaState, cx: &mut Context<Self>) {
        let picture = self.open_page.pictures.get_mut(url);
        let told = picture.map(|picture| picture.played.told(state));
        if told == Some(PlayTold::Look) {
            cx.notify();
        }
    }

    pub(crate) fn play_picture(&mut self, url: &str, act: PlayAct, cx: &mut Context<Self>) {
        let picture = self.open_page.pictures.get_mut(url);
        if picture.is_some_and(|picture| picture.played.does(act)) {
            cx.notify();
        }
    }
}
