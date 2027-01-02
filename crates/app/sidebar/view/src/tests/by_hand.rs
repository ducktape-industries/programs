//! Desk's groups handled by hand, from what a person presses: the gear and the menus of a group's
//! head and of a row, the name written in place, and the head carried with its rows.
use super::groups::{
    HEAD, LINKED, OPENED_AFTER, PUT_THERE, folds_shared, inset, is_drawn, row,
    three_put_together_and_two_opened_after, tidied_into,
};
use super::*;
use crate::{DESK, MENU, NAMING};
use view::methods::{HostSession, Session};

const GEAR: &str = "desk-group-Linked networks-gear";
const RENAMED: &str = "desk-group-Networks";

pub(super) fn chosen(cx: &mut TestAppContext, offer: &str) {
    cx.simulate_click(&format!("{MENU}/{offer}"));
    cx.run_until_parked();
}

fn clicked(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
    if id == GEAR {
        assert!(cx.find(MENU).is_none());
        cx.simulate_bounds("sidebar-menu-anchor", (140., 60.), (24., 24.));
        cx.run_until_parked();
        cx.assert_anchored(MENU, view::wire::Anchor::TopLeft, [140., 88.]);
    }
}

pub(super) fn offers(cx: &TestAppContext, offers: &[&str]) -> bool {
    (offers.iter()).all(|offer| cx.find(&format!("{MENU}/{offer}")).is_some())
}

pub(super) fn desk_reads(view: &view::Entity<Sidebar>) -> Vec<String> {
    view.read(|sidebar| {
        (shown_groups(&sidebar.desk.rows).into_iter())
            .map(|(item, group)| match group {
                Some(group) => format!("{group}: {item}"),
                None => item.to_owned(),
            })
            .collect()
    })
}

fn grouped_then(group: &str, items: &[&str], loose: &[&str]) -> Vec<String> {
    let inside = items.iter().map(|item| format!("{group}: {item}"));
    inside
        .chain(loose.iter().map(|item| (*item).to_owned()))
        .collect()
}

#[test]
fn the_gear_on_a_groups_head_opens_what_can_be_done_with_the_group_and_folds_nothing() {
    let Workspace { mut cx, view, .. } = three_put_together_and_two_opened_after();
    clicked(&mut cx, GEAR);
    assert!(
        offers(&cx, &["rename", "down", "delete"]),
        "{:?}",
        cx.texts()
    );
    assert!(!offers(&cx, &["up"]), "nothing stands above it");
    assert!(
        is_drawn(&cx, PUT_THERE[0]),
        "the press on the gear is its own"
    );

    chosen(&mut cx, "down");
    let went_down = ["decisions"].into_iter().map(str::to_owned);
    let went_down: Vec<String> = went_down
        .chain(grouped_then(LINKED, &PUT_THERE, &["notes"]))
        .collect();
    assert_eq!(desk_reads(&view), went_down);
    assert!(!offers(&cx, &["down"]), "the menu closes");

    clicked(&mut cx, GEAR);
    chosen(&mut cx, "up");
    let as_it_was = grouped_then(LINKED, &PUT_THERE, &OPENED_AFTER);
    assert_eq!(desk_reads(&view), as_it_was);
}

#[test]
fn a_right_press_and_the_menu_key_open_the_heads_menu_too() {
    let Workspace { mut cx, .. } = three_put_together_and_two_opened_after();
    right_press(&mut cx, HEAD);
    cx.run_until_parked();
    cx.assert_anchored(MENU, view::wire::Anchor::TopLeft, [40., 40.]);
    assert!(offers(&cx, &["rename", "delete"]), "{:?}", cx.texts());
    cx.simulate_dismiss("sidebar-menu-overlay");
    cx.run_until_parked();
    assert!(!offers(&cx, &["rename"]));

    cx.simulate_bounds(&format!("bounds-{HEAD}"), (0., 0.), (200., 26.));
    cx.simulate_focus(DESK);
    cx.simulate_key_down(DESK, "menu");
    cx.run_until_parked();
    cx.assert_anchored(MENU, view::wire::Anchor::TopLeft, [0., 26.]);
    assert!(offers(&cx, &["rename", "delete"]), "{:?}", cx.texts());
}

