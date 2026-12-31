//! The history: every snapshot newest first, each opening its page; and one snapshot's page, who made it
//! and when, and what it changed against its parent. Split, the history
//! is listed beside the snapshot open, its rows marked. Reads the
//! history, the authors' names and the snapshot on screen; writes the
//! route.
use files_contract::{BlobId, SnapshotRow};
use view::design::{Further, date, grouped};
use view::{Div, Stateful};

use super::*;
use crate::state::{SNAPSHOT_GLYPH, Snapshot};
use view::Paged;

pub(super) fn read_history<'a>(
    view: &'a Files,
    waiting: &'static str,
    cx: Cx,
    k: &Kit,
) -> Result<&'a Paged<SnapshotRow, Files>, AnyElement> {
    let history = view
        .history
        .as_ref()
        .filter(|history| !history.is_loading());
    let Some(history) = history else {
        return Err(to_come::history(waiting, k));
    };
    match history.failed() {
        Some(refusal) => Err(refused("files-history", refusal, cx, k)),
        None => Ok(history),
    }
}

pub(super) fn is_empty(history: &Paged<SnapshotRow, Files>) -> bool {
    history.rows().is_empty() & matches!(history.further(), Further::Ended)
}

pub(super) fn history(view: &Files, marked: Option<BlobId>, cx: Cx, k: &Kit) -> AnyElement {
    let history = match read_history(view, "files-history-reading", cx, k) {
        Ok(history) => history,
        Err(waiting) => return waiting,
    };
    let refusal = history.stale();
    let again = refusal.map(|why| refused("files-history", why, cx, k));
    div()
        .id("files-history")
        .flex()
        .flex_col()
        .children(again)
        .child(snapshots(view, history, marked, cx, k))
        .into_any_element()
}

fn snapshots(
    view: &Files,
    history: &Paged<SnapshotRow, Files>,
    marked: Option<BlobId>,
    cx: Cx,
    k: &Kit,
) -> AnyElement {
    if is_empty(history) {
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
    let older = older(history, cx, k);
    let (list, made) = view.snapshots_list(history.rows(), cx);
    let rows = snapshot_ids(history.rows()).enumerate();
    let rows = rows.map(|(at, (id, snapshot))| {
        let (look, said) = snapshot_look(view, id, snapshot, k);
        let is_marked = marked == Some(snapshot.id);
        let row = pointed_row(look, k)
            .aria_label(said)
            .when(made.is_lit(at), |row| row.bg(k.theme.surface));
        mark(made.option(at, row, is_marked), is_marked, k)
    });
    let rows: Vec<_> = rows.collect();
    div()
        .flex()
        .flex_col()
        .child(
            heading("files/snapshots-head", say!(history), None, k).children(newer(history, cx, k)),
        )
        .child(list.flex().flex_col().children(rows))
        .children(older)
        .into_any_element()
}

pub(super) fn newer(history: &Paged<SnapshotRow, Files>, cx: Cx, k: &Kit) -> Option<Div> {
    let newer = history.newer()?;
    let press = cx.listener(|view: &mut Files, event: &ClickEvent, window, cx| {
        view.show_newer_snapshots(event, window, cx)
    });
    let names = ("files-newer", say!(snapshots_in_text));
    Some(design::show_new(newer, names, &k.ladder, &k.theme, press))
}

pub(super) fn older(history: &Paged<SnapshotRow, Files>, cx: Cx, k: &Kit) -> Option<Stateful<Div>> {
    let press = cx.listener(|view: &mut Files, _: &ClickEvent, _, cx| view.older_snapshots(cx));
    let names = ("files-older", say!(snapshots_in_text));
    design::show_more(history.further(), names, &k.ladder, &k.theme, press)
}

pub(super) fn snapshot_ids(
    snapshots: &[SnapshotRow],
) -> impl Iterator<Item = (ElementId, &SnapshotRow)> {
    view::keyed(snapshots, |snapshot| {
        format!("files/snapshot/{}", snapshot.seq)
    })
}

pub(super) fn snapshot_row(
    view: &Files,
    row_id: ElementId,
    snapshot: &SnapshotRow,
    cx: Cx,
    k: &Kit,
) -> Stateful<Div> {
    let id = snapshot.id;
    let open = cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| {
        view.open(Route::Snapshot(id), cx)
    });
    let (look, said) = snapshot_look(view, row_id, snapshot, k);
    pointed_row(look, k)
        .role(Role::Button)
        .focusable()
        .aria_label(said)
        .on_click(open)
}

fn snapshot_look(
    view: &Files,
    id: ElementId,
    snapshot: &SnapshotRow,
    k: &Kit,
) -> (Stateful<Div>, String) {
    let author = words::author(&snapshot.author, view.accounts.names());
    let message = words::message_or_none(&snapshot.message).to_owned();
    let byline = words::byline(author.clone(), snapshot.time);
    let said = design::heard([message.clone(), byline]);
    let aside = aside(author, snapshot.time);
    (row_look(id, SNAPSHOT_GLYPH, message, aside, k), said)
}

