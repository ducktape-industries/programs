//! An address typed in a view, against a fake host: the app reads the page of one that nobody has shown, and of
//! no other, and what it says goes to the thing there, with its picture or without.
use abi::open::Open;
use outside_trait::{Op, Page, Picture, Thing, mock};
use serde::{Deserialize, Serialize};
use store::standings::{Stage, Standing};
use view::methods::{self, Capability, LinkPage, OpPut, Putting, Query, Submit};
use view::prelude::*;
use view::testing::{TestAppContext, applied};

use super::{is_of_a_thing, is_typed, show, under};

const BOARD: &str = "https://boards.example.com/b/9";
const NOTES: &str = "https://notes.example.com/2026/plan";

#[derive(Default, Serialize, Deserialize)]
struct Typed {}

impl View for Typed {
    const NAME: &'static str = "Typed";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Host,
        Capability::Link,
        Capability::Blob,
        Capability::Op,
    ];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let typed = ["a plan", BOARD, NOTES, BOARD].map(str::to_owned);
        let host = cx.host();
        cx.spawn(async move |_, _| show(host, typed).await).detach();
    }
}

impl Render for Typed {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn typed(shows: impl Fn(&str) -> Option<Thing> + 'static) -> TestAppContext {
    let cx = TestAppContext::new();
    let host = cx.host();
    host.fills(outside_trait::NAME, Some("shelf"));
    host.handle::<Query<outside_trait::Asked>>(move |asked| Ok(mock::answered(&asked, &shows)));
    host.handle::<Submit<outside_trait::Asked>>(|_| Ok(applied(Vec::new())));
    host.handle::<LinkPage>(|_| {
        Ok(Some(methods::LinkedPage {
            title: "Plan".into(),
            description: None,
            picture: Some(methods::PagePicture {
                jpeg: vec![0xff, 0xd8],
                width: 720,
                height: 378,
            }),
        }))
    });
    cx
}

fn waits(address: &str) -> Thing {
    Thing {
        wants_page: true,
        ..mock::thing(address)
    }
}

fn told(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<outside_trait::Asked>>()
}

fn shown(picture: Option<Picture>) -> Op {
    Op::Shows {
        address: BOARD.into(),
        page: Open::from(Page {
            title: "Plan".into(),
            about: None,
            picture,
        }),
        by: None,
    }
}

#[test]
fn the_app_reads_the_page_of_a_thing_that_waits_for_it_and_of_no_other() {
    let mut cx = typed(|address| match address {
        BOARD => Some(waits(address)),
        address => Some(mock::thing(address)),
    });
    let held = cx.host().stream::<OpPut>();
    cx.open::<Typed>();
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<LinkPage>(), [BOARD]);
    assert!(told(&cx).is_empty(), "its picture goes up first");
    held.send(Putting::Held(vec![[7; 32]]));
    cx.run_until_parked();
    let picture = Picture {
        blob: outside_trait::BlobId::Sha256([7; 32]),
        width: 720,
        height: 378,
    };
    assert_eq!(told(&cx), [shown(Some(picture))]);
}

#[test]
fn a_picture_that_does_not_go_up_leaves_the_words() {
    let mut cx = typed(|address| (address == BOARD).then(|| waits(address)));
    cx.host().refuse::<OpPut>("unavailable", "no node answered");
    cx.open::<Typed>();
    cx.run_until_parked();
    assert_eq!(told(&cx), [shown(None)]);
}

/// A network where nothing keeps what stands outside, and an address that is nothing there.
#[test]
fn where_nothing_waits_for_a_page_none_is_read() {
    let mut cx = typed(|_| None);
    cx.open::<Typed>();
    cx.run_until_parked();
    let mut without = typed(|address| Some(waits(address)));
    without.host().fills(outside_trait::NAME, None);
    without.open::<Typed>();
    without.run_until_parked();
    for cx in [cx, without] {
        assert!(cx.host().requests::<LinkPage>().is_empty());
        assert!(told(&cx).is_empty());
    }
}

#[test]
fn an_address_alone_is_typed_as_one() {
    assert!(is_typed(BOARD));
    assert!(is_typed(&format!(" {BOARD}\n")));
    for other in ["", "a plan", "http://notes.example.com/2026"] {
        assert!(!is_typed(other), "{other:?}");
    }
    assert!(!is_typed(&format!("see {BOARD}")));
    assert!(!is_typed(&format!("{BOARD} {NOTES}")));
}

#[test]
fn the_card_of_a_thing_says_where_it_is_and_how_it_stands_there() {
    let issue = "duck://example-0a1b2c3d/shelf/https%3A/github.com/acme/shop/issues/7";
    assert!(is_of_a_thing(issue));
    for other in ["duck://example-0a1b2c3d/shelf/shop/7", BOARD, "a plan"] {
        assert!(!is_of_a_thing(other), "{other}");
    }
    let place = || "github.com/acme/shop/issues/7".to_owned();
    let stands = |stage| Standing { stage, since: 0 };
    let open = stands(Stage::Unstarted {
        word: "open".into(),
    });
    assert_eq!(
        under(place(), Some(&open)),
        "github.com/acme/shop/issues/7, open"
    );
    let unsaid = stands(Stage::UnderWay);
    assert_eq!(under(place(), Some(&unsaid)), place());
    assert_eq!(under(place(), None), place());
}
