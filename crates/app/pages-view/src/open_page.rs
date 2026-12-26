//! All that is of the page on the screen beside its words (`doc.rs`): who edits and works in it, what
//! is said on it, its history, what the reader has open and in hand there, and each read begun for
//! it. It goes whole as the page leaves the screen (`Pages::put_by`), its reads with it.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use pages_contract::BlockId;
use view::prelude::*;

use crate::edit::Landing;
use crate::pointer::{Pointer, Selection};
use crate::{
    Menu, byline, columns, discussion, find, focus, fresh, history, linking, more, page_lines,
};
use crate::{Pages, offer, present, sections, sight, store};

#[derive(Default)]
pub(crate) struct OpenPage {
    pub(crate) present: present::Present,
    pub(crate) working: Reread<Vec<harness_contract::Mark>>,
    pub(crate) turns: working_view::Turns,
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
    pub(crate) link_under: Option<(BlockId, String)>,
    pub(crate) linking: Option<linking::Linking>,
    pub(crate) copied: Option<BlockId>,
    pub(crate) pending: Vec<(BlockId, view::wire::WidgetCommand)>,
    pub(crate) pending_focus: Option<BlockId>,
    pub(crate) struck: BTreeSet<BlockId>,
    pub(crate) offer: offer::Offer,
    pub(crate) is_just_made: bool,
}

/// A page asked for and still being read: what was on the screen before it, a page or the list, stays
/// there until it is here, and asking for another, or for the one on the screen, ends the read.
pub(crate) struct Opening {
    pub(crate) page: pages_contract::PageId,
    pub(crate) landing: Option<Landing>,
    pub(crate) from_the_list: bool,
    pub(crate) _read: Task<()>,
}

/// A picture of the page, by the address written for it, shown once its file is read and is one: it
/// stands on the file, so one replaced is read again, and one that could not be read is asked for
/// again as the file moves.
pub(crate) struct Picture {
    pub(crate) shown: Option<store::Picture>,
    pub(crate) is_read: bool,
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
                    Ok(shown) => picture.shown = shown,
                    Err(refusal) => cx.log_refused("a picture of the page", &refusal),
                }
                cx.notify();
            },
        );
        Self {
            shown: None,
            is_read: false,
            _kept: kept,
        }
    }
}
