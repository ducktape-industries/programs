//! The sidebar's rows over the host's events, natively: what an opening, a retitle, a notice, a
//! star and a removal write, and the order the rows show in.
use view::methods::{SlotNotice, SlotNotices, SlotPane, SlotShowing, SlotWindow, SlotWindows};

use abi::BlobId;
use programs::Programs;
use view::methods::{
    BlobManifest, CarriedView, Manifested, SlotRail, SlotRow, WatchSlotRail, WatchSlotShowing,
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

fn opened(window: u32, program: &str, item: &str, title: &str) -> SlotShowing {
    SlotShowing {
        window,
        program: program.into(),
        item: item.into(),
        title: title.into(),
        retitled: false,
        before: String::new(),
    }
}

fn turned(program: &str, before: &str, item: &str, title: &str) -> SlotShowing {
    SlotShowing {
        before: before.into(),
        ..opened(1, program, item, title)
    }
}

fn shown_titles(rows: &Rows) -> Vec<String> {
    (rows.shown().into_iter())
        .map(|(_, item)| item.title.clone())
        .collect()
}

fn retitled(window: u32, program: &str, item: &str, title: &str) -> SlotShowing {
    SlotShowing {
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
fn an_opening_in_any_window_of_the_network_adds_its_row_and_only_when_absent() {
    let popped = Rows::default().opened(&opened(2, "pages", "7", "Plans"));
    assert_eq!(
        popped.open.len(),
        1,
        "a pane in a window of its own is a frame too"
    );
    let mut rows = Rows::default();
    let writes = rows.opened(&opened(1, "chat", "general", "#general"));
    assert_eq!(writes.open.len(), 1);
    assert_eq!(writes.open[0].0, open_key("chat", "general"));
    applied(&mut rows, writes);
    let starred = rows.starred(&open_key("chat", "general"));
    applied(&mut rows, starred);
    assert!(
        rows.opened(&opened(1, "chat", "general", "#general"))
            .is_empty(),
        "opening a known item again rewrites nothing, so its star stays"
    );
    assert!(rows.opened(&opened(1, "chat", "", "")).is_empty());
}

#[test]
fn a_frame_turning_to_another_item_takes_its_row_over_in_place() {
    let mut rows = Rows::default();
    for (item, title) in [("1231", "T-1231"), ("1244", "T-1244")] {
        let writes = rows.opened(&opened(1, "task", item, title));
        applied(&mut rows, writes);
    }
    let writes = rows.opened(&turned("task", "1231", "1258", "T-1258"));
    applied(&mut rows, writes);
    assert_eq!(
        shown_titles(&rows),
        ["T-1258", "T-1244"],
        "the frame's row is the item it shows now, where the row stood"
    );
    let writes = rows.opened(&turned("task", "1258", "1244", "T-1244"));
    applied(&mut rows, writes);
    assert_eq!(
        shown_titles(&rows),
        ["T-1244"],
        "turning to an item that has its row already leaves that one row"
    );
}

#[test]
fn a_starred_row_stays_when_its_frame_turns_away() {
    let mut rows = Rows::default();
    let writes = rows.opened(&opened(1, "task", "1231", "T-1231"));
    applied(&mut rows, writes);
    let starred = rows.starred(&open_key("task", "1231"));
    applied(&mut rows, starred);
    let writes = rows.opened(&turned("task", "1231", "1258", "T-1258"));
    applied(&mut rows, writes);
    assert_eq!(shown_titles(&rows), ["T-1231", "T-1258"]);
}

#[test]
fn a_frame_coming_to_its_first_item_or_retitled_takes_no_row_over() {
    let mut rows = Rows::default();
    let writes = rows.opened(&opened(1, "task", "1231", "T-1231"));
    applied(&mut rows, writes);
    let writes = rows.opened(&turned("task", "", "1244", "T-1244"));
    applied(&mut rows, writes);
    let retitled_with_before = SlotShowing {
        retitled: true,
        ..turned("task", "1231", "1244", "T-1244, renamed")
    };
    let writes = rows.opened(&retitled_with_before);
    assert!(writes.dropped.is_empty());
    applied(&mut rows, writes);
    assert_eq!(shown_titles(&rows), ["T-1231", "T-1244, renamed"]);
}

#[test]
fn a_removed_row_stays_gone_through_everything_but_a_new_opening() {
    let mut rows = Rows::default();
    let writes = rows.opened(&opened(1, "pages", "7", "Plans"));
    applied(&mut rows, writes);
    let key = open_key("pages", "7");
    let removed = rows.removed(&key);
    applied(&mut rows, removed);
    for title in ["Plans", "Plans, commented", "Plans, written"] {
        assert!(
            rows.opened(&retitled(1, "pages", "7", title)).is_empty(),
            "work in the page it still shows renames no row into being"
        );
    }
    let again = rows.opened(&opened(1, "pages", "7", "Plans"));
    assert_eq!(again.open.len(), 1, "opened again, it is a row again");
    assert_eq!(again.open[0].0, key);
}

#[test]
fn a_title_lands_only_on_the_row_of_the_item_it_names() {
    let mut rows = Rows::default();
    for (room, title) in [("general", "#general"), ("all", "#engineering/all")] {
        let writes = rows.opened(&opened(1, "chat", room, title));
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
fn a_notice_lights_a_row_already_there_unless_its_item_is_in_front_and_the_front_clears_it() {
    let mut rows = Rows::default();
    let writes = rows.opened(&opened(1, "chat", "dm", "Kevin"));
    applied(&mut rows, writes);
    let on_the_dm = windows(1, 1, &[(1, "chat", "dm")]);
    let attended = rows.notices_moved(&on_the_dm, &notices(&[("chat", "dm", 10)]));
    assert!(attended.open.is_empty(), "the item in front takes no mark");
    applied(&mut rows, attended);
    let elsewhere = windows(1, 1, &[(1, "pages", "7")]);
    let later = notices(&[("chat", "dm", 12)]);
    let lit = rows.notices_moved(&elsewhere, &later);
    let [(key, item)] = lit.open.as_slice() else {
        panic!("one row lights: {lit:?}")
    };
    assert_eq!(key, &open_key("chat", "dm"));
    assert!(item.pushed, "the row already there lights");
    assert_eq!((item.title.as_str(), item.place), ("Kevin", 0));
    applied(&mut rows, lit);
    let looked = rows.notices_moved(&on_the_dm, &later);
    let [(_, seen)] = looked.open.as_slice() else {
        panic!("the front clears the mark: {looked:?}")
    };
    assert!(!seen.pushed);
}

#[test]
fn with_no_window_focused_the_lowest_window_files_and_the_open_item_lights() {
    let mut rows = Rows::default();
    let writes = rows.opened(&opened(1, "chat", "dm", "Kevin"));
    applied(&mut rows, writes);
    let unfocused = |here| SlotWindows {
        front: None,
        ..windows(here, 1, &[(1, "chat", "dm"), (2, "pages", "7")])
    };
    let mention = notices(&[("chat", "dm", 10)]);
    assert!(
        rows.notices_moved(&unfocused(2), &mention).is_empty(),
        "one copy files"
    );
    let lit = rows.notices_moved(&unfocused(1), &mention);
    assert!(
        lit.open[0].1.pushed,
        "the room on screen out of focus lights"
    );
}

#[test]
fn opening_a_pushed_item_clears_its_mark_and_keeps_its_place_and_a_retitle_keeps_it() {
    let mut rows = Rows::default();
    let front = windows(1, 1, &[(1, "pages", "7")]);
    let pushed = rows.notices_moved(&front, &notices(&[("chat", "general", 10)]));
    applied(&mut rows, pushed);
    let renamed = rows.opened(&retitled(1, "chat", "general", "#lobby"));
    assert!(renamed.open[0].1.pushed, "a retitle is no opening");
    let writes = rows.opened(&opened(1, "chat", "general", "#general"));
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
    let writes = rows.opened(&opened(1, "pages", "7", "#7"));
    applied(&mut rows, writes);
    let starred = rows.starred(&open_key("pages", "7"));
    applied(&mut rows, starred);
    let writes = rows.opened(&retitled(1, "pages", "7", "Plans"));
    let (_, item) = &writes.open[0];
    assert_eq!(item.title, "Plans");
    assert!(item.favourite, "a new title keeps the star");
    applied(&mut rows, writes);
    assert!(
        rows.opened(&retitled(1, "pages", "7", "")).is_empty(),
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
        let writes = rows.opened(&opened(1, "chat", item, ""));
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
    let writes = rows.opened(&opened(1, "chat", "e", ""));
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
    let openings = cx.host().stream::<WatchSlotShowing>();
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
    let openings = cx.host().stream::<WatchSlotShowing>();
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
    let played = scenario::read("slot-close-showing").expect("the scenario reads");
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

fn chat_on_the_rail() -> SlotRail {
    SlotRail {
        rows: vec![SlotRow {
            program: "chat".into(),
            label: "Chat".into(),
            ..SlotRow::default()
        }],
    }
}

fn chat_listed() -> view::methods::SlotListed {
    view::methods::SlotListed {
        programs: vec!["chat".into()],
    }
}

fn chat_top() -> view::methods::FolderListing {
    use view::methods::{FolderListing, FolderPage, FolderRow, ListRow};
    FolderListing::Page(FolderPage {
        rows: vec![
            FolderRow::Folder {
                path: "jobs".into(),
                title: "jobs".into(),
                own: None,
            },
            FolderRow::Folder {
                path: "extra".into(),
                title: "extra".into(),
                own: Some("extra".into()),
            },
            FolderRow::Item(ListRow {
                item: "general".into(),
                title: "#general".into(),
            }),
        ],
        more: true,
    })
}

fn levels_asked(cx: &TestAppContext) -> Vec<(String, Option<String>)> {
    (cx.host()
        .requests::<view::methods::SlotFolderList>()
        .into_iter())
    .map(|ask| (ask.program, ask.folder))
    .collect()
}

#[test]
fn a_list_told_by_level_shows_its_folders_folded_and_an_unfolded_folder_follows_its_own_level() {
    use view::methods::{SlotFolderList, SlotList, WatchSlotFolderListed, WatchSlotListed};
    let mut cx = TestAppContext::new();
    let rail = cx.host().stream::<WatchSlotRail>();
    let listed = cx.host().stream::<WatchSlotListed>();
    let by_level = cx.host().stream::<WatchSlotFolderListed>();
    let levels = cx.host().stream::<SlotFolderList>();
    cx.host().never::<Asked<Programs>>();
    let view = cx.open::<Sidebar>();
    cx.run_until_parked();
    rail.send(chat_on_the_rail());
    listed.send(chat_listed());
    by_level.send(chat_listed());
    cx.run_until_parked();
    cx.simulate_click("fold-chat");
    cx.run_until_parked();
    assert_eq!(levels_asked(&cx), [("chat".to_owned(), None)]);
    assert!(
        cx.host().requests::<SlotList>().is_empty(),
        "a notifier that answers by level is not asked flat"
    );
    levels.send(chat_top());
    cx.run_until_parked();
    assert!(cx.find("folder-chat/jobs").is_some());
    assert!(cx.find("folder-chat/extra").is_some());
    assert!(cx.find("entry-chat-2").is_some(), "a room keeps its place");
    assert!(
        cx.find("entry-chat/jobs-0").is_none(),
        "every folder starts folded"
    );
    assert!(
        cx.find("fold-end-chat").is_some(),
        "the top ends in its own More"
    );

    cx.simulate_click("fold-folder-chat/jobs");
    cx.run_until_parked();
    assert_eq!(
        levels_asked(&cx).last(),
        Some(&("chat".to_owned(), Some("jobs".to_owned()))),
        "an unfolded folder follows its own level"
    );
    let unfolded =
        || view.read(|sidebar| (sidebar.unfolded_folders.iter().cloned()).collect::<Vec<_>>());
    assert_eq!(unfolded(), [("chat".to_owned(), "jobs".to_owned())]);
    cx.simulate_click("open-folder-chat/jobs");
    cx.run_until_parked();
    assert!(
        unfolded().is_empty(),
        "the name of a folder with no room of its own folds it"
    );
    view.read(|sidebar| {
        let followed: Vec<_> = sidebar.lists.keys().cloned().collect();
        assert_eq!(
            followed,
            [("chat".to_owned(), None)],
            "a folded folder is let go"
        );
    });
}

#[test]
fn a_level_shown_whole_ends_at_its_last_row_whether_a_folder_is_unfolded_in_it_or_not() {
    use view::methods::{
        FolderListing, FolderPage, FolderRow, ListRow, SlotFolderList, WatchSlotFolderListed,
        WatchSlotListed,
    };
    let room = |item: &str| {
        FolderRow::Item(ListRow {
            item: item.into(),
            title: format!("#{item}"),
        })
    };
    let mut cx = TestAppContext::new();
    let rail = cx.host().stream::<WatchSlotRail>();
    let listed = cx.host().stream::<WatchSlotListed>();
    let by_level = cx.host().stream::<WatchSlotFolderListed>();
    let levels = cx.host().stream::<SlotFolderList>();
    cx.host().never::<Asked<Programs>>();
    let sidebar = cx.open::<Sidebar>();
    cx.run_until_parked();
    rail.send(chat_on_the_rail());
    listed.send(chat_listed());
    by_level.send(chat_listed());
    cx.run_until_parked();
    cx.simulate_click("fold-chat");
    cx.run_until_parked();
    levels.send(FolderListing::Page(FolderPage {
        rows: vec![
            FolderRow::Folder {
                path: "engineering".into(),
                title: "engineering".into(),
                own: None,
            },
            room("test"),
        ],
        more: false,
    }));
    cx.run_until_parked();
    cx.simulate_click("fold-folder-chat/engineering");
    cx.run_until_parked();
    let inside = ("chat".to_owned(), Some("engineering".to_owned()));
    cx.update(&sidebar, |sidebar, _, cx| {
        let fold = (sidebar.lists.get_mut(&inside)).expect("an unfolded folder follows its level");
        fold.rows = vec![room("all"), room("lab"), room("qa")];
        fold.state = crate::FoldState::Shown;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find("entry-chat/engineering-2").is_some());
    assert!(cx.find("entry-chat-1").is_some());
    assert!(
        cx.find("fold-end-chat/engineering").is_none(),
        "an unfolded folder shown whole draws no row after its last room"
    );
    assert!(
        cx.find("fold-end-chat").is_none(),
        "a list shown whole draws no row after its last room"
    );
}

#[test]
fn a_folded_folder_lets_go_of_every_level_its_rows_reach_whatever_their_paths() {
    use view::methods::FolderRow;
    let folder = |path: &str| FolderRow::Folder {
        path: path.into(),
        title: path.into(),
        own: None,
    };
    let held = |rows: Vec<FolderRow>| crate::Fold {
        rows,
        ..crate::Fold::default()
    };
    let level = |program: &str, path: Option<&str>| (program.to_owned(), path.map(str::to_owned));
    let mut sidebar = Sidebar::default();
    let lists = [
        (level("chat", None), held(vec![folder("jobs")])),
        (
            level("chat", Some("jobs")),
            held(vec![folder("inner"), folder("jobs")]),
        ),
        (level("chat", Some("inner")), held(Vec::new())),
        (level("chat", Some("jobs-not-inside")), held(Vec::new())),
        (level("files", Some("inner")), held(Vec::new())),
    ];
    sidebar.lists.extend(lists);
    let mut under = sidebar.levels_under("chat", "jobs");
    under.sort();
    assert_eq!(
        under,
        [level("chat", Some("inner")), level("chat", Some("jobs"))],
        "the folder and what its rows reach, whatever their paths, once each"
    );
}

#[test]
fn a_host_without_levels_keeps_the_flat_list() {
    use view::methods::{
        ListPage, ListRow, Listing, SlotFolderList, SlotList, WatchSlotFolderListed,
        WatchSlotListed, refusal,
    };
    let mut cx = TestAppContext::new();
    let rail = cx.host().stream::<WatchSlotRail>();
    let listed = cx.host().stream::<WatchSlotListed>();
    cx.host()
        .refuse::<WatchSlotFolderListed>(refusal::UNKNOWN_REQUEST, "unknown request");
    let flat = cx.host().stream::<SlotList>();
    cx.host().never::<Asked<Programs>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    rail.send(chat_on_the_rail());
    listed.send(chat_listed());
    cx.run_until_parked();
    cx.simulate_click("fold-chat");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<SlotList>().len(), 1);
    assert!(cx.host().requests::<SlotFolderList>().is_empty());
    flat.send(Listing::Page(ListPage {
        rows: vec![ListRow {
            item: "jobs-1".into(),
            title: "#jobs/j-1".into(),
        }],
        more: false,
    }));
    cx.run_until_parked();
    assert!(cx.find("entry-chat-0").is_some());
    assert!(cx.find("folder-chat/jobs").is_none());
}

#[test]
fn a_restored_sidebar_follows_its_unfolded_folders_once_a_level_shows_them() {
    use view::methods::{SlotFolderList, WatchSlotFolderListed, WatchSlotListed};
    let kept = Sidebar {
        unfolded: ["chat".to_owned()].into(),
        unfolded_folders: [("chat".to_owned(), "jobs".to_owned())].into(),
        ..Sidebar::default()
    };
    let bytes = view::wire::try_encode(&kept).expect("the sidebar encodes");
    let mut cx = TestAppContext::new();
    let rail = cx.host().stream::<WatchSlotRail>();
    let listed = cx.host().stream::<WatchSlotListed>();
    let by_level = cx.host().stream::<WatchSlotFolderListed>();
    let levels = cx.host().stream::<SlotFolderList>();
    cx.host().never::<Asked<Programs>>();
    cx.restore::<Sidebar>(&bytes).expect("the sidebar restores");
    cx.run_until_parked();
    rail.send(chat_on_the_rail());
    listed.send(chat_listed());
    by_level.send(chat_listed());
    cx.run_until_parked();
    assert_eq!(levels_asked(&cx), [("chat".to_owned(), None)]);
    levels.send(chat_top());
    cx.run_until_parked();
    assert_eq!(
        levels_asked(&cx),
        [
            ("chat".to_owned(), None),
            ("chat".to_owned(), Some("jobs".to_owned()))
        ]
    );
}

#[test]
fn a_sidebar_kept_before_folders_restores_its_unfolded_programs() {
    #[derive(serde::Serialize)]
    struct Kept {
        unfolded: std::collections::BTreeSet<String>,
    }
    let old = Kept {
        unfolded: ["chat".to_owned()].into(),
    };
    let bytes = view::wire::try_encode(&old).expect("it encodes");
    let mut cx = TestAppContext::new();
    let view = cx
        .restore::<Sidebar>(&bytes)
        .expect("an old sidebar restores");
    view.read(|sidebar| {
        assert!(sidebar.unfolded.contains("chat"));
        assert!(sidebar.unfolded_folders.is_empty());
        assert!(sidebar.unfolded_groups.is_empty());
    });
}

#[test]
fn a_programs_titles_rename_only_its_own_rows_keeping_their_star_and_place() {
    use view::methods::ListRow;
    let mut rows = Rows::default();
    for (program, item, title) in [("pages", "7", "Spec"), ("chat", "7", "#seven")] {
        let writes = rows.opened(&opened(1, program, item, title));
        applied(&mut rows, writes);
    }
    let starred = rows.starred(&open_key("pages", "7"));
    applied(&mut rows, starred);
    let told = [
        ListRow {
            item: "7".into(),
            title: "Spec, shipped".into(),
        },
        ListRow {
            item: "9".into(),
            title: "Not a row".into(),
        },
    ];
    let writes = rows.titled("pages", &told);
    assert_eq!(
        writes.open.len(),
        1,
        "only the row of the item told, of that program"
    );
    let (key, item) = &writes.open[0];
    assert_eq!(key, &open_key("pages", "7"));
    assert_eq!(
        (item.title.as_str(), item.favourite, item.place),
        ("Spec, shipped", true, 0)
    );
    applied(&mut rows, writes);
    assert!(
        rows.titled("pages", &told).is_empty(),
        "a title the row already holds writes nothing"
    );
}

#[test]
fn an_item_its_program_tells_ended_drops_its_row_unless_starred() {
    let mut rows = Rows::default();
    for (program, item, title) in [
        ("chat", "jobs", "#jobs"),
        ("chat", "kept", "#kept"),
        ("pages", "jobs", "Jobs"),
    ] {
        let writes = rows.opened(&opened(1, program, item, title));
        applied(&mut rows, writes);
    }
    let starred = rows.starred(&open_key("chat", "kept"));
    applied(&mut rows, starred);
    let ended: Vec<String> = vec!["jobs".into(), "kept".into(), "never-opened".into()];
    let writes = rows.ended("chat", &ended);
    assert_eq!(
        writes.dropped,
        [open_key("chat", "jobs")],
        "only the unstarred row of that program's ended item goes"
    );
    applied(&mut rows, writes);
    assert!(!rows.open.contains_key(&open_key("chat", "jobs")));
    assert!(rows.open.contains_key(&open_key("chat", "kept")));
    assert!(rows.open.contains_key(&open_key("pages", "jobs")));
    assert!(
        rows.ended("chat", &ended).is_empty(),
        "an ended item with no row left writes nothing"
    );
}

fn titles_asked(cx: &TestAppContext) -> Vec<(String, Vec<String>)> {
    (cx.host()
        .requests::<view::methods::SlotTitles>()
        .into_iter())
    .map(|ask| (ask.program, ask.items))
    .collect()
}

#[test]
fn a_program_slot_titled_names_is_asked_its_rows_titles_and_an_answer_renames_the_row_it_names() {
    use view::methods::{ListRow, SlotListed, SlotTitles, Titles, WatchSlotTitled};
    let mut cx = TestAppContext::new();
    let openings = cx.host().stream::<WatchSlotShowing>();
    let titled = cx.host().stream::<WatchSlotTitled>();
    let titles = cx.host().stream::<SlotTitles>();
    cx.host().never::<Asked<Programs>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    openings.send(opened(0, "pages", "7", "Spec"));
    openings.send(opened(0, "chat", "general", "#general"));
    cx.run_until_parked();
    assert!(
        titles_asked(&cx).is_empty(),
        "no program is asked before slot.titled names it"
    );
    titled.send(SlotListed {
        programs: vec!["pages".into()],
    });
    cx.run_until_parked();
    assert_eq!(
        titles_asked(&cx),
        [("pages".to_owned(), vec!["7".to_owned()])]
    );
    titles.send(Titles {
        rows: vec![ListRow {
            item: "7".into(),
            title: "Spec, shipped".into(),
        }],
    });
    cx.run_until_parked();
    let key = open_key("pages", "7");
    assert!(cx.has_text("Spec, shipped"));
    assert_eq!(
        cx.host().kept::<OpenItem>(&key).map(|item| item.title),
        Some("Spec, shipped".to_owned()),
        "the store keeps the title told, so the next launch shows it first"
    );

    openings.send(opened(0, "pages", "8", "Plans"));
    cx.run_until_parked();
    assert_eq!(
        titles_asked(&cx).last(),
        Some(&("pages".to_owned(), vec!["7".to_owned(), "8".to_owned()]))
    );
    assert_eq!(
        titles.subscriptions(),
        1,
        "the ask of the rows before closes as the new one opens"
    );

    titled.send(SlotListed {
        programs: Vec::new(),
    });
    cx.run_until_parked();
    assert_eq!(
        titles.subscriptions(),
        0,
        "a program gone from slot.titled has its ask closed"
    );
}

#[test]
fn a_host_without_titles_is_asked_none_and_a_row_keeps_the_title_it_holds() {
    use view::methods::{WatchSlotTitled, refusal};
    let mut cx = TestAppContext::new();
    let openings = cx.host().stream::<WatchSlotShowing>();
    cx.host()
        .refuse::<WatchSlotTitled>(refusal::UNKNOWN_REQUEST, "unknown request");
    cx.host().never::<Asked<Programs>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    openings.send(opened(0, "pages", "7", "Spec"));
    cx.run_until_parked();
    assert!(titles_asked(&cx).is_empty());
    assert!(cx.has_text("Spec"));
}

fn fill(cx: &TestAppContext, key: &str) -> Option<view::Hsla> {
    (cx.style(key).background.as_ref())
        .and_then(|fill| fill.color())
        .and_then(|color| color.as_solid())
}

#[test]
fn a_room_row_draws_the_chat_lists_sidebar_row_and_a_folder_row_keeps_the_list_row() {
    use view::Styled;
    use view::design::{self, POINTER};
    use view::methods::{SlotFolderList, WatchSlotFolderListed, WatchSlotListed};
    use view::methods::{WatchSlotNotices, WatchSlotWindows};
    let theme = view::Theme::default();
    let mut shared = design::sidebar_row("shared", false, &POINTER, &theme);
    let shared = shared.style().clone();
    let mut listed_row = design::row("listed", &POINTER, &theme);
    let listed_row = listed_row.style().clone();
    let mut cx = TestAppContext::new();
    let rail = cx.host().stream::<WatchSlotRail>();
    let openings = cx.host().stream::<WatchSlotShowing>();
    let windows_told = cx.host().stream::<WatchSlotWindows>();
    let notices_told = cx.host().stream::<WatchSlotNotices>();
    let listed = cx.host().stream::<WatchSlotListed>();
    let by_level = cx.host().stream::<WatchSlotFolderListed>();
    let levels = cx.host().stream::<SlotFolderList>();
    cx.host().never::<Asked<Programs>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    rail.send(chat_on_the_rail());
    listed.send(chat_listed());
    by_level.send(chat_listed());
    openings.send(opened(0, "chat", "general", "#general"));
    cx.run_until_parked();
    cx.simulate_click("fold-chat");
    cx.run_until_parked();
    levels.send(chat_top());
    cx.run_until_parked();

    let opened_row = format!("row-{}", open_key("chat", "general"));
    for row in [opened_row.as_str(), "entry-chat-2"] {
        let drawn = cx.style(row);
        assert_eq!(fill(&cx, row), Some(theme.sidebar), "{row}");
        assert_eq!(drawn.gap.width, shared.gap.width, "{row}");
        assert_eq!(drawn.min_size.height, shared.min_size.height, "{row}");
        assert_eq!(
            drawn.border_widths.bottom, shared.border_widths.bottom,
            "{row}"
        );
    }
    let drawn = cx.style(&opened_row);
    assert_eq!(drawn.padding.left, shared.padding.left);
    assert_eq!(drawn.padding.right, shared.padding.right);
    let folder = cx.style("folder-chat/jobs");
    assert_eq!(folder.border_widths.bottom, listed_row.border_widths.bottom);
    assert_eq!(folder.padding.right, listed_row.padding.right);
    assert_eq!(
        fill(&cx, "folder-chat/jobs"),
        None,
        "a folder row keeps the list row"
    );

    windows_told.send(windows(0, 0, &[(0, "chat", "general")]));
    notices_told.send(notices(&[("chat", "random", 12)]));
    cx.run_until_parked();
    assert_eq!(
        fill(&cx, &opened_row),
        Some(theme.sidebar_raised),
        "the front item is raised as chat's chosen room"
    );
    let pushed = format!("pushed-{}", open_key("chat", "random"));
    assert_eq!(
        fill(&cx, &pushed),
        Some(theme.accent),
        "a pushed item lights its mark in the accent"
    );
}

fn grouped_rail() -> SlotRail {
    let row = |program: &str, group: Option<&str>, badge: i64| SlotRow {
        program: program.into(),
        label: program.into(),
        group: group.map(Into::into),
        badge,
    };
    SlotRail {
        rows: vec![
            row("chat", None, 0),
            row("compute", Some("Monitor"), 2),
            row("forge", None, 0),
            row("valset", Some("Monitor"), 3),
            row("programs", Some("Settings"), 0),
        ],
    }
}

#[test]
fn a_group_stands_as_one_row_where_its_first_program_stood() {
    let rail = grouped_rail();
    let rows: Vec<&SlotRow> = rail.rows.iter().collect();
    let drawn: Vec<(&str, Vec<&str>)> = crate::shelf(&rows)
        .iter()
        .map(|shelved| match shelved {
            crate::Shelved::Program(row) => (row.program.as_str(), Vec::new()),
            crate::Shelved::Group(group, members) => (
                *group,
                members.iter().map(|row| row.program.as_str()).collect(),
            ),
        })
        .collect();
    assert_eq!(
        drawn,
        [
            ("chat", Vec::<&str>::new()),
            ("Monitor", vec!["compute", "valset"]),
            ("forge", Vec::new()),
            ("Settings", vec!["programs"]),
        ]
    );
}

#[test]
fn a_folded_group_sums_its_badges_and_unfolds_to_its_programs_and_settings_is_left_to_the_app() {
    let mut cx = TestAppContext::new();
    let rail = cx.host().stream::<WatchSlotRail>();
    cx.host().never::<Asked<Programs>>();
    let view = cx.open::<Sidebar>();
    cx.run_until_parked();
    rail.send(grouped_rail());
    cx.run_until_parked();
    assert!(cx.find("group:Monitor").is_some());
    assert!(cx.find("program-chat").is_some());
    assert!(
        cx.find("program-compute").is_none(),
        "a group starts folded"
    );
    assert!(
        cx.find("badge-group:Monitor").is_some(),
        "a folded group shows its programs' unread"
    );
    assert!(
        cx.find("program-programs").is_none() && cx.find("group:Settings").is_none(),
        "the app's Settings lists the Settings group"
    );

    cx.simulate_click("fold-group:Monitor");
    cx.run_until_parked();
    assert!(cx.find("program-compute").is_some());
    assert!(cx.find("program-valset").is_some());
    assert!(
        cx.find("badge-group:Monitor").is_none(),
        "unfolded, each program shows its own"
    );
    assert!(cx.find("badge-compute").is_some());
    view.read(|sidebar| assert!(sidebar.unfolded_groups.contains("Monitor")));

    cx.simulate_click("open-group:Monitor");
    cx.run_until_parked();
    assert!(
        cx.find("program-compute").is_none(),
        "its name folds it again"
    );
    view.read(|sidebar| assert!(sidebar.unfolded_groups.is_empty()));
}

#[test]
fn a_folded_group_follows_none_of_its_programs_lists_and_offers_none_to_search() {
    use view::methods::{
        FolderListing, FolderPage, FolderRow, HostSession, ListRow, Session, SetSlotFindable,
        SlotFolderList, SlotListed, WatchSlotFolderListed, WatchSlotListed,
    };
    let kept = Sidebar {
        unfolded: ["compute".to_owned()].into(),
        ..Sidebar::default()
    };
    let bytes = view::wire::try_encode(&kept).expect("the sidebar encodes");
    let mut cx = TestAppContext::new();
    let session = cx.host().stream::<HostSession>();
    let rail = cx.host().stream::<WatchSlotRail>();
    let listed = cx.host().stream::<WatchSlotListed>();
    let by_level = cx.host().stream::<WatchSlotFolderListed>();
    let levels = cx.host().stream::<SlotFolderList>();
    cx.host().never::<Asked<Programs>>();
    let view = cx.restore::<Sidebar>(&bytes).expect("the sidebar restores");
    cx.run_until_parked();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    });
    rail.send(grouped_rail());
    let compute = || SlotListed {
        programs: vec!["compute".into()],
    };
    listed.send(compute());
    by_level.send(compute());
    cx.run_until_parked();
    assert!(
        levels_asked(&cx).is_empty(),
        "a folded group follows none of its programs' lists, unfolded or not"
    );
    let searched = |cx: &TestAppContext| -> Vec<String> {
        (cx.host().requests::<SetSlotFindable>().last())
            .map(|offer| (offer.rows.iter()).map(|row| row.title.clone()).collect())
            .unwrap_or_default()
    };
    assert!(searched(&cx).is_empty());

    cx.simulate_click("fold-group:Monitor");
    cx.run_until_parked();
    assert_eq!(levels_asked(&cx), [("compute".to_owned(), None)]);
    levels.send(FolderListing::Page(FolderPage {
        rows: vec![FolderRow::Item(ListRow {
            item: "run-7".into(),
            title: "run 7".into(),
        })],
        more: false,
    }));
    cx.run_until_parked();
    assert_eq!(searched(&cx), ["run 7".to_owned()]);

    cx.simulate_click("fold-group:Monitor");
    cx.run_until_parked();
    view.read(|sidebar| {
        assert!(
            sidebar.lists.is_empty(),
            "folding the group lets go of its programs' lists"
        );
        assert!(
            sidebar.unfolded.contains("compute"),
            "and keeps the program's own fold"
        );
    });
    assert!(searched(&cx).is_empty(), "and takes them out of Search");
}

#[test]
fn a_room_its_program_tells_ended_leaves_open_and_the_store() {
    use view::methods::{Endings, SlotEndings, SlotListed, WatchSlotTitled};
    let mut cx = TestAppContext::new();
    let openings = cx.host().stream::<WatchSlotShowing>();
    let titled = cx.host().stream::<WatchSlotTitled>();
    let endings = cx.host().stream::<SlotEndings>();
    cx.host().never::<Asked<Programs>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    openings.send(opened(0, "chat", "jobs", "#jobs-done"));
    cx.run_until_parked();
    titled.send(SlotListed {
        programs: vec!["chat".into()],
    });
    cx.run_until_parked();
    assert!(cx.has_text("#jobs-done"));
    endings.send(Endings {
        items: vec!["jobs".into()],
    });
    cx.run_until_parked();
    assert!(!cx.has_text("#jobs-done"), "the row is gone from Open");
    assert_eq!(
        cx.host().kept::<OpenItem>(&open_key("chat", "jobs")),
        None,
        "and from the store, so the next launch does not bring it back"
    );
}

#[test]
fn a_key_seated_after_the_sidebar_opened_reads_that_keys_rows() {
    use view::methods::{HostSession, Session};
    let item = |program: &str, item: &str, title: &str| OpenItem {
        program: program.into(),
        item: item.into(),
        title: title.into(),
        place: 0,
        favourite: false,
        pushed: false,
    };
    let seated = |signer: &str| Session {
        chain_id: "testnet#0a1b2c3d".into(),
        signer: signer.into(),
        ..Session::default()
    };
    let mut cx = TestAppContext::new();
    let session = cx.host().stream::<HostSession>();
    cx.host().never::<Asked<Programs>>();
    cx.host()
        .keep(&open_key("pages", "7"), &item("pages", "7", "Device spec"));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(seated(""));
    cx.run_until_parked();
    assert!(cx.has_text("Device spec"));

    cx.host().keep(
        &open_key("chat", "general"),
        &item("chat", "general", "Keyed room"),
    );
    session.send(seated(""));
    cx.run_until_parked();
    assert!(
        !cx.has_text("Keyed room"),
        "the same key reads nothing again"
    );

    session.send(seated("aa01"));
    cx.run_until_parked();
    assert!(
        cx.has_text("Keyed room"),
        "the key seated later shows its rows"
    );
}