#[test]
fn a_group_is_renamed_where_its_name_stands_and_stays_folded() {
    let Workspace { mut cx, view, .. } = three_put_together_and_two_opened_after();
    clicked(&mut cx, HEAD);
    clicked(&mut cx, GEAR);
    chosen(&mut cx, "rename");
    assert_eq!(cx.field_text(NAMING).as_deref(), Some(LINKED));
    assert!(cx.find(HEAD).is_none(), "the field stands in its place");

    cx.simulate_field_key(NAMING, "escape");
    cx.run_until_parked();
    assert!(cx.find(NAMING).is_none());
    assert!(cx.find(HEAD).is_some(), "Escape leaves the name as it was");

    clicked(&mut cx, GEAR);
    chosen(&mut cx, "rename");
    cx.simulate_input(NAMING, " Networks ");
    cx.simulate_submit(NAMING);
    cx.run_until_parked();
    assert!(cx.find(RENAMED).is_some(), "{:?}", cx.texts());
    assert_eq!(folds_shared(&cx), ["Networks"]);
    assert_eq!(
        desk_reads(&view),
        grouped_then("Networks", &PUT_THERE, &OPENED_AFTER)
    );
    let shared = shared_row(&cx, &open_key("chat", PUT_THERE[1])).expect("the account holds it");
    assert_eq!(shared.group.as_deref(), Some("Networks"));
}

#[test]
fn an_empty_name_changes_nothing() {
    let Workspace { mut cx, view, .. } = three_put_together_and_two_opened_after();
    let as_it_was = desk_reads(&view);
    clicked(&mut cx, GEAR);
    chosen(&mut cx, "rename");
    cx.simulate_input(NAMING, "  ");
    cx.simulate_submit(NAMING);
    cx.run_until_parked();
    assert!(cx.find(HEAD).is_some());
    assert_eq!(desk_reads(&view), as_it_was);
}

#[test]
fn a_name_being_written_goes_with_the_group_it_was_for() {
    let Workspace { mut cx, view, .. } = three_put_together_and_two_opened_after();
    clicked(&mut cx, GEAR);
    chosen(&mut cx, "rename");
    cx.simulate_input(NAMING, "Networks");
    cx.update(&view, |sidebar, _, cx| {
        for item in PUT_THERE {
            sidebar.remove(&open_key("chat", item), cx);
        }
    });
    cx.run_until_parked();
    assert!(view.read(|sidebar| sidebar.over.naming().is_none()));
    let said = "That isn’t on Desk any more. You wrote: “Networks”.";
    let texts = cx.texts();
    assert!(texts.iter().any(|text| text.contains(said)), "{texts:?}");
    tidied_into(&mut cx, &view, LINKED, &OPENED_AFTER);
    assert!(cx.find(NAMING).is_none(), "a later group of that name");
    assert!(cx.find(HEAD).is_some());
}

#[test]
fn a_name_being_written_waits_while_no_account_is_told() {
    let Workspace { mut cx, .. } = three_put_together_and_two_opened_after();
    let session = cx.host().stream::<HostSession>();
    let told = |cx: &mut TestAppContext, account| {
        session.send(Session {
            chain_id: "testnet#0a1b2c3d".into(),
            account,
            ..Session::default()
        });
        cx.run_until_parked();
    };
    let of_the_account = TestAppContext::new();
    of_the_account.host().share_store(&cx.host());
    told(&mut cx, Some(READER));
    clicked(&mut cx, GEAR);
    chosen(&mut cx, "rename");
    cx.simulate_input(NAMING, "Networks");

    cx.host().share_store(&TestAppContext::new().host());
    told(&mut cx, None);
    assert!(!is_drawn(&cx, PUT_THERE[0]), "the rows are the account's");

    cx.host().share_store(&of_the_account.host());
    told(&mut cx, Some(READER));
    assert!(is_drawn(&cx, PUT_THERE[0]), "{:?}", cx.texts());
    assert_eq!(cx.field_text(NAMING).as_deref(), Some("Networks"));
}

