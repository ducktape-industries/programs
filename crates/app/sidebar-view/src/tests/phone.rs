//! The sidebar under a finger: the places its dock turns it to and what it tells back, Desk's rows
//! and their marks, a Workspace line's sheet, the apps of Resources and putting them on Desk, and the
//! sweep over all three.
use super::*;
use view::methods::{
    CloseSlotItem, Haptic, HostRoute, HostSession, HostShowing, HostVisible, LinkPlace, Session,
    Submit, Submitted, WatchSlotWindows,
};
use view::wire;

pub(super) fn phone() -> Workspace {
    under_a_finger(notes_filed())
}

fn under_a_finger(mut held: Workspace) -> Workspace {
    held.cx.simulate_touch(true);
    held.cx.simulate_resize(390., 844.);
    held.cx.run_until_parked();
    held
}

pub(super) fn tap(cx: &mut TestAppContext, key: &str) {
    let handler = (cx.interactivity(key).on_click).unwrap_or_else(|| panic!("{key} takes no tap"));
    cx.tick(vec![wire::Event::Click {
        handler,
        event: wire::click::Click::Touch {
            position: Default::default(),
            tap_count: 1,
            long_press: false,
        },
    }]);
    cx.run_until_parked();
}

/// A finger held on `key`, which the app tells as its aux click and never as a click.
pub(super) fn hold(cx: &mut TestAppContext, key: &str) {
    cx.simulate_aux_click(key);
    cx.run_until_parked();
}

pub(super) fn in_resources(cx: &mut TestAppContext) {
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    turned_to(cx, "resources");
}

pub(super) fn turned_to(cx: &mut TestAppContext, route: &str) {
    cx.host().stream::<HostRoute>().send(route.to_owned());
    cx.run_until_parked();
}

/// Something was opened over the sidebar, and the person came back from it.
pub(super) fn covered(cx: &mut TestAppContext) {
    for on_screen in [false, true] {
        cx.host().stream::<HostVisible>().send(on_screen);
        cx.run_until_parked();
    }
}

fn told_places(cx: &TestAppContext) -> Vec<String> {
    cx.host().requests::<HostShowing>()
}

pub(super) fn on_desk(phone: &mut Workspace, items: &[&str]) {
    for item in items {
        phone
            .openings
            .send(opened(0, "chat", item, &format!("#{item}")));
    }
    phone.cx.run_until_parked();
}

pub(super) fn row(item: &str) -> String {
    format!("row-{}", open_key("chat", item))
}

fn stays_under_the_title(cx: &TestAppContext, back: bool) -> Vec<String> {
    let scrolls = Some(wire::gpui::Overflow::Scroll);
    assert_eq!(cx.style("phone-column").overflow.y, scrolls);
    let place = cx.node("phone-column").children();
    let (title, rest) = place.split_first().expect("a title");
    let marked = title.interactivity().and_then(|row| row.title_row);
    assert_eq!(marked, Some(wire::TitleRow { back, rises: true }));
    rest.iter()
        .filter(|node| node.interactivity().is_some_and(|its| its.stays))
        .filter_map(|node| node.key().map(str::to_owned))
        .collect()
}

#[test]
fn the_phone_starts_at_desk_and_each_place_the_dock_hands_is_shown_and_told_back() {
    let Workspace { mut cx, .. } = phone();
    assert_eq!(told_places(&cx), ["desk"]);
    assert!(cx.has_text("Nothing on Desk yet"), "{:?}", cx.texts());
    tap(&mut cx, "desk-tabs-1");
    assert!(cx.has_text("Nothing on Desk yet"));
    assert!(!cx.has_text("No items marked unread"));
    turned_to(&mut cx, "workspace");
    assert!(cx.find("filed-chat/notes").is_some(), "{:?}", cx.texts());
    turned_to(&mut cx, "resources");
    assert!(cx.find("app-chat").is_some(), "{:?}", cx.texts());
    turned_to(&mut cx, "elsewhere");
    assert!(cx.find("app-chat").is_some(), "a route it has none of");
    assert_eq!(told_places(&cx), ["desk", "workspace", "resources"]);
}

#[test]
fn a_tile_of_resources_draws_the_face_the_rail_tells_with_no_node() {
    let mut cx = TestAppContext::new();
    shared(&cx, &Rc::new(Tree::default()));
    let rail = cx.host().stream::<WatchSlotRail>();
    cx.open::<Sidebar>();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    turned_to(&mut cx, "resources");
    let read = code_reads(&cx);
    rail.send(wearing(&[
        ("chat", "icons/messages-square.svg"),
        ("task", ""),
    ]));
    cx.run_until_parked();
    let tile = format!("{:?}", cx.node("app-chat"));
    assert!(tile.contains("icons/messages-square.svg"), "{tile}");
    let letters = cx.texts();
    assert!(letters.iter().any(|text| text == "T"), "{letters:?}");
    assert_eq!(code_reads(&cx), read, "a told face reads no code");
}

