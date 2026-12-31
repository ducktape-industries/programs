//! Which tabs stand where there is no room for the tab of each view.
use super::*;
use crate::tabs::fit;

fn stand(wide: &[f32], open: usize, room: f32) -> Vec<usize> {
    let wide: Vec<Pixels> = wide.iter().map(|wide| px(*wide)).collect();
    fit(&wide, open, px(room), px(30.))
}

#[test]
fn tabs_that_have_room_all_stand() {
    assert_eq!(stand(&[80., 100., 120.], 0, 300.), [0, 1, 2]);
    assert_eq!(stand(&[], 0, 300.), Vec::<usize>::new());
}

#[test]
fn a_tab_stands_whole_or_not_at_all_and_the_open_one_always() {
    assert_eq!(stand(&[80., 100., 120.], 0, 299.), [0, 1]);
    assert_eq!(stand(&[80., 100., 120.], 2, 299.), [0, 2]);
    assert_eq!(stand(&[80., 100., 120., 60.], 3, 250.), [0, 3]);
    assert_eq!(stand(&[80., 100., 400.], 2, 200.), [2]);
}

#[test]
fn even_the_open_tab_gives_way_to_the_button_for_the_others() {
    let net = Net::started();
    let name = "Customers who ordered last month but have not yet placed another order";
    net.does(BO, ways::save(name, None, tables_contract::Drawn::Rows));
    let mut cx = opened(&net, "1/view/1");
    cx.simulate_bounds("table-views-room", (8., 42.), (200., 36.));
    cx.simulate_bounds("table-view-all-wide", (8., 42.), (72., 36.));
    cx.simulate_bounds("table-view-1-wide", (8., 42.), (450., 36.));
    cx.run_until_parked();
    assert!(cx.find("table-view-all").is_none());
    assert!(cx.find("table-view-1").is_some());
    assert_eq!(cx.style("table-views").flex_shrink, Some(1.));
    assert!(cx.style("table-view-1").min_size.width.is_some());
    assert!(cx.find("table-add-view").is_some());
    press(&mut cx, "table-every-view");
    picks(&mut cx, say!(all_rows));
    assert!(cx.find("table-view-all").is_some());
}

#[test]
fn the_tools_fit_the_space_left_by_an_open_row() {
    let net = Net::started();
    let mut cx = handled(&net);
    cx.simulate_resize(1000., 900.);
    seated(&mut cx, Some(ADA), "1");
    assert!(cx.find("table-add-filter").is_some());
    press(&mut cx, "table-open-2");
    assert!(cx.find("table-add-filter").is_none());
    assert!(cx.find("table-asks").is_some());
    press(&mut cx, "table-side-close");
    assert!(cx.find("table-add-filter").is_some());
}
