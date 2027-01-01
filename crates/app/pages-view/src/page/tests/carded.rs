//! A page in a link's card: its words to read and nothing of its screen, on a phone and in a window, with
//! none of Pages' own first screen on the way there, and what is pressed in it opened in the app.
use conversation::frame::{Given, decode};
use view::ListOffset;
use view::methods::{Framing, FramingGiven, LinkPlace};
use view::testing::drawn_px;
use view::wire::{ListSizingBehavior, Node};

use super::history::keeps_a_history;
use super::left::{Chain, NOTES, PLANS, Send, comes_back, line_id, quiet, seated};
use super::*;

type Asked = view::methods::Query<pages::Pages>;
type Routes = view::testing::StreamSender<HostRoute>;

const PHONE: (f32, f32) = (342., 281.);
const WINDOW: (f32, f32) = (760., 300.);
const FADE: &str = "pages-card-fade";

/// What stands around a page on its own screen, and what is drawn before one is opened.
const THE_SCREENS_OWN: [&str; 20] = [
    "pages-paper",
    "pages-rows",
    "pages-head",
    "pages-page",
    "pages-page-title",
    "pages-discussion",
    "pages-history",
    "pages-wide",
    "pages-remove",
    "pages-more",
    "pages-contents-rail-at",
    "pages-contents-docked-at",
    "pages-keyboard-bar",
    "pages-read",
    "pages-end",
    "pages-offer",
    "pages-places",
    "pages-places-list",
    "pages-nav",
    "pages-search",
];

fn nothing_beside_the_page_is_read(host: &view::testing::FakeHost) {
    use view::methods::Query;
    const WHY: (&str, &str) = ("unavailable", "The node is gone");
    host.refuse::<Query<identity_role::Contract>>(WHY.0, WHY.1);
    host.refuse::<Query<chat::Chat>>(WHY.0, WHY.1);
    host.refuse::<Query<messaging_trait::Asked>>(WHY.0, WHY.1);
    host.refuse::<Query<agents_trait::Asked>>(WHY.0, WHY.1);
    host.refuse::<Query<hierarchy_trait::Asked>>(WHY.0, WHY.1);
}

fn unframed(size: (f32, f32), lines: u64) -> (TestAppContext, Entity<Pages>, Chain, Routes) {
    let mut cx = TestAppContext::new();
    let host = cx.host();
    quiet(&host);
    nothing_beside_the_page_is_read(&host);
    let chain = Chain::new(&host);
    chain.writes_out(PLANS, lines);
    let sessions = host.stream::<HostSession>();
    let routes = host.stream::<HostRoute>();
    let _ = host.stream::<FramingGiven>();
    host.never::<Send>();
    cx.simulate_resize(size.0, size.1);
    let pages = cx.open::<Pages>();
    cx.simulate_touch(size == PHONE);
    sessions.send(seated(15));
    cx.run_until_parked();
    (cx, pages, chain, routes)
}

fn in_the_card(cx: &mut TestAppContext) {
    is_told_of_the_card(cx);
    cx.run_until_parked();
}

fn is_told_of_the_card(cx: &TestAppContext) {
    let given = view::Given {
        inline: true,
        titled: true,
        ..view::Given::default()
    };
    cx.host().stream::<FramingGiven>().send(Framing {
        given: given.to_bytes(),
        ..Framing::default()
    });
}

fn carded(size: (f32, f32), lines: u64) -> (TestAppContext, Entity<Pages>, Chain, Routes) {
    let (mut cx, pages, chain, routes) = unframed(size, lines);
    routes.send(PLANS.to_string());
    in_the_card(&mut cx);
    assert_eq!(shown(&mut cx, &pages).1, Some(PLANS));
    (cx, pages, chain, routes)
}

fn link(tail: &[&str]) -> String {
    ducklink::mint(super::left::CHAIN, pages::PROGRAM, tail).expect("a link")
}

fn shows_nothing_of_the_screen(cx: &TestAppContext, size: (f32, f32)) {
    for part in THE_SCREENS_OWN {
        assert!(cx.find(part).is_none(), "{part} at {size:?}");
    }
}