#[test]
fn a_pointer_keeps_the_column_and_tells_no_place() {
    let Workspace { cx, .. } = notes_filed();
    assert!(told_places(&cx).is_empty());
    assert!(cx.find("sidebar-place").is_none());
}

#[test]
fn every_place_it_names_on_its_manifest_is_one_it_turns_to() {
    let Workspace { mut cx, .. } = phone();
    let routes: Vec<&str> = (crate::phone::PLACES.iter())
        .map(|place| place.route)
        .collect();
    for route in routes.iter().rev() {
        turned_to(&mut cx, route);
        assert_eq!(told_places(&cx).last().map(String::as_str), Some(*route));
    }
}

#[test]
fn a_tapped_folder_folds_and_unfolds_and_its_line_is_not_left_raised() {
    let tree = Tree::default();
    tree.put(Parent::Top, folder(1, "tf"));
    tree.put(Parent::Folder(1), filed("chat/infra"));
    let Workspace { mut cx, .. } = under_a_finger(sharing(tree));
    turned_to(&mut cx, "workspace");
    let ground = cx.style("folder-1").background.clone();
    for unfolded in [false, true] {
        tap(&mut cx, "folder-1");
        assert_eq!(cx.find("filed-chat/infra").is_some(), unfolded);
        assert_eq!(cx.style("folder-1").background, ground);
    }
}

#[test]
fn a_tap_on_a_desk_row_opens_it_and_its_cross_takes_it_away() {
    let mut phone = phone();
    on_desk(&mut phone, &["notes", "general"]);
    let Workspace { mut cx, .. } = phone;
    tap(&mut cx, &row("notes"));
    let opened = format!("{:?}", cx.host().visited(LinkPlace::Here));
    assert!(opened.contains("chat/notes"), "{opened}");
    let cross = format!("remove-{}", open_key("chat", "notes"));
    tap(&mut cx, &cross);
    assert!(cx.find(&row("notes")).is_none());
    assert!(cx.find(&row("general")).is_some());
    assert_eq!(cx.host().visited(LinkPlace::Here).len(), 1);
}

#[test]
fn a_line_is_seen_held_and_felt_once_as_it_opens() {
    let mut phone = phone();
    on_desk(&mut phone, &["general"]);
    let Workspace { mut cx, .. } = phone;
    tap(&mut cx, &row("general"));
    assert_eq!(cx.host().requests::<HostHaptic>(), [Haptic::Touch]);
    turned_to(&mut cx, "workspace");
    assert!(cx.interactivity("filed-chat/notes").active.is_some());
    tap(&mut cx, "filed-chat/notes");
    assert_eq!(cx.host().requests::<HostHaptic>(), [Haptic::Touch; 2]);
    assert_eq!(cx.host().visited(LinkPlace::Here).len(), 2);
}

#[test]
fn desks_unread_tab_leaves_only_what_is_unread() {
    let mut phone = phone();
    on_desk(&mut phone, &["notes", "general"]);
    let Workspace { mut cx, .. } = phone;
    let heard = cx.host().stream::<view::methods::WatchSlotUnread>();
    heard.send(unread(&[("chat", "general", 3)]));
    cx.run_until_parked();
    tap(&mut cx, "desk-tabs-1");
    assert!(cx.find(&row("notes")).is_none(), "{:?}", cx.texts());
    assert!(cx.find(&row("general")).is_some(), "{:?}", cx.texts());
    assert!(
        cx.find("desk-unread").is_some() & cx.find("desk-all").is_none(),
        "rows of its own, so one that stood under All is put here and not moved"
    );
    heard.send(unread(&[]));
    cx.run_until_parked();
    assert!(cx.has_text("No items marked unread"), "{:?}", cx.texts());
    assert!(cx.has_text("Only Desk items appear here."));
    tap(&mut cx, "desk-tabs-0");
    assert!(cx.find("desk-empty").is_none());
    assert!(cx.find(&row("notes")).is_some(), "{:?}", cx.texts());
}

