//! The apps of Resources under a pointer, and an app itself on Desk: put there from Resources or from
//! its menu, opened, starred, placed, grouped and taken off as any row, called as the rail calls it,
//! kept in a shared field of its own, and asked of no notifier.
use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::Spot;
use view::methods::{
    CloseSlotItem, KeyState, LinkPlace, ListRow, SetSlotFindable, SetSlotTrails, SlotItemsOf,
    SlotListed, SlotTitles, Submit, Titles, WatchKey, WatchSlotItemed, WatchSlotTitled,
    WatchSlotWindows,
};

fn resources() -> Workspace {
    let mut held = notes_filed();
    held.cx.simulate_click("mode-resources");
    held.cx.run_until_parked();
    held
}

fn app_key(program: &str) -> String {
    open_key(program, "")
}

fn on_desk(view: &view::Entity<Sidebar>) -> Vec<String> {
    view.read(|sidebar| shown_titles(&sidebar.desk.rows))
}

fn press(cx: &mut TestAppContext, keys: &[&str]) {
    for key in keys {
        cx.simulate_click(key);
        cx.run_until_parked();
    }
}

fn put_on_desk(cx: &mut TestAppContext, program: &str) {
    press(cx, &["apps-put", &format!("app-{program}"), "apps-put"]);
}

#[test]
fn a_press_on_an_app_opens_it_whether_or_not_it_lists() {
    let Workspace { mut cx, .. } = resources();
    press(&mut cx, &["app-chat", "app-forge"]);
    let own_view = |program| ducklink::mint("testnet#0a1b2c3d", program, &[]).unwrap();
    assert_eq!(
        cx.host().visited(LinkPlace::Here),
        ["chat", "forge"].map(own_view)
    );
    assert!(levels_asked(&cx).is_empty(), "and unfolds no list");
}

#[test]
fn put_on_desk_makes_a_press_put_an_app_there_or_take_it_off_until_done() {
    let Workspace { mut cx, view, .. } = resources();
    let glyph = |cx: &TestAppContext, program: &str| {
        let mark = format!("{:?}", cx.node(&format!("put-{program}")));
        ["plus", "check"].map(|glyph| mark.contains(&format!("icons/{glyph}.svg")))
    };
    assert!(cx.find("put-chat").is_none(), "no mark until it is asked");
    press(&mut cx, &["apps-put"]);
    for program in ["chat", "forge"] {
        assert_eq!(glyph(&cx, program), [true, false], "{program}");
        press(&mut cx, &[&format!("app-{program}")]);
        assert_eq!(glyph(&cx, program), [false, true], "{program}");
    }
    assert_eq!(on_desk(&view), ["Chat", "Forge"]);
    let opened = cx.host().visited(LinkPlace::Here);
    assert!(opened.is_empty(), "putting opens nothing: {opened:?}");
    press(&mut cx, &["app-forge"]);
    assert_eq!(on_desk(&view), ["Chat"]);
    assert_eq!(glyph(&cx, "forge"), [true, false]);

    press(&mut cx, &[&format!("row-{}", app_key("chat"))]);
    let own_view = ducklink::mint("testnet#0a1b2c3d", "chat", &[]);
    assert_eq!(
        cx.host().visited(LinkPlace::Here),
        Vec::from_iter(own_view),
        "the row opens the app's own view"
    );
    press(&mut cx, &[&format!("remove-{}", app_key("chat"))]);
    assert!(on_desk(&view).is_empty(), "{:?}", on_desk(&view));
    assert_eq!(glyph(&cx, "chat"), [true, false]);
    let closed = cx.host().requests::<CloseSlotItem>().len();
    assert_eq!(closed, 0, "an app taken off Desk closes no window of it");

    assert!(cx.has_text("Done"), "{:?}", cx.texts());
    press(&mut cx, &["apps-put"]);
    assert!(cx.find("put-chat").is_none() & cx.has_text("Put on Desk"));
}

#[test]
fn escape_and_leaving_resources_end_putting_apps_on_desk() {
    let Workspace { mut cx, .. } = resources();
    press(&mut cx, &["apps-put"]);
    assert!(cx.find("put-chat").is_some(), "{:?}", cx.texts());
    let focused = cx.focused().and_then(|node| node.key());
    assert_eq!(focused, Some(crate::LIST), "the word gives the keys back");
    cx.simulate_key_down("sidebar-list", "escape");
    cx.run_until_parked();
    assert!(cx.find("put-chat").is_none(), "{:?}", cx.texts());
    press(&mut cx, &["apps-put", "mode-workspace", "mode-resources"]);
    assert!(cx.find("put-chat").is_none(), "{:?}", cx.texts());
}

