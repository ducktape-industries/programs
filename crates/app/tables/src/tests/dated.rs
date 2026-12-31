//! What a calendar is told of the dates in a table, and how a row goes to another day.
use abi::open::Open;
use dated_trait::{Dated, Days, HasDates};

use super::*;

fn there(host: &MockHost, from: &str, to: &str) -> Vec<Dated> {
    let days = Days {
        from: from.into(),
        to: to.into(),
    };
    let ctx = host.query(env());
    let lists = Tables::lists(&ctx, None, PageRequest::first(10)).unwrap();
    let list = lists.items[0].read().unwrap();
    assert_eq!(list.name, "Last order · Customers");
    let first = PageRequest::first(10);
    let page = Tables::between(&ctx, list.path, days, Vec::new(), None, first).unwrap();
    page.items.iter().filter_map(Open::read).collect()
}

#[test]
fn a_row_stands_on_the_day_in_its_column_and_moves_by_a_write_of_that_cell() {
    let host = started();
    let titles = |host: &MockHost, from: &str, to: &str| -> Vec<(String, String)> {
        let there = there(host, from, to).into_iter();
        there.map(|one| (one.title, one.starts)).collect()
    };
    let september = [("Harbour Gym".to_owned(), "2026-09-30".to_owned())];
    assert_eq!(titles(&host, "2026-09-01", "2026-09-30"), september);
    assert_eq!(there(&host, "2026-08-01", "2026-12-31").len(), 3);

    let gym = there(&host, "2026-09-30", "2026-09-30").remove(0);
    let ctx = host.query(env());
    let op = Tables::moves(&ctx, gym.path, "2026-10-02".into(), None, ADA).unwrap();
    let op: Op = abi::decode(&op.unwrap()).unwrap();
    send(&host, ADA, op);
    let october = [("Harbour Gym".to_owned(), "2026-10-02".to_owned())];
    assert_eq!(titles(&host, "2026-10-01", "2026-10-31"), october);
}

#[test]
fn a_clock_in_a_cell_is_told_with_the_name_and_stays_as_the_row_moves() {
    let host = started();
    send(
        &host,
        ADA,
        write(vec![cell(4, "Last order", "2026-09-30 14:30")]),
    );
    let gym = there(&host, "2026-09-30", "2026-09-30").remove(0);
    assert_eq!(
        (gym.title.as_str(), gym.starts.as_str(), gym.zone),
        ("Harbour Gym, 14:30", "2026-09-30", None),
        "the clock is nobody's in particular, so the row stands on its date for everybody"
    );
    let ctx = host.query(env());
    let op = Tables::moves(&ctx, gym.path, "2026-10-02".into(), None, ADA).unwrap();
    send(&host, ADA, abi::decode(&op.unwrap()).unwrap());
    let gym = there(&host, "2026-10-02", "2026-10-02").remove(0);
    assert_eq!(gym.title, "Harbour Gym, 14:30");
}