#[test]
fn unread_filters_desk_items_even_while_now_shows_a_post_elsewhere() {
    let mut cx = crate::now::tests::under_a_finger(&newest_view::testing::a_busy_network());
    let openings = openings(&cx);
    let heard = cx.host().stream::<view::methods::WatchSlotUnread>();
    cx.simulate_rem_size(view::design::ROOT as f32 * 1.4);
    for item in ["notes", "general", "orders"] {
        openings.send(opened(0, "chat", item, &format!("#{item}")));
    }
    cx.run_until_parked();
    assert!(cx.find(&row("orders")).is_some());
    tap(&mut cx, "desk-tabs-1");
    assert!(cx.has_text("said 121"), "{:?}", cx.texts());
    assert!(cx.find("now-beat-3").is_some());
    let empty = format!("{:?}", cx.node("desk-empty"));
    assert!(empty.contains("icons/panels-top-left.svg"), "{empty}");
    assert!(cx.has_text("No items marked unread"));
    assert!(cx.has_text("Only Desk items appear here."));
    heard.send(unread(&[("chat", "orders", 3)]));
    cx.run_until_parked();
    assert!(cx.find(&row("orders")).is_some());
    assert!(cx.find("desk-empty").is_none());
    cx.simulate_locale(&["ko-KR"]);
    heard.send(unread(&[]));
    cx.run_until_parked();
    assert!(cx.find("now-beat-3").is_some());
    assert!(cx.has_text("‘읽지 않음’ 표시가 없습니다"));
    assert!(cx.has_text("데스크에 있는 항목만 보입니다."));
    tap(&mut cx, "desk-tabs-0");
    assert!(cx.find("desk-empty").is_none());
    assert!(cx.find(&row("orders")).is_some());
}

#[test]
fn clear_on_a_phone_leaves_the_starred_and_is_offered_only_over_the_whole_desk() {
    let mut phone = phone();
    on_desk(&mut phone, &["notes", "general"]);
    let Workspace { mut cx, view, .. } = phone;
    hold(&mut cx, &row("notes"));
    tap(&mut cx, "sidebar-menu/star");
    tap(&mut cx, "desk-tabs-1");
    assert!(cx.find("desk-clear").is_none(), "{:?}", cx.texts());
    tap(&mut cx, "desk-tabs-0");
    let kept_to_go_back_to = windows(1, 1, &[(1, "chat", "general")]);
    (cx.host().stream::<WatchSlotWindows>()).send(kept_to_go_back_to);
    cx.run_until_parked();
    tap(&mut cx, "desk-clear");
    assert_eq!(by_hand::desk_reads(&view), ["notes"]);
    assert!(cx.host().requests::<CloseSlotItem>().is_empty());
    assert!(
        cx.find("desk-clear").is_none(),
        "nothing is left to clear: {:?}",
        cx.texts()
    );
}

fn tidying_phone(quickchat: &Quickchat) -> TestAppContext {
    let mut cx = TestAppContext::new();
    tidy_host(&cx, quickchat);
    let openings = seated(&mut cx);
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    openings.send(opened(0, "programs", "a", "Roster"));
    openings.send(opened(0, "programs", "b", "Plans"));
    cx.run_until_parked();
    cx
}

#[test]
fn tidy_on_a_phone_is_stopped_by_a_second_tap_and_its_undo_stands_over_the_list() {
    let quickchat = Quickchat::default();
    (quickchat.borrow_mut()).push(posted(1, READER, "Tidy my Desk.", Vec::new()));
    let mut cx = tidying_phone(&quickchat);
    let talk = cx.host().stand::<messaging_trait::Asked>();
    let chief = format!("desk-tidier-{TIDIER}");
    tap(&mut cx, "desk-tidy");
    tap(&mut cx, "desk-tidy-go");
    tap(&mut cx, &chief);
    assert!(cx.has_text("Stop"), "{:?}", cx.texts());
    let says = "chief is tidying";
    assert!(cx.has_text(says), "{:?}", cx.texts());
    tap(&mut cx, "desk-tidy");
    assert!(!cx.has_text(says), "{:?}", cx.texts());
    let stopped = cx.has_text("You stopped chief's tidy");
    assert!(stopped, "{:?}", cx.texts());

    tap(&mut cx, "desk-tidy");
    tap(&mut cx, "desk-tidy-go");
    assert!(cx.find(&chief).is_none(), "who tidies is kept");
    assert!(cx.has_text(says), "{:?}", cx.texts());
    assert!(cx.has_text("See chat"), "{:?}", cx.texts());
    tap(&mut cx, "desk-tidy-chat");
    let opened = cx.host().visited(LinkPlace::Here);
    let link = "duck://testnet-0a1b2c3d/@ducktape-industries/quickchat/7";
    assert_eq!(opened, [link]);
    let answer = tidies(r#"{"remove": [1, 2]}"#);
    (quickchat.borrow_mut()).push(posted(2, TIDIER, "Both are finished.", vec![answer]));
    talk.moved();
    cx.run_until_parked();
    assert!(
        is_tidied(&cx, 2),
        "an emptied Desk can still be put back: {:?}",
        cx.texts()
    );
    let stay = ["desk-strip", "desk-tidy-held"];
    assert_eq!(stays_under_the_title(&cx, false), stay);
    tap(&mut cx, "desk-tidy-undo");
    assert!(super::on_desk(&cx, "a") & super::on_desk(&cx, "b"));
    assert!(cx.find("desk-tidy-status").is_none(), "{:?}", cx.texts());
}

#[test]
fn who_tidies_is_picked_over_the_line_and_the_words_stay_as_written() {
    const LINE: &str = "desk-tidy-line";
    let words = "릴리스만 볼래";
    let mut cx = tidying_phone(&Quickchat::default());
    cx.simulate_locale(&["ko-KR"]);
    tap(&mut cx, "desk-tidy");
    assert!(cx.has_text("누가 정리할지 고르기"), "{:?}", cx.texts());
    assert_ne!(
        cx.focused().and_then(wire::Node::key),
        Some(LINE),
        "the keyboard comes only as the line is pressed"
    );
    cx.simulate_input(LINE, words);
    cx.run_until_parked();
    tap(&mut cx, "desk-tidy-who");
    assert!(cx.find(LINE).is_none());
    cx.simulate_back();
    cx.run_until_parked();
    assert_eq!(cx.field_text(LINE).as_deref(), Some(words));
    tap(&mut cx, "desk-tidy-who");
    tap(&mut cx, &format!("desk-tidier-{TIDIER}"));
    assert_eq!(cx.field_text(LINE).as_deref(), Some(words));
    assert!(cx.has_text("chief가 정리합니다"), "{:?}", cx.texts());
    tap(&mut cx, "desk-tidy-go");
    assert!(cx.has_text("chief가 정리하는 중"), "{:?}", cx.texts());
    assert!(cx.has_text("· 릴리스만 볼래"), "{:?}", cx.texts());

    tap(&mut cx, "desk-tidy");
    tap(&mut cx, "desk-tidy");
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find(LINE).is_none(), "Back closes the sheet");
    tap(&mut cx, "desk-tidy");
    turned_to(&mut cx, "workspace");
    turned_to(&mut cx, "desk");
    assert!(cx.find(LINE).is_none(), "so does turning to another place");
}

