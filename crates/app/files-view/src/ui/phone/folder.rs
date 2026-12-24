//! A folder's screen: its name over its path, its writes behind the
//! title row's control, then its entries, each opening its folder or file.
//! New design in the kit's look; nearest Expo screen
//! `mobile/app/(tabs)/forge/[repo]/code/[...path].tsx` (a folder's rows).
//! Reads the folder; writes the route and opens the page's writes.
use files_contract::EntryRow;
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
            let shut = folder.sealed.as_ref().is_some_and(|seal| seal.shut());
            let listed =
                (!shut).then(|| entries(&folder.entries, writable, folder.sealed.is_some(), cx, k));
            let more = folder.goes_on.then(|| crate::ui::folder::more(cx, k));
            div()
                .flex()
                .flex_col()
                .children(again)
                .children(listed)
                .children(more)
                .into_any_element()
        }
        None => match view.folder.failed() {
            Some(refusal) => refused("files-folder", refusal, cx, k),
            None => waiting("files-folder-reading", words::READING_FOLDER, k),
        },
    };
    let policy = crate::policies::row(view, cx, &k.ladder, &k.theme);
    let badge = crate::sealing::badge(view, path, &k.ladder, &k.theme).map(|badge| {
        div()
            .px(design::space::BLOCK)
            .pt(design::space::SM)
            .flex()
            .child(badge)
    });
    let stands = crate::sealing::boxed(view, path, cx, &k.ladder, &k.theme);
    let search = crate::searching::field(view, path, cx, &k.ladder, &k.theme)
        .map(|search| search.px(design::space::BLOCK));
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

fn entries(entries: &[EntryRow], writable: bool, sealed: bool, cx: Cx, k: &Kit) -> AnyElement {
    if entries.is_empty() {
        let detail = words::empty_folder(writable);
        return design::empty_scene(
            "files-empty",
            scene_view::in_a_box(),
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

fn entry_row(id: ElementId, entry: &EntryRow, sealed: bool, cx: Cx, k: &Kit) -> Stateful<Div> {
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
