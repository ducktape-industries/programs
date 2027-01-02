//! The requests listed by notifications: reading, answering, clearing and going to their source.
use super::*;
use abi::open::{Later, Open};
use notifier_trait::{PanelClear, PanelMark, PanelPress, PanelRow, Unanswered};
use view::host::Error;
use view::methods::{Call, NamedSubmit, Submitted};
use view::testing::{Standings, applied};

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

fn action(program: &str, n: u64, what: &str) -> String {
    format!("{}-{what}", row(program, n))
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
    fn of(waiting: Vec<(String, PanelRow)>) -> Self {
        Self::on(&ada_at_three_things(), waiting)
    }
    fn on(net: &Net, waiting: Vec<(String, PanelRow)>) -> Self {
        let cx = TestAppContext::new();
        net.serve(&cx);
        Self::show(cx, waiting)
    }
    fn show(cx: TestAppContext, waiting: Vec<(String, PanelRow)>) -> Self {
        cx.host().fills(tasks_trait::NAME, None);
        let node = cx.host().stand::<notifications_trait::Asked>();
        let asks = Rc::new(RefCell::new(waiting));
        let mut waits = Self { cx, asks, node };
        waits.answers();
        waits.cx = folded(waits.cx);
        waits
    }
    fn under_a_finger(waiting: Vec<(String, PanelRow)>) -> Self {
        let mut waits = Self::of(waiting);
        waits.cx.simulate_touch(true);
        waits.cx.simulate_resize(390., 844.);
        waits.cx.run_until_parked();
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
                other => panic!("Now asked of the notices {other:?}"),
            });
    }

    fn press(&mut self, name: &str) {
        self.cx.simulate_click(name);
        self.cx.run_until_parked();
    }

    fn point(&mut self, is_over: bool) {
        self.cx.simulate_hover("now-panel", is_over);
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

    fn measure(&mut self, n: u64, height: f32) {
        self.cx
            .simulate_bounds(&action(TASK, n, "size"), (0., 0.), (300., height));
        self.cx.run_until_parked();
    }

    fn told(&self) -> Vec<u64> {
        let Some(rows) = self.cx.find("waits-rows") else {
            return vec![];
        };
        let keys = rows.children().iter().filter_map(|node| node.key());
        let bodies = keys
            .map(|key| format!("{key}-said"))
            .filter(|key| self.stands(key));
        let words: Vec<_> = bodies.flat_map(|key| texts_in(&self.cx, &key)).collect();
        (1..10).filter(|n| words.contains(&question(*n))).collect()
    }
}

#[test]
fn a_late_first_list_of_asks_counts_toward_room_and_a_later_ask_does_not_fold_history() {
    let cx = TestAppContext::new();
    ada_at_three_things().serve(&cx);
    cx.host().never::<Asked<notifications_trait::Asked>>();
    let node = cx.host().stand::<notifications_trait::Asked>();
    let asks = Rc::new(RefCell::new(vec![a_task(1)]));
    let mut waits = Waits {
        cx: folded(cx),
        asks,
        node,
    };
    assert!(!waits.stands("now-history-pane"));
    waits.answers();
    waits
        .cx
        .host()
        .answer_held::<Asked<notifications_trait::Asked>>();
    waits.cx.run_until_parked();
    measure_history(&mut waits.cx, 1, 360., 900., 400.);
    assert!(!at_rest(&waits.cx).is_empty());
    waits.becomes(vec![a_task(1)]);
    assert!(
        waits.stands("now-through-heading-1"),
        "the same asks read again"
    );
    waits.becomes((1..=20).map(a_task).collect());
    assert!(waits.stands(&head(TASK, 2)));
    assert!(!waits.stands("now-through-heading-1"));
    assert!(!at_rest(&waits.cx).is_empty());
}