#[test]
fn the_sheet_of_who_tidies_says_why_it_names_no_one() {
    let mut cx = tidying_phone(&Quickchat::default());
    cx.host().handle::<Asked<agents_trait::Asked>>(|_| {
        let unknown = error::code::UNKNOWN_PROGRAM;
        Err(view::host::Error::new(
            unknown,
            "ducktape-industries/harness",
        ))
    });
    tap(&mut cx, "desk-tidy");
    tap(&mut cx, "desk-tidy-who");
    assert!(
        cx.find("desk-tidiers-refused").is_some(),
        "{:?}",
        cx.texts()
    );
    cx.host()
        .handle::<Asked<agents_trait::Asked>>(|_| Ok(askable(Vec::new())));
    tap(&mut cx, "desk-tidiers-retry");
    let none = "There is no agent you can ask";
    assert!(cx.has_text(none), "{:?}", cx.texts());
}

#[test]
fn the_sheet_of_who_tidies_is_read_anew_as_its_account_is_told_again() {
    let mut cx = tidying_phone(&Quickchat::default());
    let chief = format!("desk-tidier-{TIDIER}");
    tap(&mut cx, "desk-tidy");
    tap(&mut cx, "desk-tidy-who");
    assert!(cx.find(&chief).is_some(), "{:?}", cx.texts());
    let session = cx.host().stream::<HostSession>();
    let told = |account| Session {
        chain_id: "testnet#0a1b2c3d".into(),
        account,
        connected: true,
        ..Session::default()
    };
    session.send(told(None));
    cx.run_until_parked();
    let none = "There is no agent you can ask";
    assert!(!cx.has_text(none), "{:?}", cx.texts());
    session.send(told(Some(READER)));
    cx.run_until_parked();
    assert!(cx.find(&chief).is_some(), "{:?}", cx.texts());
}

#[test]
fn a_desk_group_is_a_folder_a_tap_folds_and_what_was_opened_after_it_stands_at_the_edge() {
    const HEAD: &str = "desk-group-Release";
    let mut phone = phone();
    on_desk(&mut phone, &["notes", "general"]);
    groups::tidied_into(&mut phone.cx, &phone.view, "Release", &["notes", "general"]);
    on_desk(&mut phone, &["later"]);
    let Workspace { mut cx, .. } = phone;
    let edge = groups::inset(&cx, &row("later"));
    assert_eq!(groups::inset(&cx, HEAD), edge);
    assert_ne!(groups::inset(&cx, &row("notes")), edge);
    assert_eq!(
        groups::inset(&cx, &row("notes")),
        groups::inset(&cx, &row("general"))
    );
    tap(&mut cx, HEAD);
    assert!(cx.find(&row("notes")).is_none(), "{:?}", cx.texts());
    assert!(cx.find(&row("later")).is_some());
    tap(&mut cx, HEAD);
    assert!(cx.find(&row("notes")).is_some(), "{:?}", cx.texts());
}

