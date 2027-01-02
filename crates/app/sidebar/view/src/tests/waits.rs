//! The reader's count keeps its place above Desk. A press opens Now, never a second list here.
use std::cell::RefCell;

use abi::open::Later;
use notifier_trait::{PanelClear, PanelMark, PanelPress, PanelRow, Unanswered};
use view::methods::{ChainHeads, HostSession, HostVisible, Session};
use view::testing::Standings;

use super::phone::{tap, turned_to};
use super::*;

const TASK: &str = "ducktape-industries/task";
const APPROVALS: &str = "ducktape-industries/approvals";
const ASKER: u64 = 21;
const ASKED_AT: u64 = 60_000;
const YES: &str = "Yes, go ahead";

type Asking = Rc<RefCell<Vec<(String, PanelRow)>>>;

struct Waits {
    cx: TestAppContext,
    asks: Asking,
    node: Standings<notifications_trait::Asked>,
}

fn asks(program: &str, n: u64, says: Option<&str>) -> (String, PanelRow) {
    let row = PanelRow {
        who: Some(ASKER),
        text: format!("Title {n}"),
        mark: PanelMark::Due,
        link: Some(format!("@{program}/{n}")),
        line: Later(format!("Question {n}, whole?")),
        at: Later(Some(ASKED_AT)),
        more: Later(0),
        press: Later(says.map(|says| PanelPress {
            says: says.into(),
            op: vec![n as u8, says.len() as u8],
        })),
        clears: Later(Some(PanelClear {
            leaves_it: match program {
                APPROVALS => Unanswered::Declined,
                _ => Unanswered::Cleared,
            },
            op: vec![0, n as u8],
        })),
    };
    (program.to_owned(), row)
}

fn a_task(n: u64) -> (String, PanelRow) {
    asks(TASK, n, Some(YES))
}

fn session_of(account: u64) -> Session {
    Session {
        chain_id: "testnet#0a1b2c3d".into(),
        account: Some(account),
        ..Session::default()
    }
}

impl Waits {
    fn on(cx: TestAppContext, waiting: Vec<(String, PanelRow)>) -> Self {
        let mut waits = Self::to_start(cx, waiting);
        waits.starts();
        waits
    }

    fn to_start(cx: TestAppContext, waiting: Vec<(String, PanelRow)>) -> Self {
        let node = cx.host().stand::<notifications_trait::Asked>();
        let asks = Rc::new(RefCell::new(waiting));
        let waits = Self { cx, asks, node };
        waits.answers();
        waits
    }

    fn answers(&self) {
        let read = self.asks.clone();
        self.cx
            .host()
            .handle::<Asked<notifications_trait::Asked>>(move |query| match query {
                notifications_trait::Query::Asks { of } => {
                    let read = read.borrow();
                    let rows = read.iter().filter(|_| of.account == READER);
                    let rows = rows.map(|(program, row)| (program.clone(), Open::of(row)));
                    Ok(notifications_trait::Reply::Asks(rows.collect()))
                }
                other => panic!("the sidebar asked of the notices {other:?}"),
            });
    }

    fn starts(&mut self) {
        let cx = &mut self.cx;
        let _ = cx.host().stream::<ChainHeads>();
        let session = cx.host().stream::<HostSession>();
        let on_screen = cx.host().stream::<HostVisible>();
        cx.open::<Sidebar>();
        cx.run_until_parked();
        session.send(session_of(READER));
        on_screen.send(true);
        cx.run_until_parked();
    }

    /// The app started again on the same device, where what waits is still being read.
    fn starts_again(&self, touch: bool, waiting: Vec<(String, PanelRow)>) -> Self {
        let mut cx = TestAppContext::new();
        cx.host().share_store(&self.cx.host());
        shared(&cx, &Rc::new(Tree::default()));
        if touch {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
        }
        let mut again = Self::to_start(cx, waiting);
        again.cx.host().never::<Asked<notifications_trait::Asked>>();
        again.starts();
        again
    }