fn aside(author: String, time: u64) -> Div {
    let is_read = !author.is_empty();
    let line = || div().flex().gap(space::XXS);
    let by = line()
        .flex_none()
        .w(design::widths::COLUMN)
        .justify_end()
        .child(div().min_w_0().truncate().child(author))
        .when(is_read, |by| by.child("·"));
    line().child(by).child(date(time))
}

pub(super) fn snapshot(view: &Files, id: BlobId, cx: Cx, k: &Kit) -> AnyElement {
    let page = div().id("files-snapshot").flex().flex_col();
    let Some(snapshot) = view.snapshot_at(id) else {
        let waiting = match view.snapshot.failed() {
            Some(refusal) => refused("files-snapshot", refusal, cx, k),
            None => to_come::snapshot(k),
        };
        return page.child(waiting).into_any_element();
    };
    let Some(row) = &snapshot.row else {
        return page
            .child(
                design::quiet(say!(files_names_no_such_snapshot), &k.theme)
                    .id("files-no-snapshot")
                    .px(space::BLOCK)
                    .py(space::LG),
            )
            .into_any_element();
    };
    page.child(title(
        "files-snapshot-title",
        words::message_or_none(&row.message),
        Some(words::snapshot(row.seq)),
        k,
    ))
    .child(
        design::section(&k.theme)
            .child(line(
                say!(by),
                words::author(&row.author, view.accounts.names()),
                k,
            ))
            .child(line(say!(time), date(row.time), k))
            .child(line(say!(block), data(grouped(row.height)), k))
            .child(line(say!(snapshot), snapshot_id(view, row.id, cx, k), k)),
    )
    .child(heading("files/changes-head", say!(changes), None, k))
    .child(changes(view, row, snapshot, cx, k))
    .into_any_element()
}

pub(super) fn snapshot_id(view: &Files, id: BlobId, cx: Cx, k: &Kit) -> Div {
    let hex = abi::hex(id.digest());
    design::value_to_copy(
        "files-snapshot-id",
        say!(snapshot_id),
        hex,
        &k.ladder,
        &k.theme,
    )
    .mono()
    .copies(&view.answers, |view: &mut Files| &mut view.answers, cx)
}

fn changes(view: &Files, row: &SnapshotRow, snapshot: &Snapshot, cx: Cx, k: &Kit) -> AnyElement {
    if let Some(note) = words::changes_note(row, &snapshot.changes) {
        return design::quiet(note, &k.theme)
            .id("files-changes-note")
            .px(space::BLOCK)
            .py(space::MD)
            .into_any_element();
    }
    change_rows(view, snapshot, cx, k, |id, path, kind, opens| {
        design::table_row(id, &k.ladder, &k.theme)
            .px(space::BLOCK)
            .child(
                design::cell(design::Column::Fixed(design::widths::LABEL), kind)
                    .text_color(k.theme.muted),
            )
            .child(
                design::cell(design::Column::Share(1.), data(path.to_owned()))
                    .text_ellipsis_middle(),
            )
            .when(opens, |row| pointed_row(menu::carries(row, path, view), k))
    })
}

pub(super) fn change_rows(
    view: &Files,
    snapshot: &Snapshot,
    cx: Cx,
    k: &Kit,
    draw: impl Fn(ElementId, &str, &'static str, bool) -> Stateful<Div>,
) -> AnyElement {
    let (shown, goes_on) = view.changes_of(snapshot);
    let (list, made) = view.changes_list((shown, goes_on), cx);
    let lines = view::keyed(shown, |entry| format!("files/change:{}", entry.path));
    let mut has_links = false;
    let lines = lines.enumerate().map(|(at, (id, entry))| {
        let kind = words::diff_kind(entry.kind);
        let opens = crate::keys::opens_current(entry.kind);
        has_links |= opens;
        let action = opens.then(|| say!(opens_current_contents).to_owned());
        let said = [kind.to_owned(), entry.path.clone()]
            .into_iter()
            .chain(action);
        let row = draw(id, &entry.path, kind, opens)
            .aria_label(design::heard(said))
            .when(made.is_lit(at), |row| row.bg(k.theme.surface));
        made.option(at, row, false)
    });
    let lines: Vec<_> = lines.collect();
    let note = has_links.then(|| {
        div()
            .px(space::BLOCK)
            .pb(space::SM)
            .text_type(k.ladder.secondary)
            .text_color(k.theme.muted)
            .child(say!(added_and_changed_items_open))
    });
    let more = goes_on.then(|| folder::more("files-more-changes", Files::more_changes, cx, k));
    div()
        .flex()
        .flex_col()
        .children(note)
        .child(list.flex().flex_col().children(lines))
        .children(more)
        .into_any_element()
}