#[test]
fn a_long_press_on_a_workspace_line_offers_desk_and_star_on_a_sheet() {
    let Workspace { mut cx, view, .. } = phone();
    turned_to(&mut cx, "workspace");
    hold(&mut cx, "filed-chat/notes");
    assert!(cx.find("sidebar-menu/desk").is_some(), "{:?}", cx.texts());
    assert!(
        cx.host().visited(LinkPlace::Here).is_empty(),
        "it opens nothing"
    );
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("sidebar-menu/desk").is_none(), "Back closes it");
    hold(&mut cx, "filed-chat/notes");
    tap(&mut cx, "sidebar-menu/star");
    assert!(view.read(|sidebar| sidebar.desk.rows.is_starred("chat", "notes")));
    turned_to(&mut cx, "desk");
    let star = format!("star-{}", open_key("chat", "notes"));
    let star = cx.find(&star).expect("a starred row ends in its star");
    let drawn = format!("{star:?}");
    assert!(drawn.contains("icons/star-fill.svg"), "{drawn}");
}

#[test]
fn a_new_folder_asked_for_on_desk_is_named_in_workspace() {
    let Workspace { mut cx, .. } = phone();
    tap(&mut cx, "sidebar-new");
    tap(&mut cx, "sidebar-menu/folder");
    assert_eq!(told_places(&cx), ["desk", "workspace"]);
    assert!(cx.find(crate::NAMING).is_some(), "{:?}", cx.texts());
}

/// Chat and Forge on their own, and Compute, Explorer and Nodes in a group.
pub(super) fn with_a_group() -> SlotRail {
    let mut rail = chat_on_the_rail();
    rail.rows
        .extend(["Nodes", "Compute", "Explorer"].map(|label| SlotRow {
            program: label.to_lowercase(),
            label: label.into(),
            group: Some("Monitor".into()),
            ..SlotRow::default()
        }));
    rail
}

fn grouped(cx: &mut TestAppContext, new: &str) {
    let mut rail = with_a_group();
    let new = rail.rows.iter_mut().find(|row| row.program == new);
    new.expect("a program on the rail").badge = 2;
    cx.host().stream::<WatchSlotRail>().send(rail);
    turned_to(cx, "resources");
}

#[test]
fn the_magnifier_of_every_place_lists_the_apps_finds_one_by_name_and_back_closes_it() {
    let Workspace { mut cx, .. } = phone();
    Network::of(&cx, &["chat"], &[]).lists("chat", rooms(&["general"]));
    grouped(&mut cx, "forge");
    for place in ["desk", "workspace", "resources"] {
        turned_to(&mut cx, place);
        assert!(
            cx.find("sidebar-find-text").is_none(),
            "no field until it is asked"
        );
        tap(&mut cx, "sidebar-find");
        let every = ["chat", "compute", "explorer", "forge", "nodes"];
        assert_eq!(glances::apps_in(&cx, "apps"), every, "groups unfolded");
        cx.simulate_input("sidebar-find-text", "COMP");
        cx.run_until_parked();
        assert_eq!(finding::rows_in(&cx, "found-names"), ["found-app-compute"]);
        cx.simulate_input("sidebar-find-text", "zebra");
        cx.run_until_parked();
        assert!(cx.has_text("Nothing matches “zebra”"), "{:?}", cx.texts());
        cx.simulate_back();
        cx.run_until_parked();
        assert!(cx.find("sidebar-find-text").is_none(), "{:?}", cx.texts());
    }
    assert_eq!(glances::apps_in(&cx, "apps"), ["chat", "forge"]);

    tap(&mut cx, "sidebar-find");
    cx.simulate_input("sidebar-find-text", "expl");
    cx.run_until_parked();
    tap(&mut cx, "found-app-explorer");
    assert_eq!(cx.host().visited(LinkPlace::Here).len(), 1);
    assert!(
        cx.find("sidebar-find-text").is_some(),
        "it stands under what it opens until that covers it"
    );
    covered(&mut cx);
    assert!(
        cx.find("sidebar-find-text").is_none(),
        "what it was for is open"
    );
    assert_eq!(glances::apps_in(&cx, "apps-recent"), ["explorer"]);

    turned_to(&mut cx, "desk");
    tap(&mut cx, "sidebar-find");
    tap(&mut cx, "app-chat");
    assert!(
        cx.find("phone-list").is_some(),
        "its list, though found from Desk"
    );
    assert_eq!(told_places(&cx).pop().as_deref(), Some("resources"));
}

