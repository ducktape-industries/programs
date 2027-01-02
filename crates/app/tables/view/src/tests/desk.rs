//! What the window and Desk hear when a person opens a table or follows a link into one.
use view::methods::{HostShowing, HostTitle, ItemAsk};

use super::*;

fn names_the_pane(cx: &TestAppContext, route: &str, title: &str) {
    let places = cx.host().requests::<HostShowing>();
    let titles = cx.host().requests::<HostTitle>();
    assert_eq!(places.last().map(String::as_str), Some(route));
    assert_eq!(titles.last().map(String::as_str), Some(title));
}

#[test]
fn opening_a_table_names_it_to_the_window_and_a_rename_follows_it_into_a_row() {
    let net = Net::started();
    let mut cx = opened(&net, "");
    press(&mut cx, "table-1");
    names_the_pane(&cx, "1", "Customers");
    press(&mut cx, "table-talk");
    names_the_pane(&cx, "1", "Customers");
    press(&mut cx, "table-side-close");
    press(&mut cx, "table-open-4");
    names_the_pane(&cx, "1/row/4", "Customers");
    for (name, title) in [
        ("Home visits tomorrow", "Home visits tomorrow"),
        ("", "Table 1"),
    ] {
        net.does(
            BO,
            Op::Rename {
                table: 1,
                name: name.into(),
                from: None,
            },
        );
        settled(&mut cx);
        names_the_pane(&cx, "1/row/4", title);
    }
    cx.host().stream::<HostRoute>().send(String::new());
    cx.run_until_parked();
    names_the_pane(&cx, "", "");
}

#[test]
fn the_window_keeps_the_saved_view_but_its_links_and_rows_name_one_table_on_desk() {
    let net = Net::started();
    net.does(BO, ways::save("Visits", None, tables_contract::Drawn::Rows));
    for touch in [false, true] {
        let mut cx = handled(&net);
        let asks = cx.host().stream::<WatchItemAsks>();
        cx.open::<Tables>();
        cx.simulate_touch(touch);
        seat(&mut cx, Some(ADA), "1/view/1");
        names_the_pane(&cx, "1/view/1", "Customers");
        let links = [
            (1, "1", "1"),
            (2, "1/view/1", "1"),
            (3, "1/row/4", "1"),
            (4, "1/row/4/5", "1"),
            (5, "7/dates/5", "7"),
            (6, "", ""),
            (7, "1/other", ""),
        ];
        for (ask, route, _) in links {
            asks.send(ItemAsk {
                ask,
                route: route.into(),
            });
        }
        cx.run_until_parked();
        let expected = links.map(|(ask, _, item)| ItemIs {
            ask,
            item: item.into(),
        });
        let answers = cx.host().requests::<AnswerItem>();
        assert_eq!(answers, expected);
        drop(cx);

        let reopened = opened(&net, &answers[2].item);
        names_the_pane(&reopened, "1", "Customers");
        says(&reopened, "Northside Dental");
    }
}

#[test]
fn a_link_preview_is_not_an_open_table() {
    let cx = beside::in_a_card(&Net::started(), "1/row/1");
    assert!(cx.host().requests::<HostShowing>().is_empty());
    assert!(cx.host().requests::<HostTitle>().is_empty());
}
