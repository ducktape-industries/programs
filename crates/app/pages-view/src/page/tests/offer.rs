//! What a page nobody has written in offers, from the line pressed to the comment heard on the page,
//! and how a page just made has its title in hand and is anyone's to write in.
use conversation::frame::{self, Given};
use messaging_trait::{Block, Head, Message, Notice, PageRows, Principal, Said, Status};
use resource_trait::before::Access;
use resource_trait::{Posting, Readers};
use view::methods::{CreateAsk, HostTitle, WatchCreateAsks};

use super::left::{CHAIN, paragraph};
use super::*;

type Asked<P> = view::methods::Query<P>;
type Says = Submit<messaging_trait::Asked>;
type Makes = Submit<pages::Pages>;

const ME: u64 = 15;
const ADA: Option<(u64, &str)> = Some((17, "ada"));
const PAGE: PageId = 7;
const OTHER: PageId = 8;
const OFFER: &str = "pages-offer";
const MORNING: &str = "pages-offer-morning";
const RELEASE: &str = "pages-offer-release";
const IN_WORDS: &str = "pages-offer-in-words";
const TITLE_FIELD: &str = "pages-block-0";

fn unasked<T>() -> Result<T, view::host::Error> {
    Err(view::host::malformed("not asked in this test".to_owned()))
}

/// That the page was edited, as its own conversation tells it of everyone who edits.
fn edited(at: messaging_trait::Address) -> Message {
    let notice = Notice {
        kind: "edit".into(),
        group: String::new(),
        subject: String::new(),
        link: None,
        status: Status::Note,
        detail: String::new(),
        concerns: Vec::new(),
    };
    Message {
        at,
        seq: 1,
        blocks: vec![Block::Notice(notice)],
        ..Message::by(Principal::Account(ME))
    }
}

fn conversations_hold(cx: &TestAppContext, comments: &'static [u64]) {
    let host = cx.host();
    host.handle::<Asked<messaging_trait::Asked>>(move |query| match query {
        messaging_trait::Query::Heads { .. } => {
            Ok(messaging_trait::Reply::Heads(answered(Vec::new())))
        }
        messaging_trait::Query::Messages {
            at, around: None, ..
        } if at.anchor.is_empty() => {
            let comment = |seq: &u64| Message {
                at: at.clone(),
                seq: *seq,
                ..Message::by(Principal::Account(ME))
            };
            let said = comments.iter().map(comment).chain([edited(at.clone())]);
            Ok(messaging_trait::Reply::Messages(answered(said.collect())))
        }
        _ => unasked(),
    });
}

fn a_comment_stands_on_the_page(cx: &mut TestAppContext) {
    conversations_hold(cx, &[2]);
    cx.host().stand::<messaging_trait::Asked>().moved();
    cx.run_until_parked();
}

fn opens(cx: &mut TestAppContext, pages: &Entity<Pages>, page: PageId) {
    cx.update(pages, |view, _, cx| view.open(page, cx));
    cx.run_until_parked();
    assert_eq!(shown(cx, pages).1, Some(page));
}

