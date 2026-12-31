//! What a page shows of the talk about it as a whole: under its title and on the button of Discussion.
use std::cell::RefCell;

use conversation::frame::{self, Given, ToWrite};
use messaging_trait::{FirstLine, Gist, Principal};
use resource_trait::before::Access;
use resource_trait::{Posting, Readers};
use view::methods::KeyState;

use super::left::CHAIN;
use super::*;

type Asked<P> = view::methods::Query<P>;

const ME: u64 = 15;
const ADA: u64 = 17;
const PAGE: PageId = 7;
const LINE: &str = "pages-talk";
const ROOM: &str = "pages-talk-place";
const BUTTON: &str = "pages-discussion";
const INVITES: &str = "Ask or say something about this page";

struct Open {
    cx: TestAppContext,
    pages: Entity<Pages>,
    gist: Rc<RefCell<Gist>>,
}

fn talk(count: u64, words: &str) -> Gist {
    Gist {
        count,
        writers: vec![Principal::Account(ADA)],
        newest: Some(FirstLine {
            seq: count,
            author: Principal::Account(ADA),
            words: words.to_owned(),
        }),
    }
}

fn opened(touch: bool, written: &str, access: Access, gist: Gist) -> Open {
    let mut cx = TestAppContext::new();
    answer(&cx, Rc::new(Cell::new(true)));
    let host = cx.host();
    let written = pages::PageBlock {
        id: 5,
        pos: vec![2],
        kind: pages::Kind::Paragraph,
        text: written.to_owned(),
        ..title()
    };
    host.handle::<Asked<pages::Pages>>(move |query| match query {
        Query::Page { page } => Ok(Reply::Page(Some(made_page(page)))),
        Query::Blocks { .. } => Ok(Reply::Blocks(answered(vec![title(), written.clone()]))),
        Query::Discussable { .. } => Ok(Reply::Discussable(Some(access.clone()))),
        _ => Err(view::host::malformed("not asked in this test".to_owned())),
    });
    let gist = Rc::new(RefCell::new(gist));
    let said = Rc::clone(&gist);
    host.handle::<Asked<messaging_trait::Asked>>(move |query| match query {
        messaging_trait::Query::Heads { .. } => {
            Ok(messaging_trait::Reply::Heads(answered(Vec::new())))
        }
        messaging_trait::Query::Gist { at, .. } => {
            let page = pages::discussed::resource(PAGE);
            assert_eq!(at, messaging_trait::Address::of(page));
            Ok(messaging_trait::Reply::Gist(said.borrow().clone().into()))
        }
        _ => Err(view::host::malformed("not asked in this test".to_owned())),
    });
    let pages = cx.open::<Pages>();
    let width = match touch {
        true => 390.,
        false => 1600.,
    };
    cx.simulate_touch(touch);
    cx.simulate_resize(width, 844.);
    cx.memo_checks(true);
    cx.update(&pages, |view, _, cx| {
        view.me = Some(ME);
        view.chain = CHAIN.into();
        view.open(PAGE, cx);
    });
    cx.run_until_parked();
    Open { cx, pages, gist }
}

impl Open {
    fn hears(&mut self, gist: Gist) {
        *self.gist.borrow_mut() = gist;
        self.cx.host().stand::<messaging_trait::Asked>().moved();
        self.cx.run_until_parked();
    }

    fn presses(&mut self, control: &str) {
        self.cx.simulate_click(control);
        self.cx.run_until_parked();
    }

    fn side(&self) -> Side {
        self.pages.read(|view| view.side)
    }

    fn called(&self, control: &str) -> String {
        let label = self.cx.interactivity(control).aria.label.as_ref();
        label.map(ToString::to_string).unwrap_or_default()
    }

