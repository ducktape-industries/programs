//! The sidebar's rows over the host's events, natively: what an opening, a retitle, a notice, a
//! star and a removal write, and the order the rows show in.
use view::methods::{SlotNotice, SlotNotices, SlotOpened, SlotPane, SlotWindow, SlotWindows};

use crate::model::{OpenItem, Rows, Writes, open_key, pushed_key};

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

fn opened(window: u32, program: &str, item: &str, title: &str) -> SlotOpened {
    SlotOpened {
        window,
        program: program.into(),
        item: item.into(),
        title: title.into(),
        retitled: false,
    }
}

fn retitled(window: u32, program: &str, item: &str, title: &str) -> SlotOpened {
    SlotOpened {
        retitled: true,
        ..opened(window, program, item, title)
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

fn applied(rows: &mut Rows, writes: Writes) {
    rows.apply(&writes);
}

#[test]
fn only_an_opening_in_this_window_adds_its_row_and_only_when_absent() {
    let mut rows = Rows::default();
    assert!(rows.opened(&opened(2, "pages", "7", "Plans"), 1).is_empty());
    let writes = rows.opened(&opened(1, "chat", "general", "#general"), 1);
    assert_eq!(writes.open.len(), 1);
    assert_eq!(writes.open[0].0, open_key("chat", "general"));
    applied(&mut rows, writes);
    let starred = rows.starred(&open_key("chat", "general"));
    applied(&mut rows, starred);
    assert!(
        rows.opened(&opened(1, "chat", "general", "#general"), 1)
            .is_empty(),
        "opening a known item again rewrites nothing, so its star stays"
    );
    assert!(rows.opened(&opened(1, "chat", "", ""), 1).is_empty());
}

#[test]
fn a_removed_row_stays_gone_through_everything_but_a_new_opening() {
    let mut rows = Rows::default();
    let writes = rows.opened(&opened(1, "pages", "7", "Plans"), 1);
    applied(&mut rows, writes);
    let key = open_key("pages", "7");
    let removed = rows.removed(&key);
    applied(&mut rows, removed);
    for title in ["Plans", "Plans, commented", "Plans, written"] {
        assert!(
            rows.opened(&retitled(1, "pages", "7", title), 1).is_empty(),
            "work in the page it still shows renames no row into being"
        );
    }
    let again = rows.opened(&opened(1, "pages", "7", "Plans"), 1);
    assert_eq!(again.open.len(), 1, "opened again, it is a row again");
    assert_eq!(again.open[0].0, key);
}

#[test]
fn a_title_lands_only_on_the_row_of_the_item_it_names() {
    let mut rows = Rows::default();
    for (room, title) in [("general", "#general"), ("all", "#engineering/all")] {
        let writes = rows.opened(&opened(1, "chat", room, title), 1);
        applied(&mut rows, writes);
    }
    let titles: Vec<_> = rows
        .shown()
        .into_iter()
        .map(|(_, item)| item.title.as_str())
        .collect();
    assert_eq!(titles, ["#general", "#engineering/all"]);
}

#[test]
fn a_notice_pushes_its_item_once_and_a_removed_row_stays_gone_until_a_later_post() {
    let mut rows = Rows::default();
    let front = windows(1, 1, &[(1, "pages", "7")]);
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
fn opening_a_pushed_item_clears_its_mark_and_keeps_its_place_and_a_retitle_keeps_it() {
    let mut rows = Rows::default();
    let front = windows(1, 1, &[(1, "pages", "7")]);
    let pushed = rows.notices_moved(&front, &notices(&[("chat", "general", 10)]));
    applied(&mut rows, pushed);
    let renamed = rows.opened(&retitled(1, "chat", "general", "#lobby"), 1);
    assert!(renamed.open[0].1.pushed, "a retitle is no opening");
    let writes = rows.opened(&opened(1, "chat", "general", "#general"), 1);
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
fn a_retitle_renames_its_row_keeping_its_star_and_an_empty_title_keeps_the_one_kept() {
    let mut rows = Rows::default();
    let writes = rows.opened(&opened(1, "pages", "7", "#7"), 1);
    applied(&mut rows, writes);
    let starred = rows.starred(&open_key("pages", "7"));
    applied(&mut rows, starred);
    let writes = rows.opened(&retitled(1, "pages", "7", "Plans"), 1);
    let (_, item) = &writes.open[0];
    assert_eq!(item.title, "Plans");
    assert!(item.favourite, "a new title keeps the star");
    applied(&mut rows, writes);
    assert!(
        rows.opened(&retitled(1, "pages", "7", ""), 1).is_empty(),
        "an empty title keeps the one kept"
    );
    let front = windows(1, 1, &[(1, "pages", "7")]);
    let pushed = rows.notices_moved(&front, &notices(&[("chat", "general", 10)]));
    assert_eq!(pushed.open[0].1.title, "#general");
}
