//! A folder's screen: its name over its path, its writes behind the
//! title row's control, then its entries, each opening its folder or file.
//! New design in the kit's look; nearest Expo screen
//! `mobile/app/(tabs)/forge/[repo]/code/[...path].tsx` (a folder's rows).
//! Reads the folder; writes the route and opens the page's writes.
use files_contract::EntryInfo;
use view::{Div, Stateful};

use super::*;
use crate::state::{entry_glyph, name_of};

pub(super) fn folder(view: &Files, path: &str, cx: Cx, k: &Kit) -> AnyElement {
    let page = page("files-folder", name_of(path).to_owned(), view, cx, k).caption(path.to_owned());
    let body = match view.folder_at(path) {
        Some(folder) => {
            let writable = view.reader.writes(&folder.children());
            let refusal = view.folder.refused();
            let again = refusal.map(|why| refused("files-folder", why, cx, k));
            let listed = entries(&folder.entries, writable, folder.sealed.is_some(), cx, k);
            div()
                .flex()
                .flex_col()
                .children(again)
                .child(listed)
                .into_any_element()
        }
        None => match view.folder.failed() {
            Some(refusal) => refused("files-folder", refusal, cx, k),
            None => waiting("files-folder-reading", words::READING_FOLDER, k),
        },
    };
    let policy = crate::policies::row(view, cx, &k.ladder, &k.theme);
    let badge = crate::sealing::badge(view, path, &k.ladder, &k.theme)
        .map(|badge| div().px_4().pt_2().flex().child(badge));
    let stands = crate::sealing::boxed(view, path, cx, &k.ladder, &k.theme);
    let search =
        crate::searching::field(view, path, cx, &k.ladder, &k.theme).map(|search| search.px_4());
    let seal = crate::sealing::seal_button(view, path, cx, &k.ladder, &k.theme);
    let scroller = scroller("files-page")
        .children(badge)
        .children(stands)
        .children(search)
        .children(seal)
        .children(policy)
        .child(body);
    page.child(scroller).into_any_element()
}

fn entries(entries: &[EntryInfo], writable: bool, sealed: bool, cx: Cx, k: &Kit) -> AnyElement {
    if entries.is_empty() {
        let detail = words::empty_folder(writable);
        return design::empty_state(
            "files-empty",
            "folder-open",
            words::EMPTY_FOLDER,
            detail,
            &k.ladder,
            &k.theme,
        )
        .into_any_element();
    }
    div()
        .id("files-entries")
        .flex()
        .flex_col()
        .children(
            view::keyed(entries, |entry| {
                format!("files/entry/{}", name_of(&entry.path))
            })
            .map(|(id, entry)| entry_row(id, entry, sealed, cx, k)),
        )
        .into_any_element()
}

fn entry_row(id: ElementId, entry: &EntryInfo, sealed: bool, cx: Cx, k: &Kit) -> Stateful<Div> {
    let route = Route::of(entry);
    let open =
        cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| view.open(route.clone(), cx));
    let name = name_of(&entry.path).to_owned();
    opening_row(
        id,
        entry_glyph(entry),
        name,
        words::shown_caption(&entry.node, sealed),
        k,
        open,
    )
}
