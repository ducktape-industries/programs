//! A snapshot's screen: who made it, when, at which block, its id, then
//! what it changed against its parent, path by path. New design in the
//! kit's look; nearest Expo screen
//! `mobile/app/(tabs)/forge/[repo]/code/[...path].tsx`. Reads the snapshot
//! on screen; writes Back.
use files_contract::{BlobId, SnapshotRow};
use view::FontWeight;
use view::design::{date, grouped};

use super::*;
use crate::state::Snapshot;

pub(super) fn snapshot(view: &Files, id: BlobId, cx: Cx, k: &Kit) -> AnyElement {
    let shown = view.snapshot_at(id);
    let title = match shown.and_then(|snapshot| snapshot.row.as_ref()) {
        Some(row) => words::snapshot(row.seq),
        None => say!(snapshot).to_owned(),
    };
    let body = match shown {
        Some(snapshot) => match &snapshot.row {
            Some(row) => found(view, row, snapshot, cx, k),
            None => quiet("files-no-snapshot", say!(files_names_no_such_snapshot), k),
        },
        None => match view.snapshot.failed() {
            Some(refusal) => refused("files-snapshot", refusal, cx, k),
            None => to_come::snapshot(k),
        },
    };
    page("files-snapshot", title, view, cx, k)
        .child(scroller("files-page").child(body))
        .into_any_element()
}

fn found(view: &Files, row: &SnapshotRow, snapshot: &Snapshot, cx: Cx, k: &Kit) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .child(
            design::section(&k.theme)
                .child(
                    div()
                        .id("files-snapshot-message")
                        .text_type(k.ladder.heading)
                        .font_weight(FontWeight::MEDIUM)
                        .child(words::message_or_none(&row.message).to_owned()),
                )
                .child(key_value(
                    say!(by),
                    words::author(&row.author, view.accounts.names()),
                    k,
                ))
                .child(key_value(say!(time), date(row.time), k))
                .child(key_value(say!(block), data(grouped(row.height), k), k))
                .child(key_value(
                    say!(snapshot),
                    crate::ui::history::snapshot_id(view, row.id, cx, k),
                    k,
                )),
        )
        .child(design::section_head(
            "files/changes-head",
            say!(changes),
            &k.ladder,
            &k.theme,
        ))
        .child(changed(view, row, snapshot, cx, k))
        .into_any_element()
}

fn changed(view: &Files, row: &SnapshotRow, snapshot: &Snapshot, cx: Cx, k: &Kit) -> AnyElement {
    if let Some(note) = words::changes_note(row, &snapshot.changes) {
        return quiet("files-changes-note", note, k);
    }
    crate::ui::history::change_rows(view, snapshot, cx, k, |id, path, kind, opens| {
        let path = design::one_line(data(path.to_owned(), k), &k.ladder)
            .when(!k.ladder.narrow, Styled::text_ellipsis_middle);
        let caption = design::row_caption(kind, &k.ladder, &k.theme);
        design::row(id, &k.ladder, &k.theme)
            .min_h(k.ladder.row_tall)
            .child(design::row_words(path).child(caption))
            .when(opens, |row| {
                design::pressed(row.child(design::chevron(&k.ladder, &k.theme)), &k.ladder)
            })
    })
}
