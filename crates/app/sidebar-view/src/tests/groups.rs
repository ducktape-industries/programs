//! Desk's groups drawn as Workspace draws a folder: who stands in one and who beside it, its fold,
//! which the account keeps, and where a row let go by its head lands.
use super::*;
use crate::{DESK, Spot};
use view::design::Lands;
use view::methods::LinkVisit;

pub(super) const LINKED: &str = "Linked networks";
pub(super) const HEAD: &str = "desk-group-Linked networks";
pub(super) const PUT_THERE: [&str; 3] = ["crosspond", "traits", "sealpond"];
pub(super) const OPENED_AFTER: [&str; 2] = ["decisions", "notes"];

pub(super) fn tidied_into(
    cx: &mut TestAppContext,
    view: &view::Entity<Sidebar>,
    group: &str,
    items: &[&str],
) {
    let sent: Vec<String> = items.iter().map(|item| open_key("chat", item)).collect();
    let rows: Vec<usize> = (1..=sent.len()).collect();
    let answer = serde_json::json!({ "groups": [{ "name": group, "rows": rows }] });
    let tidy: crate::tidy::Answer = serde_json::from_value(answer).unwrap();
    cx.update(view, |sidebar, _, cx| {
        let writes = sidebar
            .desk
            .rows
            .tidied(&sent, &[], &tidy, &Default::default());
        sidebar.write(writes, cx);
    });
    cx.run_until_parked();
}

pub(super) fn inset(cx: &TestAppContext, id: &str) -> String {
    format!("{:?}", cx.style(id).padding.left)
}

pub(super) fn row(item: &str) -> String {
    format!("row-{}", open_key("chat", item))
}

pub(super) fn is_drawn(cx: &TestAppContext, item: &str) -> bool {
    cx.find(&row(item)).is_some()
}

pub(super) fn three_put_together_and_two_opened_after() -> Workspace {
    let tree = Tree::default();
    tree.put(Parent::Top, folder(1, "feat"));
    tree.put(Parent::Folder(1), filed("chat/infra"));
    tree.put(Parent::Top, filed("chat/general"));
    let mut held = sharing(tree);
    let open = |held: &mut Workspace, items: &[&str]| {
        for item in items {
            (held.openings).send(opened(0, "chat", item, &format!("#{item}")));
        }
        held.cx.run_until_parked();
    };
    open(&mut held, &PUT_THERE);
    tidied_into(&mut held.cx, &held.view, LINKED, &PUT_THERE);
    open(&mut held, &OPENED_AFTER);
    held
}

pub(super) fn folds_shared(cx: &TestAppContext) -> Vec<String> {
    use files_sealed::settings::{Declared, Values};
    let declared = Declared::new(crate::sharing::fields()).unwrap();
    let values = (cx.host().kept::<Values>("files-settings/values")).unwrap();
    (values.keys(&declared, "desk/folded/").iter())
        .filter_map(|key| values.value(&declared, key))
        .filter_map(|group| view::methods::decode(&group).ok())
        .collect()
}

#[test]
fn a_row_is_carried_by_the_address_its_press_opens() {
    let Workspace { mut cx, .. } = three_put_together_and_two_opened_after();
    for item in PUT_THERE.iter().chain(&OPENED_AFTER) {
        let carried = cx.interactivity(&row(item)).resource.clone();
        cx.simulate_click(&row(item));
        cx.run_until_parked();
        let opened = cx.host().requests::<LinkVisit>().pop();
        assert_eq!(
            carried.as_deref(),
            opened.as_ref().map(|visit| visit.link.as_str())
        );
        assert!(carried.is_some(), "{item}");
    }
    assert_eq!(cx.interactivity(HEAD).resource, None);
}

