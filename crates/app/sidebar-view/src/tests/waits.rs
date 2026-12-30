//! What waits on the reader, over Desk: one line that says how much, unfolded where it stands to what each
//! asks, answered with one press or opened where it is read first, on a computer and under a finger.
use std::cell::RefCell;

use abi::open::Later;
use notifier_trait::{PanelClear, PanelMark, PanelPress, PanelRow, Unanswered};
use view::design;
use view::host::Error;
use view::methods::{
    Call, ChainHeads, Head, HostSession, HostVisible, NamedSubmit, Session, Submitted,
};
use view::testing::{Standings, applied};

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

fn cleared(program: &str, n: u64) -> Call {
    Call {
        target: program.into(),
        body: vec![0, n as u8],
    }
}

fn a_task(n: u64) -> (String, PanelRow) {
    asks(TASK, n, Some(YES))
}

fn row(program: &str, n: u64) -> String {
    format!("wait-{program}/@{program}/{n}/{ASKED_AT}/00{n:02x}")
}

fn head(program: &str, n: u64) -> String {
    format!("{}-head", row(program, n))
}

fn question(n: u64) -> String {
    format!("Question {n}, whole?")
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
        cx.host().handle::<Asked<identity_role::Contract>>(|query| {
            let asker = identity_role::Profile {
                number: ASKER,
                name: "tech".into(),
                kind: identity_role::Kind::User,
            };
            let answer = identity_role::mock::found(&[asker.into()], &query);
            Ok(answer.unwrap_or_else(|| panic!("the sidebar asked identity {query:?}")))
        });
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

    fn sent(&self) -> Vec<Call> {
        self.cx.host().requests::<NamedSubmit>()
    }

    /// Which of the questions 1 to 9 are told whole.
    fn told(&self) -> Vec<u64> {
        (1..10)
            .filter(|n| self.cx.has_text(&question(*n)))
            .collect()
    }
}

/// The host says `HostVisible` false of a window behind another, where what waits is still read.
#[test]
fn ages_go_on_in_a_window_behind_and_rest_while_nothing_draws_the_sidebar() {
    let mut waits = Waits::of(vec![a_task(1)]);
    waits.press("waits-head");
    waits.cx.host().stream::<HostVisible>().send(false);
    waits.cx.run_until_parked();
    let heads = waits.cx.host().stream::<ChainHeads>();
    heads.send(Head {
        height: 1,
        time: ASKED_AT + 7 * 60_000,
        ..Head::default()
    });
    waits.cx.run_until_parked();
    assert!(waits.cx.has_text("7 minutes ago"), "{:?}", waits.cx.texts());
    waits.cx.simulate_drawn(false);
    waits.cx.run_until_parked();
    assert!(!heads.subscribed());
    waits.cx.simulate_drawn(true);
    assert!(heads.subscribed());
}

#[test]
fn one_line_says_how_much_waits_and_unfolds_where_it_stands_to_the_first_told_whole() {
    let mut waits = Waits::of(vec![a_task(1), a_task(2), asks(APPROVALS, 3, None)]);
    assert!(waits.cx.has_text("3 things wait on you"));
    assert!(!waits.stands("waits-rows"), "it starts folded");

    waits.press("waits-head");
    assert!(waits.stands(&row(APPROVALS, 3)));
    assert_eq!(waits.told(), [1]);
    waits.cx.host().stream::<ChainHeads>().send(Head {
        height: 1,
        time: ASKED_AT + 7 * 60_000,
        ..Head::default()
    });
    waits.cx.run_until_parked();
    assert!(waits.cx.has_text("7 minutes ago"), "{:?}", waits.cx.texts());

    waits.press(&head(TASK, 2));
    assert_eq!(waits.told(), [2], "pressed, another is told in its place");
    waits.press(&head(TASK, 2));
    assert_eq!(waits.told(), [0; 0], "and folds under a second press");

    let kept = |waits: &Waits| waits.cx.host().kept::<bool>("shape/waits-unfolded");
    assert_eq!(kept(&waits), Some(true));
    let again = TestAppContext::new();
    again.host().share_store(&waits.cx.host());
    shared(&again, &Rc::new(Tree::default()));
    let mut again = Waits::on(again, vec![a_task(4)]);
    assert!(again.cx.has_text("1 thing waits on you"));
    assert_eq!(again.told(), [4], "it stands as it was left");
    again.press("waits-head");
    assert_eq!(kept(&again), None);
}