#[test]
fn a_group_says_what_it_holds_and_what_is_new_there_and_unfolds_in_place() {
    let Workspace { mut cx, .. } = phone();
    grouped(&mut cx, "compute");
    assert!(cx.find("app-compute").is_none(), "{:?}", cx.texts());
    assert!(cx.has_text("Compute, Explorer, Nodes"), "{:?}", cx.texts());
    assert!(cx.find("new-in-Monitor").is_some(), "{:?}", cx.texts());
    tap(&mut cx, "shelf-Monitor");
    let held = ["compute", "explorer", "nodes"];
    assert_eq!(glances::apps_in(&cx, "apps-Monitor"), held);
    assert!(!cx.has_text("Compute, Explorer, Nodes"));
    assert!(
        cx.find("new-in-Monitor").is_none(),
        "Compute says so itself"
    );
    assert!(cx.find("new-compute").is_some() & cx.has_text("2"));
    for app in held {
        tap(&mut cx, &format!("app-{app}"));
    }
    assert_eq!(glances::apps_in(&cx, "apps-recent"), held);
    assert!(cx.find("shelf-Monitor").is_none(), "all it held is on top");
}

fn on_the_phones_desk(view: &view::Entity<Sidebar>) -> Vec<String> {
    view.read(|sidebar| shown_titles(&sidebar.desk.rows))
}

#[test]
fn put_on_desk_makes_a_tap_on_an_app_put_it_there_or_take_it_off_until_done() {
    let Workspace { mut cx, view, .. } = phone();
    turned_to(&mut cx, "resources");
    assert!(cx.has_text("Put on Desk"), "{:?}", cx.texts());
    assert!(cx.find("put-chat").is_none(), "no mark until it is asked");
    tap(&mut cx, "apps-put");
    let glyph = |cx: &TestAppContext, app: &str| {
        let mark = format!("{:?}", cx.node(&format!("put-{app}")));
        ["plus", "check"].map(|glyph| mark.contains(&format!("icons/{glyph}.svg")))
    };
    assert_eq!(glyph(&cx, "chat"), [true, false]);
    tap(&mut cx, "app-chat");
    tap(&mut cx, "app-forge");
    assert_eq!(on_the_phones_desk(&view), ["Chat", "Forge"]);
    assert_eq!(glyph(&cx, "chat"), [false, true]);
    tap(&mut cx, "app-forge");
    assert_eq!(on_the_phones_desk(&view), ["Chat"]);
    assert_eq!(glyph(&cx, "forge"), [true, false]);
    let opened = cx.host().visited(LinkPlace::Here);
    assert!(opened.is_empty(), "putting opens nothing: {opened:?}");
    assert!(cx.has_text("Done"), "{:?}", cx.texts());
    tap(&mut cx, "apps-put");
    assert!(cx.find("put-chat").is_none(), "{:?}", cx.texts());
    tap(&mut cx, "app-forge");
    let opened = cx.host().visited(LinkPlace::Here);
    assert_eq!(opened.len(), 1, "a tap opens the app again");
}

