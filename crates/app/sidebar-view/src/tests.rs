//! The sidebar's rows over the host's state, natively: what a window, a notice, a star and a
//! removal write, and the order the rows show in.
use view::methods::{SlotNotice, SlotNotices, SlotPane, SlotWindow, SlotWindows};

use crate::model::{OpenItem, Rows, open_key, pushed_key};

fn windows(here: u32, front: u32, panes: &[(u32, &str, &str)]) -> SlotWindows {
    let mut windows: Vec<SlotWindow> = Vec::new();
    for (window, program, item) in panes {
        let pane = SlotPane {
            program: (*program).into(),
            item: (*item).into(),
            title: format!("#{item}"),
        };
        match windows.iter_mut().find(|seen| seen.window == *window) {
            Some(seen) => seen.panes.push(pane),
            None => windows.push(SlotWindow {
                window: *window,
                panes: vec![pane],
                front_pane: 0,
            }),
        }
    }
    SlotWindows {
        here,
        front: Some(front),
        windows,
    }
}

fn notices(rows: &[(&str, &str, u64)]) -> SlotNotices {
    SlotNotices {
        rows: rows
            .iter()
            .map(|(program, item, posted)| SlotNotice {
                program: (*program).into(),
                item: (*item).into(),
                title: format!("#{item}"),
                posted: *posted,
            })
            .collect(),
    }
}

fn applied(rows: &mut Rows, writes: crate::model::Writes) {
    rows.apply(&writes);
}

#[test]
fn only_the_copy_in_an_items_window_adds_it_and_only_when_absent() {
    let mut rows = Rows::default();
    let both = windows(1, 1, &[(1, "chat", "general"), (2, "pages", "7")]);
    let writes = rows.windows_moved(&both);
    assert_eq!(writes.open.len(), 1);
    assert_eq!(writes.open[0].0, open_key("chat", "general"));
    applied(&mut rows, writes);
    let starred = rows.starred(&open_key("chat", "general"));
    applied(&mut rows, starred);
    assert!(
        rows.windows_moved(&both).is_empty(),
        "a known item is never rewritten, so its star stays"
    );
}

#[test]
fn a_pane_showing_nothing_adds_no_row() {
    let rows = Rows::default();
    assert!(
        rows.windows_moved(&windows(1, 1, &[(1, "chat", "")]))
            .is_empty()
    );
}

#[test]
fn a_notice_pushes_its_item_once_and_a_removed_row_stays_gone_until_a_later_post() {
    let mut rows = Rows::default();
    let front = windows(1, 1, &[(1, "pages", "7")]);
    let opened = rows.windows_moved(&front);
    applied(&mut rows, opened);
    let two_mentions = notices(&[("chat", "general", 10), ("chat", "general", 12)]);
    let writes = rows.notices_moved(&front, &two_mentions);
    assert_eq!(
        writes.open.len(),
        1,
        "two mentions in one room make one row"
    );
    assert!(writes.open[0].1.pushed);
    assert_eq!(writes.handled, vec![(pushed_key("chat", "general"), 12)]);
    applied(&mut rows, writes);
    let removed = rows.removed(&open_key("chat", "general"));
    applied(&mut rows, removed);
    assert!(
        rows.notices_moved(&front, &two_mentions).is_empty(),
        "a handled notice never brings it back"
    );
    let later = notices(&[("chat", "general", 12), ("chat", "general", 20)]);
    assert_eq!(
        rows.notices_moved(&front, &later).open.len(),
        1,
        "a later post is a new push"
    );
}

#[test]
fn only_the_front_copy_handles_notices_and_a_notice_gone_from_the_centre_drops_its_mark() {
    let mut rows = Rows::default();
    let behind = windows(2, 1, &[(1, "pages", "7"), (2, "chat", "x")]);
    let mention = notices(&[("chat", "general", 10)]);
    assert!(rows.notices_moved(&behind, &mention).is_empty());
    let front = windows(1, 1, &[(1, "pages", "7")]);
    let pushed = rows.notices_moved(&front, &mention);
    applied(&mut rows, pushed);
    let cleared = rows.notices_moved(&front, &notices(&[]));
    assert_eq!(cleared.dropped, vec![pushed_key("chat", "general")]);
}

#[test]
fn opening_a_pushed_item_clears_its_mark_and_keeps_its_place() {
    let mut rows = Rows::default();
    let front = windows(1, 1, &[(1, "pages", "7")]);
    let pushed = rows.notices_moved(&front, &notices(&[("chat", "general", 10)]));
    applied(&mut rows, pushed);
    let opened = windows(1, 1, &[(1, "chat", "general")]);
    let writes = rows.windows_moved(&opened);
    let (_, seen) = &writes.open[0];
    assert!(!seen.pushed);
    assert_eq!(seen.opened, 0);
}

#[test]
fn starred_rows_come_first_then_the_order_they_were_opened() {
    let mut rows = Rows::default();
    let item = |program: &str, item: &str, opened, favourite| OpenItem {
        program: program.into(),
        item: item.into(),
        title: String::new(),
        opened,
        favourite,
        pushed: false,
    };
    rows.open
        .insert(open_key("chat", "a"), item("chat", "a", 0, false));
    rows.open
        .insert(open_key("chat", "b"), item("chat", "b", 1, true));
    rows.open
        .insert(open_key("chat", "c"), item("chat", "c", 2, false));
    let order: Vec<_> = rows
        .shown()
        .into_iter()
        .map(|(_, item)| item.item.as_str())
        .collect();
    assert_eq!(order, ["b", "a", "c"]);
}

#[test]
fn a_row_shows_the_title_its_view_or_notice_gave_and_takes_a_new_one_keeping_its_star() {
    let mut rows = Rows::default();
    let opened = rows.windows_moved(&windows(1, 1, &[(1, "pages", "7")]));
    assert_eq!(opened.open[0].1.title, "#7");
    applied(&mut rows, opened);
    let starred = rows.starred(&open_key("pages", "7"));
    applied(&mut rows, starred);
    let mut renamed = windows(1, 1, &[(1, "pages", "7")]);
    renamed.windows[0].panes[0].title = "Plans".into();
    let writes = rows.windows_moved(&renamed);
    let (_, item) = &writes.open[0];
    assert_eq!(item.title, "Plans");
    assert!(item.favourite, "a new title keeps the star");
    applied(&mut rows, writes);
    renamed.windows[0].panes[0].title = String::new();
    assert!(
        rows.windows_moved(&renamed).is_empty(),
        "a pane that sent no title yet keeps the one kept"
    );
    let pushed = rows.notices_moved(&renamed, &notices(&[("chat", "general", 10)]));
    assert_eq!(pushed.open[0].1.title, "#general");
}
