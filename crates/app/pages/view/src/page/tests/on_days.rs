//! On which days an open page stands in the network's calendar: said under its title and opened from
//! there, with the line of its menu that puts it on one.
use abi::open::Open;
use calendar_trait::{Asked, Day, Days, Query as Ask, Reply as Told};
use resource_trait::Readers;
use resource_trait::before::Access;
use view::methods::{ChainHeads, Head, HostSession, LinkPlace};

use super::left::{CHAIN, Chain, PLANS, goes_to, quiet, seated};
use super::*;
use crate::more;

const CALENDAR: &str = "ducktape-industries/calendar";
const ME: u64 = 15;

/// Plans, which these read, open on a network whose calendar has it on a day.
fn plans_on_a_day(readers: Readers, touch: bool) -> TestAppContext {
    let mut cx = TestAppContext::new();
    let host = cx.host();
    quiet(&host);
    let chain = Chain::new(&host);
    host.handle::<view::methods::Query<pages::Pages>>(move |query| match query {
        Query::Discussable { .. } => Ok(Reply::Discussable(Some(Access {
            readers: readers.clone(),
            ..Access::OPEN
        }))),
        query => chain.answer(query),
    });
    host.fills(calendar_trait::NAME, Some(CALENDAR));
    host.handle::<view::methods::Query<Asked>>(|query| {
        let Ask::On { things, reader } = query;
        assert!(things[0].ends_with(&format!("/pages/{PLANS}")));
        assert_eq!(reader, Some(ME));
        let review = Day {
            address: format!("@{CALENDAR}/7"),
            title: "Budget review".into(),
            starts: "2027-02-05 10:00".into(),
            zone: None,
            from: 1_801_821_600_000,
            to: 1_801_825_200_000,
            due: None,
            comes_after: false,
        };
        Ok(Told::On(vec![Open::from(Days {
            days: vec![Open::from(review)],
            more: false,
            begin: format!("@{CALENDAR}/new/a-page"),
        })]))
    });
    let heads = host.stream::<ChainHeads>();
    let session = host.stream::<HostSession>();
    let pages = cx.open::<Pages>();
    session.send(seated(ME));
    cx.simulate_touch(touch);
    cx.run_until_parked();
    goes_to(&mut cx, &pages, PLANS);
    assert_eq!(heads.subscribed(), cx.find("on-days").is_some());
    cx
}

fn link(tail: &str) -> String {
    ducklink::on_chain(CHAIN, &format!("@{CALENDAR}/{tail}")).expect("a link")
}

#[test]
fn a_page_says_when_it_is_talked_about_and_opens_that() {
    for touch in [false, true] {
        let mut cx = plans_on_a_day(Readers::Anyone, touch);
        assert!(cx.has_text("Budget review"), "{:?}", cx.texts());
        let heads = cx.host().stream::<ChainHeads>();
        let title_ink = |cx: &TestAppContext| {
            let words = &cx.node("on-day-0").children()[1];
            let title = &words.children()[1];
            title.style().and_then(|at| cx.styles()[at].text.color)
        };
        let before = title_ink(&cx);
        heads.send(Head {
            height: 1,
            time: 1_801_825_200_000,
            ..Head::default()
        });
        cx.run_until_parked();
        assert_ne!(title_ink(&cx), before, "a meeting goes quiet when it ends");
        cx.simulate_click("on-day-0");
        cx.run_until_parked();
        assert_eq!(cx.host().visited(LinkPlace::Here), [link("7")]);
    }
}

#[test]
fn a_page_is_put_on_a_day_from_its_menu() {
    let mut cx = plans_on_a_day(Readers::Anyone, false);
    cx.simulate_click(more::BUTTON);
    cx.run_until_parked();
    cx.simulate_bounds(more::ANCHOR, (900., 10.), (32., 32.));
    cx.run_until_parked();
    cx.simulate_click(more::DAY_ITEM);
    cx.run_until_parked();
    assert_eq!(cx.host().visited(LinkPlace::Here), [link("new/a-page")]);
}

#[test]
fn the_calendar_isnt_told_of_a_page_kept_from_others() {
    let cx = plans_on_a_day(Readers::Peers(vec![ME]), false);
    let asked = cx.host().requests::<view::methods::Query<Asked>>();
    assert!(asked.is_empty(), "{asked:?}");
    assert!(cx.find("on-days").is_none());
}