#[test]
fn a_row_opened_after_a_group_stands_beside_it_as_a_line_beside_a_workspace_folder_does() {
    let Workspace { cx, .. } = three_put_together_and_two_opened_after();
    let (beside, inside) = (
        inset(&cx, "filed-chat/general"),
        inset(&cx, "filed-chat/infra"),
    );
    assert_ne!(beside, inside);
    assert_eq!(inset(&cx, HEAD), inset(&cx, "folder-1"));
    assert!(drawn_after(&cx, LINKED, "#crosspond"));
    for item in PUT_THERE {
        assert_eq!(inset(&cx, &row(item)), inside, "{item} was put there");
        assert!(drawn_after(&cx, &format!("#{item}"), "#decisions"));
    }
    for item in OPENED_AFTER {
        assert_eq!(inset(&cx, &row(item)), beside, "{item} is in no group");
    }
}

#[test]
fn a_press_on_a_groups_head_folds_it_for_the_account_and_the_head_says_what_it_hides_is_unread() {
    let Workspace { mut cx, .. } = three_put_together_and_two_opened_after();
    let heard = cx.host().stream::<view::methods::WatchSlotUnread>();
    heard.send(unread(&[("chat", "traits", 3)]));
    cx.run_until_parked();
    let dot = format!("unread-{HEAD}");
    assert!(cx.find(&dot).is_none(), "the row itself wears it");
    assert!(folds_shared(&cx).is_empty());

    cx.simulate_click(HEAD);
    cx.run_until_parked();
    assert!(PUT_THERE.iter().all(|item| !is_drawn(&cx, item)));
    assert!(OPENED_AFTER.iter().all(|item| is_drawn(&cx, item)));
    assert!(cx.find(&dot).is_some());
    assert_eq!(folds_shared(&cx), [LINKED]);

    cx.simulate_click(HEAD);
    cx.run_until_parked();
    for item in PUT_THERE {
        assert!(!comes_in(&cx, &row(item)), "{item} was on Desk all along");
    }
    assert!(cx.find(&dot).is_none());
    assert!(folds_shared(&cx).is_empty());
}

#[test]
fn the_arrows_fold_a_group_on_desk_as_they_fold_a_folder() {
    let Workspace { mut cx, view, .. } = three_put_together_and_two_opened_after();
    let picked = |view: &view::Entity<Sidebar>| view.read(|sidebar| sidebar.picked.clone());
    let head = Some(Spot::Group(LINKED.to_owned()));
    let first = Some(Spot::Row(open_key("chat", PUT_THERE[0])));
    let press = |cx: &mut TestAppContext, key: &str| {
        cx.simulate_key_down(DESK, key);
        cx.run_until_parked();
    };
    cx.simulate_focus(DESK);
    press(&mut cx, "right");
    assert_eq!(picked(&view), first, "right steps into an unfolded group");
    press(&mut cx, "left");
    assert_eq!(picked(&view), head, "left picks what the row sits under");
    press(&mut cx, "left");
    assert!(!is_drawn(&cx, PUT_THERE[0]));
    press(&mut cx, "right");
    assert!(is_drawn(&cx, PUT_THERE[0]));
    assert_eq!(picked(&view), head);
}

#[test]
fn a_fold_goes_with_its_groups_last_row_and_a_group_made_later_by_that_name_is_unfolded() {
    let Workspace { mut cx, view, .. } = three_put_together_and_two_opened_after();
    cx.simulate_click(HEAD);
    cx.run_until_parked();
    let remove = |cx: &mut TestAppContext, item: &str| {
        cx.update(&view, |sidebar, _, cx| {
            sidebar.remove(&open_key("chat", item), cx)
        });
        cx.run_until_parked();
    };
    remove(&mut cx, PUT_THERE[0]);
    remove(&mut cx, PUT_THERE[1]);
    assert_eq!(folds_shared(&cx), [LINKED], "a row is left in it");
    remove(&mut cx, PUT_THERE[2]);
    assert!(folds_shared(&cx).is_empty());
    assert!(cx.find(HEAD).is_none());
    tidied_into(&mut cx, &view, LINKED, &OPENED_AFTER);
    assert!(OPENED_AFTER.iter().all(|item| is_drawn(&cx, item)));
}

