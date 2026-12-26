//! Where a request came from: its card on the request, in a chat's card and in the lists, what a
//! press on it opens, and the lines of a why under its headline.
use approvals::Approval;
use view::methods::{BlobSection, HostRoute, LinkPlace, LinkVisit, Sectioned};
use view::prelude::Role;
use view::testing::TestAppContext;

use super::titled::titled;
use super::{Book, ORTHORY, archive, asked, hosting, one, opened, press, shows, sign_in};
use crate::{Requests, words};

const LAUNCH: &str = "duck://example-0a1b2c3d/@ducktape-industries/chat/launch/42";
const TIDY: &str = "duck://example-0a1b2c3d/@ducktape-industries/chat/tidy/7";
const ELSEWHERE: &str = "duck://other-99aabbcc/@ducktape-industries/pages/12";
const OF_ANOTHER_OWNER: &str = "duck://example-0a1b2c3d/@mallory/task/5";
const WHY: &str = "Archive the old build room\nNobody has written there since the launch.\nYou can open it again at any time.";

fn archiving(n: u64, room: &str, why: &str) -> Approval {
    asked(n, why, one(archive(room, true)))
}

fn from_the_launch() -> Book {
    Book::of(vec![archiving(3, "builds", WHY)]).came_from(3, LAUNCH)
}

fn listed(book: &Book) -> TestAppContext {
    let mut cx = hosting(book);
    cx.host().handle::<LinkVisit>(|_| Ok(()));
    cx.open::<Requests>();
    cx.simulate_resize(1000., 700.);
    sign_in(&cx, ORTHORY);
    cx.run_until_parked();
    cx
}

fn tells_its_lines(cx: &TestAppContext) {
    let texts = cx.texts();
    for said in [
        "Nobody has written there since the launch.",
        "You can open it again at any time.",
        "#launch 42",
        words::CAME_FROM,
    ] {
        assert!(cx.has_text(said), "{said}: {texts:?}");
    }
}

#[test]
fn a_request_says_where_it_came_from_and_one_press_opens_it() {
    let mut cx = opened(&from_the_launch(), 3);
    cx.host().handle::<LinkVisit>(|_| Ok(()));
    assert!(
        cx.has_text("Archive the old build room"),
        "{:?}",
        cx.texts()
    );
    tells_its_lines(&cx);
    press(&mut cx, "approval-origin-open");
    assert_eq!(cx.host().visited(LinkPlace::Beside), [LAUNCH]);
}

#[test]
fn an_origin_no_program_here_can_name_is_said_by_its_whole_link() {
    let book = Book::of(vec![archiving(3, "builds", WHY)]).came_from(3, ELSEWHERE);
    let cx = opened(&book, 3);
    assert!(cx.has_text(ELSEWHERE), "on the request: {:?}", cx.texts());
    book.ask(archiving(4, "releases", "Archive the release room"));
    let mut cx = listed(&book);
    let texts = cx.texts();
    let named = texts.iter().any(|said| said.starts_with("Asked by tech ·"));
    assert!(!named, "its row leaves it out: {texts:?}");
    press(&mut cx, "approval-tick-3");
    assert!(cx.has_text(ELSEWHERE), "gathered: {:?}", cx.texts());
    press(&mut cx, "approval-from-3");
    assert_eq!(cx.host().visited(LinkPlace::Beside), [ELSEWHERE]);
}

/// A program that runs here and names none of its links.
struct NamesNothing;

impl ::program::Program for NamesNothing {
    const NAME: &'static str = "names-nothing";
    type Op = u8;
    type Query = u8;
    type Reply = u8;
    const TABLES: &'static [::program::schema::Table] = &[];

    fn query(_: &::program::QueryCtx, asked: u8) -> Result<u8, ::program::Error> {
        Ok(asked)
    }
}

#[test]
fn an_origin_its_own_program_names_nothing_of_keeps_its_owner_before_a_signer() {
    let book = Book::of(vec![archiving(3, "builds", WHY)]).came_from(3, OF_ANOTHER_OWNER);
    let mut cx = hosting(&book);
    cx.host().handle::<BlobSection>(|_| {
        let schema = ::program::schema::interface::<NamesNothing>();
        Ok(Some(Sectioned {
            section: Some(abi::encode(&schema)),
        }))
    });
    cx.open::<Requests>();
    sign_in(&cx, ORTHORY);
    cx.host().stream::<HostRoute>().send("3".into());
    cx.run_until_parked();
    assert!(cx.has_text(OF_ANOTHER_OWNER), "{:?}", cx.texts());
}