    fn is_read(&mut self) {
        self.answers();
        self.cx
            .host()
            .answer_held::<Asked<notifications_trait::Asked>>();
        self.cx.run_until_parked();
    }

    fn of(waiting: Vec<(String, PanelRow)>) -> Self {
        let cx = TestAppContext::new();
        shared(&cx, &Rc::new(Tree::default()));
        Self::on(cx, waiting)
    }

    fn under_a_finger(waiting: Vec<(String, PanelRow)>) -> Self {
        let mut cx = TestAppContext::new();
        shared(&cx, &Rc::new(Tree::default()));
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
        Self::on(cx, waiting)
    }

    fn press(&mut self, name: &str) {
        self.cx.simulate_click(name);
        self.cx.run_until_parked();
    }

    fn point(&mut self, is_over: bool) {
        self.cx.simulate_hover("sidebar", is_over);
        self.cx.run_until_parked();
    }

    fn becomes(&mut self, waiting: Vec<(String, PanelRow)>) {
        *self.asks.borrow_mut() = waiting;
        self.node.moved();
        self.cx.run_until_parked();
    }

    fn stands(&self, key: &str) -> bool {
        self.cx.find(key).is_some()
    }
}

#[test]
fn the_count_alone_opens_the_current_now_on_a_computer_and_a_phone() {
    for touch in [false, true] {
        let waiting = vec![a_task(1), asks(APPROVALS, 3, None)];
        let mut waits = if touch {
            Waits::under_a_finger(waiting)
        } else {
            Waits::of(waiting)
        };
        let cx = &mut waits.cx;
        cx.host()
            .fills(subscriptions_trait::NAME, Some("acme/news"));
        cx.host().stream::<WatchSlotRail>().send(SlotRail {
            rows: vec![SlotRow {
                program: "acme/news".into(),
                label: "Now".into(),
                ..SlotRow::default()
            }],
        });
        cx.run_until_parked();
        if touch {
            turned_to(cx, "workspace");
            assert!(cx.find("waits-head").is_none());
            turned_to(cx, "desk");
        }
        assert!(cx.has_text("2 things wait on you"));
        assert!(cx.find("waits-rows").is_none());
        assert!(!cx.has_text("Title 1"));
        cx.simulate_locale(&["ko-KR"]);
        cx.run_until_parked();
        assert!(cx.has_text("답할 요청 2건"));
        if touch {
            tap(cx, "waits-head");
        } else {
            waits.press("waits-head");
        }
        assert_eq!(
            waits.cx.host().visited(LinkPlace::Here),
            ["duck://testnet-0a1b2c3d/@acme/news/now/waits"]
        );
        assert!(!waits.stands("waits-rows"));
    }
}

#[test]
fn the_count_does_not_claim_to_open_a_missing_screen() {
    let mut waits = Waits::of(vec![a_task(1)]);
    waits.cx.host().fills(subscriptions_trait::NAME, None);
    waits.cx.run_until_parked();
    assert!(waits.cx.has_text("1 thing waits on you"));
    assert!(waits.cx.interactivity("waits-head").on_click.is_none());
}

#[test]
fn it_comes_and_goes_only_while_the_sidebar_is_left_alone_and_leaves_no_line_behind() {
    let mut waits = Waits::of(Vec::new());
    assert!(!waits.stands("waits-head"));
    waits.point(true);
    waits.becomes(vec![a_task(1)]);
    assert!(!waits.stands("waits-head"), "nothing comes under a hand");
    waits.point(false);
    assert!(waits.cx.has_text("1 thing waits on you"));
    waits.becomes(Vec::new());
    assert!(!waits.stands("waits-head"));
}

#[test]
fn where_something_waited_the_line_has_its_room_before_what_waits_is_read() {
    for touch in [false, true] {
        let first = match touch {
            false => Waits::of(vec![a_task(1)]),
            true => Waits::under_a_finger(vec![a_task(1)]),
        };
        let mut again = first.starts_again(touch, vec![a_task(1), a_task(2)]);
        assert!(again.stands("waits-reading"));
        assert!(!again.stands("waits-head"));
        let tall = |waits: &Waits, line: &str| waits.cx.style(line).min_size.height;
        let room = tall(&again, "waits-to-come");
        assert!(room.is_some());
        again.is_read();
        assert!(!again.stands("waits-reading"));
        assert_eq!(tall(&again, "waits-head"), room);
    }
}

