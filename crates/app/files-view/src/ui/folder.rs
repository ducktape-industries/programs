//! A folder: the path as crumbs, the writes the reader may make here, then
//! its entries, each opening its folder or file; with room, in columns (a
//! name, what it holds, how big). A right press on a row opens its menu,
//! on the room the rows leave the folder's (`menu.rs`). Split, the folder
//! a file is in is listed beside the file, the file's row marked. Reads
//! the folder; writes the route and opens a write's form or a menu.
use files_contract::EntryRow;
use view::{Div, Stateful};

use super::*;
use crate::menu::{On, entry_key};
use crate::state::{Folder, entry_glyph, name_of, parent_of};

struct Listing<'a> {
    crumbs: &'a str,
    marked: Option<&'a str>,
    writes: bool,
    columns: bool,
}

pub(super) fn folder(view: &Files, path: &str, columns: bool, cx: Cx, k: &Kit) -> AnyElement {
    let listing = Listing {
        crumbs: path,
        marked: None,
        writes: true,
        columns,
    };
    listed(view, path, listing, cx, k)
}

pub(super) fn beside(view: &Files, path: &str, cx: Cx, k: &Kit) -> AnyElement {
    let listing = Listing {
        crumbs: path,
        marked: Some(path),
        writes: false,
        columns: true,
    };
    listed(view, parent_of(path), listing, cx, k)
}

fn listed(view: &Files, path: &str, listing: Listing, cx: Cx, k: &Kit) -> AnyElement {
    let page = div()
        .id("files-folder")
        .min_h_full()
        .flex()
        .flex_col()
        .child(crumbs(view, listing.crumbs, cx, k));
    if let Some(folder) = view.folder_at(path) {
        let writes = listing.writes.then(|| page_actions(view, cx, k)).flatten();
        let policy = listing
            .writes
            .then(|| crate::policies::row(view, cx, &k.ladder, &k.theme))
            .flatten();
        let badge = crate::sealing::badge(view, path, &k.ladder, &k.theme)
            .map(|badge| div().px(space::BLOCK).pt(space::SM).flex().child(badge));
        let stands = listing
            .writes
            .then(|| crate::sealing::boxed(view, path, cx, &k.ladder, &k.theme))
            .flatten();
        let search = crate::searching::field(view, path, cx, &k.ladder, &k.theme);
        let seal = listing
            .writes
            .then(|| crate::sealing::seal_button(view, path, cx, &k.ladder, &k.theme))
            .flatten();
        let refusal = view.stale_folder(folder);
        let again = refusal.map(|why| refused("files-folder", why, cx, k));
        return page
            .children(badge)
            .children(stands)
            .children(search)
            .children(writes)
            .children(seal)
            .children(policy)
            .children(again)
            .child(entries(view, folder, &listing, cx, k))
            .children(more_entries(view, folder, cx, k))
            .into_any_element();
    }
    let waiting = match view.folder.failed() {
        Some(refusal) => refused("files-folder", refusal, cx, k),
        None => {
            let reading = reading("files-folder-reading", words::READING_FOLDER, k);
            let (list, _) = view.entries_list(path, &[], cx);
            list.child(reading).into_any_element()
        }
    };
    page.child(waiting).into_any_element()
}

fn entries(view: &Files, folder: &Folder, listing: &Listing, cx: Cx, k: &Kit) -> Stateful<Div> {
    let is_shut = folder.sealed.as_ref().is_some_and(|seal| seal.shut());
    let (shown, _) = view.rows_of(folder);
    let (list, made) = view.entries_list(&folder.path, shown, cx);
    let list = list.flex_1().flex().flex_col();
    let list = menu::room(list, On::Folder(folder.path.clone()), view, cx);
    if is_shut {
        return list;
    }
    if folder.entries.is_empty() {
        let detail = words::empty_folder(view.reader.writes(&folder.children()));
        return list.child(design::empty_scene(
            "files-empty",
            scene_view::in_a_box(),
            words::EMPTY_FOLDER,
            detail,
            &k.ladder,
            &k.theme,
        ));
    }
    let rows = view::keyed(shown, |entry| entry_key(&entry.path));
    let rows = rows.enumerate().map(|(at, (id, entry))| {
        let marked = listing.marked == Some(entry.path.as_str());
        let row = entry_row(id, entry, (listing.columns, folder.sealed.is_some()), k)
            .when(made.is_lit(at), |row| row.bg(k.theme.surface));
        let row = menu::row(made.option(at, row, marked), &entry.path, view, cx);
        mark(row, marked, k)
    });
    let rows: Vec<_> = rows.collect();
    list.mt(space::SM)
        .border_t_1()
        .border_color(k.theme.border)
        .children(listing.columns.then(|| heads(k)))
        .children(rows)
}

pub(super) fn more_entries(
    view: &Files,
    folder: &Folder,
    cx: Cx,
    k: &Kit,
) -> Option<Stateful<Div>> {
    let press = cx.listener(|view: &mut Files, _: &ClickEvent, _, cx| view.more_entries(cx));
    let names = ("files-more", "files and folders");
    design::show_more(view.further_in(folder), names, &k.ladder, &k.theme, press)
}

pub(super) fn more(
    id: &'static str,
    show: fn(&mut Files, &mut Context<Files>),
    cx: Cx,
    k: &Kit,
) -> AnyElement {
    let press = cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| show(view, cx));
    let more = design::button(id, words::MORE, &k.ladder, &k.theme, press);
    div()
        .flex()
        .p(space::BLOCK)
        .child(more.small())
        .into_any_element()
}

fn heads(k: &Kit) -> Div {
    design::table_head(&k.ladder, &k.theme)
        .px(space::BLOCK)
        .child(div().flex_none().w(k.ladder.icon_row))
        .child(design::cell(design::Column::Share(1.), words::NAME))
        .child(cells(words::KIND, words::SIZE.to_owned()))
}

fn cells(kind: &'static str, size: String) -> Div {
    div()
        .flex()
        .gap(space::MD)
        .child(design::cell(
            design::Column::Fixed(design::widths::LABEL),
            kind,
        ))
        .child(design::cell(
            design::Column::Fixed(design::widths::NUMBER),
            size,
        ))
}

fn entry_row(
    id: ElementId,
    entry: &EntryRow,
    (columns, sealed): (bool, bool),
    k: &Kit,
) -> Stateful<Div> {
    let name = name_of(&entry.path).to_owned();
    let aside = match columns {
        true => cells(
            words::entry_kind(entry),
            words::shown_size(&entry.node, sealed),
        )
        .into_any_element(),
        false => words::shown_caption(&entry.node, sealed).into_any_element(),
    };
    let caption = words::shown_caption(&entry.node, sealed);
    let said = design::heard([name.clone(), caption]);
    pointed_row(row_look(id, entry_glyph(entry), name, aside, k), k).aria_label(said)
}