#[test]
fn its_origin_unfolds_in_place_and_folds_again() {
    let mut cx = opened(&from_the_launch(), 3);
    assert!(!shows(&cx, "approval-origin"), "it starts folded");
    press(&mut cx, "approval-origin-unfold");
    let view::wire::Node::Embed { link, .. } = cx.node("approval-origin") else {
        panic!("the unfolded card holds what the request came from");
    };
    assert_eq!(link, LAUNCH);
    press(&mut cx, "approval-origin-unfold");
    assert!(!shows(&cx, "approval-origin"));
}

#[test]
fn under_a_card_that_wrote_its_title_it_tells_the_rest_and_its_origin() {
    let mut cx = titled(&from_the_launch(), 3);
    cx.host().handle::<LinkVisit>(|_| Ok(()));
    assert!(!cx.has_text("Archive the old build room"));
    tells_its_lines(&cx);
    assert!(shows(&cx, "approval-verb-0"));
    press(&mut cx, "approval-origin-open");
    assert_eq!(cx.host().visited(LinkPlace::Beside), [LAUNCH]);
}

#[test]
fn a_row_says_its_headline_and_its_origin_and_one_asked_with_none_says_who_alone() {
    let book = from_the_launch();
    book.ask(archiving(4, "releases", "Archive the release room"));
    let cx = listed(&book);
    let texts = cx.texts();
    assert!(cx.has_text("Archive the old build room"), "{texts:?}");
    assert!(cx.has_text("Asked by tech · #launch 42"), "{texts:?}");
    assert!(cx.has_text("Asked by tech"), "{texts:?}");
    let without = opened(&book, 4);
    assert!(!shows(&without, "approval-origin-link"));
}

fn named(cx: &TestAppContext, key: &str) -> String {
    let label = cx.interactivity(key).aria.label.as_deref();
    label.expect("a name").to_owned()
}

#[test]
fn a_row_and_a_card_are_heard_by_the_headline_and_the_row_by_its_origin_too() {
    let book = from_the_launch();
    book.ask(archiving(4, "releases", "Archive the release room"));
    let mut cx = listed(&book);
    let row = named(&cx, "approval-waiting-3");
    assert!(row.starts_with("Archive the old build room. "), "{row}");
    assert!(row.contains("Asked by tech. #launch 42"), "{row}");
    assert!(!row.contains("Nobody has written there"), "{row}");
    let tick = named(&cx, "approval-tick-3");
    assert!(tick.ends_with("Archive the old build room"), "{tick}");
    press(&mut cx, "approval-tick-3");
    let single = named(&cx, "approval-single-3");
    assert_eq!(single, "Archive the old build room");
    let from = cx.interactivity("approval-from-3");
    assert_eq!(from.role, Some(Role::Link));
    let said = named(&cx, "approval-from-3");
    assert_eq!(said, "Open #launch 42, where this came from");
    let card = opened(&book, 3);
    assert_eq!(named(&card, "approval"), "Archive the old build room");
}

#[test]
fn where_a_request_came_from_opens_by_the_keys() {
    let mut cx = opened(&from_the_launch(), 3);
    cx.host().handle::<LinkVisit>(|_| Ok(()));
    let link = "approval-origin-open";
    let stops = 0..12;
    let met = stops.into_iter().any(|_| {
        cx.simulate_tab(true);
        cx.focused().and_then(|held| held.key()) == Some(link)
    });
    assert!(met, "Tab comes to it");
    cx.simulate_enter(link);
    cx.run_until_parked();
    assert_eq!(cx.host().visited(LinkPlace::Beside), [LAUNCH]);
}

#[test]
fn alike_requests_of_two_origins_stand_apart_and_each_opens_its_own_before_approve() {
    let why = |room: &str| format!("Archive {room}\nYou can open {room} again at any time.");
    let rooms = [(3, "alpha"), (4, "beta"), (5, "gamma")];
    let requests = rooms.map(|(n, room)| archiving(n, room, &why(room)));
    let book = Book::of(requests.into())
        .came_from(3, LAUNCH)
        .came_from(4, LAUNCH)
        .came_from(5, TIDY);
    let mut cx = listed(&book);
    assert!(shows(&cx, "approval-alike-3"), "{:?}", cx.texts());
    assert!(cx.has_text("2 alike"), "{:?}", cx.texts());
    press(&mut cx, "approval-tick-3");
    press(&mut cx, "approval-tick-5");
    let texts = cx.texts();
    assert!(
        cx.has_text("You can open … again at any time."),
        "{texts:?}"
    );
    press(&mut cx, "approval-from-3");
    press(&mut cx, "approval-from-5");
    assert_eq!(cx.host().visited(LinkPlace::Beside), [LAUNCH, TIDY]);
}
