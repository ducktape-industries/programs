//! Places: where to start. The reader's home (or why there is none),
//! `/shared`, the whole tree, then the newest snapshots. Reads the reader
//! and the history; writes the route.
use view::{Div, Stateful};

use super::*;
use crate::menu::On;
use crate::state::{HOME_GLYPH, NoHome, Place};

const LATEST: usize = 5;

pub(super) fn places(view: &Files, cx: Cx, k: &Kit) -> AnyElement {
    let places = Place::ALL.map(|place| {
        let (title, caption) = words::place(place);
        let row = place_row(
            place.key(),
            place.glyph(),
            title,
            place.path(),
            caption,
            cx,
            k,
        );
        place_menu(view, row, place.key(), place.path(), cx)
    });
    let newer = view.history.as_ref();
    let newer = newer.and_then(|history| history::newer(history, cx, k));
    div()
        .id("files-places")
        .flex()
        .flex_col()
        .child(heading("files/places-head", say!(places), None, k))
        .child(home(view, cx, k))
        .children(places)
        .child(heading("files/latest-head", say!(latest_snapshots), None, k).children(newer))
        .child(latest(view, cx, k))
        .into_any_element()
}

fn home(view: &Files, cx: Cx, k: &Kit) -> Stateful<Div> {
    match view.reader.home() {
        Ok(path) => {
            let row = place_row("home", HOME_GLYPH, say!(home), &path, &path, cx, k);
            place_menu(view, row, "home", &path, cx)
        }
        Err(why) => {
            let aside = match why {
                NoHome::Asking => {
                    let id = "files/place/home/reading";
                    design::reading(id, say!(finding_your_home), &k.theme).into_any_element()
                }
                _ => words::no_home(&why).into_any_element(),
            };
            let home = say!(home).to_owned();
            row_look("files/place/home", HOME_GLYPH, home, aside, k)
        }
    }
}

fn place_row(
    key: &str,
    glyph: &'static str,
    title: &str,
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
    row(
        format!("files/place/{key}"),
        glyph,
        title.to_owned(),
        caption.to_owned(),
        k,
        open,
    )
}

fn place_menu(view: &Files, row: Stateful<Div>, key: &str, path: &str, cx: Cx) -> Stateful<Div> {
    let on = On::Place {
        path: path.to_owned(),
        back: format!("files/place/{key}"),
    };
    menu::opens(menu::carries(row, path, view), on, view, cx)
}

fn latest(view: &Files, cx: Cx, k: &Kit) -> AnyElement {
    let history = match history::read_history(view, "files-latest-reading", cx, k) {
        Ok(history) => history,
        Err(waiting) => return waiting,
    };
    if history::is_empty(history) {
        return design::empty_state(
            "files-no-snapshots",
            "history",
            say!(no_snapshot_yet),
            say!(first_commit_to_files_makes),
            &k.ladder,
            &k.theme,
        )
        .into_any_element();
    }
    let rows: Vec<_> = history::snapshot_ids(history.rows())
        .take(LATEST)
        .map(|(id, snapshot)| history::snapshot_row(view, id, snapshot, cx, k))
        .collect();
    let older = match history.rows() {
        [] => history::older(history, cx, k),
        _ => None,
    };
    div()
        .flex()
        .flex_col()
        .children(rows)
        .children(older)
        .into_any_element()
}