/// The film: the words of a folded question went at once while its Open and Decline stayed under it,
/// shown by a place that empties until it has closed.
#[test]
fn a_question_folds_with_its_words_and_its_buttons_in_the_one_height_of_its_row() {
    let asked = || vec![asks(APPROVALS, 1, None), a_task(2), a_task(3)];
    let mut under_a_finger = Waits::under_a_finger(asked());
    turned_to(&mut under_a_finger.cx, "desk");
    for mut waits in [Waits::of(asked()), under_a_finger] {
        waits.press("waits-head");
        let told = row(APPROVALS, 1);
        let holds = |waits: &Waits, row: &str| waits.cx.node(row).children().len();
        let answers = |waits: &Waits| (waits.stands("wait-open"), waits.stands("wait-clear"));
        assert_eq!((holds(&waits, &told), answers(&waits)), (2, (true, true)));

        waits.press(&head(APPROVALS, 1));
        assert_eq!((holds(&waits, &told), answers(&waits)), (1, (false, false)));

        for n in [&told, &row(TASK, 2), &row(TASK, 3)] {
            let motion = waits.cx.interactivity(n).motion.clone();
            let motion = motion.expect("a row moves");
            assert_eq!(motion.height, Some(design::FOLD));
            assert!(
                motion.enter.is_none(),
                "it stands at its height as the list opens round it"
            );
        }
    }
}

#[test]
fn new_code_tells_the_question_that_was_told_before_it_is_told_anything() {
    let mut waits = Waits::of(vec![a_task(1), a_task(2), asks(APPROVALS, 3, None)]);
    waits.press("waits-head");
    waits.press(&head(TASK, 2));
    let stood = waits.cx.texts();
    taken_over(&mut waits.cx);
    assert_eq!(waits.cx.texts(), stood);
    assert_eq!(waits.told(), [2], "a press on it answers what was read");
}

#[test]
fn one_press_answers_in_the_words_on_it_and_the_next_is_told() {
    let mut waits = Waits::of(vec![a_task(1), a_task(2), a_task(3)]);
    waits.press("waits-head");
    waits.press(&head(TASK, 2));
    waits.point(true);
    waits
        .cx
        .host()
        .handle::<NamedSubmit>(|_| Ok(applied(Vec::new())));
    waits.press(&format!("Answer “{YES}”"));
    let answer = Call {
        target: TASK.into(),
        body: vec![2, YES.len() as u8],
    };
    assert_eq!(waits.sent(), [answer]);
    assert!(
        waits.cx.has_text(&format!("You answered “{YES}”")),
        "{:?}",
        waits.cx.texts()
    );
    assert!(waits.cx.has_text("2 things wait on you"));
    assert_eq!(waits.told(), [3], "the one after it");

    waits.becomes(vec![a_task(1), a_task(3)]);
    assert!(waits.stands(&row(TASK, 2)), "nothing goes under a hand");
    waits.point(false);
    assert!(!waits.stands(&row(TASK, 2)));
    assert_eq!(waits.told(), [3]);
}

#[test]
fn one_press_lets_one_go_unanswered_and_tells_no_other_where_it_stood() {
    let mut under_a_finger = Waits::under_a_finger(vec![a_task(1), a_task(2), a_task(3)]);
    turned_to(&mut under_a_finger.cx, "desk");
    let at_a_pointer = Waits::of(vec![a_task(1), a_task(2), a_task(3)]);
    for (mut waits, is_pointed) in [(at_a_pointer, true), (under_a_finger, false)] {
        waits.press("waits-head");
        waits.press(&head(TASK, 2));
        if is_pointed {
            waits.point(true);
        }
        waits
            .cx
            .host()
            .handle::<NamedSubmit>(|_| Ok(applied(Vec::new())));
        assert!(waits.cx.has_text("Clear"));
        waits.press("wait-clear");
        assert_eq!(waits.sent(), [cleared(TASK, 2)]);
        assert!(
            !waits.stands(&row(TASK, 2)),
            "gone under the hand that did it"
        );
        assert!(waits.cx.has_text("2 things wait on you"));
        assert_eq!(waits.told(), [0; 0], "a second press answers nothing");

        if is_pointed {
            waits.point(false);
        }
        waits.becomes(vec![a_task(1), a_task(2)]);
        assert!(!waits.stands(&row(TASK, 2)), "read from before it landed");
        assert!(waits.cx.has_text("1 thing waits on you"));
        waits.becomes(vec![a_task(1)]);

        let (program, anew) = a_task(2);
        let at = Later(Some(ASKED_AT + 1));
        waits.becomes(vec![a_task(1), (program, PanelRow { at, ..anew })]);
        assert!(waits.cx.has_text("2 things wait on you"), "asked anew");
    }
}

