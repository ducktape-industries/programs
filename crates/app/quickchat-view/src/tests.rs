//! The quickchat view and its notifier against a fake host: a routed quickchat's header and
//! conversation, renaming it in place, and the reader's list and titles read again on each write.
use std::cell::RefCell;
use std::rc::Rc;

use quickchat::{PageResponse, Query, QuickchatRow, Reply, Stamp, Title, Titler};
use view::methods::{
    AnswerList, AnswerTitles, HostRoute, HostSession, HostTitle, ListAsked, ListRow, Listing,
    Session, TitleAnswer, TitleAsked, WatchListAsks, WatchTitleAsks,
};
use view::prelude::{Changes, Query as Asked, Submit};
use view::testing::{TestAppContext, TestNotifier};

use super::*;

const ORTHORY: u64 = 15;
const TECH: u64 = 21;

fn quickchat(id: u64, title: Option<&str>) -> QuickchatRow {
    QuickchatRow {
        id,
        opener: ORTHORY,
        agent: TECH,
        opened: Stamp {
            height: id,
            time: id,
        },
        title: title.map(|text| Title {
            text: text.into(),
            by: Titler::Agent,
        }),
    }
}

type Held = Rc<RefCell<Vec<QuickchatRow>>>;

fn answer(held: &Held, query: Query) -> Result<Reply, view::prelude::Error> {
    let held = held.borrow();
    Ok(match query {
        Query::Quickchat { quickchat } => {
            Reply::Quickchat(held.iter().find(|row| row.id == quickchat).cloned())
        }
        Query::Mine { account, page } => {
            let mine: Vec<QuickchatRow> = (held.iter().rev())
                .filter(|row| (row.opener == account) | (row.agent == account))
                .cloned()
                .collect();
            let limit = usize::try_from(page.limit.unwrap_or(20)).unwrap();
            Reply::Quickchats(PageResponse {
                height: 1,
                items: mine.iter().take(limit).cloned().collect(),
                next: (mine.len() > limit).then(|| vec![1]),
            })
        }
        Query::Titles { quickchats } => Reply::Titles(
            (quickchats.iter())
                .filter_map(|id| held.iter().find(|row| row.id == *id))
                .map(|row| (row.id, row.title.clone().map(|title| title.text)))
                .collect(),
        ),
        other => panic!("unexpected quickchat query: {other:?}"),
    })
}

fn named(cx: &TestAppContext) {
    cx.host()
        .handle::<Asked<identity::Identity>>(|query| match query {
            identity::Query::Profile { number: TECH } => {
                Ok(identity::Reply::Profile(Some(identity::Profile {
                    number: TECH,
                    name: "tech".into(),
                    kind: identity::Kind::User,
                })))
            }
            _ => Ok(identity::Reply::Profile(None)),
        });
}

fn routed(held: &Held, route: &str) -> TestAppContext {
    let mut cx = TestAppContext::new();
    named(&cx);
    let read = held.clone();
    cx.host()
        .handle::<Asked<quickchat::Quickchat>>(move |query| answer(&read, query));
    cx.open::<Quickchats>();
    cx.host().stream::<HostSession>().send(Session {
        account: Some(ORTHORY),
        chain_id: "duckpond-725bcad1".into(),
        ..Session::default()
    });
    cx.host().stream::<HostRoute>().send(route.into());
    cx.run_until_parked();
    cx
}

#[test]
fn a_routed_quickchat_shows_its_title_and_agent_and_names_the_pane() {
    let held: Held = Rc::new(RefCell::new(vec![quickchat(7, None)]));
    let mut cx = routed(&held, "7");
    assert!(cx.has_text(quickchat::UNTITLED), "{:?}", cx.texts());
    assert!(cx.has_text("with tech"), "{:?}", cx.texts());
    held.borrow_mut()[0] = quickchat(7, Some("Slow release build"));
    cx.host()
        .stream::<Changes<quickchat::Quickchat>>()
        .send(None);
    cx.run_until_parked();
    assert!(cx.has_text("Slow release build"), "{:?}", cx.texts());
    assert_eq!(
        cx.host().requests::<HostTitle>().last().map(String::as_str),
        Some("Slow release build")
    );
}

#[test]
fn the_title_renames_in_place_and_cancel_leaves_it() {
    let held: Held = Rc::new(RefCell::new(vec![quickchat(7, Some("Slow release build"))]));
    let mut cx = routed(&held, "7");
    cx.host()
        .handle::<Submit<quickchat::Quickchat>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.simulate_click("quickchat-title");
    cx.run_until_parked();
    cx.simulate_click("quickchat-rename-cancel");
    cx.run_until_parked();
    assert!(
        cx.host()
            .requests::<Submit<quickchat::Quickchat>>()
            .is_empty()
    );
    cx.simulate_click("quickchat-title");
    cx.run_until_parked();
    cx.simulate_input("quickchat-name", "Build cache");
    cx.simulate_submit("quickchat-name");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<Submit<quickchat::Quickchat>>(),
        [quickchat::Op::Retitle {
            quickchat: 7,
            title: "Build cache".into(),
        }]
    );
}