#[test]
fn a_page_shows_what_is_written_on_it_and_nothing_of_its_screen() {
    for size in [PHONE, WINDOW] {
        let (cx, ..) = carded(size, 3);
        let texts = cx.texts();
        assert_eq!(texts[..3], ["line 0", "line 1", "line 2"], "{texts:?}");
        shows_nothing_of_the_screen(&cx, size);
        assert!(cx.back_handler().is_none(), "nothing leads back out of it");
        let card = cx.style("pages-card");
        assert!(card.size.height.is_none(), "it is as tall as its words");
        let Node::List { sizing, .. } = cx.node("pages-card-lines") else {
            panic!("the page's lines are a list");
        };
        assert_eq!(*sizing, ListSizingBehavior::Infer);
    }
}

#[test]
fn what_shows_last_fades_out_and_the_last_line_ends_over_the_fade() {
    for size in [PHONE, WINDOW] {
        let (cx, ..) = carded(size, 3);
        let room_under = |line: u64| {
            let line = cx.style(&format!("pages-card-line-{line}"));
            drawn_px(line.padding.bottom.map(Into::into))
        };
        let fade = drawn_px(cx.style(FADE).size.height);
        assert!(fade.is_some_and(|tall| tall > 0.), "{fade:?}");
        assert_eq!([0, 1, 2].map(room_under), [None, None, fade]);
        assert!(cx.interactivity(FADE).on_click.is_none());
    }
}

#[test]
fn nothing_is_drawn_until_the_host_says_what_frames_it_and_no_first_screen_on_the_way() {
    for size in [PHONE, WINDOW] {
        let (mut cx, _pages, chain, routes) = unframed(size, 1);
        let root = &cx.styles()[cx.root().style().expect("the root is styled")];
        assert!(root.size.height.is_none(), "it would take the whole card");
        assert!(cx.root().children().is_empty(), "{:?}", cx.texts());
        cx.host().never::<Asked>();
        routes.send(PLANS.to_string());
        in_the_card(&mut cx);
        assert!(cx.texts().is_empty(), "{:?}", cx.texts());
        shows_nothing_of_the_screen(&cx, size);
        chain.answers(&cx.host());
        cx.host().answer_held::<Asked>();
        cx.run_until_parked();
        assert_eq!(cx.texts()[0], "line 0");
    }
}

#[test]
fn a_page_opens_its_card_once_in_whatever_order_its_answers_land() {
    for size in [PHONE, WINDOW] {
        for is_last_first in [false, true] {
            let (mut cx, _pages, _chain, routes) = unframed(size, 3);
            routes.send(PLANS.to_string());
            is_told_of_the_card(&cx);
            cx.opens_in_one_move(is_last_first);
            assert!(cx.has_text("line 2"), "{:?}", cx.texts());
        }
    }
}

#[test]
fn a_page_with_nothing_written_and_one_that_is_gone_say_so() {
    for size in [PHONE, WINDOW] {
        for empty_lines in [0, 1] {
            let (mut cx, _pages, chain, routes) = unframed(size, empty_lines);
            (0..empty_lines).for_each(|at| {
                writes(&chain, at, pages::Kind::Paragraph, "", Vec::new());
            });
            routes.send(PLANS.to_string());
            in_the_card(&mut cx);
            assert_eq!(cx.texts(), [words::NOTHING_WRITTEN.said()]);
            assert!(cx.find(FADE).is_none(), "nothing more comes");
            shows_nothing_of_the_screen(&cx, size);
        }
        let (mut cx, _pages, _chain, routes) = unframed(size, 0);
        routes.send("77".to_owned());
        in_the_card(&mut cx);
        assert_eq!(cx.texts(), [words::GONE.said()]);
        assert!(cx.find(FADE).is_none());
        shows_nothing_of_the_screen(&cx, size);
    }
}

#[test]
fn a_page_that_could_not_be_read_says_why_and_is_read_again_in_the_card() {
    const WHY: &str = "The node is gone";
    for size in [PHONE, WINDOW] {
        let (mut cx, _pages, chain, routes) = unframed(size, 1);
        cx.host().refuse::<Asked>("unavailable", WHY);
        routes.send(PLANS.to_string());
        in_the_card(&mut cx);
        assert!(cx.texts()[0].contains(WHY), "{:?}", cx.texts());
        shows_nothing_of_the_screen(&cx, size);
        chain.answers(&cx.host());
        cx.simulate_click("pages-page-retry");
        cx.run_until_parked();
        assert_eq!(cx.texts()[0], "line 0");
    }
}

