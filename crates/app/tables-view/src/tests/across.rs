//! What stands out of sight to the side: a cell gone to by keys and a column just added are scrolled to.
use view::wire::WidgetCommand;

use super::*;

/// How far the rows were asked to be scrolled, each time they were.
fn scrolled(cx: &TestAppContext) -> Vec<f32> {
    let asked = cx.host().requests::<HostWidget>().into_iter();
    let to = asked.filter_map(|command| match command {
        WidgetCommand::ScrollTo { x, .. } => Some(x),
        _ => None,
    });
    to.collect()
}

/// The rows are `wide`, in a page that shows 400 of it from `past` on.
fn lie(cx: &mut TestAppContext, past: f32, wide: f32) {
    cx.simulate_bounds("table-seen-across", (272., 134.), (400., 700.));
    cx.simulate_bounds("table-all-across", (272. - past, 134.), (wide, 700.));
    cx.run_until_parked();
}

fn count(cx: &mut TestAppContext, wide: f32) {
    cx.simulate_bounds("table-count-across", (272., 795.), (wide, 31.));
    cx.run_until_parked();
}

pub(super) fn whole_grid(cx: &mut TestAppContext) {
    cx.simulate_bounds("table-seen-across", (272., 134.), (1168., 700.));
    cx.simulate_bounds("table-all-across", (272., 134.), (1200., 700.));
    count(cx, 90.);
}

#[test]
fn a_cut_total_cannot_pass_for_a_different_amount() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "table-group");
    picks(&mut cx, "Stage");
    let total = "$22,320.50";
    let quiet = "$19,200.00";
    count(&mut cx, 90.);
    lie(&mut cx, 99., 1200.);
    says_no(&cx, total);
    says_no(&cx, quiet);
    lie(&mut cx, 100., 1200.);
    says(&cx, total);
    says(&cx, quiet);
    lie(&mut cx, 282., 1200.);
    says(&cx, total);
    count(&mut cx, 91.);
    says_no(&cx, total);
    says(&cx, quiet);
    count(&mut cx, 90.);
    says(&cx, total);
    lie(&mut cx, 283., 1200.);
    says_no(&cx, total);
    says(&cx, quiet);
    lie(&mut cx, 373., 1200.);
    says_no(&cx, quiet);
    says(&cx, "4 rows");
}

#[test]
fn a_cell_out_of_sight_is_scrolled_to_by_as_little_as_shows_it() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    lie(&mut cx, 0., 1200.);
    press(&mut cx, "cell-1-1");
    key(&mut cx, "cell-1-1", "tab");
    assert!(scrolled(&cx).is_empty(), "it ends at 372");
    key(&mut cx, "cell-1-2", "tab");
    assert_eq!(scrolled(&cx), [100.], "from 372 to 500");
    lie(&mut cx, 100., 1200.);
    key(&mut cx, "cell-1-3", "shift-tab");
    assert_eq!(scrolled(&cx).len(), 1, "from 228 on, all of it is seen");
    key(&mut cx, "cell-1-2", "shift-tab");
    assert_eq!(
        scrolled(&cx),
        [100., 0.],
        "the first with the rows' numbers"
    );
}

#[test]
fn a_row_link_brings_its_line_into_sight_even_when_it_is_not_on_the_first_screen() {
    let net = Net::started();
    net.does(
        ADA,
        Op::Add {
            table: 1,
            columns: vec!["Name".into()],
            rows: (5..=150).map(|n| vec![format!("Shop {n}")]).collect(),
            today: None,
            from: None,
        },
    );
    let cx = opened(&net, "1/row/149");
    assert!(cx.find("table-open-149").is_some());
    assert!(cx.find("table-open-2").is_none());
}

#[test]
fn stepping_through_fields_does_not_scroll_the_grid_behind_them() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    press(&mut cx, "table-open-1");
    lie(&mut cx, 0., 1200.);
    press(&mut cx, "table-field-1-2");
    press(&mut cx, "table-field-1-5");
    assert_eq!(has_the_keyboard(&cx).as_deref(), Some("field-1-5"));
    key(&mut cx, "field-1-5", "shift-tab");
    assert_eq!(has_the_keyboard(&cx).as_deref(), Some("field-1-4"));
    assert!(scrolled(&cx).is_empty());
}

#[test]
fn a_column_added_out_of_sight_is_scrolled_to_once_it_is_there() {
    let net = Net::started();
    let mut cx = opened(&net, "1");
    lie(&mut cx, 0., 1024.);
    press(&mut cx, "table-add-column");
    types(&mut cx, crate::form::FIELD, "Phone");
    press(&mut cx, "tables-form-send");
    settled(&mut cx);
    assert!(scrolled(&cx).is_empty(), "the rows are not that wide yet");
    lie(&mut cx, 0., 1204.);
    let to = scrolled(&cx);
    assert_eq!(to.len(), 1);
    lie(&mut cx, to[0], 1204.);
    lie(&mut cx, 0., 1204.);
    assert_eq!(
        scrolled(&cx).len(),
        1,
        "whoever scrolls away from it stays there"
    );
}