#[test]
fn the_room_is_held_by_what_was_drawn_last_and_not_by_a_read_that_failed() {
    let waited = Waits::of(vec![a_task(1)]);
    let mut unread = waited.starts_again(false, Vec::new());
    unread
        .cx
        .host()
        .refuse::<Asked<notifications_trait::Asked>>("unavailable", "The node is gone");
    unread
        .cx
        .host()
        .answer_held::<Asked<notifications_trait::Asked>>();
    unread.cx.run_until_parked();
    assert!(!unread.stands("waits-reading"), "nothing is on its way");

    let mut emptied = unread.starts_again(false, Vec::new());
    assert!(emptied.stands("waits-reading"));
    emptied.is_read();
    assert!(!emptied.stands("waits-reading"));
    assert!(!emptied.stands("waits-head"));

    let after = emptied.starts_again(false, vec![a_task(1)]);
    assert!(!after.stands("waits-reading"), "nothing waited here last");
}

#[test]
fn under_a_hand_the_line_comes_into_its_room_alone() {
    let first = Waits::of(vec![a_task(1)]);
    for (waiting, comes) in [(vec![a_task(1)], true), (Vec::new(), false)] {
        let mut again = first.starts_again(false, waiting);
        again.point(true);
        again.is_read();
        assert_eq!(again.stands("waits-head"), comes);
        assert_eq!(again.stands("waits-reading"), !comes);
        again.point(false);
        assert!(!again.stands("waits-reading"));
    }
}

#[test]
fn what_waits_on_one_account_is_not_shown_to_the_next() {
    let mut waits = Waits::of(vec![a_task(1)]);
    let session = waits.cx.host().stream::<HostSession>();
    session.send(session_of(READER + 1));
    waits.cx.run_until_parked();
    assert!(!waits.stands("waits-head"), "{:?}", waits.cx.texts());
}

pub(super) fn drawn(state: &str) -> TestAppContext {
    const APPS: [(&str, &str, view::Tint); 5] = [
        ("acme/news", "icons/activity.svg", view::Tint::None),
        (TASK, "icons/list-checks.svg", view::Tint::Green),
        (APPROVALS, "icons/circle-check.svg", view::Tint::None),
        ("chat", "icons/messages-square.svg", view::Tint::Blue),
        ("pages", "icons/file-text.svg", view::Tint::Amber),
    ];
    const DESK: [(&str, &str, &str); 4] = [
        (TASK, "2598", "Pull Desk down to find"),
        ("chat", "design", "#design"),
        ("pages", "1", "Desk spec"),
        ("chat", "engineering", "#engineering"),
    ];
    let waiting = (1..=4).map(a_task).collect();

    let mut cx = TestAppContext::new();
    shared(&cx, &Rc::new(Tree::default()));
    cx.host()
        .fills(subscriptions_trait::NAME, Some("acme/news"));
    let (rail, desk) = (cx.host().stream::<WatchSlotRail>(), openings(&cx));
    let on_a_phone = state.starts_with("phone");
    if on_a_phone {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
    }
    let mut waits = Waits::on(cx, waiting);
    let rows = APPS.map(|(program, icon, tint)| SlotRow {
        program: program.into(),
        label: program.into(),
        face: Some(SlotFace {
            icon: icon.into(),
            tint,
        }),
        ..SlotRow::default()
    });
    rail.send(SlotRail { rows: rows.into() });
    for (program, item, title) in DESK {
        desk.send(opened(0, program, item, title));
    }
    waits.cx.run_until_parked();
    if on_a_phone {
        turned_to(&mut waits.cx, "desk");
    }
    assert!(waits.cx.has_text("4 things wait on you"));
    waits.cx
}
