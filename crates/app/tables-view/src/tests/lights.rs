//! What somebody else writes into a table that is open here: it lights as it lands, under their name, and
//! only then.
use tables_contract::Drawn;

use super::beside::in_a_card;
use super::ways::save;
use super::*;

/// Whether a light stands in the element of that key, of the change the table stands at.
fn is_lit(cx: &TestAppContext, net: &Net, key: &str) -> bool {
    let light = format!("table-lit-{}", net.table(1).change);
    let node = cx.find(key).map(|node| format!("{node:?}"));
    node.is_some_and(|node| node.contains(&light))
}

fn is_named(cx: &TestAppContext, cell: &str) -> bool {
    format!("{:?}", cx.node(cell)).contains("Bo Rangi")
}

#[test]
fn a_cell_somebody_else_writes_lights_under_their_name_and_no_other_does() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    net.does(BO, write(2, 1, "Kaitaia Kitchen"));
    settled(&mut cx);
    assert!(is_lit(&cx, &net, "cell-2-1"));
    assert!(!is_lit(&cx, &net, "cell-2-2"));
    assert!(!is_lit(&cx, &net, "cell-1-1"));
    assert!(is_named(&cx, "cell-2-1"));
    net.does(ADA, write(3, 1, "Bay Bicycles"));
    settled(&mut cx);
    assert!(!is_lit(&cx, &net, "cell-3-1"), "my own words are no news");
}

#[test]
fn of_many_cells_one_person_wrote_the_first_bears_their_name() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    let rows = vec![puts(4, 3, "10"), puts(3, 3, "20"), puts(2, 3, "30")];
    net.does(
        BO,
        Op::Write {
            table: 1,
            rows,
            since: None,
            today: None,
            from: None,
        },
    );
    settled(&mut cx);
    let lit = ["cell-1-3", "cell-2-3", "cell-3-3", "cell-4-3"];
    assert_eq!(
        lit.map(|cell| is_lit(&cx, &net, cell)),
        [false, true, true, true]
    );
    assert_eq!(
        lit.map(|cell| is_named(&cx, cell)),
        [false, true, false, false]
    );
}

#[test]
fn what_was_not_in_sight_as_it_landed_is_not_lit_later() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    types(&mut cx, "table-search", "Bay");
    net.does(BO, write(2, 1, "Kaitaia Kitchen"));
    settled(&mut cx);
    types(&mut cx, "table-search", "");
    says(&cx, "Kaitaia Kitchen");
    assert!(!is_lit(&cx, &net, "cell-2-1"));
}

#[test]
fn nothing_lights_again_as_a_row_opens_beside_the_others() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    net.does(BO, write(2, 1, "Kaitaia Kitchen"));
    settled(&mut cx);
    assert!(is_lit(&cx, &net, "table-row-2"));
    press(&mut cx, "table-open-2");
    assert!(!is_lit(&cx, &net, "table-row-2"));
    assert!(!is_lit(&cx, &net, "table-field-2-1"));
    net.does(BO, write(2, 1, "Kaitaia Cafe"));
    settled(&mut cx);
    assert!(is_lit(&cx, &net, "table-field-2-1"));
}

#[test]
fn a_card_somebody_else_moved_lights_where_it_went() {
    let net = Net::started();
    net.does(ADA, save("Board", Some("Stage"), Drawn::Board));
    let mut cx = opened(&net, "1/view/1");
    net.does(BO, write(3, 2, "Quiet"));
    settled(&mut cx);
    assert!(is_lit(&cx, &net, "table-card-3"));
    assert!(!is_lit(&cx, &net, "table-card-4"));
}

#[test]
fn a_row_under_a_finger_lights_whole() {
    let net = Net::started();
    let mut cx = handled(&net);
    cx.simulate_touch(true);
    seated(&mut cx, Some(ADA), "1");
    net.does(BO, write(2, 1, "Kaitaia Kitchen"));
    settled(&mut cx);
    assert!(is_lit(&cx, &net, "table-row-2"));
    assert!(!is_lit(&cx, &net, "table-row-1"));
}

#[test]
fn the_card_of_a_rows_link_lights_what_changed() {
    let net = Net::started();
    let mut cx = in_a_card(&net, "1/row/2");
    let is_lit = |cx: &TestAppContext| {
        let card = format!("{:?}", cx.node("tables-card"));
        card.matches("tables-card-lit-").count()
    };
    assert_eq!(is_lit(&cx), 0);
    net.does(BO, write(2, 2, "Quiet"));
    settled(&mut cx);
    says(&cx, "Quiet");
    assert_eq!(is_lit(&cx), 1);
}
