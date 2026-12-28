//! The sidebar by keys and by ear, from the key a person presses and the words a screen reader reads:
//! a row carried, taken off and asked for its menu with no pointer, and what each row is called.
use super::by_hand::desk_reads;
use super::groups::{HEAD, LINKED, PUT_THERE, row, three_put_together_and_two_opened_after};
use super::*;
use crate::{DESK, LIST, MENU, Spot};
use view::Role;
use view::wire::Action;

fn press(cx: &mut TestAppContext, list: &str, key: &str) {
    cx.simulate_key_down(list, key);
    cx.run_until_parked();
}

fn says(cx: &TestAppContext, place: &str) -> Option<String> {
    let told = cx.find(place)?.children();
    let told = told.first()?.interactivity()?;
    told.aria.label.as_ref().map(ToString::to_string)
}

fn called(cx: &TestAppContext, id: &str) -> String {
    let aria = &cx.interactivity(id).aria;
    aria.label.as_ref().map(ToString::to_string).expect("named")
}

fn over_named(cx: &TestAppContext) -> Option<&str> {
    match cx.find("sidebar-menu-overlay")? {
        view::wire::Node::Overlay { label, .. } => label.as_deref(),
        _ => None,
    }
}

fn picked(view: &view::Entity<Sidebar>) -> Option<Spot> {
    view.read(|sidebar| sidebar.picked.clone())
}

fn on_desk(item: &str) -> Option<Spot> {
    Some(Spot::Row(open_key("chat", item)))
}

#[test]
fn keys_carry_a_row_of_desk_into_a_group_and_every_place_is_said() {
    let Workspace { mut cx, view, .. } = three_put_together_and_two_opened_after();
    let as_it_was = desk_reads(&view);
    cx.simulate_focus(DESK);
    press(&mut cx, DESK, "end");
    press(&mut cx, DESK, "alt-up");
    assert_eq!(
        says(&cx, "carried-said").as_deref(),
        Some("Moving #notes. Above #decisions. Enter puts it there, Escape leaves it")
    );
    press(&mut cx, DESK, "up");
    assert_eq!(
        says(&cx, "carried-said").as_deref(),
        Some("Above #sealpond, in Linked networks")
    );
    assert_eq!(
        desk_reads(&view),
        as_it_was,
        "none moves until it is let go"
    );
    let onto = &cx.interactivity(&row("sealpond")).aria;
    assert!(
        onto.active_descendant,
        "the list scrolls to where it would land"
    );
    press(&mut cx, DESK, "enter");
    assert_eq!(
        desk_reads(&view),
        [
            "Linked networks: crosspond",
            "Linked networks: traits",
            "Linked networks: notes",
            "Linked networks: sealpond",
            "decisions",
        ]
    );
    assert_eq!(picked(&view), on_desk("notes"), "the keys stay on it");
}

#[test]
fn keys_carry_a_whole_group_past_the_row_after_it() {
    let Workspace { mut cx, view, .. } = three_put_together_and_two_opened_after();
    cx.simulate_focus(DESK);
    press(&mut cx, DESK, "home");
    press(&mut cx, DESK, "alt-down");
    assert_eq!(
        says(&cx, "carried-said").as_deref(),
        Some("Moving Linked networks. Below #decisions. Enter puts it there, Escape leaves it")
    );
    press(&mut cx, DESK, "space");
    let read = desk_reads(&view);
    assert_eq!(read.first().map(String::as_str), Some("decisions"));
    assert_eq!(read.last().map(String::as_str), Some("notes"));
}

#[test]
fn keys_carry_a_line_of_workspace_into_a_folder() {
    use view::methods::Submit;
    let Workspace { mut cx, view, .. } = three_put_together_and_two_opened_after();
    cx.host().never::<Submit<Hierarchy>>();
    cx.simulate_click("folder-1");
    cx.run_until_parked();
    cx.simulate_focus(LIST);
    press(&mut cx, LIST, "end");
    let line = Spot::Filed("chat/general".to_owned());
    assert_eq!(picked(&view), Some(line));
    press(&mut cx, LIST, "alt-up");
    let said = says(&cx, "carried-said").expect("said");
    assert!(said.contains(", in feat."), "{said}");
    press(&mut cx, LIST, "enter");
    let infra = hierarchy::Child::Entry("chat/infra".to_owned());
    assert_eq!(
        cx.host().requests::<Submit<Hierarchy>>(),
        [hierarchy::Op::File {
            filings: vec![hierarchy::Filing {
                address: "chat/general".to_owned(),
                parent: Parent::Folder(1),
                spot: hierarchy::Spot::After(infra),
            }]
        }]
    );
}

#[test]
fn delete_takes_the_picked_row_off_desk_and_the_keys_go_to_the_one_beside_it() {
    let Workspace { mut cx, view, .. } = three_put_together_and_two_opened_after();
    cx.simulate_focus(DESK);
    press(&mut cx, DESK, "end");
    press(&mut cx, DESK, "delete");
    assert!(!super::groups::is_drawn(&cx, "notes"));
    assert_eq!(picked(&view), on_desk("decisions"));
    press(&mut cx, DESK, "backspace");
    assert_eq!(picked(&view), on_desk("sealpond"));
    press(&mut cx, DESK, "home");
    press(&mut cx, DESK, "delete");
    assert!(cx.find(HEAD).is_some(), "a group is not taken off by a key");
    assert_eq!(cx.focused().and_then(|node| node.key()), Some(DESK));
}