fn new_page(
    access: Access,
    askable: Option<(u64, &'static str)>,
) -> (TestAppContext, Entity<Pages>) {
    new_page_in((1600., 1000.), false, access, askable)
}

fn new_page_in(
    (width, height): (f32, f32),
    touch: bool,
    access: Access,
    askable: Option<(u64, &'static str)>,
) -> (TestAppContext, Entity<Pages>) {
    let mut cx = TestAppContext::new();
    answer(&cx, Rc::new(Cell::new(true)));
    let host = cx.host();
    host.handle::<Asked<pages::Pages>>(move |query| match query {
        Query::Page { page } => Ok(Reply::Page(Some(made_page(page)))),
        Query::Blocks { .. } => {
            let untitled = pages::PageBlock {
                text: String::new(),
                ..title()
            };
            Ok(Reply::Blocks(answered(vec![untitled])))
        }
        Query::Discussable { .. } => Ok(Reply::Discussable(Some(access.clone()))),
        _ => unasked(),
    });
    conversations_hold(&cx, &[]);
    host.handle::<Asked<agents_trait::Asked>>(move |query| match query {
        agents_trait::Query::Askable { account: ME, .. } => {
            let listed = askable.map(|(agent, name)| agents_trait::AskableAgent {
                agent,
                name: name.to_owned(),
            });
            Ok(agents_trait::Reply::Askable(PageRows {
                items: listed.into_iter().collect(),
                next: None,
            }))
        }
        _ => unasked(),
    });
    host.never::<Says>();
    let pages = cx.open::<Pages>();
    cx.simulate_touch(touch);
    cx.simulate_resize(width, height);
    cx.run_until_parked();
    cx.update(&pages, |view, _, cx| {
        view.me = Some(ME);
        view.chain = CHAIN.into();
        view.new_page(Place::Shared, cx);
    });
    cx.run_until_parked();
    assert_eq!(shown(&mut cx, &pages).1, Some(PAGE));
    (cx, pages)
}

fn said(cx: &TestAppContext) -> Vec<(messaging_trait::Address, String)> {
    let sent = cx.host().requests::<Says>().into_iter();
    let posts = sent.filter_map(|op| match op {
        messaging_trait::Op::Post(post) => match post.said {
            Said::Blocks(blocks) => Some((post.at, messaging_trait::plain_text(&blocks))),
            Said::Notice { .. } => None,
        },
        _ => None,
    });
    posts.collect()
}

fn landed() -> Submitted {
    Submitted::Applied {
        frame: FRAME,
        until: UNTIL,
        output: Vec::new(),
    }
}

fn answers_what_was_said(cx: &mut TestAppContext, answer: Submitted) {
    cx.host().handle::<Says>(move |_| Ok(answer.clone()));
    cx.host().answer_held::<Says>();
    cx.run_until_parked();
}

fn given(cx: &TestAppContext) -> Given {
    match cx.node("pages-discussion-frame") {
        view::wire::Node::Embed { given, .. } => frame::decode(given).expect("a given"),
        node => panic!("no frame: {node:?}"),
    }
}

#[test]
fn a_job_pressed_is_said_on_the_page_once_and_discussion_takes_the_offers_place() {
    for (width, touch) in [(1600., false), (390., true)] {
        let (mut cx, pages) = new_page_in((width, 1000.), touch, Access::OPEN, ADA);
        assert!(cx.has_text("Or ask ada to write it"), "{:?}", cx.texts());
        cx.simulate_click(MORNING);
        cx.run_until_parked();
        cx.simulate_click(RELEASE);
        cx.run_until_parked();
        let sent = said(&cx);
        let [(at, text)] = sent.as_slice() else {
            panic!("one comment, not {sent:?}");
        };
        let page = messaging_trait::Address::of(pages::discussed::resource(PAGE));
        assert_eq!(*at, page);
        let asks = "<@17> Keep this page as my morning board.";
        assert!(text.starts_with(asks), "{text}");
        assert_eq!(pages.read(|view| view.side), Side::None);
        answers_what_was_said(&mut cx, landed());
        assert!(cx.find(OFFER).is_some(), "not heard on the page yet");
        assert_eq!(pages.read(|view| view.side), Side::None);
        a_comment_stands_on_the_page(&mut cx);
        assert_eq!(pages.read(|view| view.side), Side::Discussion);
        assert_eq!(given(&cx), Given::default());
    }
}

#[test]
fn a_job_heard_before_its_press_is_answered_leaves_no_blank_page() {
    let (mut cx, pages) = new_page(Access::OPEN, ADA);
    cx.simulate_click(MORNING);
    cx.run_until_parked();
    a_comment_stands_on_the_page(&mut cx);
    assert!(cx.find(OFFER).is_none(), "{:?}", cx.texts());
    assert_eq!(pages.read(|view| view.side), Side::Discussion);
    cx.simulate_click("pages-discussion");
    cx.run_until_parked();
    assert_eq!(pages.read(|view| view.side), Side::None);
    answers_what_was_said(&mut cx, landed());
    assert_eq!(pages.read(|view| view.side), Side::None, "closed by hand");
}

#[test]
fn no_second_job_is_said_until_the_page_hears_the_first() {
    let (mut cx, _pages) = new_page(Access::OPEN, ADA);
    cx.simulate_click(MORNING);
    cx.run_until_parked();
    answers_what_was_said(&mut cx, landed());
    cx.simulate_click(RELEASE);
    cx.run_until_parked();
    assert_eq!(said(&cx).len(), 1);
}

#[test]
fn a_page_that_hears_a_comment_offers_no_more_and_neither_does_one_discussed_before() {
    let (mut cx, pages) = new_page(Access::OPEN, ADA);
    cx.simulate_click(MORNING);
    cx.run_until_parked();
    answers_what_was_said(&mut cx, landed());
    assert!(cx.find(OFFER).is_some(), "not heard on the page yet");
    a_comment_stands_on_the_page(&mut cx);
    assert!(cx.find(OFFER).is_none(), "{:?}", cx.texts());
    for page in [OTHER, PAGE] {
        opens(&mut cx, &pages, page);
        assert!(cx.find(OFFER).is_none(), "{page}: {:?}", cx.texts());
    }
}

#[test]
fn a_page_left_while_its_job_is_on_its_way_says_no_second_one() {
    let (mut cx, pages) = new_page(Access::OPEN, ADA);
    cx.simulate_click(MORNING);
    cx.run_until_parked();
    for page in [OTHER, PAGE] {
        opens(&mut cx, &pages, page);
        assert!(cx.find(OFFER).is_some(), "{page}: {:?}", cx.texts());
    }
    cx.simulate_click(RELEASE);
    cx.run_until_parked();
    assert_eq!(said(&cx).len(), 1);
    opens(&mut cx, &pages, OTHER);
    answers_what_was_said(&mut cx, landed());
    assert_eq!(
        pages.read(|view| view.side),
        Side::None,
        "it was said there"
    );
    cx.simulate_click(RELEASE);
    cx.run_until_parked();
    let of = |page| messaging_trait::Address::of(pages::discussed::resource(page));
    let said_at: Vec<_> = said(&cx).into_iter().map(|(at, _)| at).collect();
    assert_eq!(said_at, [of(PAGE), of(OTHER)]);
}

#[test]
fn a_job_refused_says_why_and_is_offered_again() {
    let (mut cx, pages) = new_page(Access::OPEN, ADA);
    cx.simulate_click(MORNING);
    cx.run_until_parked();
    let refusal = view::host::Error::new("unauthorized", "ada takes no more today");
    let refused = Submitted::Refused {
        frame: FRAME,
        until: UNTIL,
        refusal,
    };
    answers_what_was_said(&mut cx, refused);
    let note = shown(&mut cx, &pages).0.unwrap_or_default();
    assert!(note.contains("ada takes no more today"), "{note}");
    assert_eq!(pages.read(|view| view.side), Side::None);
    cx.simulate_click(MORNING);
    cx.run_until_parked();
    assert_eq!(said(&cx).len(), 2);
}

#[test]
fn the_offer_goes_with_the_first_word_or_comment_and_empty_lines_leave_it() {
    let (mut cx, pages) = new_page(Access::OPEN, ADA);
    cx.simulate_input(&paragraph(), "We meet on Tuesday");
    cx.run_until_parked();
    assert!(cx.find(OFFER).is_none());
    cx.simulate_input(&paragraph(), "");
    cx.run_until_parked();
    cx.simulate_field_key(&paragraph(), "enter");
    cx.run_until_parked();
    assert!(cx.find(OFFER).is_some());
    cx.update(&pages, |view, _, cx| {
        let comment = Head {
            newest: Some(1),
            shown: Some(1),
            ..Head::at(pages::discussed::block_address(PAGE, 5))
        };
        *view.open_page.talk.parts = Loadable::Ready(vec![comment]);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.find(OFFER).is_none());
}

#[test]
fn a_page_no_agent_reads_or_writes_offers_none_and_neither_does_a_network_without_one() {
    let on_a_home_page = Access {
        posting: Posting::Asked,
        ..Access::OPEN
    };
    let kept = Access {
        readers: Readers::Peers(vec![ME]),
        ..on_a_home_page.clone()
    };
    for (access, askable) in [(on_a_home_page, ADA), (kept, ADA), (Access::OPEN, None)] {
        let (cx, _pages) = new_page(access, askable);
        assert!(cx.find(OFFER).is_none(), "{:?}", cx.texts());
    }
}

#[test]
fn own_words_open_discussion_to_write_in_and_say_whom_to_name() {
    let (mut cx, pages) = new_page(Access::OPEN, ADA);
    cx.simulate_click(IN_WORDS);
    cx.run_until_parked();
    assert_eq!(pages.read(|view| view.side), Side::Discussion);
    let asked = given(&cx);
    let intro = asked.intro.unwrap_or_default();
    assert!(asked.compose & intro.contains("@ada"), "{intro}");
    for _ in 0..2 {
        cx.simulate_click("pages-discussion");
        cx.run_until_parked();
    }
    assert_eq!(given(&cx), Given::default(), "opened to be read");
    assert!(said(&cx).is_empty());
}

#[test]
fn the_apps_new_and_the_phones_plus_make_a_page_anyone_writes_in() {
    for from_the_app in [true, false] {
        let mut cx = TestAppContext::new();
        answer(&cx, Rc::new(Cell::new(true)));
        let asks = cx.host().stream::<WatchCreateAsks>();
        let pages = cx.open::<Pages>();
        cx.simulate_touch(true);
        cx.simulate_resize(390., 800.);
        cx.update(&pages, |view, _, cx| {
            view.me = Some(ME);
            cx.notify();
        });
        cx.run_until_parked();
        match from_the_app {
            true => asks.send(CreateAsk {
                ask: 1,
                label: "Page".to_owned(),
            }),
            false => cx.simulate_click("pages-new"),
        }
        cx.run_until_parked();
        let made = cx.host().requests::<Makes>().into_iter();
        let places = made.filter_map(|op| match op {
            pages::Op::CreatePage { place, .. } => Some(place),
            _ => None,
        });
        assert_eq!(places.collect::<Vec<_>>(), [Place::Shared]);
    }
}

fn opened_by_the_app_for_a_new_page(touch: bool) -> (TestAppContext, Entity<Pages>) {
    let mut cx = TestAppContext::new();
    answer(&cx, Rc::new(Cell::new(true)));
    cx.host().never::<Makes>();
    let asks = cx.host().stream::<WatchCreateAsks>();
    let pages = cx.open::<Pages>();
    cx.simulate_touch(touch);
    let width = match touch {
        true => 390.,
        false => 1200.,
    };
    cx.simulate_resize(width, 844.);
    cx.update(&pages, |view, _, cx| {
        view.me = Some(ME);
        cx.notify();
    });
    asks.send(CreateAsk {
        ask: 1,
        label: "Page".to_owned(),
    });
    cx.run_until_parked();
    (cx, pages)
}

fn lists_the_pages(cx: &TestAppContext) -> bool {
    let lists = ["pages-nav", "pages-places-list"];
    lists.iter().any(|list| cx.find(list).is_some())
}

fn ends_as(cx: &mut TestAppContext, ended: Submitted) {
    cx.host().handle::<Makes>(move |_| Ok(ended.clone()));
    cx.host().answer_held::<Makes>();
    cx.run_until_parked();
}

#[test]
fn a_pane_opened_for_a_new_page_stands_at_it_untitled_and_never_shows_the_list() {
    for touch in [false, true] {
        let (mut cx, pages) = opened_by_the_app_for_a_new_page(touch);
        assert_eq!(shown(&mut cx, &pages), (None, None), "it is still made");
        assert!(!lists_the_pages(&cx), "{:?}", cx.texts());
        assert!(cx.has_text(&words::UNTITLED), "{:?}", cx.texts());
        let called = cx.host().requests::<HostTitle>().pop();
        assert_eq!(called.as_deref(), Some(words::UNTITLED.said()));

        cx.host().never::<Asked<pages::Pages>>();
        ends_as(&mut cx, landed());
        assert_eq!(shown(&mut cx, &pages), (None, None), "it is still read");
        assert!(!lists_the_pages(&cx), "{:?}", cx.texts());
        assert!(cx.has_text(&words::UNTITLED), "{:?}", cx.texts());

        answer(&cx, Rc::new(Cell::new(true)));
        cx.host().answer_held::<Asked<pages::Pages>>();
        cx.run_until_parked();
        assert_eq!(shown(&mut cx, &pages), (None, Some(PAGE)));
    }
}

#[test]
fn a_pane_opened_for_a_page_that_is_not_made_shows_the_list_and_says_why() {
    for touch in [false, true] {
        let (mut cx, pages) = opened_by_the_app_for_a_new_page(touch);
        let why = "a page takes an account";
        let refused = Submitted::Refused {
            frame: FRAME,
            until: UNTIL,
            refusal: view::host::Error::new("unauthorized", why),
        };
        ends_as(&mut cx, refused);
        let (note, open) = shown(&mut cx, &pages);
        assert_eq!(open, None);
        assert!(note.is_some_and(|note| note.contains(why)));
        assert!(lists_the_pages(&cx), "{:?}", cx.texts());
    }
}

#[test]
fn a_page_whose_maker_went_back_while_it_was_made_opens_over_nothing() {
    let (mut cx, pages) = opened_by_the_app_for_a_new_page(true);
    cx.simulate_back();
    cx.run_until_parked();
    assert!(lists_the_pages(&cx), "{:?}", cx.texts());
    ends_as(&mut cx, landed());
    assert_eq!(shown(&mut cx, &pages), (None, None));
    assert!(lists_the_pages(&cx), "{:?}", cx.texts());
}

#[test]
fn a_page_just_made_has_the_keys_in_its_empty_title_and_enter_goes_on_under_it() {
    let (mut cx, _pages) = new_page(Access::OPEN, ADA);
    let made = cx.host().requests::<Makes>().into_iter();
    let titles = made.filter_map(|op| match op {
        pages::Op::CreatePage { title, .. } => Some(title),
        _ => None,
    });
    assert_eq!(titles.collect::<Vec<_>>(), [""]);
    let holds_the_keys = cx.focused().and_then(|node| node.key().map(str::to_owned));
    assert_eq!(holds_the_keys.as_deref(), Some(TITLE_FIELD));
    assert_eq!(cx.field_text(TITLE_FIELD).as_deref(), Some(""));
    let called = |cx: &TestAppContext| cx.host().requests::<HostTitle>().pop();
    assert_eq!(called(&cx).as_deref(), Some(words::UNTITLED.said()));
    assert!(cx.has_text(&words::UNTITLED), "{:?}", cx.texts());
    cx.simulate_field_key(TITLE_FIELD, "enter");
    cx.run_until_parked();
    assert_eq!(cx.field_text(TITLE_FIELD).as_deref(), Some(""));
    let holds_the_keys = cx.focused().and_then(|node| node.key().map(str::to_owned));
    assert_ne!(holds_the_keys.as_deref(), Some(TITLE_FIELD));
    assert!(cx.find(OFFER).is_some());
}

/// A title goes up from the row it was pressed on: a page just made was pressed on none.
#[test]
fn the_title_of_a_page_just_made_on_a_phone_comes_from_no_row_of_the_list() {
    let (mut cx, pages) = new_page_in((390., 844.), true, Access::OPEN, ADA);
    let comes_from_a_row =
        |cx: &TestAppContext, page: PageId| cx.find(&format!("pages-{page}-title")).is_some();
    assert!(cx.find("pages-page").is_some());
    assert!(!comes_from_a_row(&cx, PAGE));
    opens(&mut cx, &pages, OTHER);
    assert!(comes_from_a_row(&cx, OTHER));
}
