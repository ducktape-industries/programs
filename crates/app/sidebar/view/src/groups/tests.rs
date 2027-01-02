//! What a hand does to a group, by the order Desk shows after it: rows are written as (item, place,
//! group), an item starting with a star as a starred row.
use view::design::{Lands, Way};

use super::group_name;
use crate::model::{OpenItem, Rows, Writes, open_key};
use crate::resources;

fn desk(rows: &[(&str, u64, Option<&str>)]) -> Rows {
    let mut desk = Rows::default();
    for (item, place, group) in rows {
        let row = OpenItem {
            program: "chat".into(),
            item: (*item).into(),
            title: format!("#{item}"),
            place: *place,
            favourite: item.starts_with('*'),
            pushed: false,
            group: group.map(str::to_owned),
        };
        desk.open.insert(open_key("chat", item), row);
    }
    desk
}

fn key(item: &str) -> String {
    open_key("chat", item)
}

fn after(mut rows: Rows, writes: &Writes) -> String {
    rows.apply(writes);
    let mut shown = String::new();
    let mut under = None;
    for (_, row) in rows.shown() {
        let group = row.shown_group();
        if group != under {
            shown.push_str(&format!("[{}] ", group.unwrap_or_default()));
            under = group;
        }
        shown.push_str(&row.item);
        shown.push(' ');
    }
    shown.trim_end().to_owned()
}

fn two_groups() -> Rows {
    desk(&[
        ("*star", 7, Some("Release")),
        ("ops", 0, Some("Release")),
        ("qa", 3, None),
        ("board", 1, Some("Review")),
        ("tf", 2, Some("Review")),
        ("ci", 9, Some("Release")),
        ("note", 5, None),
    ])
}

const AS_IT_STANDS: &str = "*star [Release] ops ci [Review] board tf [] qa note";

#[test]
fn a_group_gathers_its_rows_at_the_first_of_them() {
    assert_eq!(after(two_groups(), &Writes::default()), AS_IT_STANDS);
    assert_eq!(two_groups().groups(), ["Release", "Review"]);
}

#[test]
fn a_new_name_goes_to_every_row_of_the_group_and_to_the_starred_one_that_returns_to_it() {
    let rows = two_groups();
    let writes = rows.regrouped("Release", Some("This week"));
    assert_eq!(
        after(two_groups(), &writes),
        "*star [This week] ops ci [Review] board tf [] qa note"
    );
    let starred = writes.open.iter().find(|(at, _)| *at == key("*star"));
    let named = starred.and_then(|(_, row)| row.group.clone());
    assert_eq!(named.as_deref(), Some("This week"));
}

#[test]
fn a_group_given_the_name_of_another_joins_it_where_the_first_of_the_two_stands() {
    let rows = two_groups();
    let joined = "*star [Review] ops ci board tf [] qa note";
    let writes = rows.regrouped("Release", Some("Review"));
    assert_eq!(after(two_groups(), &writes), joined);

    let writes = rows.regrouped("Review", Some("Release"));
    assert_eq!(
        after(two_groups(), &writes),
        "*star [Release] ops ci board tf [] qa note"
    );
}

#[test]
fn a_group_taken_apart_leaves_its_rows_where_they_were_shown() {
    let writes = two_groups().regrouped("Release", None);
    assert_eq!(
        after(two_groups(), &writes),
        "*star ops ci [Review] board tf [] qa note"
    );
    let starred = writes.open.iter().find(|(at, _)| *at == key("*star"));
    assert_eq!(starred.and_then(|(_, row)| row.group.clone()), None);
    assert!(starred.is_some());
}

#[test]
fn a_row_put_in_a_group_goes_last_in_it() {
    let writes = two_groups().put_in(&key("note"), Some("Release"));
    assert_eq!(
        after(two_groups(), &writes),
        "*star [Release] ops ci note [Review] board tf [] qa"
    );
    let writes = two_groups().put_in(&key("ops"), Some("Review"));
    assert_eq!(
        after(two_groups(), &writes),
        "*star [Release] ci [Review] board tf ops [] qa note"
    );
}

#[test]
fn a_row_given_a_new_group_starts_it_where_the_row_stands_or_after_the_group_it_leaves() {
    let writes = two_groups().put_in(&key("qa"), Some("Launch"));
    assert_eq!(
        after(two_groups(), &writes),
        "*star [Release] ops ci [Review] board tf [Launch] qa [] note"
    );
    let writes = two_groups().put_in(&key("ops"), Some("Launch"));
    assert_eq!(
        after(two_groups(), &writes),
        "*star [Release] ci [Launch] ops [Review] board tf [] qa note"
    );
}

#[test]
fn a_row_taken_out_stands_right_after_the_group_it_left() {
    let writes = two_groups().put_in(&key("board"), None);
    assert_eq!(
        after(two_groups(), &writes),
        "*star [Release] ops ci [Review] tf [] board qa note"
    );
}

#[test]
fn a_row_put_where_it_already_is_or_a_starred_one_changes_nothing() {
    let rows = two_groups();
    assert_eq!(rows.put_in(&key("ops"), Some("Release")), Writes::default());
    assert_eq!(rows.put_in(&key("qa"), None), Writes::default());
    assert_eq!(
        rows.put_in(&key("*star"), Some("Review")),
        Writes::default()
    );
}

