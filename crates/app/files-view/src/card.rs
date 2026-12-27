//! A file or a folder in a link's card, whose own line says its name and whose press opens it: what the
//! file holds, or the folder's rows, and nothing of the screen around them, as tall as that is. Nothing
//! here leads back, so what leads to another path opens it in the app.
use view::design::{self, space};
use view::prelude::*;
use view::{Linked, fitted};

use crate::state::{Note, Route};
use crate::ui::{self, phone};
use crate::{Cx, Files, Kit, actions, words};

impl Files {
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

    pub(crate) fn opens_in_the_app(&self, path: &str, cx: &mut Context<Self>) {
        if let Some(link) = actions::link(&self.chain, path) {
            cx.host().open_link(&link);
        }
    }

    fn refused_in_places(&self) -> Option<&Note> {
        (self.note.as_ref()).filter(|note| matches!(note, Note::Refused(_)))
    }

    fn linked_in_the_card(&self) -> Option<Linked> {
        let (is_read, is_missing) = match self.page() {
            Route::File(path) => {
                let opened = self.file_at(path);
                let is_gone = opened.is_some_and(|opened| opened.file().is_none());
                let is_refused = opened.is_none() & self.file_shown().failed().is_some();
                (opened.is_some(), is_gone | is_refused)
            }
            Route::Folder(path) => {
                let opened = self.folder_at(path);
                let is_refused = opened.is_none() & self.folder_shown().failed().is_some();
                (opened.is_some(), is_refused)
            }
            Route::Linked(_) => (false, self.unopened().is_some()),
            Route::Places if self.opening.is_some() | self.left.is_some() => (false, false),
            Route::Places if self.refused_in_places().is_some() => (false, true),
            Route::Places | Route::History | Route::Snapshot(_) | Route::Found(_) => return None,
        };
        Some(match (is_missing, is_read) {
            (true, _) => Linked::Missing,
            (false, true) => Linked::Read,
            (false, false) => Linked::ToBeRead,
        })
    }

    pub(crate) fn settle_card(&mut self, cx: &mut Context<Self>) {
        let linked = self.linked_in_the_card().filter(|_| self.in_a_card);
        if let Some(linked) = linked {
            (self.card).settle(linked, |view: &mut Self| Some(&mut view.card), cx);
        }
    }

    /// What is drawn in a card, and nothing at all until the host has said whether one frames this: the
    /// screen would show in the card for a moment and take all the height a card may have.
    pub(crate) fn in_its_card(&self, cx: Cx, k: &Kit) -> Option<AnyElement> {
        if !self.framing_heard {
            let unframed = div().id("files-unframed").w_full();
            return Some(unframed.into_any_element());
        }
        if !self.in_a_card {
            return None;
        }
        self.linked_in_the_card()?;
        let reading =
            || design::waiting("files-card-reading", words::READING, &k.theme).into_any_element();
        let shown = match self.page().clone() {
            Route::File(path) => self.file_card(&path, cx, k),
            Route::Folder(path) => {
                let rows = match k.ladder.touch {
                    true => phone::folder::rows(self, &path, cx, k),
                    false => ui::folder::rows(self, &path, (None, false), cx, k),
                };
                to_the_sides(rows)
            }
            Route::Linked(_) => match self.unopened() {
                Some(refusal) => to_the_sides(vec![ui::refused("files-linked", refusal, cx, k)]),
                None => reading(),
            },
            Route::Places if self.opening.is_some() | self.left.is_some() => reading(),
            Route::Places => {
                let refused = self.refused_in_places()?;
                design::quiet(words::note(refused), &k.theme).into_any_element()
            }
            Route::History | Route::Snapshot(_) | Route::Found(_) => return None,
        };
        let card = div()
            .id("files-card")
            .w_full()
            .overflow_y_scroll()
            .bg(k.theme.background)
            .text_color(k.theme.foreground)
            .map(|card| match k.ladder.touch {
                true => card.text_type(k.ladder.body),
                false => card.text_size(design::text::BODY),
            })
            .child(shown);
        let card = fitted(card, |size, style| style.max_h(size.height));
        Some(self.card.shows("files-card", card))
    }

    fn file_card(&self, path: &str, cx: Cx, k: &Kit) -> AnyElement {
        let Some(file) = self.file_at(path) else {
            return match self.file_shown().failed() {
                Some(refusal) => to_the_sides(vec![ui::refused("files-file", refusal, cx, k)]),
                None => {
                    let reading = words::READING_FILE;
                    design::waiting("files-file-reading", reading, &k.theme).into_any_element()
                }
            };
        };
        let Some(entry) = file.file() else {
            let gone = design::quiet(words::GONE, &k.theme).id("files-gone");
            return gone.into_any_element();
        };
        let refusal = self.file_shown().refused();
        let again = refusal.map(|why| to_the_sides(vec![ui::refused("files-file", why, cx, k)]));
        let held = match k.ladder.touch {
            true => vec![phone::file::held(self, file, &entry.node, cx, k)],
            false => ui::file::held(self, file, &entry.node, cx, k),
        };
        let card = div().w_full().flex().flex_col();
        card.children(again).children(held).into_any_element()
    }
}

/// What a screen draws with room at its sides, whose words begin at the card's own: the card sets what
/// it shows in by itself.
fn to_the_sides(drawn: Vec<AnyElement>) -> AnyElement {
    let drawn = div().mx(-space::BLOCK).children(drawn);
    div().overflow_hidden().child(drawn).into_any_element()
}