#[test]
fn a_slim_request_comes_first_and_only_an_open_question_can_be_answered() {
    let mut waits = Waits::of(vec![a_task(1), asks(APPROVALS, 3, None)]);
    let answer = action(TASK, 1, "answer");
    waits.measure(1, 52.);
    assert!(waits.stands(&answer));
    waits.cx.simulate_resize(275., 800.);
    waits.cx.simulate_locale(&["ko-KR"]);
    waits.cx.run_until_parked();
    assert!(waits.cx.has_text("답할 요청 2건"));
    let keys = line_keys(waits.cx.node("now-lines"));
    assert_eq!(keys.first().copied(), Some("now-panel"));
    let title = head(TASK, 1);
    let folded = texts_in(&waits.cx, &title);
    assert!(folded.contains(&"Title 1".to_owned()));
    assert!(!folded.contains(&question(1)));
    assert!(!waits.stands(&answer));
    assert!(!waits.stands(&action(TASK, 1, "size")));
    let open = action(APPROVALS, 3, "open");
    assert!(!waits.stands(&open));
    waits.press(&head(APPROVALS, 3));
    assert!(waits.stands(&open));
    waits.press(&title);
    for width in [200., 240., 319., 320., 559., 560., 275.] {
        waits.cx.simulate_resize(width, 800.);
        waits.cx.run_until_parked();
        assert_eq!(waits.told(), [1]);
        assert_eq!(waits.cx.interactivity(&title).aria.expanded, Some(true));
        assert!(waits.stands(&answer));
    }
    waits.press(&title);
    assert!(!waits.stands(&answer));
    assert!(waits.sent().is_empty());
}

#[test]
fn at_the_largest_letters_a_slim_requests_words_go_under_its_face() {
    let mut waits = Waits::of(vec![a_task(1)]);
    let title = head(TASK, 1);
    let words = "Title 1".to_owned();
    waits.cx.simulate_resize(275., 800.);
    waits.cx.run_until_parked();
    assert!(waits.cx.cut().contains(&words));
    // The app hands a view its pane's width over the text's scale: 200 px in letters 53/17 as large.
    waits.cx.simulate_resize(200. * 17. / 53., 270.);
    waits.cx.run_until_parked();
    let wraps = Some(view::wire::gpui::FlexWrap::Wrap);
    assert_eq!(waits.cx.style(&title).flex_wrap, wraps);
    assert!(!waits.cx.cut().contains(&words));
    assert!(waits.cx.has_text(&words));
}

#[test]
fn folding_a_slim_row_keeps_the_answer_in_flight_and_the_reason_for_a_refusal() {
    let mut waits = Waits::of((1..=50).map(a_task).collect());
    waits.cx.simulate_resize(200., 800.);
    waits.cx.simulate_rem_size(13. * 53. / 17.);
    waits.cx.run_until_parked();
    waits.cx.host().never::<NamedSubmit>();
    waits.press(&head(TASK, 1));
    waits.press(&action(TASK, 1, "answer"));
    waits.press(&head(TASK, 2));
    assert!(waits.stands(&action(TASK, 1, "sending")));
    assert!(!waits.stands(&action(TASK, 1, "answer")));
    waits.cx.host().handle::<NamedSubmit>(|_| {
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 9,
            refusal: Error::new("stale", "it was asked anew"),
        })
    });
    waits.press(&action(TASK, 2, "answer"));
    waits.press(&head(TASK, 2));
    assert!(waits.stands(&action(TASK, 2, "refused")));
    assert_eq!(waits.sent().len(), 2);
    waits.press(&head(TASK, 2));
    waits
        .cx
        .host()
        .handle::<NamedSubmit>(|_| Ok(applied(Vec::new())));
    waits.press(&action(TASK, 2, "answer"));
    assert!(!waits.stands(&action(TASK, 2, "refused")));
    assert_eq!(waits.sent().len(), 3);
}

#[test]
fn every_request_shows_its_title_and_question_before_it_is_opened() {
    for (touch, width) in [(false, 1100.), (false, 320.), (true, 390.)] {
        let mut waits = Waits::of(vec![asks(APPROVALS, 3, None), a_task(1)]);
        waits.cx.simulate_touch(touch);
        waits.cx.simulate_resize(width, 844.);
        waits.cx.run_until_parked();
        assert!(waits.cx.has_text("2 things wait on you"));
        let keys: Vec<_> = waits
            .cx
            .node("waits-rows")
            .children()
            .iter()
            .filter_map(|node| node.key())
            .collect();
        assert_eq!(keys, [row(APPROVALS, 3), row(TASK, 1)]);
        for (program, n) in [(APPROVALS, 3), (TASK, 1)] {
            let key = head(program, n);
            let words = texts_in(&waits.cx, &key);
            assert!(words.contains(&format!("Title {n}")) && words.contains(&question(n)));
            assert_eq!(waits.cx.interactivity(&key).aria.expanded, Some(false));
            waits.press(&key);
            assert_eq!(waits.told(), [n]);
            waits.press(&key);
            assert!(!waits.stands(&action(program, n, "said")));
        }
        waits.cx.simulate_locale(&["ko-KR"]);
        waits.cx.run_until_parked();
        assert!(waits.cx.has_text("답할 요청 2건"));
    }
}