#[test]
fn a_row_taken_off_by_its_mark_gives_its_pick_to_the_one_beside_it() {
    let Workspace { mut cx, view, .. } = three_put_together_and_two_opened_after();
    for (gone, beside) in [
        ("traits", "sealpond"),
        ("sealpond", "decisions"),
        ("notes", "decisions"),
    ] {
        cx.simulate_hover(&row(gone), true);
        cx.simulate_click(&format!("remove-{}", open_key("chat", gone)));
        cx.run_until_parked();
        assert!(!super::groups::is_drawn(&cx, gone));
        assert_eq!(picked(&view), on_desk(beside), "{gone} went");
        let begins = &cx.interactivity(&row(beside)).aria;
        assert!(begins.active_descendant, "the arrows go on from {beside}");
    }
}

#[test]
fn a_press_that_goes_with_what_it_did_leaves_the_keys_on_a_list() {
    let Workspace { mut cx, .. } = three_put_together_and_two_opened_after();
    cx.simulate_focus("desk-clear");
    cx.simulate_click("desk-clear");
    cx.run_until_parked();
    assert!(cx.find("desk-clear").is_none());
    assert_eq!(cx.focused().and_then(|node| node.key()), Some(LIST));
}

#[test]
fn a_row_says_what_its_dot_its_icon_its_depth_and_its_fold_show() {
    let Workspace { mut cx, .. } = three_put_together_and_two_opened_after();
    let heard = cx.host().stream::<view::methods::WatchSlotUnread>();
    heard.send(unread(&[("chat", "traits", 3)]));
    cx.run_until_parked();
    for list in [DESK, LIST] {
        assert_eq!(cx.interactivity(list).role, Some(Role::Tree));
    }
    let traits = cx.interactivity(&row("traits"));
    assert_eq!(traits.role, Some(Role::TreeItem));
    assert_eq!(traits.aria.level, Some(2));
    assert_eq!(called(&cx, &row("traits")), "#traits, unread");
    let of = traits.aria.description.as_deref().unwrap_or_default();
    assert!(of.contains("Chat"), "whose it is, as its icon shows: {of}");
    let head = cx.interactivity(HEAD);
    assert_eq!((head.aria.level, head.aria.expanded), (Some(1), Some(true)));
    assert_eq!(called(&cx, HEAD), LINKED);
    cx.simulate_focus(DESK);
    press(&mut cx, DESK, "home");
    press(&mut cx, DESK, "left");
    assert_eq!(called(&cx, HEAD), "Linked networks, unread inside");
}

#[test]
fn a_rows_own_presses_are_no_tab_stops_and_its_menu_opens_for_a_screen_reader() {
    let Workspace { mut cx, .. } = three_put_together_and_two_opened_after();
    let key = open_key("chat", PUT_THERE[0]);
    for mark in [
        format!("star-{key}"),
        format!("remove-{key}"),
        format!("{HEAD}-gear"),
    ] {
        assert!(!cx.interactivity(&mark).focusable, "{mark}");
    }
    cx.simulate_bounds(&format!("bounds-{HEAD}"), (0., 0.), (200., 26.));
    cx.simulate_a11y_action(HEAD, Action::ShowContextMenu, None);
    cx.run_until_parked();
    assert!(cx.find(&format!("{MENU}/rename")).is_some());
}

#[test]
fn a_menu_is_told_by_what_it_is_of_and_never_as_the_one_that_makes_things() {
    let Workspace { mut cx, .. } = three_put_together_and_two_opened_after();
    cx.simulate_bounds(&format!("bounds-{HEAD}"), (0., 0.), (200., 26.));
    cx.simulate_a11y_action(HEAD, Action::ShowContextMenu, None);
    cx.run_until_parked();
    assert_eq!(over_named(&cx), Some("Group"));
    cx.simulate_dismiss("sidebar-menu-overlay");
    cx.run_until_parked();
    cx.simulate_click("sidebar-new");
    cx.run_until_parked();
    cx.simulate_bounds("sidebar-menu-anchor", (160., 0.), (24., 24.));
    cx.run_until_parked();
    assert_eq!(over_named(&cx), Some("New"));
}

#[test]
fn a_refused_change_is_told_wherever_the_keys_are() {
    let Workspace { mut cx, view, .. } = three_put_together_and_two_opened_after();
    assert_eq!(says(&cx, "sidebar-refused"), None);
    cx.update(&view, |sidebar, _, cx| {
        sidebar
            .workspace
            .refused
            .push("That folder is gone".to_owned().into());
        cx.notify();
    });
    cx.run_until_parked();
    let told = says(&cx, "sidebar-refused");
    assert_eq!(told.as_deref(), Some("That folder is gone"));
}

#[test]
fn a_row_of_desk_the_arrows_come_to_shows_its_preview_until_escape_or_the_keys_leave() {
    let Acting { mut cx, .. } = desk_of_two();
    cx.host()
        .stream::<view::methods::WatchSlotWindows>()
        .send(filer_here());
    cx.run_until_parked();
    let rows = ["a", "b"].map(|item| format!("row-{}", open_key("programs", item)));
    for row in &rows {
        cx.simulate_bounds(&format!("bounds-{row}"), (0., 40.), (200., 30.));
    }
    let shows = |cx: &TestAppContext| cx.find("sidebar-preview").is_some();
    cx.simulate_focus(DESK);
    cx.run_until_parked();
    assert!(!shows(&cx), "the arrows are on no row yet");
    press(&mut cx, DESK, "down");
    assert!(shows(&cx));
    press(&mut cx, DESK, "escape");
    assert!(!shows(&cx));
    press(&mut cx, DESK, "up");
    assert!(shows(&cx));
    cx.simulate_focus(LIST);
    cx.run_until_parked();
    assert!(!shows(&cx), "the keys left Desk");
}
