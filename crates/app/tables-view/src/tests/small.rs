//! A table on a phone, and what outlives a view that is put away.
use super::*;

const PHONE: (f32, f32) = (390., 844.);

fn on_a_phone(net: &Net, route: &str) -> TestAppContext {
    let mut cx = handled(net);
    cx.simulate_resize(PHONE.0, PHONE.1);
    cx.open::<Tables>();
    cx.simulate_touch(true);
    seat(&mut cx, Some(ADA), route);
    cx
}

#[test]
fn a_phone_shows_a_row_in_two_lines_and_opens_it_as_its_fields() {
    let net = Net::started();
    let mut cx = on_a_phone(&net, "1");
    says(&cx, "Northside Dental");
    says(&cx, "$18,240.00");
    says(&cx, "Quiet · 152");
    assert!(cx.find("table-across").is_none(), "no grid on a phone");
    press(&mut cx, "table-row-2");
    is_at(&cx, "1/row/2");
    press(&mut cx, "table-field-2-1");
    types(&mut cx, "field-2-1", "Kaitaia Kitchen");
    enters(&mut cx, "field-2-1");
    settled(&mut cx);
    assert_eq!(net.says(&["Name"])[1], "Kaitaia Kitchen");
    cx.simulate_back();
    cx.run_until_parked();
    says(&cx, "Northside Dental");
}

#[test]
fn a_phone_asks_for_rows_in_a_sheet_and_adds_one_from_its_foot() {
    let net = Net::started();
    let mut cx = on_a_phone(&net, "1");
    press(&mut cx, "table-asks");
    says(&cx, say!(show_rows_where));
    press(&mut cx, "tables-asks-done");
    assert!(cx.find("tables-asks").is_none());
    press(&mut cx, "table-add-row");
    settled(&mut cx);
    is_at(&cx, "1/row/5");
    assert_eq!(net.table(1).rows, 5);
    says_no(&cx, say!(row_is_gone));
}

#[test]
fn a_view_that_comes_back_opens_where_it_was() {
    let net = Net::started();
    let cx = opened(&net, "1/row/2");
    let kept = cx.snapshot().expect("a snapshot");
    let mut cx = handled(&net);
    cx.restore::<Tables>(&kept).expect("it goes on");
    seat(&mut cx, Some(ADA), "1/row/2");
    says(&cx, "Kaitaia Cafe");
}