#[test]
fn a_deleted_group_leaves_its_rows_on_desk_where_they_were() {
    let Workspace { mut cx, view, .. } = three_put_together_and_two_opened_after();
    clicked(&mut cx, HEAD);
    assert!(!is_drawn(&cx, PUT_THERE[0]));
    clicked(&mut cx, GEAR);
    assert!(cx.has_text("Delete, keep its rows"), "{:?}", cx.texts());
    chosen(&mut cx, "delete");
    assert!(cx.find(HEAD).is_none());
    assert!(folds_shared(&cx).is_empty());
    assert_eq!(
        desk_reads(&view),
        [&PUT_THERE[..], &OPENED_AFTER[..]].concat()
    );
    let edge = inset(&cx, &row(OPENED_AFTER[0]));
    for item in PUT_THERE {
        assert_eq!(inset(&cx, &row(item)), edge);
    }
}

#[test]
fn a_rows_menu_puts_it_in_a_group_and_takes_it_out() {
    let Workspace { mut cx, view, .. } = three_put_together_and_two_opened_after();
    right_press(&mut cx, &row("notes"));
    cx.run_until_parked();
    assert!(cx.has_text("Put in a group"), "{:?}", cx.texts());
    chosen(&mut cx, "groups");
    assert!(offers(&cx, &["new-group", "group-0"]), "{:?}", cx.texts());
    assert!(!offers(&cx, &["out"]), "it is in none");
    chosen(&mut cx, "group-0");
    let put_in = [&PUT_THERE[..], &["notes"]].concat();
    assert_eq!(
        desk_reads(&view),
        grouped_then(LINKED, &put_in, &["decisions"])
    );

    right_press(&mut cx, &row("traits"));
    cx.run_until_parked();
    assert!(cx.has_text("Change its group"), "{:?}", cx.texts());
    chosen(&mut cx, "groups");
    chosen(&mut cx, "out");
    let left = ["crosspond", "sealpond", "notes"];
    assert_eq!(
        desk_reads(&view),
        grouped_then(LINKED, &left, &["traits", "decisions"])
    );
}

#[test]
fn a_rows_menu_moves_it_one_place_and_past_a_folded_group_whole() {
    let Workspace { mut cx, view, .. } = three_put_together_and_two_opened_after();
    let moved = |cx: &mut TestAppContext, item: &str, way: &str| {
        right_press(cx, &row(item));
        cx.run_until_parked();
        assert!(offers(cx, &[way]), "{:?}", cx.texts());
        chosen(cx, way);
        assert!(!offers(cx, &[way]), "the menu closes");
    };
    moved(&mut cx, "notes", "up");
    let swapped = ["notes", "decisions"];
    assert_eq!(
        desk_reads(&view),
        grouped_then(LINKED, &PUT_THERE, &swapped)
    );
    clicked(&mut cx, HEAD);
    moved(&mut cx, "notes", "up");
    assert_eq!(
        desk_reads(&view),
        ["notes".to_owned()]
            .into_iter()
            .chain(grouped_then(LINKED, &PUT_THERE, &["decisions"]))
            .collect::<Vec<_>>(),
        "it went past the group, not out of sight in it"
    );
    right_press(&mut cx, &row("notes"));
    cx.run_until_parked();
    assert!(offers(&cx, &["down"]));
    assert!(!offers(&cx, &["up"]), "nothing stands above it");
}

#[test]
fn the_newest_row_put_in_a_group_stands_still_when_the_group_is_folded_and_unfolded() {
    let Workspace { mut cx, .. } = three_put_together_and_two_opened_after();
    right_press(&mut cx, &row("notes"));
    cx.run_until_parked();
    chosen(&mut cx, "groups");
    chosen(&mut cx, "group-0");
    assert!(comes_in(&cx, &row("notes")), "nothing came after it");

    clicked(&mut cx, HEAD);
    assert!(!is_drawn(&cx, "notes"));
    clicked(&mut cx, HEAD);
    assert!(!comes_in(&cx, &row("notes")), "it was on Desk all along");
}