#[test]
fn a_removed_question_cannot_be_sent_from_the_held_list() {
    let mut waits = Waits::of(vec![a_task(1)]);
    waits.point(true);
    waits.press(&head(TASK, 1));
    waits.becomes(vec![a_task(2)]);
    assert!(!waits.stands(&action(TASK, 1, "answer")));
    assert!(!waits.stands(&action(TASK, 1, "clear")));
    assert!(!waits.stands(&head(TASK, 2)));
    waits.press(&action(TASK, 1, "changed"));
    assert!(waits.sent().is_empty());
    waits.point(false);
    assert!(waits.stands(&head(TASK, 2)));
}

#[test]
fn one_press_answers_in_the_words_on_it_and_does_not_move_the_next_question() {
    let mut waits = Waits::of(vec![a_task(1), a_task(2), a_task(3)]);
    for n in 1..=3 {
        waits.measure(n, 56.);
        assert!(waits.stands(&action(TASK, n, "answer")));
    }
    waits.point(true);
    waits
        .cx
        .host()
        .handle::<NamedSubmit>(|_| Ok(applied(Vec::new())));
    waits.press(&action(TASK, 2, "answer"));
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
    assert!(waits.told().is_empty());
    assert!(waits.stands(&action(TASK, 2, "receipt")));
    assert!(!waits.stands(&action(TASK, 2, "answer")));
    assert!(waits.stands(&action(TASK, 3, "answer")));

    waits.becomes(vec![a_task(1), a_task(3)]);
    assert!(waits.stands(&row(TASK, 2)), "nothing goes under a hand");
    waits.point(false);
    assert!(!waits.stands(&row(TASK, 2)));
    assert!(waits.told().is_empty());
}