#[test]
fn a_new_name_keeps_the_fold_and_the_name_of_a_group_that_stands_keeps_that_groups_own() {
    let mut rows = two_groups();
    rows.apply(&rows.group_folded("Release", true));
    let renamed = rows.ending_folds(rows.regrouped("Release", Some("This week")));
    rows.apply(&renamed);
    assert_eq!(rows.folded_groups.iter().collect::<Vec<_>>(), ["This week"]);
    let joined = rows.ending_folds(rows.regrouped("This week", Some("Review")));
    rows.apply(&joined);
    assert!(rows.folded_groups.is_empty(), "Review was unfolded");
}

#[test]
fn a_new_name_only_a_starred_row_still_has_leaves_the_group_folded_or_not_as_it_was() {
    let mut rows = desk(&[
        ("*star", 0, Some("Launch")),
        ("ops", 1, Some("Release")),
        ("ci", 2, Some("Release")),
    ]);
    rows.folded_groups.insert("Launch".into());
    let writes = rows.ending_folds(rows.regrouped("Release", Some("Launch")));
    rows.apply(&writes);
    assert!(rows.folded_groups.is_empty(), "Release was unfolded");
}

#[test]
fn a_group_made_by_a_name_only_a_starred_row_still_has_starts_unfolded() {
    let mut rows = desk(&[("*star", 0, Some("Launch")), ("ops", 1, None)]);
    rows.folded_groups.insert("Launch".into());
    let writes = rows.ending_folds(rows.put_in(&key("ops"), Some("Launch")));
    rows.apply(&writes);
    assert_eq!(rows.groups(), ["Launch"]);
    assert!(rows.folded_groups.is_empty(), "its row is in sight");
}

#[test]
fn a_fold_goes_when_the_last_row_of_its_group_is_starred() {
    let mut rows = desk(&[("ops", 0, Some("Launch"))]);
    rows.apply(&rows.group_folded("Launch", true));
    let writes = rows.ending_folds(rows.starred("chat", "ops", "#ops"));
    rows.apply(&writes);
    assert!(rows.groups().is_empty());
    assert!(rows.folded_groups.is_empty());
}

#[test]
fn a_name_for_a_group_that_is_gone_or_the_name_it_has_changes_nothing() {
    let rows = two_groups();
    assert_eq!(rows.regrouped("Gone", Some("Back")), Writes::default());
    assert_eq!(
        rows.regrouped("Release", Some("Release")),
        Writes::default()
    );
}

#[test]
fn a_group_is_carried_whole_and_lands_past_the_far_edge_of_what_it_is_over() {
    let rows = two_groups();
    let on_the_head = resources::desk_group_id("Review");
    for over in [&on_the_head, &key("board"), &key("tf")] {
        assert_eq!(
            rows.group_lands("Release", over),
            Some((key("tf"), Lands::Below))
        );
        let onto = rows.unit_of_line(over).expect("a unit");
        let writes = rows.group_placed("Release", onto);
        assert_eq!(
            after(two_groups(), &writes),
            "*star [Review] board tf [Release] ops ci [] qa note"
        );
    }

    let last_row = key("note");
    assert_eq!(
        rows.group_lands("Release", &last_row),
        Some((last_row.clone(), Lands::Below))
    );
    let onto = rows.unit_of_line(&last_row).expect("a row");
    assert_eq!(
        after(two_groups(), &rows.group_placed("Release", onto)),
        "*star [Review] board tf [] qa note [Release] ops ci"
    );

    let above = resources::desk_group_id("Release");
    assert_eq!(
        rows.group_lands("Review", &key("ci")),
        Some((above, Lands::Above))
    );
}

#[test]
fn a_group_carried_down_over_a_folded_one_lands_below_its_head() {
    let mut rows = two_groups();
    rows.apply(&rows.group_folded("Review", true));
    let head = resources::desk_group_id("Review");
    assert_eq!(
        rows.group_lands("Release", &head),
        Some((head.clone(), Lands::Below))
    );
}

#[test]
fn a_group_lands_nowhere_on_itself_or_among_the_stars() {
    let rows = two_groups();
    for over in [
        resources::desk_group_id("Release"),
        key("ops"),
        key("*star"),
    ] {
        assert_eq!(rows.group_lands("Release", &over), None);
    }
}

#[test]
fn a_group_goes_one_past_what_stands_beside_it_and_stops_at_the_ends() {
    let rows = two_groups();
    assert_eq!(rows.unit_beside("Release", Way::Up), None);
    let down = rows.unit_beside("Release", Way::Down).expect("a unit");
    let writes = rows.group_placed("Release", down);
    assert_eq!(
        after(two_groups(), &writes),
        "*star [Review] board tf [Release] ops ci [] qa note"
    );
    let last = desk(&[("qa", 0, None), ("ops", 1, Some("Release"))]);
    assert_eq!(last.unit_beside("Release", Way::Down), None);
    assert_eq!(last.unit_beside("Release", Way::Up), Some(0));
}

#[test]
fn a_groups_name_is_one_line_that_says_something() {
    assert_eq!(group_name("  This week "), Some("This week"));
    assert_eq!(group_name("   "), None);
    assert_eq!(group_name("This\nweek"), None);
}