#[test]
fn of_two_things_one_task_asked_at_once_letting_one_go_leaves_the_other() {
    let (program, first) = asks(TASK, 1, None);
    let clears = asks(TASK, 2, None).1.clears;
    let second = PanelRow {
        clears,
        ..first.clone()
    };
    let mut waits = Waits::of(vec![(program.clone(), first)]);
    waits
        .cx
        .host()
        .handle::<NamedSubmit>(|_| Ok(applied(Vec::new())));
    waits.press("waits-head");
    waits.press("wait-clear");
    waits.becomes(vec![(program, second)]);
    assert!(waits.cx.has_text("1 thing waits on you"));
    waits.press("wait-clear");
    assert_eq!(waits.sent(), [cleared(TASK, 1), cleared(TASK, 2)]);
}

#[test]
fn the_last_one_let_go_takes_the_line_with_it() {
    let mut waits = Waits::of(vec![a_task(1)]);
    waits.press("waits-head");
    waits.point(true);
    waits
        .cx
        .host()
        .handle::<NamedSubmit>(|_| Ok(applied(Vec::new())));
    waits.press("wait-clear");
    assert!(!waits.stands("waits-head"));
}

#[test]
fn what_is_refused_unanswered_says_so_and_what_goes_only_by_its_answer_has_no_such_press() {
    let (program, row) = asks(APPROVALS, 4, None);
    let clears = Later(None);
    let only_answered = (program, PanelRow { clears, ..row });
    let mut waits = Waits::of(vec![asks(APPROVALS, 3, None), only_answered]);
    waits
        .cx
        .host()
        .handle::<NamedSubmit>(|_| Ok(applied(Vec::new())));
    waits.press("waits-head");
    assert!(waits.cx.has_text("Decline"));
    waits.press("wait-clear");
    assert_eq!(waits.sent(), [cleared(APPROVALS, 3)]);
    waits.press(&format!("wait-{APPROVALS}/@{APPROVALS}/4/{ASKED_AT}/-head"));
    assert_eq!(waits.told(), [4]);
    assert!(!waits.stands("wait-clear"));
}

#[test]
fn while_one_press_on_it_is_out_no_other_is_taken_and_one_refused_says_why() {
    let mut waits = Waits::of(vec![a_task(1), a_task(2)]);
    waits.press("waits-head");
    waits.cx.host().never::<NamedSubmit>();
    waits.press("wait-clear");
    for press in ["wait-clear", "wait-answer"] {
        let taken = waits.cx.interactivity(press).on_click.is_some();
        assert!(!taken, "{press}");
    }
    waits.press(&head(TASK, 2));
    waits.cx.host().handle::<NamedSubmit>(|_| {
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 9,
            refusal: Error::new("stale", "it was asked anew"),
        })
    });
    waits.press("wait-clear");
    assert_eq!(waits.sent(), [cleared(TASK, 1), cleared(TASK, 2)]);
    assert!(waits.stands("wait-refused"));
    assert_eq!(waits.told(), [2]);
}

#[test]
fn a_refused_answer_says_why_and_can_be_given_again() {
    let mut waits = Waits::of(vec![a_task(1)]);
    waits.press("waits-head");
    waits.cx.host().handle::<NamedSubmit>(|_| {
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 9,
            refusal: Error::new("wrong_state", "it was answered elsewhere"),
        })
    });
    waits.press("wait-answer");
    let why = waits.cx.find("wait-refused").expect("why it was refused");
    let why = format!("{why:?}");
    assert!(why.contains("was answered elsewhere"), "{why}");
    assert_eq!(waits.told(), [1]);

    waits
        .cx
        .host()
        .handle::<NamedSubmit>(|_| Ok(applied(Vec::new())));
    waits.press("wait-answer");
    assert!(!waits.stands("wait-refused"));
    assert!(waits.cx.has_text("Nothing waits on you now"));
}

