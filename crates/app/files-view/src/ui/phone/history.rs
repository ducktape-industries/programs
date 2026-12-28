//! The history screen: every snapshot, newest first, each opening its
//! screen. New design in the kit's
//! look; nearest Expo screen
//! `mobile/app/(tabs)/forge/[repo]/code/[...path].tsx` (its rows). Reads
//! the history and the authors' names; writes the route.
use files_contract::SnapshotRow;

use super::*;
use crate::state::SNAPSHOT_GLYPH;
use view::Paged;

pub(super) fn history(view: &Files, cx: Cx, k: &Kit) -> AnyElement {
    let shown = view.history.as_ref();
    let refusal = shown.and_then(Paged::stale);
    let again = refusal.map(|why| refused("files-history", why, cx, k));
    let body = match shown.filter(|history| !history.is_loading()) {
        None => to_come::history("files-history-reading", k),
        Some(history) => match history.failed() {
            Some(refusal) => refused("files-history", refusal, cx, k),
            None => listed(view, history, cx, k),
        },
    };
    let newer = shown.and_then(|history| crate::ui::history::newer(history, cx, k));
    page("files-history", say!(history), view, cx, k)
        .when_some(newer, |page, newer| {
            page.trailing(newer.px(design::space::SM))
        })
        .child(
            scroller("files-page")
                .track_scroll(&view.list_scroll)
                .children(again)
                .child(body),
        )
        .into_any_element()
}

fn listed(view: &Files, history: &Paged<SnapshotRow, Files>, cx: Cx, k: &Kit) -> AnyElement {
    if crate::ui::history::is_empty(history) {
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
    let older = crate::ui::history::older(history, cx, k);
    let (list, made) = view.snapshots_list(history.rows(), cx);
    let rows = view::keyed(history.rows(), |snapshot| {
        format!("files/snapshot/{}", snapshot.seq)
    });
    let rows = rows.enumerate().map(|(at, (id, snapshot))| {
        let author = words::author(&snapshot.author, view.accounts.names());
        let caption = words::byline(author, snapshot.time);
        let words = (
            words::message_or_none(&snapshot.message).to_owned(),
            caption,
        );
        let row = listed_row(id, SNAPSHOT_GLYPH, words, made.is_lit(at), k);
        made.option(at, row, false)
    });
    let rows: Vec<_> = rows.collect();
    div()
        .flex()
        .flex_col()
        .child(list.flex().flex_col().children(rows))
        .children(older)
        .into_any_element()
}