#[test]
fn a_new_group_is_named_over_the_row_it_is_made_of() {
    let Workspace { mut cx, view, .. } = three_put_together_and_two_opened_after();
    let ask = |cx: &mut TestAppContext| {
        right_press(cx, &row("decisions"));
        cx.run_until_parked();
        chosen(cx, "groups");
        chosen(cx, "new-group");
        assert!(cx.find(NAMING).is_some(), "{:?}", cx.texts());
        assert!(is_drawn(cx, "decisions"), "the row stands under its name");
    };
    let as_it_was = desk_reads(&view);
    ask(&mut cx);
    cx.simulate_field_key(NAMING, "escape");
    cx.run_until_parked();
    assert_eq!(desk_reads(&view), as_it_was, "Escape makes no group");

    ask(&mut cx);
    cx.simulate_input(NAMING, "Decide");
    cx.simulate_submit(NAMING);
    cx.run_until_parked();
    assert!(cx.find("desk-group-Decide").is_some(), "{:?}", cx.texts());
    let made = ["Decide: decisions".to_owned(), "notes".to_owned()];
    let made = [&grouped_then(LINKED, &PUT_THERE, &[])[..], &made].concat();
    assert_eq!(desk_reads(&view), made);
}

#[test]
fn a_starred_row_is_offered_no_group() {
    let Workspace { mut cx, .. } = three_put_together_and_two_opened_after();
    clicked(&mut cx, &format!("star-{}", open_key("chat", "notes")));
    right_press(&mut cx, &row("notes"));
    cx.run_until_parked();
    assert!(offers(&cx, &["star"]), "{:?}", cx.texts());
    assert!(!offers(&cx, &["groups"]));
}

fn stand_in_lines(cx: &mut TestAppContext) {
    let rows = PUT_THERE.iter().chain(&OPENED_AFTER).map(|item| row(item));
    for (at, line) in std::iter::once(HEAD.to_owned()).chain(rows).enumerate() {
        let top = 30. * at as f32;
        cx.simulate_bounds(&format!("bounds-{line}"), (0., top), (200., 30.));
    }
}

fn dragged_from_the_first_line_to_the_last(cx: &mut TestAppContext, pressed: &str) {
    let at = |line: usize| view::Point {
        x: view::px(60.),
        y: view::px(15. + 30. * line as f32),
    };
    let last = PUT_THERE.len() + OPENED_AFTER.len();
    let over = row(OPENED_AFTER[1]);
    cx.simulate_mouse_down(pressed, press(at(0)));
    cx.simulate_mouse_move(&over, moved(at(last)));
    told_where_it_is_carried(cx, DESK);
    cx.simulate_mouse_up(&over, release(at(last)));
    cx.run_until_parked();
}

#[test]
fn a_drag_across_the_name_being_written_carries_no_group() {
    let Workspace { mut cx, view, .. } = three_put_together_and_two_opened_after();
    let as_it_was = desk_reads(&view);
    stand_in_lines(&mut cx);
    clicked(&mut cx, GEAR);
    chosen(&mut cx, "rename");
    dragged_from_the_first_line_to_the_last(&mut cx, NAMING);
    assert_eq!(desk_reads(&view), as_it_was);
    assert!(cx.find(NAMING).is_some(), "the name is still being written");
}

#[test]
fn a_group_dragged_by_its_head_goes_with_all_its_rows() {
    let Workspace { mut cx, view, .. } = three_put_together_and_two_opened_after();
    stand_in_lines(&mut cx);
    dragged_from_the_first_line_to_the_last(&mut cx, HEAD);
    let landed: Vec<String> = (OPENED_AFTER.iter().map(|item| (*item).to_owned()))
        .chain(grouped_then(LINKED, &PUT_THERE, &[]))
        .collect();
    assert_eq!(desk_reads(&view), landed);
    assert!(is_drawn(&cx, PUT_THERE[0]), "a drag folds nothing");
}