    fn pressed_to_write(&self) -> Option<u64> {
        let given = match self.cx.node("pages-discussion-frame") {
            view::wire::Node::Embed { given, .. } => frame::decode::<Given>(given),
            node => panic!("no frame: {node:?}"),
        };
        let ToWrite { press, at } = given.expect("the frame is handed a given").write?;
        let page = pages::discussed::resource(PAGE);
        assert_eq!(at, messaging_trait::Address::of(page));
        Some(press)
    }
}

#[test]
fn a_page_people_talk_about_says_so_under_its_title_and_leads_to_the_talk() {
    for touch in [false, true] {
        let gist = talk(34, "Shall we meet on Tuesday?");
        let mut open = opened(touch, "We meet weekly", Access::OPEN, gist);
        let ada = open.pages.read(|view| view.name_of(ADA));
        let newest = format!("{ada}: Shall we meet on Tuesday?");
        for shown in ["34 messages", "34", &newest] {
            assert!(open.cx.has_text(shown), "{shown}: {:?}", open.cx.texts());
        }
        assert_eq!(open.called(LINE), format!("34 messages, {newest}"));
        assert_eq!(open.called(BUTTON), "Discussion, 34 messages");
        for _ in 0..2 {
            open.presses(LINE);
            assert_eq!(open.side(), Side::Discussion, "a press never closes it");
            assert_eq!(
                open.pressed_to_write(),
                None,
                "it is there to be read first"
            );
        }
    }
}

#[test]
fn a_page_nobody_wrote_about_asks_for_a_word_and_opens_discussion_to_write_in() {
    for touch in [false, true] {
        let mut open = opened(touch, "We meet weekly", Access::OPEN, Gist::default());
        assert!(open.cx.has_text(INVITES), "{:?}", open.cx.texts());
        assert_eq!(open.called(BUTTON), "Discussion");
        assert!(!open.cx.has_text("0"), "{:?}", open.cx.texts());
        open.presses(LINE);
        assert_eq!(open.side(), Side::Discussion);
        assert_eq!(open.pressed_to_write(), Some(1));
        open.presses(LINE);
        let again = open.pressed_to_write();
        assert_eq!(again, Some(2), "each press raises the keyboard");
        for _ in 0..2 {
            open.presses(BUTTON);
        }
        assert_eq!(open.pressed_to_write(), None, "opened to be read");
    }
}

#[test]
fn the_line_and_the_number_go_with_the_talk_while_the_page_stands_open() {
    let mut open = opened(false, "We meet weekly", Access::OPEN, Gist::default());
    open.hears(talk(1, "On Tuesday?"));
    assert!(open.cx.has_text("1 message"), "{:?}", open.cx.texts());
    assert!(!open.cx.has_text(INVITES));
    open.hears(talk(100, "On Friday then"));
    assert!(open.cx.has_text("99+ messages"), "{:?}", open.cx.texts());
    assert!(open.cx.has_text("99+"), "{:?}", open.cx.texts());
    open.hears(Gist {
        newest: None,
        ..talk(2, "")
    });
    assert_eq!(open.called(LINE), "2 messages", "none the reader may see");
}

#[test]
fn a_page_with_nothing_on_it_and_one_kept_from_others_keep_the_room_and_ask_for_nothing() {
    let kept = Access {
        readers: Readers::Peers(vec![ME]),
        posting: Posting::Asked,
        ..Access::OPEN
    };
    for (written, access) in [("", Access::OPEN), ("My own list", kept)] {
        let open = opened(false, written, access, Gist::default());
        assert!(open.cx.find(ROOM).is_some(), "{written}");
        assert!(open.cx.find(LINE).is_none(), "{:?}", open.cx.texts());
    }
}

#[test]
fn whoever_cannot_write_is_shown_no_line() {
    let gist = talk(34, "Shall we meet on Tuesday?");
    let mut open = opened(false, "We meet weekly", Access::OPEN, gist);
    open.cx.update(&open.pages, |view, _, cx| {
        view.key = Some(KeyState::Absent);
        cx.notify();
    });
    open.cx.run_until_parked();
    assert!(open.cx.find(ROOM).is_none(), "{:?}", open.cx.texts());
}