#[test]
fn the_keys_go_into_a_group_and_out_of_it_and_open_an_apps_menu_under_it() {
    let Workspace { mut cx, view, .. } = resources();
    let rail = cx.host().stream::<WatchSlotRail>();
    rail.send(super::phone::with_a_group());
    cx.run_until_parked();
    let picked = || view.read(|sidebar| sidebar.picked.clone());
    let (monitor, compute) = (
        Some(Spot::Shelf("Monitor".to_owned())),
        Some(Spot::Program("compute".to_owned())),
    );
    press(&mut cx, &["shelf-Monitor"]);
    assert_eq!(super::glances::apps_in(&cx, "apps-Monitor").len(), 3);
    cx.simulate_focus("sidebar-list");
    cx.simulate_key_down("sidebar-list", "right");
    assert_eq!(picked(), compute);
    cx.simulate_key_down("sidebar-list", "menu");
    cx.run_until_parked();
    cx.simulate_bounds("sidebar-menu-anchor", (0., 200.), (110., 26.));
    cx.run_until_parked();
    assert!(cx.find("sidebar-menu/open").is_some(), "{:?}", cx.texts());
    press(&mut cx, &["sidebar-menu/star"]);
    assert!(view.read(|sidebar| sidebar.desk.rows.is_starred("compute", "")));

    cx.simulate_key_down("sidebar-list", "left");
    assert_eq!(picked(), monitor, "out to the group's own line");
    cx.simulate_key_down("sidebar-list", "left");
    cx.run_until_parked();
    assert!(cx.find("app-compute").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_row_of_desk_filed_nowhere_is_added_to_workspace_from_its_menu() {
    let tree = Tree::default();
    tree.put(Parent::Top, filed("chat/notes", Parent::Top));
    tree.ungrouped.borrow_mut().push("chat/general".to_owned());
    let Workspace {
        mut cx, openings, ..
    } = sharing(tree);
    cx.host().never::<Submit<Hierarchy>>();
    for item in ["notes", "general"] {
        openings.send(opened(0, "chat", item, item));
    }
    cx.run_until_parked();
    right_press(&mut cx, &format!("row-{}", open_key("chat", "notes")));
    assert!(cx.find("sidebar-menu/star").is_some(), "{:?}", cx.texts());
    assert!(cx.find("sidebar-menu/file").is_none(), "{:?}", cx.texts());
    press(&mut cx, &["sidebar-menu/star"]);
    right_press(&mut cx, &format!("row-{}", open_key("chat", "general")));
    press(&mut cx, &["sidebar-menu/file"]);
    let asked = cx.host().requests::<Submit<Hierarchy>>();
    let [hierarchy::Op::File { filings }] = asked.as_slice() else {
        panic!("one filing is asked: {asked:?}");
    };
    assert_eq!(filings[0].address, "chat/general");
    assert_eq!(filings[0].parent, Parent::Top);
}

#[test]
fn where_no_key_opens_the_desk_is_the_readers_and_the_workspace_is_only_read() {
    let tree = Tree::default();
    tree.put(Parent::Top, filed("chat/notes", Parent::Top));
    tree.ungrouped.borrow_mut().push("chat/general".to_owned());
    let Workspace {
        mut cx, openings, ..
    } = sharing(tree);
    openings.send(opened(0, "chat", "general", "general"));
    cx.run_until_parked();
    assert!(cx.find("sidebar-new").is_some());
    cx.host().stream::<WatchKey>().send(KeyState::Absent);
    cx.run_until_parked();
    assert!(cx.find("sidebar-new").is_none());
    assert!(cx.find("filed-chat/notes").is_some(), "{:?}", cx.texts());
    right_press(&mut cx, &format!("row-{}", open_key("chat", "general")));
    assert!(cx.find("sidebar-menu/star").is_some(), "{:?}", cx.texts());
    assert!(cx.find("sidebar-menu/file").is_none(), "{:?}", cx.texts());
}

#[test]
fn an_apps_menu_opens_it_puts_it_on_desk_and_stars_it_whether_or_not_it_lists() {
    let Workspace { mut cx, view, .. } = resources();
    let offers = |cx: &TestAppContext| {
        let slugs = ["open", "desk", "star"];
        slugs.map(|slug| cx.find(&format!("sidebar-menu/{slug}")).is_some())
    };
    for program in ["chat", "forge"] {
        right_press(&mut cx, &format!("app-{program}"));
        assert_eq!(offers(&cx), [true; 3], "{program}");
        cx.simulate_click("sidebar-menu/star");
        cx.run_until_parked();
        assert!(view.read(|sidebar| sidebar.desk.rows.is_starred(program, "")));
        right_press(&mut cx, &format!("app-{program}"));
        assert_eq!(offers(&cx), [true, false, true], "{program} is on Desk");
        assert!(cx.has_text("Unstar"), "{:?}", cx.texts());
        cx.simulate_click("sidebar-menu/star");
        cx.run_until_parked();
    }
    assert_eq!(on_desk(&view), ["Chat", "Forge"], "unstarred, both stay");
}

#[test]
fn an_apps_row_stars_moves_groups_and_clears_as_any_row_does() {
    let mut rows = Rows::default();
    let writes = rows.opened(&opened(1, "task", "7", "Seven"));
    applied(&mut rows, writes);
    for program in ["Chat", "Forge"] {
        let writes = rows.raised(program, "", program);
        applied(&mut rows, writes);
    }
    let (chat, forge) = (app_key("Chat"), app_key("Forge"));
    let writes = rows.placed(&forge, &open_key("task", "7"));
    applied(&mut rows, writes);
    assert_eq!(shown_titles(&rows), ["Forge", "Seven", "Chat"]);
    let writes = rows.put_in(&chat, Some("Work"));
    applied(&mut rows, writes);
    assert_eq!(shown_groups(&rows).last(), Some(&("", Some("Work"))));
    let writes = rows.starred("Forge", "", "Forge");
    applied(&mut rows, writes);
    let writes = rows.cleared();
    applied(&mut rows, writes);
    assert_eq!(shown_titles(&rows), ["Forge"]);
}

#[test]
fn an_app_on_desk_is_asked_of_no_notifier_previews_nothing_and_is_left_to_search_itself() {
    let Workspace { mut cx, view, .. } = resources();
    let forge = || SlotListed {
        programs: vec!["forge".into()],
    };
    cx.host().stream::<WatchSlotItemed>().send(forge());
    cx.host().stream::<WatchSlotTitled>().send(forge());
    cx.run_until_parked();
    put_on_desk(&mut cx, "forge");
    assert_eq!(on_desk(&view), ["Forge"], "its notifier's items leave it");
    assert!(cx.host().requests::<SlotItemsOf>().is_empty());
    assert!(titles_asked(&cx).is_empty(), "{:?}", titles_asked(&cx));
    let told = cx.host().requests::<SetSlotFindable>();
    let mut findable = told.iter().flat_map(|told| &told.rows);
    assert!(findable.all(|row| row.title != "Forge"), "{told:?}");
    let row = format!("row-{}", app_key("forge"));
    cx.simulate_hover(&row, true);
    cx.simulate_mouse_move(&row, view::MouseMoveEvent::default());
    cx.run_until_parked();
    assert!(cx.find("sidebar-preview").is_none(), "{:?}", cx.texts());
}

#[test]
fn an_app_filed_in_workspace_has_the_rails_name_and_is_not_findable_or_asked_about() {
    let tree = Tree::default();
    let app = Parent::Entry("forge".to_owned());
    tree.put(Parent::Top, filed("forge", Parent::Top));
    tree.put(Parent::Top, filed("chat/general", Parent::Top));
    tree.put(app.clone(), filed("chat/notes", app));
    let Workspace { mut cx, view, .. } = sharing(tree);
    let rail = cx.host().stream::<WatchSlotRail>();
    let shown = cx.host().stream::<WatchSlotWindows>();
    let titled = SlotListed {
        programs: vec!["chat".into(), "forge".into()],
    };
    cx.host().stream::<WatchSlotTitled>().send(titled);
    shown.send(windows(1, 1, &[(1, "chat", "notes")]));
    cx.run_until_parked();
    let named = |item: &str| ListRow {
        item: item.to_owned(),
        title: item.to_owned(),
        ..ListRow::default()
    };
    cx.host().stream::<SlotTitles>().send(Titles {
        rows: ["general", "notes"].map(named).to_vec(),
    });
    cx.run_until_parked();
    let within = |cx: &TestAppContext| {
        let told = cx.host().requests::<SetSlotTrails>();
        told.last().map(|told| told.rows[0].within.clone())
    };
    assert!(cx.has_text("Forge"), "{:?}", cx.texts());
    assert_eq!(within(&cx), Some(vec!["Forge".to_owned()]));

    let asked = titles_asked(&cx);
    let programs: BTreeSet<&str> = asked.iter().map(|(program, _)| program.as_str()).collect();
    assert_eq!(programs, BTreeSet::from(["chat"]), "{asked:?}");
    let told = cx.host().requests::<SetSlotFindable>();
    let rows = &told.last().expect("what is filed is findable").rows;
    let own_view = ducklink::mint("testnet#0a1b2c3d", "forge", &[]).unwrap();
    assert!(rows.iter().any(|row| row.title == "general"), "{rows:?}");
    assert!(rows.iter().all(|row| row.link != own_view), "{rows:?}");

    let mut renamed = chat_on_the_rail();
    renamed.rows[1].label = "Code".into();
    rail.send(renamed);
    cx.run_until_parked();
    assert!(cx.has_text("Code"), "{:?}", cx.texts());
    assert_eq!(within(&cx), Some(vec!["Code".to_owned()]));

    right_press(&mut cx, "filed-forge");
    cx.simulate_click("sidebar-menu/desk");
    cx.run_until_parked();
    assert_eq!(on_desk(&view), ["Code"]);
}

#[test]
fn now_opens_by_the_name_its_screen_shows_from_every_line_that_is_the_app_itself() {
    let program = subscriptions::PROGRAM;
    let named = ducklink::mint("testnet#0a1b2c3d", program, &["now"]).unwrap();
    let address = ducklink::path(program, &[]).unwrap();
    let tree = Tree::default();
    tree.put(Parent::Top, filed(&address, Parent::Top));
    let Workspace { mut cx, .. } = sharing(tree);
    cx.host().stream::<WatchSlotRail>().send(SlotRail {
        rows: vec![SlotRow {
            program: program.into(),
            label: "Now".into(),
            ..SlotRow::default()
        }],
    });
    cx.run_until_parked();
    let mut opens = |line: &str, presses: &[&str]| {
        let before = cx.host().visited(LinkPlace::Here).len();
        for key in presses {
            cx.simulate_click(key);
            cx.run_until_parked();
        }
        let opened = cx.host().visited(LinkPlace::Here).split_off(before);
        assert_eq!(opened, std::slice::from_ref(&named), "{line}");
    };
    opens("filed in Workspace", &[&format!("filed-{address}")]);
    let line = format!("app-{program}");
    opens("in Resources", &["mode-resources", &line]);
    let row = format!("row-{}", app_key(program));
    opens("on Desk", &["apps-put", &line, "apps-put", &row]);
    right_press(&mut cx, &line);
    cx.simulate_click("sidebar-menu/open");
    cx.run_until_parked();
    let opened = cx.host().visited(LinkPlace::Here);
    assert_eq!(opened, vec![named; 4], "from the app's menu");
}

#[test]
fn an_apps_row_is_called_as_the_rail_calls_it_and_keeps_its_name_off_the_rail() {
    let Workspace { mut cx, view, .. } = resources();
    let rail = cx.host().stream::<WatchSlotRail>();
    put_on_desk(&mut cx, "forge");
    let mut renamed = chat_on_the_rail();
    renamed.rows[1].label = "Code".into();
    rail.send(renamed);
    cx.run_until_parked();
    assert_eq!(on_desk(&view), ["Code"]);
    let kept = cx.node(&format!("row-{}", app_key("forge")));
    let described = kept
        .interactivity()
        .and_then(|row| row.aria.description.clone());
    assert_eq!(described.as_deref(), Some("App"));
    let mut without = chat_on_the_rail();
    without.rows.pop();
    rail.send(without);
    cx.run_until_parked();
    assert_eq!(on_desk(&view), ["Code"]);
}

#[test]
fn a_programs_items_leave_its_app_on_desk_and_a_rename_takes_the_row_along() {
    let mut rows = Rows::default();
    let raised = rows.raised("chat", "", "Chat");
    applied(&mut rows, raised);
    rows.heard_itemed(vec!["chat".into(), "pages".into()]);
    assert!(rows.addresses_to_judge().is_empty());
    assert!(rows.folded().is_empty());
    let naming_no_item = [notified("pages", ""), notified("task", "")];
    let writes = rows.noticed(&filer_here(), Some(5), &naming_no_item);
    assert!(writes.open.is_empty(), "a notice puts no app: {writes:?}");
    rows.renames_heard(BTreeMap::from([("chat".into(), "acme/chat".into())]));
    let writes = rows.folded();
    applied(&mut rows, writes);
    let kept: Vec<&String> = rows.open.keys().collect();
    assert_eq!(kept, [&app_key("acme/chat")]);
}

#[test]
fn an_apps_row_is_shared_in_a_field_of_its_own_that_an_earlier_sidebar_does_not_read() {
    let written = |rows: &Rows, writes: &Writes| {
        let edits = crate::sharing::edits(&rows.open, writes);
        let fields = edits.into_iter().flat_map(|(_, fields)| fields);
        fields.map(|(field, _)| field).collect::<Vec<_>>()
    };
    let key = app_key("forge");
    let id = key.strip_prefix(crate::model::OPEN).unwrap();
    let named = |fields: &[&str]| {
        let fields = fields.iter().map(|field| format!("desk/{field}/{id}"));
        fields.collect::<Vec<_>>()
    };
    let mut rows = Rows::default();
    let raised = rows.raised("forge", "", "Forge");
    assert_eq!(written(&rows, &raised), named(&["app", "place"]));
    applied(&mut rows, raised);
    let starred = rows.starred("forge", "", "Forge");
    assert_eq!(written(&rows, &starred), named(&["star"]));
    let removed = written(&rows, &rows.removed(&key));
    assert_eq!(removed, named(&["app", "group", "place", "row", "star"]));
}