#[test]
fn one_press_lets_one_go_unanswered_and_tells_no_other_where_it_stood() {
    let under_a_finger = Waits::under_a_finger(vec![a_task(1), a_task(2), a_task(3)]);
    let at_a_pointer = Waits::of(vec![a_task(1), a_task(2), a_task(3)]);
    for (mut waits, is_pointed) in [(at_a_pointer, true), (under_a_finger, false)] {
        waits.press(&head(TASK, 2));
        if is_pointed {
            waits.point(true);
        }
        waits
            .cx
            .host()
            .handle::<NamedSubmit>(|_| Ok(applied(Vec::new())));
        assert!(waits.cx.has_text("Clear"));
        waits.press(&action(TASK, 2, "clear"));
        assert_eq!(waits.sent(), [cleared(TASK, 2)]);
        assert!(waits.stands(&action(TASK, 2, "receipt")));
        assert!(waits.cx.has_text("Cleared"));
        assert!(!waits.stands(&action(TASK, 2, "answer")));
        assert!(waits.cx.has_text("2 things wait on you"));
        assert_eq!(waits.told(), [2], "nothing moved under the hand");

        if is_pointed {
            waits.point(false);
        } else {
            waits.cx.simulate_press(&head(TASK, 1));
            waits.cx.run_until_parked();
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
    waits.press(&head(TASK, 1));
    waits.press(&action(TASK, 1, "clear"));
    waits.becomes(vec![(program, second)]);
    waits.press(&format!("wait-{TASK}/@{TASK}/1/{ASKED_AT}/0002-head"));
    assert!(waits.cx.has_text("1 thing waits on you"));
    waits.press(&format!("wait-{TASK}/@{TASK}/1/{ASKED_AT}/0002-clear"));
    assert_eq!(waits.sent(), [cleared(TASK, 1), cleared(TASK, 2)]);
}

#[test]
fn a_hand_on_the_questions_keeps_the_first_work_that_arrives_under_it() {
    let net = ada_at_three_things();
    let cx = TestAppContext::new();
    net.serve(&cx);
    cx.host().never::<Asked<agents_trait::Asked>>();
    let mut waits = Waits::show(cx, vec![a_task(1)]);
    assert!(waits.stands("now-reading"));
    waits.point(true);
    waits.becomes(vec![a_task(2), a_task(1)]);
    assert!(!waits.stands(&head(TASK, 2)));

    net.serve_agents(&waits.cx);
    waits.cx.host().answer_held::<Asked<agents_trait::Asked>>();
    waits.cx.run_until_parked();
    assert_eq!(rows(&waits.cx)[0], [ADA]);
    assert!(waits.stands("now-hand-11"));
    net.begins(work(91, HAL, "A new room"));
    work_moves(&mut waits.cx);
    assert_eq!(rows(&waits.cx)[0], [ADA]);
    assert!(!waits.stands(&head(TASK, 2)));
    waits.point(false);
    assert!(rows(&waits.cx)[0].contains(&HAL));
    assert!(waits.stands(&head(TASK, 2)));
}

/// Seen at once under the spinner, the requests were pushed down as whoever works or sleeps came to
/// stand over them.
#[test]
fn what_stands_under_the_faces_is_first_seen_where_it_stays() {
    let net = ada_at_three_things();
    let cx = TestAppContext::new();
    net.serve(&cx);
    cx.host().never::<Asked<agents_trait::Asked>>();
    let mut waits = Waits::show(cx, vec![a_task(1)]);
    let below = ["now-panel", "now-rule", "now-history"];
    assert!(waits.stands("now-reading"));
    assert_eq!(below.map(|key| is_hidden(&waits.cx, key)), [true; 3]);

    net.serve_agents(&waits.cx);
    waits.cx.host().answer_held::<Asked<agents_trait::Asked>>();
    waits.cx.run_until_parked();
    assert!(!waits.stands("now-reading"));
    assert_eq!(rows(&waits.cx)[0], [ADA]);
    assert_eq!(below.map(|key| is_hidden(&waits.cx, key)), [false; 3]);
}

#[test]
fn lines_that_come_later_wait_for_their_names_and_take_nothing_back() {
    let net = ada_at_three_things();
    let cx = TestAppContext::new();
    net.serve(&cx);
    cx.host().never::<Asked<subscriptions_trait::Asked>>();
    let mut waits = Waits::show(cx, vec![a_task(1)]);
    let below = ["now-panel", "now-rule", "now-history"];
    assert_eq!(rows(&waits.cx)[0], [ADA]);
    assert_eq!(below.map(|key| is_hidden(&waits.cx, key)), [false; 3]);

    serve(&waits.cx, &net.kept);
    names_wait(&waits.cx, None);
    let host = waits.cx.host();
    host.answer_held::<Asked<subscriptions_trait::Asked>>();
    waits.cx.run_until_parked();
    assert_eq!(rows(&waits.cx)[0], [ADA]);
    assert_eq!(below.map(|key| is_hidden(&waits.cx, key)), [false; 3]);

    waits.press("now-history");
    assert!(
        waits_for_its_name(&waits.cx, CLO),
        "the line waits by itself"
    );
    assert_eq!(rows(&waits.cx)[0], [ADA]);
}

#[test]
fn recent_activity_tried_again_says_it_reads_and_leaves_the_rest_standing() {
    let net = Net::of(a_busy_network());
    let cx = TestAppContext::new();
    net.serve(&cx);
    cx.host()
        .refuse::<Asked<subscriptions_trait::Asked>>("busy", "not at the moment");
    let mut waits = Waits::show(cx, vec![a_task(1)]);
    let below = ["now-panel", "now-rule", "now-history"];
    waits.press("now-history");
    waits.cx.host().never::<Asked<subscriptions_trait::Asked>>();
    waits.press("now-retry");
    assert_eq!(below.map(|key| is_hidden(&waits.cx, key)), [false; 3]);
    assert!(!waits.stands("now-reading"));
    assert!(waits.stands("now-rest-reading"), "under the fold");
}

fn is_hidden(cx: &TestAppContext, key: &str) -> bool {
    let hidden = Some(view::wire::gpui::Visibility::Hidden);
    let style = cx.node(key).style().map(|style| &cx.styles()[style]);
    style.is_some_and(|style| style.visibility == hidden)
}

#[test]
fn leaving_the_keys_on_a_request_does_not_stop_work_or_requests_from_moving() {
    let net = ada_at_three_things();
    let mut waits = Waits::on(&net, vec![a_task(1)]);
    let key = head(TASK, 1);
    waits.point(true);
    waits.cx.simulate_focus(&key);
    waits.press(&key);
    waits.point(false);
    assert_eq!(
        waits.cx.focused().and_then(|node| node.key()),
        Some(key.as_str())
    );
    for ended in [10, 11, 12] {
        net.ends(ended);
    }
    net.begins(work(91, HAL, "A new room"));
    work_moves(&mut waits.cx);
    waits.becomes(vec![a_task(2), a_task(1)]);
    assert_eq!(rows(&waits.cx)[0], [HAL]);
    assert!(waits.stands(&head(TASK, 2)));
    assert_eq!(waits.told(), [1]);
}

#[test]
fn clearing_the_last_request_without_a_tasks_program_leaves_room_for_the_next() {
    let mut waits = Waits::of(vec![a_task(1)]);
    waits.press(&head(TASK, 1));
    waits.point(true);
    waits
        .cx
        .host()
        .handle::<NamedSubmit>(|_| Ok(applied(Vec::new())));
    waits.press(&action(TASK, 1, "clear"));
    assert!(waits.stands(&action(TASK, 1, "receipt")));
    waits.point(false);
    assert!(!waits.stands("waits-head"));
    assert!(!waits.stands("now-panel"));
    waits.becomes(vec![a_task(2)]);
    assert!(waits.stands(&head(TASK, 2)));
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
    waits.press(&head(APPROVALS, 3));
    assert!(waits.cx.has_text("Decline"));
    waits.press(&action(APPROVALS, 3, "clear"));
    assert_eq!(waits.sent(), [cleared(APPROVALS, 3)]);
    waits.press(&format!("wait-{APPROVALS}/@{APPROVALS}/4/{ASKED_AT}/-head"));
    assert_eq!(waits.told(), [4]);
    assert!(!waits.stands(&format!(
        "wait-{APPROVALS}/@{APPROVALS}/4/{ASKED_AT}/-clear"
    )));
}

#[test]
fn while_one_press_on_it_is_out_no_other_is_taken_and_one_refused_says_why() {
    let mut waits = Waits::of(vec![a_task(1), a_task(2)]);
    waits.press(&head(TASK, 1));
    waits.cx.host().never::<NamedSubmit>();
    waits.press(&action(TASK, 1, "clear"));
    for press in ["clear", "answer"] {
        let taken = waits
            .cx
            .interactivity(&action(TASK, 1, press))
            .on_click
            .is_some();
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
    waits.press(&action(TASK, 2, "clear"));
    assert_eq!(waits.sent(), [cleared(TASK, 1), cleared(TASK, 2)]);
    assert!(waits.stands(&action(TASK, 2, "refused")));
    assert_eq!(waits.told(), [2]);
}

#[test]
fn a_refused_answer_says_why_and_can_be_given_again() {
    let mut waits = Waits::of(vec![a_task(1)]);
    waits.press(&head(TASK, 1));
    waits.cx.host().handle::<NamedSubmit>(|_| {
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 9,
            refusal: Error::new("wrong_state", "it was answered elsewhere"),
        })
    });
    waits.press(&action(TASK, 1, "answer"));
    let why = waits
        .cx
        .find(&action(TASK, 1, "refused"))
        .expect("why it was refused");
    let why = format!("{why:?}");
    assert!(why.contains("was answered elsewhere"), "{why}");
    assert_eq!(waits.told(), [1]);

    waits
        .cx
        .host()
        .handle::<NamedSubmit>(|_| Ok(applied(Vec::new())));
    waits.press(&action(TASK, 1, "answer"));
    assert!(!waits.stands(&action(TASK, 1, "refused")));
    assert!(waits.cx.has_text("Nothing waits on you now"));
}

#[test]
fn what_is_read_first_is_only_opened_and_opens_where_it_is_answered() {
    let mut waits = Waits::of(vec![asks(APPROVALS, 3, None)]);
    waits.press(&head(APPROVALS, 3));
    assert!(!waits.stands(&action(APPROVALS, 3, "answer")));
    waits.press(&action(APPROVALS, 3, "open"));
    assert_eq!(
        waits.cx.host().visited(LinkPlace::Beside),
        ["duck://testnet-0a1b2c3d/@ducktape-industries/approvals/3"]
    );
}

#[test]
fn a_press_on_its_words_opens_it_as_open_does_and_neither_folds_nor_answers() {
    let waiting = || vec![a_task(1), asks(APPROVALS, 3, None)];
    let under_a_finger = Waits::under_a_finger(waiting());
    for mut waits in [Waits::of(waiting()), under_a_finger] {
        waits.cx.host().never::<NamedSubmit>();
        waits.press(&head(TASK, 1));
        waits.press(&action(TASK, 1, "said"));
        assert_eq!(waits.told(), [1]);
        assert!(waits.sent().is_empty());

        waits.press(&action(TASK, 1, "answer"));
        waits.press(&action(TASK, 1, "said"));
        assert_eq!(waits.sent().len(), 1, "while its answer is on the way too");

        waits.press(&head(APPROVALS, 3));
        waits.press(&action(APPROVALS, 3, "said"));
        assert_eq!(waits.told(), [3]);
        let opened = [(TASK, 1), (TASK, 1), (APPROVALS, 3)]
            .map(|(program, n)| format!("duck://testnet-0a1b2c3d/@{program}/{n}"));
        assert_eq!(waits.cx.host().visited(LinkPlace::Beside), opened);
    }
}

#[test]
fn words_that_lead_nowhere_take_no_press() {
    let (program, row) = a_task(1);
    let mut waits = Waits::of(vec![(program, PanelRow { link: None, ..row })]);
    waits.press(&format!("wait-{TASK}/Title 1/{ASKED_AT}/0001-head"));
    assert_eq!(waits.told(), [1]);
    assert!(!waits.stands(&format!("wait-{TASK}/Title 1/{ASKED_AT}/0001-open")));
    assert!(
        waits
            .cx
            .interactivity(&format!("wait-{TASK}/Title 1/{ASKED_AT}/0001-said"))
            .on_click
            .is_none()
    );
}
#[test]
fn an_answer_its_asker_changed_is_shown_before_a_press_gives_it() {
    let mut waits = Waits::of(vec![a_task(1), a_task(2)]);
    waits.press(&head(TASK, 1));
    waits.becomes(vec![
        asks(TASK, 1, Some("No, leave it")),
        asks(TASK, 2, Some("No, leave it")),
    ]);
    assert!(!waits.stands(&action(TASK, 1, "answer")));
    waits.press(&action(TASK, 1, "changed"));
    assert!(waits.cx.has_text("No, leave it"));
    assert!(waits.sent().is_empty());

    waits
        .cx
        .host()
        .handle::<NamedSubmit>(|_| Ok(applied(Vec::new())));
    waits.press(&action(TASK, 1, "answer"));
    assert!(waits.stands(&action(TASK, 2, "changed")));
    waits.press(&action(TASK, 2, "changed"));
    assert_eq!(waits.told(), [2]);
    waits.press("Answer “No, leave it”");
    let bodies: Vec<_> = waits.sent().into_iter().map(|call| call.body).collect();
    assert_eq!(
        bodies,
        [vec![1, 12], vec![2, 12]],
        "even a folded answer has to be read anew"
    );
}

#[test]
fn what_waits_on_one_account_is_not_shown_to_the_next() {
    let mut waits = Waits::of(vec![a_task(1)]);
    waits.press(&head(TASK, 1));
    let session = waits.cx.host().stream::<HostSession>();
    session.send(session_of(READER + 1));
    waits.cx.run_until_parked();
    assert!(!waits.stands("waits-head"), "{:?}", waits.cx.texts());
}

fn reveals_first(cx: &mut TestAppContext) -> bool {
    let reveal = format!("{:?}", view::wire::ListCommand::ScrollToRevealItem(0));
    let mut asked = false;
    loop {
        let report = cx.tick(Vec::new());
        asked |= format!("{:?}", cx.last_frame()).contains(&reveal);
        if !report.busy && report.requests == 0 {
            return asked;
        }
    }
}

const AT_REQUESTS: &str = "now/waits";

#[test]
fn the_count_and_see_all_share_one_item_and_only_the_count_scrolls_down() {
    let net = Net::of(a_busy_network());
    for agent in 100..113 {
        net.begins(work(agent, agent, "Checking a drawing"));
    }
    let mut waits = Waits::on(&net, (1..=5).map(a_task).collect());
    let cx = &mut waits.cx;
    cx.simulate_resize(826., 912.);
    cx.run_until_parked();
    let items = cx.host().stream::<WatchItemAsks>();
    for (ask, route) in [(1, NOW), (2, AT_REQUESTS), (3, "nowhere")] {
        items.send(view::methods::ItemAsk {
            ask,
            route: route.into(),
        });
    }
    cx.run_until_parked();
    let answers: Vec<_> = cx
        .host()
        .requests::<AnswerItem>()
        .into_iter()
        .map(|answer| (answer.ask, answer.item))
        .collect();
    assert_eq!(
        answers,
        [(1, NOW), (2, NOW), (3, "")].map(|(ask, item)| (ask, item.to_owned()))
    );
    let route = cx.host().stream::<HostRoute>();
    route.send(AT_REQUESTS.to_owned());
    assert!(reveals_first(cx));
    let shown = cx.host().requests::<HostShowing>();
    assert_eq!(shown, [NOW]);
    let state = cx.snapshot().unwrap();
    route.send(NOW.to_owned());
    assert!(!reveals_first(cx));
    let offsets: Vec<_> = cx
        .host()
        .requests::<view::methods::HostWidget>()
        .into_iter()
        .filter_map(|command| match command {
            view::wire::WidgetCommand::ScrollTo { target, x, y } => {
                (target.last()?.name()? == "now-scrolls").then_some((x, y))
            }
            _ => None,
        })
        .collect();
    assert_eq!(offsets, [(0., 0.)]);
    cx.restore::<Now>(&state).unwrap();
    cx.host().stream::<HostRoute>().send(shown[0].clone());
    assert!(!reveals_first(cx));
    assert_eq!(rows(cx)[0].len(), 13);
    assert!(cx.find("waits-head").is_some());
}

#[test]
fn a_link_brings_the_first_question_into_sight_each_time_and_a_new_question_does_not() {
    for (touch, width) in [(false, 1100.), (false, 320.), (true, 390.)] {
        let mut waits = Waits::of(vec![a_task(1)]);
        waits.cx.simulate_touch(touch);
        waits.cx.simulate_resize(width, 380.);
        waits.cx.run_until_parked();
        let route = waits.cx.host().stream::<HostRoute>();
        route.send(AT_REQUESTS.to_owned());
        assert!(reveals_first(&mut waits.cx));
        *waits.asks.borrow_mut() = vec![a_task(2), a_task(1)];
        waits.node.moved();
        assert!(!reveals_first(&mut waits.cx));
        route.send(AT_REQUESTS.to_owned());
        assert!(reveals_first(&mut waits.cx));
    }
}

#[test]
fn pressing_the_count_before_the_reader_is_known_waits_for_the_first_question() {
    let mut cx = TestAppContext::new();
    ada_at_three_things().serve(&cx);
    cx.host().handle::<Asked<notifications_trait::Asked>>(|_| {
        let (program, row) = a_task(1);
        Ok(notifications_trait::Reply::Asks(vec![(
            program,
            Open::of(&row),
        )]))
    });
    let route = cx.host().stream::<HostRoute>();
    let session = cx.host().stream::<HostSession>();
    cx.open::<Now>();
    route.send(AT_REQUESTS.to_owned());
    cx.run_until_parked();
    session.send(the_readers());
    assert!(reveals_first(&mut cx));
}

#[test]
fn a_link_to_nothing_here_says_so_over_what_now_shows() {
    for touch in [false, true] {
        let mut cx = opened(&ada_at_three_things());
        cx.simulate_touch(touch);
        cx.run_until_parked();
        cx.simulate_link_to_nothing("nowhere");
        assert_eq!(rows(&cx)[0], [ADA]);
    }
}

#[test]
fn when_asks_are_refused_the_other_sections_stand_and_the_reader_can_ask_again() {
    let mut waits = Waits::of(vec![a_task(1)]);
    waits
        .cx
        .host()
        .refuse::<Asked<notifications_trait::Asked>>("busy", "not at the moment");
    waits.node.moved();
    waits.cx.run_until_parked();
    assert!(waits.stands("now-history"));
    assert!(waits.stands(&format!("now-{ADA}")));
    assert!(!waits.stands(&head(TASK, 1)));
    waits.answers();
    waits.press("waits-retry");
    assert!(waits.stands(&head(TASK, 1)));
}

#[test]
fn the_whole_question_heads_the_row_and_only_a_whole_one_offers_an_answer() {
    let (program, mut asked) = a_task(1);
    asked.text = "Shall I share the drawing?".to_owned();
    asked.line = Later("The design\n\nThe first paragraph.\n\nThe second paragraph.".to_owned());
    let mut quiet = asks(TASK, 2, None);
    quiet.1.mark = PanelMark::Waits;
    let list = vec![(program, asked), quiet, asks(APPROVALS, 3, None)];
    for mut waits in [Waits::of(list.clone()), Waits::under_a_finger(list)] {
        let key = head(TASK, 1);
        let button = action(TASK, 1, "answer");
        let words = texts_in(&waits.cx, &key);
        assert!(words.contains(&"?".to_owned()));
        let at = |part: &str| words.iter().position(|word| word == part).unwrap();
        assert!(at("Shall I share the drawing?") < at("The design"));
        assert!(waits.cx.has_text("3 things wait on you"));
        assert!(!texts_in(&waits.cx, &head(TASK, 2)).contains(&"?".to_owned()));
        assert!(!waits.stands(&action(TASK, 2, "open")));
        assert!(waits.stands(&action(APPROVALS, 3, "open")));
        assert!(!waits.stands(&button));
        waits.measure(1, 0.);
        assert!(!waits.stands(&button));
        waits.measure(1, 52.);
        assert!(waits.stands(&button));
        assert!(!waits.stands(&action(TASK, 1, "clear")));
        waits.measure(1, 900.);
        assert!(!waits.stands(&button));
        waits.press(&key);
        assert_eq!(
            texts_in(&waits.cx, &action(TASK, 1, "said")),
            ["The first paragraph.", "The second paragraph."]
        );
        assert!(waits.stands(&button));
        assert!(waits.sent().is_empty());
        waits.press(&head(TASK, 2));
        assert!(waits.stands(&action(TASK, 2, "clear")));
        assert!(!waits.stands(&button));
    }
}

#[test]
fn a_change_to_the_question_alone_stops_the_press_even_when_it_is_folded() {
    let mut waits = Waits::under_a_finger(vec![a_task(1)]);
    let button = action(TASK, 1, "answer");
    waits.measure(1, 750.);
    assert!(!waits.stands(&button));
    waits.measure(1, 64.);
    assert!(waits.stands(&button));
    let mut changed = a_task(1);
    changed.1.line.0 = "Shall I publish it too?".into();
    waits.becomes(vec![changed]);
    assert!(!waits.stands(&button));
    assert!(waits.cx.has_text(&question(1)));
    waits.press(&action(TASK, 1, "changed"));
    assert!(waits.cx.has_text("Shall I publish it too?"));
    assert!(waits.stands(&button));
    waits.cx.simulate_clicks(&button, 2);
    waits.cx.simulate_clicks(&action(TASK, 1, "clear"), 2);
    waits.cx.run_until_parked();
    assert!(waits.sent().is_empty());
    waits.press(&head(TASK, 1));
    assert!(!waits.stands(&button));
    waits.measure(1, 64.);
    assert!(waits.stands(&button));
}

#[test]
fn a_reread_before_the_answer_returns_keeps_its_receipt_in_the_same_place() {
    let mut waits = Waits::under_a_finger(vec![a_task(1), a_task(2)]);
    waits.measure(1, 60.);
    waits.measure(2, 60.);
    let button = action(TASK, 1, "answer");
    waits.cx.host().never::<NamedSubmit>();
    waits.cx.simulate_press(&button);
    waits.cx.run_until_parked();
    waits.becomes(vec![a_task(2)]);
    assert_eq!(waits.sent().len(), 1);
    assert!(waits.stands(&button));
    assert!(waits.cx.interactivity(&button).on_click.is_none());
    waits
        .cx
        .host()
        .handle::<NamedSubmit>(|_| Ok(applied(Vec::new())));
    waits.cx.host().answer_held::<NamedSubmit>();
    waits.cx.run_until_parked();
    let rows = waits.cx.node("waits-rows").children();
    assert_eq!(rows[0].key(), Some(row(TASK, 1).as_str()));
    assert!(waits.stands(&action(TASK, 1, "receipt")));
    assert!(waits.stands(&action(TASK, 2, "answer")));
    assert!(waits.cx.has_text("1 thing waits on you"));
    assert_eq!(waits.sent().len(), 1);
}

#[test]
fn who_asks_never_gives_up_room_to_the_rest_of_the_line() {
    let waits = Waits::of(vec![a_task(1)]);
    let asker = waits.cx.node(&action(TASK, 1, "who"));
    let style = asker.style().map(|id| &waits.cx.styles()[id]);
    let style = style.expect("the asker's box is styled");
    assert_eq!(style.flex_shrink, Some(0.));
    // Where too long it is cut on one line. A `line_clamp` also cuts a name that just fits.
    let mut cut = div().truncate();
    assert_eq!(style.text.white_space, cut.style().text.white_space);
    assert_eq!(style.text.line_clamp, None);
}
