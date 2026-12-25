//! A folder's screen: its name over its path, its writes behind the
//! title row's control, then its entries, each opening its folder or file.
//! New design in the kit's look; nearest Expo screen
//! `mobile/app/(tabs)/forge/[repo]/code/[...path].tsx` (a folder's rows).
//! Reads the folder; writes the route and opens the page's writes.
use super::*;
use crate::menu::entry_key;
use crate::state::{Folder, entry_glyph, name_of};

pub(super) fn folder(view: &Files, path: &str, cx: Cx, k: &Kit) -> AnyElement {
    let page = page("files-folder", name_of(path).to_owned(), view, cx, k).caption(path.to_owned());
    let body = match view.folder_at(path) {
        Some(folder) => {
            let writable = view.reader.writes(&folder.children());
            let refusal = view.folder.refused();
            let again = refusal.map(|why| refused("files-folder", why, cx, k));
            let shut = folder.sealed.as_ref().is_some_and(|seal| seal.shut());
            let listed = match shut {
                true => view.entries_list(path, &[], cx).0.into_any_element(),
                false => entries(view, folder, writable, cx, k),
            };
            let (_, goes_on) = view.rows_of(folder);
            let more =
                goes_on.then(|| crate::ui::folder::more("files-more", Files::more_entries, cx, k));
            div()
                .flex()
                .flex_col()
                .children(again)
                .child(listed)
                .children(more)
                .into_any_element()
        }
        None => match view.folder.failed() {
            Some(refusal) => refused("files-folder", refusal, cx, k),
            None => {
                let reading = waiting("files-folder-reading", words::READING_FOLDER, k);
                let (list, _) = view.entries_list(path, &[], cx);
                list.child(reading).into_any_element()
            }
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

fn entries(view: &Files, folder: &Folder, writable: bool, cx: Cx, k: &Kit) -> AnyElement {
    let (shown, _) = view.rows_of(folder);
    let (list, made) = view.entries_list(&folder.path, shown, cx);
    if folder.entries.is_empty() {
        let detail = words::empty_folder(writable);
        let empty = design::empty_scene(
            "files-empty",
            scene_view::in_a_box(),
            words::EMPTY_FOLDER,
            detail,
            &k.ladder,
            &k.theme,
        );
        return list.child(empty).into_any_element();
    }
    let sealed = folder.sealed.is_some();
    let rows = view::keyed(shown, |entry| entry_key(&entry.path));
    let rows = rows.enumerate().map(|(at, (id, entry))| {
        let caption = words::shown_caption(&entry.node, sealed);
        let words = (name_of(&entry.path).to_owned(), caption);
        let row = listed_row(id, entry_glyph(entry), words, made.is_lit(at), k);
        made.option(at, row, false)
    });
    let rows: Vec<_> = rows.collect();
    list.flex().flex_col().children(rows).into_any_element()
}
