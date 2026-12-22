//! The history screen: every snapshot, newest first, each opening its
//! screen. New design in the kit's
//! look; nearest Expo screen
//! `mobile/app/(tabs)/forge/[repo]/code/[...path].tsx` (its rows). Reads
//! the history and the authors' names; writes the route.
use files_contract::SnapshotRow;
use view::{Div, Stateful};

use super::*;
use crate::state::{History, SNAPSHOT_GLYPH};

pub(super) fn history(view: &Files, cx: Cx, k: &Kit) -> AnyElement {
    let refusal = view.history.refused();
    let again = refusal.map(|why| refused("files-history", why, cx, k));
    let body = match &*view.history {
        Loadable::Ready(history) | Loadable::Reloading(history, _) => listed(view, history, cx, k),
        Loadable::Failed(refusal) => refused("files-history", refusal, cx, k),
        Loadable::Idle | Loadable::Loading(_) => {
            waiting("files-history-reading", words::READING_HISTORY, k)
        }
    };
    page("files-history", words::HISTORY, view, cx, k)
        .child(scroller("files-page").children(again).child(body))
        .into_any_element()
}

fn listed(view: &Files, history: &History, cx: Cx, k: &Kit) -> AnyElement {
    if history.snapshots.is_empty() {
        return design::empty_state(
            "files-no-snapshots",
            "history",
            words::NO_SNAPSHOTS,
            words::NO_SNAPSHOTS_DETAIL,
            &k.ladder,
            &k.theme,
        )
        .into_any_element();
    }
    let older = history.older.then(|| quiet("files-older", words::OLDER, k));
    div()
        .flex()
        .flex_col()
        .children(
            view::keyed(&history.snapshots, |snapshot| {
                format!("files/snapshot/{}", snapshot.seq)
            })
            .map(|(id, snapshot)| snapshot_row(view, id, snapshot, cx, k)),
        )
        .children(older)
        .into_any_element()
}

fn snapshot_row(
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
    let author = words::author(&snapshot.author, view.names.ready());
    let caption = words::byline(author, snapshot.time);
    opening_row(
        row_id,
        SNAPSHOT_GLYPH,
        words::message_or_none(&snapshot.message).to_owned(),
        caption,
        k,
        open,
    )
}