#[test]
fn enter_on_a_name_left_as_it_was_sends_nothing() {
    let held: Held = Rc::new(RefCell::new(vec![
        quickchat(7, None),
        quickchat(8, Some("Slow release build")),
    ]));
    for route in ["7", "8"] {
        let mut cx = routed(&held, route);
        cx.simulate_click("quickchat-title");
        cx.run_until_parked();
        cx.simulate_submit("quickchat-name");
        cx.run_until_parked();
        let sent = cx.host().requests::<Submit<quickchat::Quickchat>>();
        assert!(sent.is_empty(), "quickchat {route} sent {sent:?}");
    }
}

#[test]
fn a_refused_rename_says_why_where_it_was_typed() {
    let held: Held = Rc::new(RefCell::new(vec![quickchat(7, Some("Slow release build"))]));
    let mut cx = routed(&held, "7");
    cx.host().refuse::<Submit<quickchat::Quickchat>>(
        "wrong_state",
        "the person who opened quickchat 7 named it: only they rename it now",
    );
    cx.simulate_click("quickchat-title");
    cx.run_until_parked();
    cx.simulate_input("quickchat-name", "Something else");
    cx.simulate_submit("quickchat-name");
    cx.run_until_parked();
    let texts = cx.texts();
    let says_why = texts
        .iter()
        .any(|text| text.ends_with("only they rename it now"));
    assert!(says_why, "{texts:?}");
}

#[test]
fn no_route_and_an_unknown_number_each_say_so() {
    let held: Held = Rc::new(RefCell::new(Vec::new()));
    let cx = routed(&held, "");
    assert!(cx.has_text(words::NONE_OPEN), "{:?}", cx.texts());
    let cx = routed(&held, "9");
    assert!(cx.has_text(words::GONE), "{:?}", cx.texts());
}

fn row(item: u64, title: &str) -> ListRow {
    ListRow {
        item: item.to_string(),
        title: title.into(),
    }
}

#[test]
fn the_notifier_lists_one_page_newest_first_and_tells_each_title_that_moves() {
    let held: Held = Rc::new(RefCell::new(vec![
        quickchat(1, Some("First")),
        quickchat(2, None),
        quickchat(3, Some("Third")),
    ]));
    let mut notifier = TestNotifier::<QuickchatLists>::new();
    let host = notifier.host();
    let read = held.clone();
    host.handle::<view::methods::Query<quickchat::Quickchat>>(move |query| answer(&read, query));
    let list_asks = host.stream::<WatchListAsks>();
    let title_asks = host.stream::<WatchTitleAsks>();
    let changes = host.stream::<Changes<quickchat::Quickchat>>();
    notifier.start();
    host.stream::<HostSession>().send(Session {
        account: Some(ORTHORY),
        ..Session::default()
    });
    notifier.run_until_parked();
    list_asks.send(ListAsked::Open { ask: 1, limit: 2 });
    title_asks.send(TitleAsked::Open {
        ask: 2,
        items: vec!["2".into(), "1".into(), "9".into()],
    });
    notifier.run_until_parked();
    let listing = host
        .requests::<AnswerList>()
        .pop()
        .map(|answer| answer.listing);
    let Some(Listing::Page(page)) = listing else {
        panic!("no page listed: {listing:?}");
    };
    assert_eq!(page.rows, [row(3, "Third"), row(2, quickchat::UNTITLED)]);
    assert!(page.more, "one more row than asked says more follow");
    let mine = host.requests::<view::methods::Query<quickchat::Quickchat>>();
    assert!(
        mine.iter().any(|query| matches!(
            query,
            Query::Mine { page, .. } if page.limit == Some(3)
        )),
        "the list reads one page of the widest ask plus one: {mine:?}"
    );
    assert_eq!(
        host.requests::<AnswerTitles>().last(),
        Some(&TitleAnswer {
            ask: 2,
            rows: vec![row(2, quickchat::UNTITLED), row(1, "First")],
        })
    );

    held.borrow_mut()[1] = quickchat(2, Some("Second"));
    changes.send(None);
    notifier.run_until_parked();
    assert_eq!(
        host.requests::<AnswerTitles>().last(),
        Some(&TitleAnswer {
            ask: 2,
            rows: vec![row(2, "Second")],
        }),
        "only the title that moved is told again"
    );
}