#[test]
fn what_is_read_first_is_only_opened_and_opens_where_it_is_answered() {
    let mut waits = Waits::of(vec![asks(APPROVALS, 3, None)]);
    waits.press("waits-head");
    assert!(!waits.stands("wait-answer"));
    waits.press("wait-open");
    assert_eq!(
        waits.cx.host().visited(LinkPlace::Here),
        ["duck://testnet-0a1b2c3d/@ducktape-industries/approvals/3"]
    );
}

#[test]
fn a_press_on_its_words_opens_it_as_open_does_and_neither_folds_nor_answers() {
    let waiting = || vec![a_task(1), asks(APPROVALS, 3, None)];
    let mut under_a_finger = Waits::under_a_finger(waiting());
    turned_to(&mut under_a_finger.cx, "desk");
    for mut waits in [Waits::of(waiting()), under_a_finger] {
        waits.cx.host().never::<NamedSubmit>();
        waits.press("waits-head");
        waits.press("wait-said");
        assert_eq!(waits.told(), [1]);
        assert!(waits.sent().is_empty());

        waits.press("wait-answer");
        waits.press("wait-said");
        assert_eq!(waits.sent().len(), 1, "while its answer is on the way too");

        waits.press(&head(APPROVALS, 3));
        waits.press("wait-said");
        assert_eq!(waits.told(), [3]);
        let opened = [(TASK, 1), (TASK, 1), (APPROVALS, 3)]
            .map(|(program, n)| format!("duck://testnet-0a1b2c3d/@{program}/{n}"));
        assert_eq!(waits.cx.host().visited(LinkPlace::Here), opened);
    }
}