#[test]
fn the_link_of_a_comment_shows_that_comment_alone() {
    for size in [PHONE, WINDOW] {
        let (mut cx, _pages, _chain, routes) = unframed(size, 1);
        routes.send(format!("page:{PLANS}/block:{}/3", line_id(0)));
        in_the_card(&mut cx);
        assert_eq!(cx.texts(), Vec::<String>::new());
        let Node::Embed {
            link, given, flows, ..
        } = cx.node("pages-card-message")
        else {
            panic!("the comment is conversations' to draw");
        };
        let link = ducklink::Link::parse(link).expect("a link");
        let at = pages::discussed::block_address(PLANS, line_id(0));
        assert_eq!(link.tail, messaging_trait::link::path(&at, Some(3)));
        assert!(*flows, "as tall as it is");
        assert_eq!(decode::<Given>(given), Some(Given::a_cards_message()));
    }
}

#[test]
fn the_link_of_a_version_shows_the_history_that_holds_it() {
    for size in [PHONE, WINDOW] {
        let (mut cx, _pages, _chain, routes) = unframed(size, 1);
        routes.send(format!("{PLANS}/v/1"));
        in_the_card(&mut cx);
        assert!(cx.find("pages-history-panel").is_some(), "{:?}", cx.texts());
        shows_nothing_of_the_screen(&cx, size);
        let card = cx.style("pages-card");
        assert!(card.size.height.is_some(), "its list scrolls in the card");
        assert!(cx.find(FADE).is_none());
    }
}

#[test]
fn the_link_of_an_edit_shows_what_it_changed_and_a_line_of_it_opens_the_page_at_its_words() {
    for size in [PHONE, WINDOW] {
        let (mut cx, _pages, chain, routes) = unframed(size, 3);
        keeps_a_history(&cx.host(), &chain, 5, 3);
        routes.send(format!("{PLANS}/run/9"));
        in_the_card(&mut cx);
        for part in ["pages-freeze-note", "pages-freeze"] {
            assert!(cx.find(part).is_none(), "{part} at {size:?}");
        }
        assert!(!cx.has_text(&words::HISTORY), "{:?}", cx.texts());
        cx.simulate_click("pages-run-line-1002");
        cx.run_until_parked();
        let words = link(&[&PLANS.to_string(), &line_id(2).to_string()]);
        assert_eq!(cx.host().visited(LinkPlace::Here), [words]);
        assert!(cx.find("pages-history-panel").is_some());
    }
}

#[test]
fn a_card_still_shows_what_its_link_names_once_new_code_takes_it_over() {
    let message = format!("page:{PLANS}/block:{}/3", line_id(0));
    let version = format!("{PLANS}/v/1");
    for (route, part) in [
        (&message, "pages-card-message"),
        (&version, "pages-history-panel"),
    ] {
        for framed_first in [false, true] {
            let (mut cx, _pages, chain, routes) = unframed(PHONE, 1);
            routes.send(route.clone());
            in_the_card(&mut cx);
            assert!(cx.find(part).is_some(), "{route}: {:?}", cx.texts());
            let saved = cx.snapshot().expect("the view is saved");
            if framed_first {
                cx.host().never::<Asked>();
            }
            comes_back(&mut cx, &saved);
            in_the_card(&mut cx);
            chain.answers(&cx.host());
            cx.host().answer_held::<Asked>();
            cx.run_until_parked();
            let said = format!("{route}, framed before it is read: {framed_first}");
            assert!(cx.find(part).is_some(), "{said}: {:?}", cx.texts());
        }
    }
}

pub(super) fn writes(
    chain: &Chain,
    at: u64,
    kind: pages::Kind,
    text: &str,
    marks: Vec<pages::Marked>,
) {
    let mut pages = chain.0.borrow_mut();
    let written = pages.get_mut(&PLANS).expect("the page read");
    let block = (written.blocks.iter_mut()).find(|held| held.id == line_id(at));
    let block = block.expect("a line of it");
    (block.kind, block.text, block.marks) = (kind, text.to_owned(), marks);
}

fn stands_under(chain: &Chain, at: u64, above: u64) {
    let mut pages = chain.0.borrow_mut();
    let written = pages.get_mut(&PLANS).expect("the page read");
    let block = (written.blocks.iter_mut()).find(|held| held.id == line_id(at));
    block.expect("a line of it").parent = Some(line_id(above));
}

