//! The root screen, "Files": the places (the reader's home, or why there
//! is none; `/shared`; the whole tree) and the history. New design in the
//! kit's look; nearest Expo screen
//! `mobile/app/(tabs)/forge/[repo]/code/[...path].tsx`. Reads the reader
//! and the history; writes the route.
use view::{Div, Stateful};

use super::*;
use crate::state::{HISTORY_GLYPH, HOME_GLYPH, Place};

pub(super) fn places(view: &Files, cx: Cx, k: &Kit) -> AnyElement {
    let history = history_caption(view);
    let places = Place::ALL.map(|place| {
        let (title, caption) = words::place(place);
        place_row(
            place.key(),
            place.glyph(),
            title,
            place.path(),
            caption,
            cx,
            k,
        )
    });
    let listed = div()
        .flex()
        .flex_col()
        .child(design::section_head(
            "files/places-head",
            words::PLACES,
            &k.ladder,
            &k.theme,
        ))
        .child(home(view, cx, k))
        .children(places)
        .child(design::section_head(
            "files/history-head",
            words::HISTORY,
            &k.ladder,
            &k.theme,
        ))
        .child(opening_row(
            "files/place/history",
            HISTORY_GLYPH,
            words::HISTORY,
            history,
            k,
            cx.listener(|view: &mut Files, _: &ClickEvent, _, cx| view.open(Route::History, cx)),
        ));
    over(view, listed.into_any_element(), cx, k)
}

pub(super) fn over(view: &Files, body: AnyElement, cx: Cx, k: &Kit) -> AnyElement {
    let (page, room) = bare("files-places", words::TITLE, view, cx, k).shrinks("files-page");
    let scroller = scroller("files-page")
        .children(room)
        .children(find(view, cx, k))
        .child(body);
    page.children(note(view, cx, k))
        .child(scroller)
        .into_any_element()
}

fn home(view: &Files, cx: Cx, k: &Kit) -> Stateful<Div> {
    match view.reader.home() {
        Ok(path) => place_row("home", HOME_GLYPH, words::HOME, &path, &path, cx, k),
        Err(why) => {
            let row = still_row(
                "files/place/home",
                HOME_GLYPH,
                words::HOME,
                words::no_home(&why),
                k,
            );
            match why {
                crate::state::NoHome::Asking => design::spinner_after(row, &k.theme),
                _ => row,
            }
        }
    }
}

fn place_row(
    key: &str,
    glyph: &'static str,
    title: &'static str,
    path: &str,
    caption: &str,
    cx: Cx,
    k: &Kit,
) -> Stateful<Div> {
    let route = Route::Folder(path.to_owned());
    let open = cx.listener(move |view: &mut Files, event: &ClickEvent, _, cx| {
        view.open(route.clone(), cx);
        view.keys_follow(event);
    });
    opening_row(
        ElementId::Name(format!("files/place/{key}").into()),
        glyph,
        title,
        caption.to_owned(),
        k,
        open,
    )
}

fn history_caption(view: &Files) -> String {
    let Some(history) = &view.history else {
        return words::READING_HISTORY.to_owned();
    };
    match (history.failed(), history.known().next()) {
        (Some(refusal), _) => design::sentence(refusal),
        (None, Some(newest)) => words::message_or_none(&newest.message).to_owned(),
        (None, None) if history.is_loading() => words::READING_HISTORY.to_owned(),
        (None, None) => words::NO_SNAPSHOTS.to_owned(),
    }
}