#[test]
fn words_that_lead_nowhere_take_no_press() {
    let (program, row) = a_task(1);
    let mut waits = Waits::of(vec![(program, PanelRow { link: None, ..row })]);
    waits.press("waits-head");
    assert_eq!(waits.told(), [1]);
    assert!(!waits.stands("wait-open"));
    assert!(waits.cx.interactivity("wait-said").on_click.is_none());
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
fn an_answer_its_asker_changed_is_shown_before_a_press_gives_it() {
    let mut waits = Waits::of(vec![a_task(1), a_task(2)]);
    waits.press("waits-head");
    waits.becomes(vec![
        asks(TASK, 1, Some("No, leave it")),
        asks(TASK, 2, Some("No, leave it")),
    ]);
    assert!(!waits.stands("wait-answer"));
    waits.press("wait-changed");
    assert!(waits.cx.has_text("No, leave it"));
    assert!(waits.sent().is_empty());

    waits
        .cx
        .host()
        .handle::<NamedSubmit>(|_| Ok(applied(Vec::new())));
    waits.press("wait-answer");
    waits.press("Answer “No, leave it”");
    let bodies: Vec<_> = waits.sent().into_iter().map(|call| call.body).collect();
    assert_eq!(
        bodies,
        [vec![1, 12], vec![2, 12]],
        "the one nobody was reading is told as it reads now"
    );
}

#[test]
fn under_a_finger_it_stands_in_desk_alone_and_answers_there() {
    let mut waits = Waits::under_a_finger(vec![a_task(1), a_task(2)]);
    turned_to(&mut waits.cx, "workspace");
    assert!(!waits.stands("waits-head"));
    turned_to(&mut waits.cx, "desk");
    tap(&mut waits.cx, "waits-head");
    assert_eq!(waits.told(), [1]);
    waits
        .cx
        .host()
        .handle::<NamedSubmit>(|_| Ok(applied(Vec::new())));
    waits.press("wait-answer");
    waits.becomes(vec![a_task(2)]);
    assert!(waits.cx.has_text("1 thing waits on you"));
    assert_eq!(waits.told(), [2]);
}

#[test]
fn what_waits_on_one_account_is_not_shown_to_the_next() {
    let mut waits = Waits::of(vec![a_task(1)]);
    waits.press("waits-head");
    let session = waits.cx.host().stream::<HostSession>();
    session.send(session_of(READER + 1));
    waits.cx.run_until_parked();
    assert!(!waits.stands("waits-head"), "{:?}", waits.cx.texts());
}

#[test]
fn what_waits_is_said_in_korean() {
    let mut waits = Waits::of(vec![a_task(1), a_task(2)]);
    waits.cx.simulate_locale(&["ko-KR"]);
    waits.press("waits-head");
    assert!(waits.cx.has_text("내 답을 기다리는 일 2개"));
    waits
        .cx
        .host()
        .handle::<NamedSubmit>(|_| Ok(applied(Vec::new())));
    waits.point(true);
    waits.press("wait-answer");
    let given = ["Title", "Question", "whole", "tech", "Yes", "go", "ahead"];
    assert_eq!(waits.cx.left_in_english(&given), [""; 0]);
}

#[test]
fn unfolded_it_takes_its_room_from_desk_which_leaves_the_list_three_rows() {
    let row = view::design::POINTER.row;
    for (state, left) in [("column-folded", 0.), ("column", 3.)] {
        let mut cx = drawn(state);
        let gives_way = |key: &str| cx.style(key).flex_shrink.unwrap();
        assert!(
            gives_way("sidebar-desk-group") >= 1000. * gives_way("waits"),
            "{state}: Desk gives way before what waits does"
        );
        assert_eq!(
            cx.style("sidebar-under-desk").flex_basis,
            Some(view::Rems(row.0 * left).into()),
            "{state}"
        );

        cx.simulate_resize(300., 800.);
        cx.simulate_bounds("sidebar-desk-drawn", (0., 200.), (300., 300.));
        cx.simulate_bounds("sidebar-desk-head-drawn", (0., 208.), (300., 28.));
        cx.simulate_bounds("sidebar-modes-drawn", (0., 508.), (300., 40.));
        cx.simulate_drag("sidebar-desk-edge", 0., 800.);
        let most = 800. - 200. - 48. - left * f32::from(row.to_pixels(cx.rem_size()));
        assert_eq!(
            cx.style("sidebar-desk-group").size.height,
            Some(view::px(most).into()),
            "{state}: a drag takes Desk no further than what it leaves"
        );
    }
}

/// The canvas `asks-in-sidebar.grida` as the view draws it: folded, told, answered, and one that is
/// only opened.
pub(super) fn drawn(state: &str) -> TestAppContext {
    const MINUTE: u64 = 60_000;
    const NOW: u64 = 6_000 * MINUTE;
    const APPS: [(&str, &str, view::Tint); 4] = [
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
    const SEAT: &str = "Give the new validator its seat";
    let asked = |(program, row): (String, PanelRow), minutes: u64, title: &str, said: &str| {
        let row = PanelRow {
            text: title.into(),
            line: Later(said.into()),
            at: Later(Some(NOW - minutes * MINUTE)),
            ..row
        };
        (program, row)
    };
    let waiting = vec![
        asked(
            asks(TASK, 1, Some("Yes, go ahead with these screens")),
            0,
            "Take your own computer out of the network from any device",
            "The code is written and waits its turn to merge. The drawing of the app’s screens is up. \
             Shall I go ahead with them as drawn?",
        ),
        asked(
            asks(TASK, 2, Some("Yes, ship this screen as it is")),
            7,
            "Find people on other networks by name and open a chat with them",
            "Open profile on the name of someone from another network says “No account” today. Shall \
             I ship the After screen in its place?",
        ),
        asked(
            asks(APPROVALS, 3, None),
            60,
            SEAT,
            "It has run for three weeks without missing a block. Until it votes, the network stops \
             when one computer does. Another vote takes it back.",
        ),
        asked(
            asks(TASK, 4, Some("Build it")),
            600,
            "One computer votes by default, six start together with one vote",
            "May I add a vote that seats five computers at once?",
        ),
    ];

    let mut cx = TestAppContext::new();
    shared(&cx, &Rc::new(Tree::default()));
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
    if state.ends_with("folded") {
        assert!(waits.cx.has_text("4 things wait on you"));
        return waits.cx;
    }
    waits.press("waits-head");
    waits.cx.host().stream::<ChainHeads>().send(Head {
        height: 1,
        time: NOW,
        ..Head::default()
    });
    waits.cx.run_until_parked();
    if state.ends_with("opened") {
        waits.press(SEAT);
        assert!(!waits.stands("wait-answer"));
    }
    if state.ends_with("answered") {
        waits.point(true);
        waits
            .cx
            .host()
            .handle::<NamedSubmit>(|_| Ok(applied(Vec::new())));
        waits.press("wait-answer");
        assert!(waits.cx.has_text("3 things wait on you"));
    }
    waits.cx
}
