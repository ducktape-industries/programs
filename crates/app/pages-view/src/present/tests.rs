//! Two people on one page over the test relay: whose face stands where as each reads, writes and
//! leaves, and who is told nothing.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use pages::{Change, Event, Op, PageResponse, Query, Reply, Since};
use view::Modifiers;
use view::methods::{HostRandom, HostSession, HostVisible, Submit, Submitted};
use view::prelude::*;
use view::testing::{FakeHost, Relay, Standings, StreamSender, TestAppContext};
use view::wire::Node;

use super::latest;
use crate::Pages;
use crate::hand::field_id;
use pages_contract::presence::{self, Here};

impl Pages {
    pub(crate) fn hears_editing(&mut self, by: u64, block: u64, cx: &mut Context<Self>) {
        let here = Here {
            block,
            editing: true,
        };
        let other = super::Other {
            here: Some(here),
            turn: 0,
            _hearing: cx.spawn(async |_, _| {}),
        };
        let others = &mut self.open_page.present.others;
        others.insert((by, format!("track-{by}")), other);
    }
}

const OPEN: u64 = 7;
const ROOM: &str = "page/7";
const ADA: u64 = 1;
const BEA: u64 = 2;

/// How a caret goes, and where the others see its person once it has.
type Way = (&'static str, fn(&mut TestAppContext), (u64, bool));

struct Seat {
    cx: TestAppContext,
    pages: Entity<Pages>,
    node: Standings<pages::Pages>,
    visible: StreamSender<HostVisible>,
    _session: StreamSender<HostSession>,
}

#[derive(Clone, Default)]
struct Says {
    keeps: Rc<Cell<bool>>,
    hides: Rc<Cell<bool>>,
    edits: Rc<RefCell<Vec<Event>>>,
}

fn applied() -> Result<Submitted, Error> {
    Ok(Submitted::Applied {
        frame: [9; 32],
        until: 50,
        output: Vec::new(),
    })
}

fn block(id: u64, pos: u8, kind: pages::Kind) -> pages::PageBlock {
    pages::PageBlock {
        id,
        parent: None,
        pos: vec![pos],
        kind,
        text: format!("words {id}"),
        marks: Vec::new(),
        checked: false,
        rev: 0,
        by: ADA,
    }
}

fn answered<T>(items: Vec<T>) -> PageResponse<T> {
    PageResponse {
        height: 3,
        items,
        next: None,
    }
}

fn answers(says: &Says, query: Query) -> Result<Reply, Error> {
    Ok(match query {
        Query::Page { page } => Reply::Page(Some(pages::Page {
            id: page,
            place: pages::Place::Shared,
            parent: None,
            by: ADA,
            made: 3,
            seq: says.edits.borrow().len() as u64,
        })),
        Query::Since { after, .. } => {
            let edits = says.edits.borrow();
            Reply::Since(Since::Events {
                events: edits.iter().skip(after as usize).cloned().collect(),
                more: false,
            })
        }
        Query::Blocks { .. } => {
            let title = block(pages::TITLE, 1, pages::Kind::Title);
            let rest = (5..15).map(|id| block(id, id as u8, pages::Kind::Paragraph));
            Reply::Blocks(answered(std::iter::once(title).chain(rest).collect()))
        }
        Query::Titles { .. } => Reply::Titles(answered(Vec::new()).into()),
        Query::Presence { page: OPEN, .. } => {
            let there = pages::Presence {
                room: ROOM.into(),
                shown: !says.hides.get(),
            };
            let is_told = !says.keeps.get();
            Reply::Presence(is_told.then(|| abi::open::Open::of(&there)))
        }
        _ => return Err(view::host::malformed("not asked in this test".to_owned())),
    })
}

fn reads_answer(host: &FakeHost, says: &Says) {
    let says = says.clone();
    host.handle::<view::methods::Query<pages::Pages>>(move |query| answers(&says, query));
}

fn seat(me: u64, relay: &Relay, says: &Says) -> Seat {
    let mut cx = TestAppContext::new();
    relay.link(&cx);
    let host = cx.host();
    host.never::<view::methods::Query<identity_role::Contract>>();
    host.never::<view::methods::Query<chat::Chat>>();
    host.never::<view::methods::Query<messaging_trait::Asked>>();
    host.never::<view::methods::Query<agents_trait::Asked>>();
    host.never::<view::methods::Query<hierarchy_trait::Asked>>();
    host.handle::<HostRandom>(|n| Ok(vec![7; n as usize]));
    host.handle::<Submit<pages::Pages>>(|_| applied());
    reads_answer(&host, says);
    let node = host.stand::<pages::Pages>();
    let session = host.stream::<HostSession>();
    let visible = host.stream::<HostVisible>();
    let pages = cx.open::<Pages>();
    cx.simulate_resize(1800., 1000.);
    session.send(view::methods::Session {
        connected: true,
        chain_id: "dognet#b5b6ea90".into(),
        signer: String::new(),
        account: Some(me),
        endpoint: String::new(),
        ..Default::default()
    });
    visible.send(true);
    cx.run_until_parked();
    cx.update(&pages, |view, _, cx| view.open(OPEN, cx));
    cx.run_until_parked();
    Seat {
        cx,
        pages,
        node,
        visible,
        _session: session,
    }
}

fn settle(seats: &mut [&mut Seat]) {
    for _ in 0..6 {
        for seat in seats.iter_mut() {
            seat.cx.run_until_parked();
        }
    }
}

fn opened(relay: &Relay) {
    relay.grant(ROOM, None, presence::grant());
}

fn holds(node: &Node, key: &str) -> bool {
    node.key() == Some(key) || node.children().iter().any(|child| holds(child, key))
}

impl Seat {
    fn sees(&self, who: u64) -> Option<(u64, bool)> {
        let face = format!("pages-here-{who}");
        [pages::TITLE].into_iter().chain(5..15).find_map(|id| {
            let beside = self.cx.find(&format!("pages-row-{id}-0-here"))?;
            let tag = format!("pages-row-{id}-0-here-editing");
            holds(beside, &face).then(|| (id, holds(beside, &tag)))
        })
    }

    fn scrolls(&mut self, lines: std::ops::Range<usize>) {
        self.cx.simulate_range("pages-rows", lines);
        self.cx.run_until_parked();
    }

    fn sent(&self) -> Vec<Op> {
        self.cx.host().requests::<Submit<pages::Pages>>()
    }
}

#[test]
fn each_face_stands_beside_the_block_its_person_reads_and_a_name_joins_it_as_they_write() {
    let relay = Relay::new();
    relay.hold(ROOM);
    let says = Says::default();
    let (mut ada, mut bea) = (seat(ADA, &relay, &says), seat(BEA, &relay, &says));
    settle(&mut [&mut ada, &mut bea]);
    assert_eq!(ada.sent(), [Op::PrepareLive { page: OPEN }]);
    opened(&relay);
    ada.scrolls(0..5);
    bea.scrolls(4..9);
    settle(&mut [&mut ada, &mut bea]);
    assert_eq!(bea.sees(ADA), Some((6, false)));
    assert_eq!(ada.sees(BEA), Some((10, false)));
    assert_eq!(ada.sees(ADA), None, "nobody sees their own face");

    ada.scrolls(3..8);
    settle(&mut [&mut ada, &mut bea]);
    assert_eq!(bea.sees(ADA), Some((9, false)));

    ada.cx.simulate_input(&field_id(8), "words 8 and more");
    settle(&mut [&mut ada, &mut bea]);
    assert_eq!(bea.sees(ADA), Some((8, true)));
    ada.scrolls(6..11);
    settle(&mut [&mut ada, &mut bea]);
    assert_eq!(
        bea.sees(ADA),
        Some((12, false)),
        "a caret left behind says nothing"
    );

    ada.visible.send(false);
    settle(&mut [&mut ada, &mut bea]);
    assert_eq!(bea.sees(ADA), None);
    ada.visible.send(true);
    settle(&mut [&mut ada, &mut bea]);
    assert_eq!(bea.sees(ADA), Some((12, false)));
    ada.cx.update(&ada.pages, |view, _, cx| view.close(cx));
    settle(&mut [&mut ada, &mut bea]);
    assert_eq!(bea.sees(ADA), None);
}

#[test]
fn a_person_who_sits_still_keeps_their_face_as_their_connection_comes_back() {
    let relay = Relay::new();
    opened(&relay);
    let says = Says::default();
    let (mut ada, mut bea) = (seat(ADA, &relay, &says), seat(BEA, &relay, &says));
    ada.scrolls(0..5);
    settle(&mut [&mut ada, &mut bea]);
    assert_eq!(bea.sees(ADA), Some((6, false)));
    for _ in 0..2 {
        relay.reconnects(&ada.cx);
        settle(&mut [&mut ada, &mut bea]);
        assert_eq!(bea.sees(ADA), Some((6, false)));
    }
}

#[test]
fn a_name_leaves_a_block_as_the_caret_does_whichever_way_it_goes_and_is_back_as_they_type() {
    let relay = Relay::new();
    opened(&relay);
    let says = Says::default();
    let (mut ada, mut bea) = (seat(ADA, &relay, &says), seat(BEA, &relay, &says));
    ada.scrolls(3..8);
    let ways: [Way; 9] = [
        (
            "Escape",
            |cx| cx.simulate_field_key(&field_id(8), "escape"),
            (9, false),
        ),
        (
            "a press off the blocks",
            |cx| cx.simulate_mouse_down("pages-paper", MouseDownEvent::default()),
            (9, false),
        ),
        (
            "a second press off the blocks, with words typed since the first",
            |cx| {
                cx.simulate_mouse_down("pages-paper", MouseDownEvent::default());
                cx.run_until_parked();
                cx.simulate_input(&field_id(8), "words since");
                cx.run_until_parked();
                cx.simulate_mouse_down("pages-paper", MouseDownEvent::default())
            },
            (9, false),
        ),
        (
            "the blocks from here to another selected",
            |cx| {
                let shift = Modifiers {
                    shift: true,
                    ..Default::default()
                };
                let pressed = MouseDownEvent {
                    modifiers: shift,
                    ..Default::default()
                };
                cx.simulate_mouse_down("pages-row-10", pressed)
            },
            (9, false),
        ),
        (
            "another block's comments",
            |cx| cx.simulate_click("pages-row-10-comment"),
            (9, false),
        ),
        (
            "a press into the comments open there, which lie over the page",
            |cx| cx.simulate_mouse_down("pages-bubble-10", MouseDownEvent::default()),
            (9, false),
        ),
        (
            "a press on the same block",
            |cx| cx.simulate_mouse_down("pages-row-8", MouseDownEvent::default()),
            (8, true),
        ),
        (
            "the find",
            |cx| {
                cx.simulate_focus(&field_id(8));
                cx.simulate_key_down(&field_id(8), "ctrl-f")
            },
            (9, false),
        ),
        (
            "the find closed on another block",
            |cx| {
                cx.simulate_focus(crate::find::FIELD);
                cx.simulate_input(crate::find::FIELD, "words 10");
                cx.run_until_parked();
                cx.simulate_field_key(crate::find::FIELD, "escape")
            },
            (10, true),
        ),
    ];
    for (way, goes, stands) in ways {
        ada.cx
            .simulate_mouse_down("pages-row-8", MouseDownEvent::default());
        ada.cx
            .simulate_input(&field_id(8), &format!("before {way}"));
        settle(&mut [&mut ada, &mut bea]);
        assert_eq!(bea.sees(ADA), Some((8, true)), "before {way}");
        goes(&mut ada.cx);
        settle(&mut [&mut ada, &mut bea]);
        assert_eq!(bea.sees(ADA), Some(stands), "{way}");
    }
}

#[test]
fn an_edit_is_named_once_while_its_writer_still_stands_named_beside_it() {
    let relay = Relay::new();
    opened(&relay);
    let (hers, his) = (Says::default(), Says::default());
    let (mut ada, mut bea) = (seat(ADA, &relay, &hers), seat(BEA, &relay, &his));
    ada.scrolls(3..8);
    bea.scrolls(3..8);
    ada.cx.simulate_input(&field_id(8), "words 8 and more");
    settle(&mut [&mut ada, &mut bea]);
    his.edits.borrow_mut().push(Event {
        seq: 1,
        height: 4,
        by: ADA,
        tag: 1,
        changes: vec![Change::Text {
            block: 8,
            rev: 1,
            edits: vec![pages::Splice {
                at: 7,
                delete: 0,
                insert: " and more".into(),
            }],
        }],
    });
    bea.node.moved();
    settle(&mut [&mut ada, &mut bea]);
    assert_eq!(bea.sees(ADA), Some((8, true)));
    assert!(bea.cx.find("pages-lit-1").is_some());
    let is_unseen = |seat: &Seat| seat.cx.style("pages-edited-1").visibility.is_some();
    assert!(is_unseen(&bea));
    ada.cx.simulate_field_key(&field_id(8), "escape");
    settle(&mut [&mut ada, &mut bea]);
    assert_eq!(bea.sees(ADA), Some((9, false)));
    assert!(!is_unseen(&bea));
}

#[test]
fn a_page_a_personal_workspace_takes_in_shows_nobody_and_is_asked_for_nothing() {
    let relay = Relay::new();
    relay.hold(ROOM);
    opened(&relay);
    let says = Says::default();
    let (mut ada, mut bea) = (seat(ADA, &relay, &says), seat(BEA, &relay, &says));
    ada.scrolls(0..5);
    settle(&mut [&mut ada, &mut bea]);
    assert!(bea.sees(ADA).is_some());
    says.keeps.set(true);
    relay.revoke(ROOM, None);
    ada.node.moved();
    bea.node.moved();
    settle(&mut [&mut ada, &mut bea]);
    assert_eq!(bea.sees(ADA), None);
    assert!(ada.sent().is_empty() & bea.sent().is_empty());
    says.keeps.set(false);
    opened(&relay);
    ada.node.moved();
    bea.node.moved();
    settle(&mut [&mut ada, &mut bea]);
    assert_eq!(bea.sees(ADA), Some((6, false)));
}

#[test]
fn whoever_hides_their_place_is_seen_by_nobody_and_still_sees_the_others() {
    let relay = Relay::new();
    opened(&relay);
    let (hers, his) = (Says::default(), Says::default());
    let (mut ada, mut bea) = (seat(ADA, &relay, &hers), seat(BEA, &relay, &his));
    ada.scrolls(0..5);
    bea.scrolls(0..5);
    settle(&mut [&mut ada, &mut bea]);
    assert!(bea.sees(ADA).is_some());
    ada.cx.simulate_click(crate::more::BUTTON);
    ada.cx.run_until_parked();
    ada.cx
        .simulate_bounds(crate::more::ANCHOR, (900., 10.), (32., 32.));
    ada.cx.run_until_parked();
    ada.cx.simulate_click(crate::more::PLACE_ITEM);
    ada.cx.run_until_parked();
    assert_eq!(ada.sent(), [Op::ShowPlace { shown: false }]);
    hers.hides.set(true);
    ada.node.moved();
    settle(&mut [&mut ada, &mut bea]);
    assert_eq!(bea.sees(ADA), None);
    assert!(ada.sees(BEA).is_some());
}

fn menu_on_a_phone(relay: &Relay, says: &Says) -> Seat {
    opened(relay);
    let mut ada = seat(ADA, relay, says);
    ada.cx.simulate_touch(true);
    ada.cx.simulate_resize(390., 844.);
    ada.cx.simulate_click("pages-page-open");
    ada.cx.run_until_parked();
    ada
}

fn is_turning(ada: &Seat) -> bool {
    let row = ada.cx.interactivity(crate::more::PLACE_ITEM);
    row.aria.busy
}

#[test]
fn hiding_ones_place_on_a_phone_is_under_way_until_it_is_hidden() {
    let (relay, says) = (Relay::new(), Says::default());
    let mut ada = menu_on_a_phone(&relay, &says);
    assert!(!is_turning(&ada));
    let host = ada.cx.host();
    host.never::<Submit<pages::Pages>>();
    ada.cx.simulate_click(crate::more::PLACE_ITEM);
    ada.cx.run_until_parked();
    assert!(is_turning(&ada));
    assert!(ada.cx.has_text(&crate::words::HIDE_MY_PLACE));
    says.hides.set(true);
    host.handle::<Submit<pages::Pages>>(|_| applied());
    host.answer_held::<Submit<pages::Pages>>();
    ada.cx.run_until_parked();
    assert!(!is_turning(&ada));
    assert!(ada.cx.has_text(&crate::words::SHOW_MY_PLACE));
}

#[test]
fn a_read_out_since_before_ones_place_was_hidden_says_nothing_of_it() {
    let (relay, says) = (Relay::new(), Says::default());
    let mut ada = menu_on_a_phone(&relay, &says);
    let host = ada.cx.host();
    host.never::<Submit<pages::Pages>>();
    ada.cx.simulate_click(crate::more::PLACE_ITEM);
    host.never::<view::methods::Query<pages::Pages>>();
    let pages = ada.pages.clone();
    (ada.cx).update(&pages, |view, _, cx| view.read_presence(cx));
    ada.cx.run_until_parked();
    let places_asked = || {
        let asked = host.requests::<view::methods::Query<pages::Pages>>();
        let is_of_a_place = |query: &&Query| matches!(query, Query::Presence { .. });
        asked.iter().filter(is_of_a_place).count()
    };
    let before = places_asked();
    host.handle::<Submit<pages::Pages>>(|_| applied());
    host.answer_held::<Submit<pages::Pages>>();
    ada.cx.run_until_parked();
    assert_eq!(places_asked(), before + 1, "the one out is not waited for");
    assert!(is_turning(&ada));
    says.hides.set(true);
    reads_answer(&host, &says);
    host.answer_held::<view::methods::Query<pages::Pages>>();
    ada.cx.run_until_parked();
    assert!(!is_turning(&ada));
    assert!(ada.cx.has_text(&crate::words::SHOW_MY_PLACE));
}

#[test]
fn a_person_on_two_devices_stands_where_they_were_heard_last() {
    let at = |block| Here {
        block,
        editing: false,
    };
    let (phone, desk) = ((ADA, 2, at(5)), (ADA, 1, at(9)));
    let stands = |heard: &[(u64, u64, Here)]| latest(heard.iter().copied()).get(&ADA).copied();
    assert_eq!(stands(&[phone, desk]), Some(at(5)));
    assert_eq!(stands(&[desk, phone]), Some(at(5)));
    assert_eq!(stands(&[desk]), Some(at(9)), "the phone was put away");
}