#[test]
fn the_dock_ends_putting_apps_on_desk() {
    let Workspace { mut cx, .. } = phone();
    turned_to(&mut cx, "resources");
    tap(&mut cx, "apps-put");
    assert!(cx.find("put-chat").is_some(), "{:?}", cx.texts());
    turned_to(&mut cx, "desk");
    turned_to(&mut cx, "resources");
    assert!(cx.find("put-chat").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_long_press_on_an_app_offers_desk_on_a_sheet_and_its_row_there_opens_the_app() {
    let Workspace { mut cx, view, .. } = phone();
    turned_to(&mut cx, "resources");
    hold(&mut cx, "app-chat");
    for slug in ["open", "desk", "star"] {
        let id = format!("sidebar-menu/{slug}");
        assert!(cx.find(&id).is_some(), "{id}: {:?}", cx.texts());
    }
    tap(&mut cx, "sidebar-menu/desk");
    assert_eq!(on_the_phones_desk(&view), ["Chat"]);
    turned_to(&mut cx, "desk");
    assert!(cx.has_text("App"), "{:?}", cx.texts());
    tap(&mut cx, &row(""));
    let own_view = ducklink::mint("testnet#0a1b2c3d", "chat", &[]);
    let opened = cx.host().visited(LinkPlace::Here);
    assert_eq!(opened, Vec::from_iter(own_view));
    tap(&mut cx, &format!("remove-{}", open_key("chat", "")));
    assert!(on_the_phones_desk(&view).is_empty());
}

pub(super) fn in_chats_list() -> (TestAppContext, view::Entity<Sidebar>) {
    let tree = Tree::default();
    tree.put(Parent::Top, filed("chat/notes"));
    tree.ungrouped.borrow_mut().push("chat/general".to_owned());
    let Workspace { mut cx, view, .. } = under_a_finger(sharing(tree));
    Network::of(&cx, &["chat"], &[]).lists("chat", rooms(&["general", "notes"]));
    turned_to(&mut cx, "resources");
    assert!(
        lists_asked(&cx, "chat").is_empty(),
        "the grid reads no list"
    );
    tap(&mut cx, "app-chat");
    (cx, view)
}

#[test]
fn a_program_with_a_list_shows_it_one_level_in_and_back_shows_the_grid() {
    let (mut cx, _) = in_chats_list();
    assert!(cx.find("entry-chat/notes").is_some(), "{:?}", cx.texts());
    assert!(cx.find("app-chat").is_none(), "its name is the title");
    assert!(cx.find("app-forge").is_none(), "{:?}", cx.texts());
    assert!(cx.host().visited(LinkPlace::Here).is_empty());
    tap(&mut cx, "app-open");
    assert_eq!(cx.host().visited(LinkPlace::Here).len(), 1);
    tap(&mut cx, "sidebar-back");
    assert!(cx.find("app-chat").is_some(), "{:?}", cx.texts());
    tap(&mut cx, "app-chat");
    assert!(cx.find("app-open").is_some(), "{:?}", cx.texts());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("app-chat").is_some(), "{:?}", cx.texts());
}

#[test]
fn new_code_stays_in_the_list_a_finger_was_in() {
    let (mut cx, _) = in_chats_list();
    taken_over(&mut cx);
    assert!(cx.find("app-open").is_some(), "{:?}", cx.texts());
    assert!(cx.find("app-forge").is_none(), "{:?}", cx.texts());
}

#[test]
fn the_dock_shows_the_grid_again_from_a_programs_list() {
    let (mut cx, _) = in_chats_list();
    turned_to(&mut cx, "resources");
    assert!(cx.find("app-chat").is_some(), "{:?}", cx.texts());
}

#[test]
fn every_places_title_leads_what_scrolls_and_what_acts_on_the_rows_stays_under_it() {
    let (mut cx, _) = in_chats_list();
    let none: [&str; 0] = [];
    assert_eq!(stays_under_the_title(&cx, true), none);
    assert_eq!(cx.style("sidebar-list").overflow.y, None, "one scroller");
    cx.host().handle::<Submit<Hierarchy>>(|_| {
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 9,
            refusal: view::prelude::Error::new("invalid_input", "not yours to file in"),
        })
    });
    tap(&mut cx, "ungrouped-chat");
    hold(&mut cx, "filed-chat/general");
    tap(&mut cx, "sidebar-menu/file");
    assert!(cx.find("workspace-refused").is_some(), "{:?}", cx.texts());
    assert_eq!(stays_under_the_title(&cx, false), none);
    turned_to(&mut cx, "resources");
    let stay = ["phone-refused-held"];
    assert_eq!(stays_under_the_title(&cx, false), stay);
    turned_to(&mut cx, "desk");
    let stay = ["phone-refused-held", "desk-strip"];
    assert_eq!(stays_under_the_title(&cx, false), stay);
    cx.simulate_seconds(15);
    assert_eq!(stays_under_the_title(&cx, false), ["desk-strip"]);
    tap(&mut cx, "sidebar-find");
    assert_eq!(stays_under_the_title(&cx, true), none);
    let found = cx.style("phone-found").overflow.y;
    let scrolls = Some(wire::gpui::Overflow::Scroll);
    assert_eq!(found, scrolls, "the field stands still over what it finds");
}

