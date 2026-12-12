//! The sidebar's rows over the host's events, natively: what an opening, a retitle, a notice, a
//! star and a removal write, and the order the rows show in.
use view::methods::{SlotPane, SlotShowing, SlotUnread, SlotUnreadItem, SlotWindow, SlotWindows};

use abi::BlobId;
use programs::Programs;
use view::methods::{
    BlobManifest, CarriedView, Manifested, SlotRail, SlotRow, WatchSlotRail, WatchSlotShowing,
};
use view::prelude::Query as Asked;
use view::testing::TestAppContext;
use view::wire::manifest::Manifest;

use crate::Sidebar;
use crate::Spot;
use crate::model::{
    Group, Onto, OpenItem, Placed, Rows, Section, Writes, group_key, in_key, open_key, pushed_key,
};

fn windows(here: u32, front: u32, panes: &[(u32, &str, &str)]) -> SlotWindows {
    let mut windows: Vec<SlotWindow> = Vec::new();
    for (window, program, item) in panes {
        let pane = SlotPane {
            program: (*program).into(),
            item: (*item).into(),
            title: format!("#{item}"),
            ..SlotPane::default()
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
        ..SlotShowing::default()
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

fn unread(items: &[(&str, &str, u64)]) -> SlotUnread {
    SlotUnread {
        items: items
            .iter()
            .map(|(program, item, posted)| SlotUnreadItem {
                program: (*program).into(),
                item: (*item).into(),
                title: format!("#{item}"),
                unread: 1,
                posted: *posted,
                ..SlotUnreadItem::default()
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
fn an_unread_item_lists_its_row_once_and_a_removed_row_stays_gone_until_a_later_post() {
    let mut rows = Rows::default();
    let front = windows(1, 1, &[(1, "pages", "7")]);
    let mention = unread(&[("chat", "general", 12)]);
    let writes = rows.unread_moved(&front, &mention);
    assert_eq!(writes.open.len(), 1);
    assert_eq!(writes.handled, vec![(pushed_key("chat", "general"), 12)]);
    applied(&mut rows, writes);
    let removed = rows.removed(&open_key("chat", "general"));
    applied(&mut rows, removed);
    assert!(
        rows.unread_moved(&front, &mention).is_empty(),
        "a post already listed never brings it back"
    );
    let later = unread(&[("chat", "general", 20)]);
    assert_eq!(
        rows.unread_moved(&front, &later).open.len(),
        1,
        "a later post lists it again"
    );
}

#[test]
fn only_the_filing_copy_lists_and_an_item_read_in_the_centre_drops_its_post() {
    let mut rows = Rows::default();
    let behind = windows(2, 1, &[(1, "pages", "7"), (2, "chat", "x")]);
    let mention = unread(&[("chat", "general", 10)]);
    assert!(rows.unread_moved(&behind, &mention).is_empty());
    let front = windows(1, 1, &[(1, "pages", "7")]);
    let listed = rows.unread_moved(&front, &mention);
    applied(&mut rows, listed);
    let read = rows.unread_moved(&front, &unread(&[]));
    assert_eq!(read.dropped, vec![pushed_key("chat", "general")]);
}

#[test]
fn the_dot_is_the_centres_unread_wherever_it_was_read_and_a_row_already_there_stays_put() {
    let mut rows = Rows::default();
    let writes = rows.opened(&opened(1, "chat", "dm", "Kevin"));
    applied(&mut rows, writes);
    let elsewhere = windows(1, 1, &[(1, "pages", "7")]);
    let mention = unread(&[("chat", "dm", 12)]);
    rows.heard_unread(&mention);
    let listed = rows.unread_moved(&elsewhere, &mention);
    assert!(
        listed.open.is_empty(),
        "the row already there is not written again"
    );
    applied(&mut rows, listed);
    assert!(rows.unread.contains(&open_key("chat", "dm")));
    let (_, item) = rows.shown()[0];
    assert_eq!((item.title.as_str(), item.place), ("Kevin", 0));
    rows.heard_unread(&unread(&[]));
    assert!(rows.unread.is_empty(), "read anywhere, the dot goes");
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
    let mention = unread(&[("chat", "dm", 10)]);
    assert!(
        rows.unread_moved(&unfocused(2), &mention).is_empty(),
        "one copy files"
    );
    assert_eq!(rows.unread_moved(&unfocused(1), &mention).handled.len(), 1);
    rows.heard_unread(&mention);
    assert!(
        rows.unread.contains(&open_key("chat", "dm")),
        "the room on screen out of focus lights"
    );
}

#[test]
fn a_listed_item_keeps_its_place_when_opened_and_opening_it_reads_nothing_here() {
    let mut rows = Rows::default();
    let front = windows(1, 1, &[(1, "pages", "7")]);
    let listed = rows.unread_moved(&front, &unread(&[("chat", "general", 10)]));
    applied(&mut rows, listed);
    let renamed = rows.opened(&retitled(1, "chat", "general", "#lobby"));
    assert_eq!(renamed.open[0].1.title, "#lobby");
    applied(&mut rows, renamed);
    assert!(
        rows.opened(&opened(1, "chat", "general", "#lobby"))
            .open
            .is_empty(),
        "the centre owns read: an opening writes nothing"
    );
    assert_eq!(rows.open[&open_key("chat", "general")].place, 0);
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
    let listed = rows.unread_moved(&front, &unread(&[("chat", "general", 10)]));
    assert_eq!(listed.open[0].1.title, "#general");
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

fn chat_on_the_rail() -> SlotRail {
    SlotRail {
        rows: vec![
            SlotRow {
                program: "chat".into(),
                label: "Chat".into(),
                ..SlotRow::default()
            },
            SlotRow {
                program: "forge".into(),
                label: "Forge".into(),
                ..SlotRow::default()
            },
        ],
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

fn opened_rows(rows: &mut Rows, titles: &[&str]) -> Vec<String> {
    let mut keys = Vec::new();
    for title in titles {
        let writes = rows.opened(&opened(1, "chat", title, title));
        applied(rows, writes);
        keys.push(open_key("chat", title));
    }
    keys
}

fn section_keys(rows: &Rows, group: Option<u64>) -> Vec<String> {
    let sections = rows.sections();
    let held = match group {
        Some(id) => sections.grouped.get(&id).cloned().unwrap_or_default(),
        None => sections.open.clone(),
    };
    held.into_iter().map(|(key, _)| key.clone()).collect()
}

#[test]
fn a_group_holds_the_rows_its_name_heads_and_a_row_placed_by_hand_goes_where_it_was_put() {
    let mut rows = Rows::default();
    let keys = opened_rows(&mut rows, &["tf/alpha", "tf/beta", "general", "notes"]);
    let writes = rows.grouped(0, "tf", None);
    applied(&mut rows, writes);
    assert_eq!(section_keys(&rows, Some(0)), &keys[0..2]);
    assert_eq!(section_keys(&rows, None), &keys[2..4]);
    assert!(
        rows.placed.is_empty(),
        "a name's rows need no key of their own"
    );

    let writes = rows.placed_onto(&keys[2], &Onto::Group(0));
    assert_eq!(
        writes.placed,
        [(
            keys[2].clone(),
            Placed {
                group: Some(0),
                place: 2
            }
        )]
    );
    applied(&mut rows, writes);
    assert_eq!(section_keys(&rows, Some(0)), &keys[0..3]);

    let writes = rows.placed_onto(&keys[0], &Onto::Row(keys[3].clone()));
    applied(&mut rows, writes);
    assert_eq!(
        rows.section(&keys[0]),
        Some(Section::Open),
        "a row its group's name heads stays in Open once put there"
    );
    assert_eq!(rows.placed[&keys[0]].group, None);
    assert_eq!(
        section_keys(&rows, None),
        [keys[0].clone(), keys[3].clone()]
    );

    let writes = rows.removed(&keys[2]);
    assert!(writes.dropped.contains(&in_key(&keys[2])));
}

#[test]
fn a_row_into_open_by_hand_drops_its_key_when_no_group_names_it() {
    let mut rows = Rows::default();
    let keys = opened_rows(&mut rows, &["a", "b"]);
    let writes = rows.grouped(0, "box", None);
    applied(&mut rows, writes);
    let writes = rows.placed_onto(&keys[0], &Onto::Group(0));
    applied(&mut rows, writes);
    let writes = rows.placed_onto(&keys[0], &Onto::Row(keys[1].clone()));
    assert!(writes.dropped.contains(&in_key(&keys[0])));
    applied(&mut rows, writes);
    assert_eq!(rows.section(&keys[0]), Some(Section::Open));
    assert_eq!(section_keys(&rows, None), &keys[0..2]);
}

#[test]
fn a_removed_group_sends_its_rows_to_open_and_its_groups_up_a_level() {
    let mut rows = Rows::default();
    let keys = opened_rows(&mut rows, &["x"]);
    for (id, name, parent) in [(0, "a", None), (1, "b", Some(0))] {
        let writes = rows.grouped(id, name, parent);
        applied(&mut rows, writes);
    }
    let writes = rows.placed_onto(&keys[0], &Onto::Group(0));
    applied(&mut rows, writes);
    let writes = rows.ungrouped(0);
    assert!(writes.dropped.contains(&group_key(0)));
    assert!(writes.dropped.contains(&in_key(&keys[0])));
    assert_eq!(writes.groups[0].0, 1);
    assert_eq!(writes.groups[0].1.parent, None);
    applied(&mut rows, writes);
    assert_eq!(rows.section(&keys[0]), Some(Section::Open));
    assert_eq!(rows.next_group(), 2);
    assert!(
        rows.renamed(1, "  ").is_empty(),
        "a blank name keeps the one held"
    );
    assert_eq!(rows.renamed(1, " c ").groups[0].1.name, "c");
}

#[test]
fn resources_unfolds_a_list_and_its_folders_in_place_and_left_folds_them() {
    use view::methods::{SlotFolderList, WatchSlotFolderListed, WatchSlotListed};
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
    assert!(cx.find("program-chat").is_none(), "Group shows no programs");
    cx.simulate_click("mode-resources");
    cx.run_until_parked();
    assert!(cx.find("program-chat").is_some());
    assert!(
        cx.find("program-forge").is_some(),
        "a program with no list is on the first level too"
    );
    assert!(
        levels_asked(&cx).is_empty(),
        "nothing is followed before a list unfolds"
    );

    cx.simulate_click("program-chat");
    cx.run_until_parked();
    assert_eq!(levels_asked(&cx), [("chat".to_owned(), None)]);
    levels.send(chat_top());
    cx.run_until_parked();
    assert!(cx.find("folder-chat/jobs").is_some());
    assert!(cx.find("entry-chat/general").is_some());
    assert!(
        cx.find("fold-end-chat").is_some(),
        "the list ends in its own More"
    );
    assert!(
        cx.find("program-forge").is_some(),
        "the lines after the unfolded list stay"
    );

    cx.simulate_click("folder-chat/jobs");
    cx.run_until_parked();
    assert_eq!(
        levels_asked(&cx).last(),
        Some(&("chat".to_owned(), Some("jobs".to_owned()))),
        "a folder unfolds its own level"
    );
    assert!(
        cx.find("fold-end-chat/jobs").is_some(),
        "the folder's level shows under it"
    );
    assert!(
        cx.find("entry-chat/general").is_some(),
        "the list the folder sits in stays"
    );
    let followed = |sidebar: &Sidebar| -> Vec<(String, Option<String>)> {
        sidebar.followed.keys().cloned().collect()
    };
    assert_eq!(
        view.read(followed),
        [
            ("chat".to_owned(), None),
            ("chat".to_owned(), Some("jobs".to_owned()))
        ],
        "every unfolded list that shows is followed"
    );

    cx.simulate_focus("sidebar-list");
    cx.simulate_key_down("sidebar-list", "left");
    cx.run_until_parked();
    assert!(
        cx.find("fold-end-chat/jobs").is_none(),
        "left folds the folder it is on"
    );
    assert_eq!(
        view.read(followed),
        [("chat".to_owned(), None)],
        "a folded list is let go"
    );
    cx.simulate_key_down("sidebar-list", "left");
    cx.run_until_parked();
    assert_eq!(
        view.read(|sidebar| sidebar.picked.clone()),
        Some(Spot::Program("chat".into())),
        "left on a folded line picks the line it sits under"
    );
    cx.simulate_key_down("sidebar-list", "left");
    cx.run_until_parked();
    assert!(cx.find("folder-chat/jobs").is_none());
    assert!(view.read(followed).is_empty());
    cx.simulate_key_down("sidebar-list", "right");
    cx.run_until_parked();
    assert_eq!(
        levels_asked(&cx).last(),
        Some(&("chat".to_owned(), None)),
        "right unfolds it again"
    );
}

#[test]
fn a_starred_row_sits_in_starred_above_the_mode_picker_in_every_mode() {
    use view::methods::{HostSession, Session};
    let mut cx = TestAppContext::new();
    let session = cx.host().stream::<HostSession>();
    let openings = cx.host().stream::<WatchSlotShowing>();
    cx.host().never::<Asked<Programs>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    });
    openings.send(opened(0, "programs", "a", "Roster"));
    cx.run_until_parked();
    assert!(
        cx.find("sidebar-starred").is_none(),
        "nothing starred draws no Starred"
    );
    let key = open_key("programs", "a");
    cx.simulate_click(&format!("star-{key}"));
    cx.run_until_parked();
    for mode in ["mode-linear", "mode-resources", "mode-group"] {
        cx.simulate_click(mode);
        cx.run_until_parked();
        assert!(cx.find("sidebar-starred").is_some(), "{mode} draws Starred");
        assert!(
            cx.find(&format!("row-{key}")).is_some(),
            "{mode} draws the starred row"
        );
    }
}

#[test]
fn a_new_group_from_the_plus_menu_takes_a_row_dragged_onto_it_and_the_arrows_walk_it() {
    let mut cx = TestAppContext::new();
    let openings = cx.host().stream::<WatchSlotShowing>();
    let view = cx.open::<Sidebar>();
    cx.run_until_parked();
    openings.send(opened(0, "chat", "a", "#a"));
    cx.run_until_parked();
    cx.simulate_click("sidebar-new");
    cx.run_until_parked();
    cx.simulate_bounds("sidebar-menu-anchor", (160., 0.), (24., 24.));
    cx.run_until_parked();
    cx.simulate_click("sidebar-menu/group");
    cx.run_until_parked();
    assert_eq!(
        cx.host()
            .kept::<Group>(&group_key(0))
            .map(|group| group.name),
        Some("New group".to_owned())
    );
    assert!(cx.find("group-0").is_some());
    assert!(
        view.read(|sidebar| sidebar.naming.is_some()),
        "a new group is named at once"
    );

    let key = open_key("chat", "a");
    cx.simulate_bounds("bounds-group-0", (0., 40.), (200., 30.));
    cx.simulate_bounds(&format!("bounds-{key}"), (0., 100.), (200., 30.));
    let at = |y: f32| view::Point {
        x: view::px(100.),
        y: view::px(y),
    };
    cx.simulate_mouse_down(&format!("row-{key}"), press(at(115.)));
    cx.simulate_mouse_move("group-0", moved(at(55.)));
    cx.simulate_mouse_up("group-0", release(at(55.)));
    cx.run_until_parked();
    assert_eq!(
        cx.host()
            .kept::<Placed>(&in_key(&key))
            .and_then(|placed| placed.group),
        Some(0),
        "a row let go on a group's head is kept in it"
    );

    cx.simulate_hover(&format!("row-{key}"), true);
    cx.run_until_parked();
    cx.simulate_key_down("sidebar-list", "left");
    cx.run_until_parked();
    assert_eq!(
        view.read(|sidebar| sidebar.picked.clone()),
        Some(Spot::Group(0)),
        "left from a row in a group picks the group"
    );
    cx.simulate_key_down("sidebar-list", "left");
    cx.run_until_parked();
    assert!(view.read(|sidebar| sidebar.folded.contains(&0)));
    assert!(
        cx.find(&format!("row-{key}")).is_none(),
        "a folded group hides its rows"
    );
    cx.simulate_key_down("sidebar-list", "right");
    cx.run_until_parked();
    assert!(view.read(|sidebar| !sidebar.folded.contains(&0)));
}

#[test]
fn an_unread_row_lights_its_group_and_every_group_above_it_and_no_other() {
    let mut rows = Rows::default();
    let keys = opened_rows(&mut rows, &["x", "y"]);
    for (id, name, parent) in [(0, "a", None), (1, "b", Some(0)), (2, "c", None)] {
        let writes = rows.grouped(id, name, parent);
        applied(&mut rows, writes);
    }
    for (key, group) in [(&keys[0], 1), (&keys[1], 2)] {
        let writes = rows.placed_onto(key, &Onto::Group(group));
        applied(&mut rows, writes);
    }
    assert!(
        rows.sections().lit.is_empty(),
        "nothing unread lights nothing"
    );
    rows.unread.insert(keys[0].clone());
    let lit: Vec<u64> = rows.sections().lit.into_iter().collect();
    assert_eq!(lit, [0, 1]);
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

#[test]
fn a_thing_made_for_a_group_goes_in_whether_its_row_comes_before_or_after() {
    let mut rows = Rows::default();
    let writes = rows.grouped(0, "work", None);
    applied(&mut rows, writes);
    let keys = opened_rows(&mut rows, &["early"]);
    let writes = rows.made(&keys[0], 0);
    applied(&mut rows, writes);
    assert_eq!(
        rows.section(&keys[0]),
        Some(crate::model::Section::Group(0)),
        "a row already there goes in at once"
    );

    let late = open_key("chat", "late");
    let writes = rows.made(&late, 0);
    assert_eq!(
        writes.placed.len(),
        1,
        "its in/ key is written before its row comes, so a reload keeps it"
    );
    applied(&mut rows, writes);
    let writes = rows.opened(&opened(0, "chat", "late", "#late"));
    applied(&mut rows, writes);
    assert_eq!(
        rows.section(&late),
        Some(crate::model::Section::Group(0)),
        "the row that comes later lands in the group"
    );
    assert!(
        rows.made(&late, 9).is_empty(),
        "a group that is gone places nothing"
    );
}

#[test]
fn the_plus_menu_offers_what_the_views_make_and_asks_the_slot_to_make_it() {
    use view::methods::{Creatable, Creatables, Created, SlotCreate, WatchSlotCreatables};
    let chat = Creatable {
        program: "chat".into(),
        label: "Chat".into(),
    };
    let mut cx = TestAppContext::new();
    let creatables = cx.host().stream::<WatchSlotCreatables>();
    cx.host().handle::<SlotCreate>(|_| Ok(Created::Cancelled));
    cx.open::<Sidebar>();
    cx.run_until_parked();
    creatables.send(Creatables {
        rows: vec![chat.clone()],
    });
    cx.run_until_parked();
    cx.simulate_click("sidebar-new");
    cx.run_until_parked();
    cx.simulate_bounds("sidebar-menu-anchor", (160., 0.), (24., 24.));
    cx.run_until_parked();
    assert!(cx.has_text("New chat"));
    cx.simulate_click("sidebar-menu/new-chat");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<SlotCreate>(), vec![chat]);
}

#[test]
fn the_row_under_the_pointer_shows_its_preview_until_the_pointer_leaves_the_sidebar() {
    use view::methods::{HostSession, Session};
    let mut cx = TestAppContext::new();
    let session = cx.host().stream::<HostSession>();
    let openings = cx.host().stream::<WatchSlotShowing>();
    cx.host().never::<Asked<Programs>>();
    cx.open::<Sidebar>();
    cx.run_until_parked();
    session.send(Session {
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    });
    openings.send(opened(0, "programs", "a", "Roster"));
    cx.run_until_parked();
    let key = open_key("programs", "a");
    cx.simulate_bounds(&format!("bounds-{key}"), (0., 40.), (200., 30.));
    cx.simulate_hover(&format!("row-{key}"), true);
    cx.run_until_parked();
    assert!(
        cx.find("sidebar-preview").is_some(),
        "the row under the pointer shows its preview"
    );
    cx.simulate_hover("sidebar", false);
    cx.run_until_parked();
    assert!(
        cx.find("sidebar-preview").is_none(),
        "leaving the sidebar closes it"
    );
}

#[test]
fn until_the_centre_answers_its_unread_list_no_listed_post_is_dropped() {
    let mut rows = Rows::default();
    let front = windows(1, 1, &[(1, "pages", "7")]);
    let mention = unread(&[("chat", "general", 12)]);
    let listed = rows.settled(&front, Some(&mention));
    applied(&mut rows, listed);
    let removed = rows.removed(&open_key("chat", "general"));
    applied(&mut rows, removed);
    assert!(
        rows.settled(&front, None).is_empty(),
        "an unread list not heard yet, or refused by an older host, drops nothing"
    );
    assert!(rows.handled.contains_key(&pushed_key("chat", "general")));
    assert!(
        rows.settled(&front, Some(&mention)).is_empty(),
        "the removed row stays gone"
    );
}