#[test]
fn a_fold_leaves_a_tidys_undo_standing() {
    let mut rows = grouped_desk(&[("a", 0, false, None), ("b", 1, false, None)]);
    let sent = [open_key("chat", "a"), open_key("chat", "b")];
    let tidy = serde_json::json!({ "groups": [{ "name": LINKED, "rows": [1, 2] }] });
    let writes = rows.tidied(
        &sent,
        &[],
        &serde_json::from_value(tidy).unwrap(),
        &Default::default(),
    );
    let undo = crate::tidy::Undo::of(&rows, &writes);
    applied(&mut rows, writes);
    let folds = rows.group_folded(LINKED, true);
    applied(&mut rows, folds);
    assert!(undo.stands(&rows));
}

fn let_go_by_the_head(item: &str, lands: Lands, folded: bool) -> Vec<(String, bool)> {
    let mut rows = grouped_desk(&[
        ("a", 0, false, Some(LINKED)),
        ("b", 1, false, Some(LINKED)),
        ("c", 2, false, None),
        ("d", 3, false, None),
    ]);
    let folds = rows.group_folded(LINKED, folded);
    applied(&mut rows, folds);
    let writes = rows.placed_by_the_head(&open_key("chat", item), LINKED, lands);
    applied(&mut rows, writes);
    (shown_groups(&rows).into_iter())
        .map(|(item, group)| (item.to_owned(), group.is_some()))
        .collect()
}

#[test]
fn a_row_let_go_by_a_groups_head_lands_where_a_line_by_a_folder_does() {
    let desk = |rows: [(&str, bool); 4]| rows.map(|(item, inside)| (item.to_owned(), inside));
    assert_eq!(
        let_go_by_the_head("d", Lands::Above, false),
        desk([("d", false), ("a", true), ("b", true), ("c", false)])
    );
    assert_eq!(
        let_go_by_the_head("d", Lands::Inside, true),
        desk([("a", true), ("b", true), ("d", true), ("c", false)])
    );
    assert_eq!(
        let_go_by_the_head("d", Lands::Below, false),
        desk([("d", true), ("a", true), ("b", true), ("c", false)])
    );
    assert_eq!(
        let_go_by_the_head("d", Lands::Below, true),
        desk([("a", true), ("b", true), ("d", false), ("c", false)])
    );
    assert_eq!(
        let_go_by_the_head("b", Lands::Above, false),
        desk([("b", false), ("a", true), ("c", false), ("d", false)]),
        "a row of the group leaves it"
    );
}

#[test]
fn a_row_dragged_onto_the_head_of_a_folded_group_goes_into_it() {
    let Workspace { mut cx, view, .. } = three_put_together_and_two_opened_after();
    cx.simulate_click(HEAD);
    cx.run_until_parked();
    let held = row("notes");
    cx.simulate_bounds(&format!("bounds-{HEAD}"), (0., 0.), (200., 40.));
    cx.simulate_bounds(
        &format!("bounds-{}", row("decisions")),
        (0., 40.),
        (200., 40.),
    );
    cx.simulate_bounds(&format!("bounds-{held}"), (0., 80.), (200., 40.));
    let at = |y: f32| view::Point {
        x: view::px(100.),
        y: view::px(y),
    };
    cx.simulate_mouse_down(&held, press(at(100.)));
    cx.simulate_mouse_move(HEAD, moved(at(20.)));
    told_where_it_is_carried(&mut cx, DESK);
    cx.simulate_mouse_up(HEAD, release(at(20.)));
    cx.run_until_parked();
    assert!(!is_drawn(&cx, "notes"), "the group it went into is folded");
    let shown = view.read(|sidebar| {
        (shown_groups(&sidebar.desk.rows).into_iter())
            .map(|(item, group)| (item.to_owned(), group.is_some()))
            .collect::<Vec<_>>()
    });
    let went_last = [
        ("crosspond", true),
        ("traits", true),
        ("sealpond", true),
        ("notes", true),
        ("decisions", false),
    ];
    assert_eq!(
        shown,
        went_last.map(|(item, inside)| (item.to_owned(), inside))
    );
}