#[test]
fn a_program_with_no_list_opens() {
    let Workspace { mut cx, .. } = phone();
    turned_to(&mut cx, "resources");
    tap(&mut cx, "app-forge");
    let opened = format!("{:?}", cx.host().visited(LinkPlace::Here));
    assert!(opened.contains("forge"), "{opened}");
    assert!(cx.find("app-forge").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_long_press_in_a_programs_ungrouped_adds_it_to_workspace() {
    let (mut cx, view) = in_chats_list();
    cx.host().never::<Submit<Hierarchy>>();
    tap(&mut cx, "ungrouped-chat");
    hold(&mut cx, "filed-chat/general");
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("app-open").is_some(), "Back closes the sheet first");
    hold(&mut cx, "filed-chat/general");
    tap(&mut cx, "sidebar-menu/file");
    assert_eq!(cx.host().requests::<Submit<Hierarchy>>().len(), 1);
    assert_eq!(
        told_places(&cx).last().map(String::as_str),
        Some("workspace")
    );
    assert_eq!(view.read(|sidebar| sidebar.mode), crate::Mode::Workspace);
}

#[test]
fn every_place_and_its_sheet_fit_a_finger_at_every_width() {
    let mut phone = phone();
    on_desk(&mut phone, &["notes", "general"]);
    let Workspace { mut cx, .. } = phone;
    Network::of(&cx, &["chat"], &[]).lists("chat", rooms(&["general", "notes"]));
    cx.run_until_parked();
    view::testing::sweep(&mut cx, |cx| {
        for place in ["workspace", "resources", "desk"] {
            turned_to(cx, place);
        }
        tap(cx, "sidebar-new");
        cx.simulate_back();
        turned_to(cx, "resources");
        for act in ["apps-put", "apps-put", "sidebar-find", "app-chat"] {
            tap(cx, act);
        }
    });
}

#[test]
fn a_desk_row_comes_in_and_a_tab_turned_or_a_row_that_stood_does_not() {
    let mut phone = phone();
    on_desk(&mut phone, &["notes"]);
    on_desk(&mut phone, &["general"]);
    let Workspace { mut cx, .. } = phone;
    assert!(comes_in(&cx, &row("general")));
    assert!(!comes_in(&cx, &row("notes")));
    tap(&mut cx, "desk-tabs-1");
    assert!(cx.find(&row("notes")).is_none(), "{:?}", cx.texts());
    tap(&mut cx, "desk-tabs-0");
    assert!(!comes_in(&cx, &row("notes")));
}

#[test]
fn a_desk_that_started_again_says_so_on_a_phone_until_it_is_put_away() {
    use view::methods::StoreChanges;
    const NOTE: &str = "files-settings/started-again";
    let Workspace { mut cx, .. } = phone();
    cx.host().keep(NOTE, &true);
    cx.host().stream::<StoreChanges>().send(NOTE.to_string());
    cx.run_until_parked();
    assert!(cx.has_text("Your Desk started again"), "{:?}", cx.texts());
    tap(&mut cx, "desk-started-again-heard");
    assert!(cx.find("desk-started-again").is_none());
    assert_eq!(cx.host().kept::<bool>(NOTE), None);
}

#[test]
fn a_group_is_handled_from_the_gear_on_its_head_and_from_a_long_press() {
    const HEAD: &str = "desk-group-Release";
    const GEAR: &str = "desk-group-Release-gear";
    let mut phone = phone();
    on_desk(&mut phone, &["notes", "general"]);
    groups::tidied_into(&mut phone.cx, &phone.view, "Release", &["notes", "general"]);
    on_desk(&mut phone, &["later"]);
    let Workspace { mut cx, view, .. } = phone;

    hold(&mut cx, HEAD);
    assert!(cx.find("sidebar-menu/rename").is_some(), "{:?}", cx.texts());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("sidebar-menu/rename").is_none(), "Back closes it");

    tap(&mut cx, GEAR);
    assert!(cx.find(&row("notes")).is_some(), "the gear folds nothing");
    tap(&mut cx, "sidebar-menu/down");
    assert_eq!(
        by_hand::desk_reads(&view),
        ["later", "Release: notes", "Release: general"]
    );

    tap(&mut cx, GEAR);
    tap(&mut cx, "sidebar-menu/rename");
    cx.simulate_input(crate::NAMING, "Launch");
    cx.simulate_submit(crate::NAMING);
    cx.run_until_parked();
    assert!(cx.find("desk-group-Launch").is_some(), "{:?}", cx.texts());

    hold(&mut cx, &row("later"));
    tap(&mut cx, "sidebar-menu/groups");
    tap(&mut cx, "sidebar-menu/group-0");
    assert_eq!(
        by_hand::desk_reads(&view),
        ["Launch: notes", "Launch: general", "Launch: later"]
    );

    tap(&mut cx, "desk-group-Launch-gear");
    tap(&mut cx, "sidebar-menu/delete");
    assert_eq!(by_hand::desk_reads(&view), ["notes", "general", "later"]);
}

#[test]
fn at_the_largest_letters_names_are_whole_and_every_act_has_a_line_to_go_to() {
    let mut phone = phone();
    on_desk(&mut phone, &["general", "design"]);
    let mut cx = phone.cx;
    let columns = |cx: &TestAppContext| cx.node("apps").children().len();
    turned_to(&mut cx, "resources");
    assert_eq!(columns(&cx), 2);
    tap(&mut cx, "app-forge");
    cx.simulate_resize(201., 435.);
    cx.run_until_parked();
    assert_eq!(columns(&cx), 1);
    cx.simulate_resize(125., 270.);
    cx.run_until_parked();
    turned_to(&mut cx, "desk");
    assert!(cx.style("sidebar-place").text.text_overflow.is_none());
    let wraps = Some(wire::gpui::FlexWrap::Wrap);
    for line in ["sidebar-title", "desk-strip"] {
        assert_eq!(cx.style(line).flex_wrap, wraps, "{line}");
        assert_eq!(cx.style(line).size.height, None, "{line}");
    }
    for place in ["desk", "resources", "workspace"] {
        turned_to(&mut cx, place);
        assert_eq!(cx.cut(), [""; 0], "{place}");
    }
}
