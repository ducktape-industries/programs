//! A folder's screen: its name, its writes behind the title row's
//! control, its path, then its entries, each opening its folder or file.
//! New design in the kit's look; nearest Expo screen
//! `mobile/app/(tabs)/forge/[repo]/code/[...path].tsx` (a folder's rows).
//! Reads the folder; writes the route and opens the page's writes.
use super::*;
use crate::menu::entry_key;
use crate::state::{Folder, entry_glyph, name_of};

pub(super) fn folder(view: &Files, path: &str, cx: Cx, k: &Kit) -> AnyElement {
    let body = div().flex().flex_col().children(rows(view, path, cx, k));
    let policy = crate::policies::row(view, path, cx, &k.ladder, &k.theme);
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
    let listed = div()
        .flex()
        .flex_col()
        .children(path_to_copy(view, path, cx, k))
        .children(badge)
        .children(stands)
        .children(search)
        .children(seal)
        .children(policy)
        .child(body);
    over(view, path, listed.into_any_element(), cx, k)
}

pub(super) fn over(view: &Files, path: &str, body: AnyElement, cx: Cx, k: &Kit) -> AnyElement {
    let scroller = scroller("files-page")
        .track_scroll(&view.page_scroll)
        .children(find(view, cx, k))
        .child(body);
    page("files-folder", name_of(path).to_owned(), view, cx, k)
        .child(scroller)
        .into_any_element()
}

/// What the folder holds, or how the read of it stands.
pub(crate) fn rows(view: &Files, path: &str, cx: Cx, k: &Kit) -> Vec<AnyElement> {
    let Some(folder) = view.folder_at(path) else {
        return vec![match view.folder_shown().failed() {
            Some(refusal) => refused("files-folder", refusal, cx, k),
            None => {
                let reading = waiting("files-folder-reading", words::READING_FOLDER, k);
                let (list, _) = view.entries_list(path, &[], cx);
                list.child(reading).into_any_element()
            }
        }];
    };
    let writable = view.reader.writes(&folder.children());
    let refusal = view.stale_folder(folder);
    let again = refusal.map(|why| refused("files-folder", why, cx, k));
    let shut = folder.sealed.as_ref().is_some_and(|seal| seal.shut());
    let listed = match shut {
        true => {
            let sealed = (view.in_a_card)
                .then(|| crate::sealing::boxed(view, path, cx, &k.ladder, &k.theme));
            let (list, _) = view.entries_list(path, &[], cx);
            list.children(sealed.flatten()).into_any_element()
        }
        false => entries(view, folder, writable, cx, k),
    };
    let more = crate::ui::folder::more_entries(view, folder, cx, k);
    let more = more.map(IntoElement::into_any_element);
    again.into_iter().chain([listed]).chain(more).collect()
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
    let rows = view::keyed(shown, |entry| entry_key(&entry.path));
    let rows = rows.enumerate().map(|(at, (id, entry))| {
        let caption = words::shown_caption(&entry.node, folder.seen(entry));
        let words = (name_of(&entry.path).to_owned(), caption);
        let row = listed_row(id, entry_glyph(entry), words, made.is_lit(at), k);
        made.option(at, row, false)
    });
    let rows: Vec<_> = rows.collect();
    list.flex().flex_col().children(rows).into_any_element()
}
