//! The sidebar's rows over the host's events, natively: what an opening, a retitle, a notice, a
//! star and a removal write, and the order the rows show in.
use view::methods::{SlotNotice, SlotNotices, SlotOpened, SlotPane, SlotWindow, SlotWindows};

use abi::BlobId;
use programs::Programs;
use view::methods::{
    BlobManifest, CarriedView, Manifested, SlotRail, SlotRow, WatchSlotOpened, WatchSlotRail,
};
use view::prelude::Query as Asked;
use view::testing::TestAppContext;
use view::wire::manifest::Manifest;

use crate::Sidebar;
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
    assert_eq!(seen.place, 0);
}

#[test]
fn starred_rows_come_first_then_the_order_they_were_opened() {
    let mut rows = Rows::default();
    let item = |program: &str, item: &str, place, favourite| OpenItem {
        program: program.into(),
        item: item.into(),
        title: String::new(),
        place,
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

#[test]
fn a_row_placed_onto_another_of_its_section_moves_only_the_rows_between_and_a_new_one_goes_last() {
    let mut rows = Rows::default();
    for item in ["a", "b", "c", "d"] {
        let writes = rows.opened(&opened(1, "chat", item, ""), 1);
        applied(&mut rows, writes);
    }
    let starred = rows.starred(&open_key("chat", "d"));
    applied(&mut rows, starred);
    let key = |item: &str| open_key("chat", item);
    assert!(
        rows.placed(&key("a"), &key("d")).is_empty(),
        "a starred row is another section"
    );
    assert!(rows.placed(&key("a"), &key("a")).is_empty());
    let writes = rows.placed(&key("a"), &key("c"));
    assert_eq!(writes.open.len(), 3);
    applied(&mut rows, writes);
    let writes = rows.opened(&opened(1, "chat", "e", ""), 1);
    applied(&mut rows, writes);
    let order: Vec<_> = rows
        .shown()
        .into_iter()
        .map(|(_, item)| item.item.as_str())
        .collect();
    assert_eq!(order, ["d", "b", "c", "a", "e"]);
    let writes = rows.placed(&key("e"), &key("b"));
    assert_eq!(writes.open.len(), 4, "e, b, c and a each move one place");
}

#[test]
fn rows_kept_on_one_place_are_placed_apart_when_one_is_dragged_onto_the_other() {
    let mut rows = Rows::default();
    let item = |item: &str| OpenItem {
        program: "chat".into(),
        item: item.into(),
        title: String::new(),
        place: 5,
        favourite: false,
        pushed: false,
    };
    rows.open.insert(open_key("chat", "a"), item("a"));
    rows.open.insert(open_key("chat", "b"), item("b"));
    let writes = rows.placed(&open_key("chat", "b"), &open_key("chat", "a"));
    applied(&mut rows, writes);
    let order: Vec<_> = rows
        .shown()
        .into_iter()
        .map(|(_, item)| (item.item.as_str(), item.place))
        .collect();
    assert_eq!(order, [("b", 5), ("a", 6)]);
}

fn manifest_naming(icon: &str) -> Manifested {
    Manifested {
        size: 512,
        view: Some(CarriedView {
            size: 256,
            manifest: Some(Manifest {
                wire_id: String::new(),
                name: "Chat".into(),
                description: String::new(),
                capabilities: Vec::new(),
                min_width: 0,
                targets: Vec::new(),
                icon: icon.into(),
                tint: view::Tint::None,
                width: None,
            }),
        }),
    }
}

#[test]
fn an_open_row_draws_the_icon_its_programs_view_manifest_names() {
    let mut cx = TestAppContext::new();
    let rail = cx.host().stream::<WatchSlotRail>();
    let openings = cx.host().stream::<WatchSlotOpened>();
    cx.host().handle::<Asked<Programs>>(|query| {
        Ok(match query {
            programs::Query::Roster => programs::Reply::Roster {
                height: 10,
                programs: vec![programs::Entry {
                    program: "chat".into(),
                    code: BlobId::Sha256([1; 32]),
                    params: Vec::new(),
                }],
                views: Vec::new(),
            },
            other => panic!("unexpected query: {other:?}"),
        })
    });
    cx.host()
        .handle::<BlobManifest>(|_| Ok(Some(manifest_naming("icons/messages-square.svg"))));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    openings.send(opened(0, "chat", "general", "#general"));
    rail.send(SlotRail {
        rows: vec![SlotRow {
            program: "chat".into(),
            label: "Chat".into(),
            ..SlotRow::default()
        }],
    });
    cx.run_until_parked();
    let row = format!(
        "{:?}",
        cx.node(&format!("row-{}", open_key("chat", "general")))
    );
    assert!(row.contains("icons/messages-square.svg"), "{row}");
    assert_eq!(
        cx.host().requests::<BlobManifest>(),
        [format!("sha256:{}", "01".repeat(32))]
    );
    rail.send(SlotRail {
        rows: vec![SlotRow {
            program: "chat".into(),
            label: "Chat".into(),
            badge: 2,
            ..SlotRow::default()
        }],
    });
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<BlobManifest>().len(),
        1,
        "a program whose icon is read is not asked again"
    );
}

fn press(position: view::Point<view::Pixels>) -> view::MouseDownEvent {
    view::MouseDownEvent {
        button: view::MouseButton::Left,
        position,
        modifiers: Default::default(),
        click_count: 1,
        first_mouse: false,
    }
}

fn moved(position: view::Point<view::Pixels>) -> view::MouseMoveEvent {
    view::MouseMoveEvent {
        position,
        pressed_button: Some(view::MouseButton::Left),
        modifiers: Default::default(),
    }
}

fn release(position: view::Point<view::Pixels>) -> view::MouseUpEvent {
    view::MouseUpEvent {
        button: view::MouseButton::Left,
        position,
        modifiers: Default::default(),
        click_count: 1,
    }
}

#[test]
fn an_open_row_dragged_onto_another_of_its_section_takes_its_place() {
    let mut cx = TestAppContext::new();
    let openings = cx.host().stream::<WatchSlotOpened>();
    let view = cx.open::<Sidebar>();
    cx.run_until_parked();
    for item in ["a", "b", "c"] {
        openings.send(opened(0, "chat", item, &format!("#{item}")));
    }
    cx.run_until_parked();
    let keys: Vec<String> = ["a", "b", "c"]
        .iter()
        .map(|item| open_key("chat", item))
        .collect();
    for (at, key) in keys.iter().enumerate() {
        let top = 30. * at as f32;
        cx.simulate_bounds(&format!("bounds-{key}"), (0., top), (200., 30.));
    }
    let at = |row: usize| view::Point {
        x: view::px(100.),
        y: view::px(15. + 30. * row as f32),
    };
    cx.simulate_mouse_down(&format!("row-{}", keys[0]), press(at(0)));
    cx.simulate_mouse_move(&format!("row-{}", keys[2]), moved(at(2)));
    cx.run_until_parked();
    let onto = keys[2].clone();
    let lands = view.read(move |sidebar| sidebar.landing(&onto));
    assert_eq!(lands, Some(true), "from above, it lands below");
    cx.simulate_mouse_up(&format!("row-{}", keys[2]), release(at(2)));
    cx.run_until_parked();
    let shown = view.read(|sidebar| {
        (sidebar.rows.shown().into_iter())
            .map(|(_, item)| item.item.clone())
            .collect::<Vec<_>>()
    });
    assert_eq!(shown, ["b", "c", "a"]);
    assert!(view.read(|sidebar| sidebar.drag.is_none()));
}

#[test]
fn a_refused_roster_is_logged_once_and_not_asked_again_on_a_later_rail() {
    let mut cx = TestAppContext::new();
    let rail = cx.host().stream::<WatchSlotRail>();
    cx.host()
        .refuse::<Asked<Programs>>("unavailable", "the node is behind");
    cx.open::<Sidebar>();
    cx.run_until_parked();
    let chat = |badge| SlotRail {
        rows: vec![SlotRow {
            program: "chat".into(),
            label: "Chat".into(),
            badge,
            ..SlotRow::default()
        }],
    };
    rail.send(chat(0));
    cx.run_until_parked();
    rail.send(chat(3));
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Asked<Programs>>().len(), 1);
    assert!(cx.host().requests::<BlobManifest>().is_empty());
}

#[test]
fn a_removed_row_closes_its_item_everywhere_as_the_slot_close_scenario_plays() {
    use view::testing::Replay;
    use view::wire::scenario::{self, Seat};
    let played = scenario::read("slot-close").expect("the scenario reads");
    let mut cx = TestAppContext::new();
    let mut replay = Replay::new(&cx, &played, Seat::Slot);
    cx.open::<Sidebar>();
    cx.run_until_parked();
    replay.until(&mut cx, "slot.close");
    let key = open_key("rooms", "room-9");
    assert!(
        cx.find(&format!("row-{key}")).is_some(),
        "the opening in this window adds the item's row"
    );
    cx.simulate_click(&format!("remove-{key}"));
    replay.rest(&mut cx);
    assert!(cx.find(&format!("row-{key}")).is_none());
}
