//! A folder: its path as crumbs, the writes the reader may make here, then its
//! entries. A right press opens a menu (`menu.rs`), files dropped on it its
//! upload (`upload.rs`). Split, it stays as it is beside the file opened from
//! it, whose row is marked.
use files_contract::{EntryRow, NodeRow};
use view::methods::Picked;
use view::{Div, HighlightStyle, Stateful};

use super::*;
use crate::menu::{On, entry_key};
use crate::state::{Folder, Seen, entry_glyph, name_of};

pub(super) fn folder(
    view: &Files,
    path: &str,
    opened: Option<&str>,
    columns: bool,
    cx: Cx,
    k: &Kit,
) -> AnyElement {
    let page = div()
        .id("files-folder")
        .min_h_full()
        .flex()
        .flex_col()
        .child(crumbs(view, path, cx, k));
    let page = match view.made_in(path).is_empty() {
        true => page,
        false => takes_files(page, path, cx, k),
    };
    let page = match view.folder_at(path) {
        Some(folder) => page
            .children(crate::sealing::folder_readers(folder, k))
            .children(crate::sealing::boxed(view, path, cx, &k.ladder, &k.theme))
            .children(crate::searching::field(view, path, cx, &k.ladder, &k.theme))
            .children(actions(view, path, cx, k))
            .children(crate::sealing::seal_button(
                view, path, cx, &k.ladder, &k.theme,
            ))
            .children(crate::policies::row(view, path, cx, &k.ladder, &k.theme)),
        None => page,
    };
    let rows = rows(view, path, (opened, columns), cx, k);
    page.children(rows).into_any_element()
}

/// What the folder holds, or how the read of it stands.
pub(crate) fn rows(
    view: &Files,
    path: &str,
    (opened, columns): (Option<&str>, bool),
    cx: Cx,
    k: &Kit,
) -> Vec<AnyElement> {
    if let Some(folder) = view.folder_at(path) {
        let refusal = view.stale_folder(folder);
        let again = refusal.map(|why| refused("files-folder", why, cx, k));
        let entries = entries(view, folder, opened, columns, cx, k).into_any_element();
        let more = more_entries(view, folder, cx, k).map(IntoElement::into_any_element);
        return again.into_iter().chain([entries]).chain(more).collect();
    }
    let waiting = match view.folder_shown().failed() {
        Some(refusal) => refused("files-folder", refusal, cx, k),
        None => {
            let (list, _) = view.entries_list(path, &[], cx);
            let folder = to_come::folder(view.in_a_card, k);
            list.child(folder).into_any_element()
        }
    };
    vec![waiting]
}

fn takes_files(page: Stateful<Div>, path: &str, cx: Cx, k: &Kit) -> Stateful<Div> {
    let (folder, lit) = (path.to_owned(), k.theme.accent_soft);
    let dropped = cx.listener(move |view: &mut Files, files: &Vec<Picked>, _, cx| {
        view.upload_to(folder.clone(), files.clone(), cx)
    });
    page.on_file_drop(dropped)
        .file_drag_over(move |style| style.bg(lit))
}

fn entries(
    view: &Files,
    folder: &Folder,
    opened: Option<&str>,
    columns: bool,
    cx: Cx,
    k: &Kit,
) -> Stateful<Div> {
    let is_shut = folder.sealed.as_ref().is_some_and(|seal| seal.shut());
    let (shown, _) = view.rows_of(folder);
    let (list, made) = view.entries_list(&folder.path, shown, cx);
    let list = list.flex_1().flex().flex_col();
    let list = menu::room(list, On::Folder(folder.path.clone()), view, cx);
    if is_shut {
        let sealed = (view.in_a_card)
            .then(|| crate::sealing::boxed(view, &folder.path, cx, &k.ladder, &k.theme));
        return list.children(sealed.flatten());
    }
    if folder.entries.is_empty() {
        let detail = words::empty_folder(view.reader.writes(&folder.children()));
        return list.child(design::empty_scene(
            "files-empty",
            scene_view::in_a_box(),
            say!(nothing_here_yet),
            detail,
            &k.ladder,
            &k.theme,
        ));
    }
    let rows = view::keyed(shown, |entry| entry_key(&entry.path));
    let rows = rows.enumerate().map(|(at, (id, entry))| {
        let marked = opened == Some(entry.path.as_str());
        let row = entry_row(id, entry, (columns, folder.seen(entry)), k)
            .when(made.is_lit(at), |row| row.bg(k.theme.surface));
        let row = menu::menued(made.option(at, row, marked), &entry.path, view, cx);
        mark(row, marked, k)
    });
    let rows: Vec<_> = rows.collect();
    list.when(!view.in_a_card, |list| {
        list.mt(space::SM).border_t_1().border_color(k.theme.border)
    })
    .children(columns.then(|| heads(k)))
    .children(rows)
}

pub(super) fn more_entries(
    view: &Files,
    folder: &Folder,
    cx: Cx,
    k: &Kit,
) -> Option<Stateful<Div>> {
    let press = cx.listener(|view: &mut Files, _: &ClickEvent, _, cx| view.more_entries(cx));
    let names = ("files-more", say!(files_and_folders));
    design::show_more(view.further_in(folder), names, &k.ladder, &k.theme, press)
}

pub(super) fn more(
    id: &'static str,
    show: fn(&mut Files, &mut Context<Files>),
    cx: Cx,
    k: &Kit,
) -> AnyElement {
    let press = cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| show(view, cx));
    let more = design::button(id, say!(show_more), &k.ladder, &k.theme, press);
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
        .child(design::cell(design::Column::Share(1.), say!(name)))
        .child(cells(say!(kind), say!(size).to_owned()))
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
    (columns, seen): (bool, Seen),
    k: &Kit,
) -> Stateful<Div> {
    let name = name_of(&entry.path).to_owned();
    let aside = match columns {
        true => cells(
            words::entry_kind(entry, seen),
            words::shown_size(&entry.node, seen),
        )
        .into_any_element(),
        false => words::shown_aside(entry, seen).into_any_element(),
    };
    let caption = words::shown_caption(&entry.node, seen);
    let said = design::heard([name.clone(), caption]);
    let named = match &entry.node {
        NodeRow::Symlink { target } => leads_to(name, target, k).into_any_element(),
        _ => name.into_any_element(),
    };
    pointed_row(row_look(id, entry_glyph(entry, seen), named, aside, k), k).aria_label(said)
}

fn leads_to(name: String, target: &str, k: &Kit) -> StyledText {
    let after_the_name = name.len();
    let said = format!("{name} → {target}");
    let muted = HighlightStyle {
        color: Some(k.theme.muted),
        ..HighlightStyle::default()
    };
    let target = (after_the_name..said.len(), muted);
    StyledText::new(said).with_highlights([target])
}