fn takes_words(node: &Node) -> bool {
    matches!(node, Node::Field { .. }) || node.children().iter().any(takes_words)
}

#[test]
fn a_page_is_read_there_and_not_written_in() {
    for size in [PHONE, WINDOW] {
        let (mut cx, _pages, chain, routes) = unframed(size, 5);
        let todo = pages::Kind::Todo { indent: 0 };
        writes(&chain, 1, todo, "a thing to do", Vec::new());
        let picture = pages::Kind::Image {
            url: "https://example.org/plan.png".to_owned(),
        };
        writes(&chain, 2, picture, "the plan", Vec::new());
        stands_under(&chain, 3, 2);
        let place = pages::Kind::Image { url: String::new() };
        writes(&chain, 4, place, "the next plan", Vec::new());
        routes.send(PLANS.to_string());
        in_the_card(&mut cx);
        assert!(cx.has_text("a thing to do"), "{:?}", cx.texts());
        let picture = format!("pages-image-{}-words", line_id(2));
        assert!(cx.find(&picture).is_some(), "a picture is drawn as one");
        assert!(cx.has_text("line 3"), "and what stands under it as words");
        assert!(cx.has_text("the next plan"), "{:?}", cx.texts());
        assert!(!cx.has_text(&words::CHOOSE_PICTURE), "none is chosen there");
        assert!(!takes_words(cx.root()), "{:?}", cx.texts());
    }
}

#[test]
fn whatever_is_pressed_in_it_opens_in_the_app() {
    for size in [PHONE, WINDOW] {
        let (mut cx, pages, chain, routes) = unframed(size, 3);
        let another = link(&[&NOTES.to_string()]);
        let further_down = link(&[&PLANS.to_string(), &line_id(2).to_string()]);
        for (at, leads) in [(0, &another), (1, &further_down)] {
            let marked = pages::Marked {
                start: 0,
                end: 4,
                style: pages::Style::Link(leads.clone()),
            };
            writes(&chain, at, pages::Kind::Paragraph, "read", vec![marked]);
        }
        routes.send(PLANS.to_string());
        in_the_card(&mut cx);
        for at in 0..2 {
            cx.simulate_rich_click(&format!("pages-read-block-{at}"), 0);
            cx.run_until_parked();
        }
        assert_eq!(cx.host().visited(LinkPlace::Here), [another, further_down]);
        assert_eq!(shown(&mut cx, &pages).1, Some(PLANS));
    }
}

#[test]
fn the_link_of_a_block_opens_at_it_and_an_edit_elsewhere_leaves_the_reader_there() {
    for size in [PHONE, WINDOW] {
        let (mut cx, pages, chain, routes) = unframed(size, 40);
        for (at, indent) in [(20, 0), (21, 1)] {
            let item = pages::Kind::Bullet { indent };
            writes(&chain, at, item, "a point", Vec::new());
        }
        let within_the_item_before_it = line_id(21);
        routes.send(format!("{PLANS}/{within_the_item_before_it}"));
        in_the_card(&mut cx);
        let top = |cx: &mut TestAppContext| {
            cx.update(&pages, |view, _, _| {
                view.card.lines.list.logical_scroll_top()
            })
        };
        let there = ListOffset {
            item_ix: 20,
            offset_in_item: px(0.),
        };
        assert_eq!(top(&mut cx), there);
        assert!(cx.focused().is_none(), "the keyboard stays where it was");
        let block = line_id(3);
        chain.edits(16, vec![pages::BlockEdit::Remove { block }]);
        cx.host().landed();
        cx.run_until_parked();
        let there = ListOffset {
            item_ix: 19,
            ..there
        };
        assert_eq!(top(&mut cx), there);
    }
}

#[test]
fn in_a_pane_the_keyboard_goes_to_the_block_a_link_names_once_the_page_is_drawn() {
    let (mut cx, _pages, _chain, routes) = unframed(WINDOW, 3);
    routes.send(format!("{PLANS}/{}", line_id(1)));
    cx.run_until_parked();
    assert!(cx.focused().is_none(), "nothing is drawn: {:?}", cx.texts());
    let pane = Framing::default();
    cx.host().stream::<FramingGiven>().send(pane);
    cx.run_until_parked();
    let field = crate::hand::field_id(line_id(1));
    assert_eq!(cx.focused().and_then(Node::key), Some(field.as_str()));
}
