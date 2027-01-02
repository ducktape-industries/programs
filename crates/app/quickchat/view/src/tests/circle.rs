//! The circle that stands over every screen: called, pressed, folded, dragged and hidden, asked in and of
//! which agent, and holding the talks whose agents go on, with what it keeps for the next window.
use agents_trait::Which;
use agents_trait::mock::{Agents, Mark};
use conversation::frame::{Given, Ground, decode};
use view::methods::{PartRead, StoreChanges, StoreGet, WatchReadParts};
use view::testing::drawn_px;
use view::wire::ElementIdWire;
use view::wire::gpui::{DefiniteLength, Length, StyleRefinement};

use super::*;
use crate::circle::{Extent, HIDDEN, Place as Stood, RENEWED};

const CIRCLE: &str = "quickchat-circle";
const SEVEN: &str = "duck://example-0a1b2c3d/@ducktape-industries/quickchat/7";

const OPEN: &str = "quickchat-circle-open";
const GROUND: &str = "quickchat-circle-ground";
const WHOLE: &str = "quickchat-circle-whole";
const ACROSS: &str = "quickchat-circle-edge-across";
const DOWN: &str = "quickchat-circle-edge-down";
const CORNER: &str = "quickchat-circle-edge-corner";
const CLOSE: &str = "quickchat-circle-close";
const WHOM: &str = "quickchat-circle-whom";
const BAR: &str = "quickchat-circle-bar";
const BY_NAME: &str = "quickchat-circle-name-grip";
const STOPPED: &str = "quickchat-circle-stopped";
const CHIEF: &str = "quickchat-agent-17";
const BESIDE_SEVEN: &str = "quickchat-circle-other-7";
const NOT_SENT: &str = "quickchat-circle-not-sent";
const ASKED: &str = "quickchat-circle-other-question";
const QUESTION: &str = "why is it slow?";
const WHY: &str = "tech takes no questions";

/// Quickchats 7 and 8, which of them the reader has going, whose agents are at work, and what was said in
/// them.
#[derive(Default)]
struct Talks {
    held: Held,
    next: Cell<u64>,
    askable: Vec<(u64, &'static str)>,
    going: RefCell<Vec<u64>>,
    at_work: RefCell<Vec<u64>>,
    said: RefCell<Vec<(u64, u64, &'static str)>>,
}

impl Talks {
    fn two() -> Rc<Self> {
        Self::with(vec![(TECH, "tech"), (17, "chief")])
    }

    fn with(askable: Vec<(u64, &'static str)>) -> Rc<Self> {
        Rc::new(Talks {
            held: two_named(),
            next: Cell::new(9),
            askable,
            ..Talks::default()
        })
    }

    fn going(talks: &[u64]) -> Rc<Self> {
        let two = Self::two();
        two.goes_on(talks);
        two
    }

    fn goes_on(&self, talks: &[u64]) {
        self.going.replace(talks.to_vec());
    }

    fn going_with(&self, agent: u64) -> Option<QuickchatRow> {
        let (held, going) = (self.held.borrow(), self.going.borrow());
        let mut goes_on = (held.iter()).filter(|row| going.contains(&row.id));
        goes_on.find(|row| row.agent == agent).cloned()
    }

    fn answers(&self, quickchat: u64, seq: u64, text: &'static str) {
        self.at_work
            .borrow_mut()
            .retain(|at_work| *at_work != quickchat);
        self.said.borrow_mut().insert(0, (quickchat, seq, text));
    }

    fn marks(&self, at: &messaging_trait::Address) -> Vec<Mark> {
        let at_work = self.at_work.borrow();
        let quickchat = at_work.iter().find(|id| id.to_string() == at.resource.id);
        let mark = quickchat.map(|quickchat| Mark {
            conversation: 100 + quickchat,
            agent: TECH,
            at: at.clone(),
            state: agents_trait::ActivityState::Preparing,
        });
        mark.into_iter().collect()
    }

    fn newest(&self, at: &messaging_trait::Address) -> Vec<messaging_trait::Message> {
        let said = self.said.borrow();
        let said = said
            .iter()
            .find(|(id, ..)| id.to_string() == at.resource.id);
        let row = said.map(|(quickchat, seq, text)| hit(*quickchat, *seq, text));
        row.into_iter().collect()
    }
}

fn accepts_opening(cx: &TestAppContext, talks: &Rc<Talks>, going_then: &'static [u64]) {
    let talks = talks.clone();
    cx.host().handle::<Submit<quickchat::Quickchat>>(move |op| {
        match op {
            quickchat::Op::Renew { .. } => talks.goes_on(going_then),
            quickchat::Op::GoOn { agent } => {
                if talks.going_with(agent).is_none() {
                    let mut held = talks.held.borrow_mut();
                    let id = talks.next.get();
                    talks.next.set(id + 1);
                    held.push(QuickchatRow {
                        agent,
                        ..quickchat(id, None)
                    });
                    talks.going.borrow_mut().push(id);
                }
            }
            other => panic!("not an opening or a renewal: {other:?}"),
        }
        Ok(view::testing::applied(Vec::new()))
    });
}

fn knows(cx: &TestAppContext, talks: &Rc<Talks>) {
    accepts_opening(cx, talks, &[]);
    cx.host()
        .stream::<WatchReadParts>()
        .hold(vec![PartRead::default()]);
    let read = talks.clone();
    cx.host()
        .handle::<Asked<quickchat::Quickchat>>(move |query| match query {
            Query::Going {
                account: ORTHORY,
                agent,
            } => Ok(Reply::Going(read.going_with(agent))),
            query => answer(&read.held, query),
        });
    let read = talks.clone();
    cx.host()
        .handle::<Asked<agents_trait::Asked>>(move |query| {
            let marks = match &query {
                agents_trait::Query::Askable { .. } => {
                    return Ok(agents_trait::Reply::Askable(askable(&read.askable)));
                }
                agents_trait::Query::At {
                    which: Which::At(at),
                    ..
                } => read.marks(at),
                _ => Vec::new(),
            };
            let agents = Agents {
                marks,
                ..Agents::default()
            };
            let answer = agents.answer(&query);
            Ok(answer.unwrap_or_else(|| panic!("unexpected question of agents: {query:?}")))
        });
    let read = talks.clone();
    cx.host()
        .handle::<Asked<messaging_trait::Asked>>(move |query| {
            Ok(match query {
                messaging_trait::Query::Messages { at, .. } => {
                    messaging_trait::Reply::Messages(messaging_trait::PageResponse {
                        height: 1,
                        items: read.newest(&at),
                        next: None,
                    })
                }
                messaging_trait::Query::Message { .. } => messaging_trait::Reply::Message(None),
                other => said_in_the_clear(&other)
                    .unwrap_or_else(|| panic!("unexpected conversations query: {other:?}")),
            })
        });
}

fn stands(talks: &Rc<Talks>, cx: TestAppContext, route: &str) -> TestAppContext {
    let here = OverAll::Here { calls: 0 };
    routed_where(here, cx, &talks.held, route, &[], |cx| {
        knows(cx, talks);
        cx.open::<Quickchats>();
    })
}

fn stands_anew(talks: &Rc<Talks>, before: &TestAppContext) -> TestAppContext {
    let cx = TestAppContext::new();
    cx.host().share_store(&before.host());
    stands(talks, cx, "")
}

fn calls(cx: &mut TestAppContext, calls: u32) {
    let here = OverAll::Here { calls };
    cx.host().stream::<WatchOverAll>().send(here);
    cx.run_until_parked();
}

fn presses(cx: &mut TestAppContext) {
    cx.simulate_release(CIRCLE);
    cx.run_until_parked();
}

fn leaves_the_list(cx: &mut TestAppContext) {
    cx.simulate_field_key("quickchat-agent-search", "escape");
    cx.run_until_parked();
}

fn folds(cx: &mut TestAppContext) {
    cx.simulate_focus(CIRCLE);
    cx.simulate_key_down(CIRCLE, "escape");
    cx.run_until_parked();
    assert!(cx.find(OPEN).is_none());
}

fn closes(cx: &mut TestAppContext) {
    cx.simulate_press_over(BAR, CLOSE);
    cx.run_until_parked();
    assert!(cx.find(OPEN).is_none());
}

fn presses_the_name(cx: &mut TestAppContext) {
    lets_go(cx, BY_NAME);
}

fn opens_the_list(cx: &mut TestAppContext) {
    presses_the_name(cx);
    cx.simulate_bounds("quickchat-agent-anchor", (1040., 700.), (60., 28.));
    cx.run_until_parked();
}

fn lists_the_agents(cx: &mut TestAppContext) {
    opens_the_list(cx);
    assert!(cx.find(CHIEF).is_some(), "{:?}", cx.texts());
}

fn picks(cx: &mut TestAppContext, choice: &str) {
    opens_the_list(cx);
    cx.simulate_click(choice);
    cx.run_until_parked();
}

fn moves(cx: &mut TestAppContext) {
    cx.host().stand::<agents_trait::Asked>().moved();
    cx.host().stand::<messaging_trait::Asked>().moved();
    cx.host().stand::<quickchat::Quickchat>().moved();
    cx.run_until_parked();
}

/// What was said so far came into view, in the circle or anywhere else the reader has it open.
fn is_read_to(cx: &mut TestAppContext, seq: u64) {
    let read = PartRead {
        read_to: Some(seq),
        ..PartRead::default()
    };
    cx.host().stream::<WatchReadParts>().hold(vec![read]);
    cx.run_until_parked();
}

fn renews(cx: &mut TestAppContext, talks: &Rc<Talks>, going_then: &'static [u64]) {
    accepts_opening(cx, talks, going_then);
    cx.simulate_click(RENEW);
    cx.run_until_parked();
    moves(cx);
}

fn recovering_question(cx: &TestAppContext) -> bool {
    cx.find("quickchat-draft").is_some()
}

fn talks_with(cx: &TestAppContext, quickchat: u64) -> Option<Given> {
    let talk = cx.find(&format!("quickchat-circle-talk-{quickchat}"))?;
    let view::wire::Node::Embed { given, .. } = talk else {
        panic!("the conversation is no embed: {talk:?}");
    };
    decode(given)
}

fn draws(cx: &TestAppContext, part: &str, rim: &str) -> bool {
    fn within(node: &view::wire::Node, rim: &str) -> bool {
        let is_it = match node.identity() {
            Some(ElementIdWire::Name(name) | ElementIdWire::NamedInteger(name, _)) => name == rim,
            _ => false,
        };
        is_it | node.children().iter().any(|child| within(child, rim))
    }
    within(cx.node(part), rim)
}

fn is_finished(cx: &TestAppContext, part: &str) -> bool {
    draws(cx, part, "finished-mark")
}

fn said_of(cx: &TestAppContext, part: &str) -> Option<String> {
    let says = cx.find(part)?.interactivity()?.aria.label.as_ref()?;
    Some(says.to_string())
}

/// Asks in the circle a question no answer comes to yet.
fn asks_and_waits(cx: &mut TestAppContext) {
    calls(cx, 1);
    cx.host()
        .handle::<HostRandom>(|bytes| Ok(vec![1; bytes as usize]));
    cx.host().never::<Submit<questions_trait::Asked>>();
    cx.simulate_input("quickchat-draft", QUESTION);
    cx.simulate_field_key("quickchat-draft", "enter");
    cx.run_until_parked();
}

fn is_refused(cx: &mut TestAppContext) {
    cx.host()
        .refuse::<Submit<questions_trait::Asked>>("unauthorized", WHY);
    cx.host().answer_held::<Submit<questions_trait::Asked>>();
    cx.run_until_parked();
}

#[test]
fn it_stands_folded_over_a_screen_and_lists_nothing() {
    let cx = stands(&Talks::two(), TestAppContext::new(), "");
    assert!(cx.find(CIRCLE).is_some());
    assert!(!recovering_question(&cx));
    let listed = asked(&cx).into_iter();
    assert_eq!(
        listed
            .filter(|query| matches!(query, Query::Mine { .. }))
            .count(),
        0
    );
}

#[test]
fn a_call_opens_it_with_the_keys_and_another_never_folds_it() {
    let talks = Talks::two();
    let mut cx = stands(&talks, TestAppContext::new(), "");
    calls(&mut cx, 1);
    assert!(talks_with(&cx, 9).unwrap().write.is_some());
    calls(&mut cx, 2);
    assert!(talks_with(&cx, 9).is_some());
    folds(&mut cx);
    let kept = cx.snapshot().expect("the view is saved");
    let mut next = TestAppContext::new();
    next.host().share_store(&cx.host());
    let here = OverAll::Here { calls: 2 };
    next = routed_where(here, next, &talks.held, "", &[], |cx| {
        knows(cx, &talks);
        cx.restore::<Quickchats>(&kept).expect("the view is back");
    });
    assert!(next.find(OPEN).is_none(), "a count heard first is no call");
    calls(&mut next, 3);
    assert!(talks_with(&next, 9).is_some());
}

#[test]
fn a_press_opens_it_and_a_hand_that_shakes_is_a_press() {
    let mut cx = stands(&Talks::two(), TestAppContext::new(), "");
    cx.simulate_drag(CIRCLE, 2., 1.);
    presses(&mut cx);
    assert!(talks_with(&cx, 9).is_some());
    closes(&mut cx);
}

#[test]
fn a_press_on_the_name_lists_the_agents_and_the_next_puts_them_away() {
    let mut cx = stands(&Talks::two(), TestAppContext::new(), "");
    presses(&mut cx);
    assert_eq!(said_of(&cx, WHOM), Some(words::chooses("tech")));
    lists_the_agents(&mut cx);
    assert!(has_keys(&cx, "quickchat-agent-search"));
    let ways: [fn(&mut TestAppContext); 2] = [presses_the_name, leaves_the_list];
    for goes_back in ways {
        goes_back(&mut cx);
        assert!(cx.find(CHIEF).is_none());
        assert!(talks_with(&cx, 9).is_some(), "the question stays open");
        assert!(talks_with(&cx, 9).unwrap().write.is_some());
        lists_the_agents(&mut cx);
    }
    cx.simulate_click(CHIEF);
    cx.run_until_parked();
    assert!(cx.find(CHIEF).is_none());
    assert_eq!(said_of(&cx, WHOM), Some(words::chooses("chief")));
    assert!(talks_with(&cx, 10).unwrap().write.is_some());
}

#[test]
fn a_shake_on_the_bar_is_still_a_press_and_only_the_name_lists_the_agents() {
    let mut cx = stands(&Talks::two(), TestAppContext::new(), "7");
    pulls(&mut cx, BAR, (2., 1.));
    lets_go(&mut cx, BAR);
    assert!(cx.find("quickchat-agent-anchor").is_none());
    pulls(&mut cx, BY_NAME, (2., 1.));
    lists_the_agents(&mut cx);
    lets_go(&mut cx, BAR);
    assert!(cx.find(CHIEF).is_none());
    assert_eq!(cx.host().kept::<Stood>("circle/place"), None);
    cx.simulate_focus(WHOM);
    cx.simulate_enter(WHOM);
    cx.run_until_parked();
    assert!(cx.find("quickchat-agent-anchor").is_some());
    presses_the_name(&mut cx);
    pulls(&mut cx, BY_NAME, (50., 0.));
    pulls(&mut cx, BY_NAME, (-50., 0.));
    lets_go(&mut cx, BY_NAME);
    assert!(
        cx.find("quickchat-agent-anchor").is_none(),
        "coming back is no press"
    );
    assert!(talks_with(&cx, 7).is_some());
}

#[test]
fn a_press_on_the_picture_folds_what_is_open_and_the_next_shows_it_again() {
    let mut cx = stands(&Talks::two(), TestAppContext::new(), "7");
    let fold = say!(fold_quickchat).to_owned();
    assert_eq!(said_of(&cx, CIRCLE), Some(fold));
    lists_the_agents(&mut cx);
    presses(&mut cx);
    assert!(cx.find(OPEN).is_none());
    assert_eq!(said_of(&cx, CIRCLE), Some(words::opens_on("tech")));
    presses(&mut cx);
    assert!(talks_with(&cx, 7).is_some());
    assert!(cx.find(CHIEF).is_none(), "its press lists nobody");
}

#[test]
fn the_folded_talk_names_its_agent_only_once_read() {
    let talks = Talks::with(vec![(31, "River"), (32, "Hill")]);
    let here = OverAll::Here { calls: 0 };
    let mut cx = routed_where(here, TestAppContext::new(), &talks.held, "7", &[], |cx| {
        knows(cx, &talks);
        cx.host().never::<Asked<identity_role::Contract>>();
        cx.open::<Quickchats>();
    });
    assert_eq!(said_of(&cx, WHOM), Some(words::chooses(say!(quickchat))));
    presses(&mut cx);
    assert_eq!(said_of(&cx, CIRCLE).as_deref(), Some(say!(open_quickchat)));
    named(&cx);
    cx.host().answer_held::<Asked<identity_role::Contract>>();
    cx.run_until_parked();
    assert_eq!(said_of(&cx, CIRCLE), Some(words::opens_on("tech")));
}

#[test]
fn the_words_of_a_talk_have_the_keys_but_while_the_agents_are_listed() {
    let talks = Talks::two();
    let mut cx = stands(&talks, TestAppContext::new(), "7");
    let press = |cx: &TestAppContext| talks_with(cx, 7).and_then(|given| given.write);
    let mut last = press(&cx).expect("the talk is written in").press;
    let ways: [fn(&mut TestAppContext); 2] = [presses_the_name, leaves_the_list];
    for goes_back in ways {
        lists_the_agents(&mut cx);
        assert!(press(&cx).is_none(), "what is typed is sought in the list");
        goes_back(&mut cx);
        let again = press(&cx).expect("the talk is written in").press;
        assert!(again > last, "a press it has not heard hands it the keys");
        last = again;
    }
    let ways: [fn(&mut TestAppContext); 2] = [
        |cx| cx.simulate_mouse_down("quickchat-circle-talk", MouseDownEvent::default()),
        |cx| cx.simulate_drag(CIRCLE, -200., 0.),
    ];
    for goes in ways {
        lists_the_agents(&mut cx);
        goes(&mut cx);
        cx.run_until_parked();
        assert!(cx.find(CHIEF).is_none());
        let press = press(&cx);
        assert!(press.is_none(), "the keys stay where the hand put them");
    }
}

#[test]
fn an_agent_with_no_talk_going_is_asked_once_it_is_picked() {
    let talks = Talks::two();
    let mut cx = stands(&talks, TestAppContext::new(), "7");
    assert!(talks_with(&cx, 7).is_some());
    lists_the_agents(&mut cx);
    cx.simulate_click(CHIEF);
    cx.run_until_parked();
    assert!(talks_with(&cx, 7).is_none());
    assert!(talks_with(&cx, 9).is_some());
    assert_eq!(said_of(&cx, WHOM), Some(words::chooses("chief")));
}

#[test]
fn where_one_agent_alone_answers_its_name_lists_nobody() {
    for route in ["", "7"] {
        let talks = Talks::with(vec![(TECH, "tech")]);
        let mut cx = stands(&talks, TestAppContext::new(), route);
        calls(&mut cx, 1);
        assert_eq!(said_of(&cx, WHOM).as_deref(), Some("tech"));
        presses_the_name(&mut cx);
        assert!(cx.find("quickchat-agent-anchor").is_none());
        pulls(&mut cx, BY_NAME, (-100., 0.));
        lets_go(&mut cx, BY_NAME);
        assert!(cx.host().kept::<Stood>("circle/place").is_some());
    }
}

#[test]
fn it_opens_on_the_talk_going_with_its_agent_until_that_is_renewed() {
    let talks = Talks::going(&[7]);
    let mut cx = stands(&talks, TestAppContext::new(), "");
    let ways: [fn(&mut TestAppContext); 2] = [folds, closes];
    for puts_away in ways {
        presses(&mut cx);
        assert!(talks_with(&cx, 7).is_some());
        puts_away(&mut cx);
    }
    let mut cx = stands_anew(&talks, &cx);
    presses(&mut cx);
    assert!(talks_with(&cx, 7).is_some(), "in the next window too");
    renews(&mut cx, &talks, &[]);
    assert_eq!(
        told_quickchat(&cx),
        [
            quickchat::Op::Renew { quickchat: 7 },
            quickchat::Op::GoOn { agent: TECH }
        ]
    );
    assert!(talks_with(&cx, 9).is_some() & talks_with(&cx, 7).is_none());
    assert!(talks_with(&cx, 9).unwrap().write.is_some());
    assert!(cx.find(RENEW).is_some(), "there is a new address");
    let mut cx = stands_anew(&talks, &cx);
    presses(&mut cx);
    assert!(talks_with(&cx, 9).is_some());
}

#[test]
fn a_talk_begun_with_no_words_and_named_by_nobody_is_renewed_as_any_other() {
    let talks = Talks::going(&[7]);
    talks.held.replace(vec![quickchat(7, None)]);
    let mut cx = stands(&talks, TestAppContext::new(), "");
    presses(&mut cx);
    assert!(talks_with(&cx, 7).is_some());
    renews(&mut cx, &talks, &[]);
    assert_eq!(
        told_quickchat(&cx),
        [
            quickchat::Op::Renew { quickchat: 7 },
            quickchat::Op::GoOn { agent: TECH }
        ]
    );
    assert!(talks_with(&cx, 9).is_some());
}

#[test]
fn a_talk_begun_or_renewed_on_another_device_is_so_here() {
    let talks = Talks::going(&[7]);
    let mut cx = stands(&talks, TestAppContext::new(), "");
    presses(&mut cx);
    talks.goes_on(&[]);
    moves(&mut cx);
    assert!(talks_with(&cx, 9).is_some());
    talks.goes_on(&[8]);
    moves(&mut cx);
    assert!(talks_with(&cx, 8).is_some());
    assert!(talks_with(&cx, 9).is_none());
}

#[test]
fn an_older_question_is_kept_until_cleared_even_if_a_talk_begins_elsewhere() {
    let talks = Talks::two();
    let mut cx = stands(&talks, previous_question(TestAppContext::new()), "");
    presses(&mut cx);
    cx.simulate_input("quickchat-draft", QUESTION);
    talks.goes_on(&[7]);
    moves(&mut cx);
    assert!(
        recovering_question(&cx),
        "the words are still being written"
    );
    folds(&mut cx);
    presses(&mut cx);
    assert!(recovering_question(&cx));
    cx.simulate_input("quickchat-draft", "");
    cx.run_until_parked();
    assert!(talks_with(&cx, 7).is_some());
    assert!(told_quickchat(&cx).is_empty());
}

#[test]
fn before_it_is_read_what_goes_on_it_offers_no_field() {
    let talks = Talks::going(&[7]);
    let here = OverAll::Here { calls: 0 };
    let mut cx = routed_where(here, TestAppContext::new(), &talks.held, "", &[], |cx| {
        knows(cx, &talks);
        cx.host().never::<Asked<quickchat::Quickchat>>();
        cx.open::<Quickchats>();
    });
    presses(&mut cx);
    assert!(cx.find(OPEN).is_some());
    assert!(
        !recovering_question(&cx),
        "words would go where nobody was told"
    );
    knows(&cx, &talks);
    cx.host().answer_held::<Asked<quickchat::Quickchat>>();
    cx.run_until_parked();
    assert!(talks_with(&cx, 7).is_some());
}

#[test]
fn an_agent_picked_has_its_own_talk_going() {
    let talks = Talks::going(&[7, 5]);
    let with_chief = QuickchatRow {
        agent: 17,
        ..quickchat(5, Some("Next week"))
    };
    talks.held.borrow_mut().push(with_chief);
    let mut cx = stands(&talks, TestAppContext::new(), "");
    presses(&mut cx);
    picks(&mut cx, CHIEF);
    assert!(talks_with(&cx, 5).is_some());
    assert_eq!(said_of(&cx, WHOM), Some(words::chooses("chief")));
    picks(&mut cx, "quickchat-agent-21");
    assert!(talks_with(&cx, 7).is_some());
    cx.host().stream::<HostRoute>().send("5".into());
    cx.run_until_parked();
    renews(&mut cx, &talks, &[7]);
    assert!(
        talks_with(&cx, 9).is_some(),
        "whoever is renewed is asked next"
    );
    assert_eq!(said_of(&cx, WHOM), Some(words::chooses("chief")));
}

#[test]
fn a_talk_turned_to_by_its_link_is_not_the_one_going_and_its_cross_leads_back_to_that() {
    let talks = Talks::going(&[7]);
    let mut cx = stands(&talks, TestAppContext::new(), "8");
    assert!(talks_with(&cx, 8).is_some());
    assert!(cx.find(RENEW).is_none());
    folds(&mut cx);
    presses(&mut cx);
    assert!(talks_with(&cx, 8).is_some());
    closes(&mut cx);
    presses(&mut cx);
    assert!(talks_with(&cx, 7).is_some());
}

#[test]
fn a_renewal_refused_says_why_and_the_talk_goes_on() {
    let mut cx = stands(&Talks::going(&[7]), TestAppContext::new(), "");
    presses(&mut cx);
    cx.host()
        .refuse::<Submit<quickchat::Quickchat>>("unauthorized", WHY);
    for times in 1..=2 {
        cx.simulate_press_over(BAR, RENEW);
        cx.run_until_parked();
        assert_eq!(
            told_quickchat(&cx).len(),
            times,
            "it is there to press again"
        );
        let says_why = cx.texts().iter().any(|text| text.contains(WHY));
        assert!(says_why, "{:?}", cx.texts());
        assert!(talks_with(&cx, 7).is_some());
    }
}

#[test]
fn a_talk_renewed_while_its_agent_is_at_work_goes_on_beside_the_field() {
    let talks = Talks::going(&[7]);
    talks.at_work.borrow_mut().push(7);
    let mut cx = stands(&talks, TestAppContext::new(), "");
    presses(&mut cx);
    renews(&mut cx, &talks, &[]);
    assert!(talks_with(&cx, 9).is_some());
    folds(&mut cx);
    assert!(draws(&cx, BESIDE_SEVEN, "thinks"));
}

#[test]
fn enter_on_it_is_a_press_and_the_click_of_a_hand_is_told_by_its_release_alone() {
    let talks = Talks::with(vec![(TECH, "tech")]);
    let mut cx = stands(&talks, TestAppContext::new(), "");
    cx.simulate_enter(CIRCLE);
    cx.run_until_parked();
    assert!(talks_with(&cx, 9).is_some());
    cx.simulate_click(CIRCLE);
    cx.run_until_parked();
    assert!(
        talks_with(&cx, 9).is_some(),
        "one press would open and fold it at once"
    );
    cx.simulate_enter(CIRCLE);
    cx.run_until_parked();
    assert!(cx.find(OPEN).is_none());
}

fn corners(style: &StyleRefinement) -> [Option<f32>; 4] {
    let round = &style.corner_radii;
    let corners = [
        round.top_left,
        round.top_right,
        round.bottom_right,
        round.bottom_left,
    ];
    corners.map(|radius| drawn_px(radius.map(Into::into)))
}

#[test]
fn the_outline_of_what_is_open_goes_round_the_picture_and_is_square_elsewhere() {
    let talks = Talks::two();
    let mut cx = TestAppContext::new();
    cx.simulate_resize(1440., 900.);
    let mut cx = stands(&talks, cx, "");
    presses(&mut cx);
    let at_the_picture = [0., 0., 28., 0.].map(Some);
    assert_eq!(corners(cx.style(GROUND)), at_the_picture);
    cx.host().stream::<HostRoute>().send("7".into());
    cx.run_until_parked();
    assert_eq!(corners(cx.style(GROUND)), at_the_picture);
}

#[test]
fn what_opens_grows_out_of_the_closed_circle_wherever_that_stands() {
    for (at_left, at_top) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut cx = TestAppContext::new();
        cx.simulate_resize(1440., 900.);
        let place = Stood {
            at_left,
            at_top,
            across: 44.,
            down: 120.,
        };
        cx.host().keep("circle/place", &place);
        let mut cx = stands(&Talks::two(), cx, "");
        cx.host().never::<Submit<quickchat::Quickchat>>();
        presses(&mut cx);
        let ground = cx.interactivity(GROUND).motion.as_ref();
        let enter = ground.and_then(|motion| motion.enter.as_ref());
        let closed = enter.and_then(|enter| enter.pose.style);
        let closed = &cx.styles()[closed.expect("it comes as the closed circle")];
        assert_eq!(corners(closed), [Some(28.); 4]);
        let tall = 2. + if at_top { 54. } else { 44. } + 55.;
        let side = |near: Option<Length>, far: Option<Length>, whole: f32| {
            assert_eq!(near, None, "the picture stands still");
            let Some(Length::Definite(DefiniteLength::Fraction(clear))) = far else {
                panic!("{far:?} is no share of what is open");
            };
            (whole * (1. - clear)).round()
        };
        let inset = &closed.inset;
        let (left, right) = (inset.left, inset.right);
        let (top, bottom) = (inset.top, inset.bottom);
        let across = if at_left {
            (left, right)
        } else {
            (right, left)
        };
        let down = if at_top { (top, bottom) } else { (bottom, top) };
        assert_eq!(side(across.0, across.1, 400.), 56.);
        assert_eq!(side(down.0, down.1, tall), 56.);
    }
}

/// How much of an eased way is behind it once this share of its time is.
fn come([x1, y1, x2, y2]: [f32; 4], time: f32) -> f32 {
    let along = |first: f32, second: f32, at: f32| {
        let left = 1. - at;
        3. * left * left * at * first + 3. * left * at * at * second + at * at * at
    };
    let steps = (0..=1000).map(|step| step as f32 / 1000.);
    let mut later = steps.skip_while(|at| along(x1, x2, *at) < time);
    along(y1, y2, later.next().expect("it ends"))
}

#[test]
fn no_word_is_seen_before_the_ground_is_under_it() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(1440., 900.);
    let mut cx = stands(&Talks::two(), cx, "");
    presses(&mut cx);
    let timing = |part: &str| {
        let motion = cx.interactivity(part).motion.as_ref();
        let enter = motion.and_then(|motion| motion.enter.as_ref());
        enter.expect("it comes").timing.clone()
    };
    let (ground, words) = (timing(GROUND), timing("quickchat-circle-holds"));
    let time = words.delay_ms as f32 / ground.duration_ms as f32;
    let come = come(ground.curve.bezier.expect("it never passes its end"), time);
    let to_come = (400. - 56.) * (1. - come);
    assert!(to_come <= 16., "{to_come} pixels of the page are bare yet");
}

#[test]
fn a_question_goes_on_in_it_as_its_talk() {
    let talks = Talks::two();
    let mut cx = stands(&talks, previous_question(TestAppContext::new()), "");
    calls(&mut cx, 1);
    cx.host()
        .handle::<HostRandom>(|bytes| Ok(vec![1; bytes as usize]));
    cx.host()
        .handle::<Submit<questions_trait::Asked>>(|_| Ok(opens(9)));
    let question = "why is it slow?";
    talks.held.borrow_mut().push(quickchat(9, Some(question)));
    cx.simulate_input("quickchat-draft", question);
    cx.simulate_field_key("quickchat-draft", "enter");
    cx.run_until_parked();
    assert_eq!(asks(&cx), [ask_op(1, question)]);
    let given = talks_with(&cx, 9).expect("its talk is open");
    let at_rest = Ground {
        is_field_first: false,
        field: 55,
        left: 0,
        right: 60,
        between: 0,
    };
    assert_eq!(given.floats_on, Some(at_rest));
    assert_eq!(given.writes_to.as_deref(), Some("tech"));
    assert!(given.write.is_some(), "it is written on at once");
    assert!(cx.has_text(question), "{:?}", cx.texts());
    let field_to_come = |cx: &TestAppContext| cx.find("quickchat-circle-coming").is_some();
    assert!(field_to_come(&cx));
    cx.simulate_bounds("quickchat-circle-room", (900., 500.), (412., 24.));
    cx.run_until_parked();
    assert!(field_to_come(&cx), "the app draws there that it is coming");
    cx.simulate_bounds("quickchat-circle-room", (900., 500.), (412., 160.));
    cx.run_until_parked();
    assert!(!cx.has_text(question), "its talk says it now");
    assert!(!field_to_come(&cx), "its talk is written in");
    folds(&mut cx);
    presses(&mut cx);
    assert!(field_to_come(&cx), "its talk is drawn anew");
    let showing = cx.host().requests::<HostShowing>();
    assert_eq!(showing.last().map(String::as_str), Some("9"));
}

#[test]
fn nothing_invites_a_drop_until_the_conversation_is_ready() {
    for touch in [false, true] {
        let mut cx = TestAppContext::new();
        cx.simulate_touch(touch);
        let mut cx = stands(&Talks::two(), cx, "7");
        assert!(cx.find("quickchat-waiting").is_some());
        assert!(!cx.has_text("Ask tech…"), "{:?}", cx.texts());
        cx.simulate_bounds("quickchat-circle-room", (900., 500.), (412., 160.));
        cx.run_until_parked();
        assert!(!cx.has_text("Ask tech…"), "its talk says it now");
    }
}

#[test]
fn a_talk_a_link_opened_has_a_face_before_it_is_read_whose_it_is() {
    let talks = Talks::two();
    let here = OverAll::Here { calls: 0 };
    let cx = routed_where(here, TestAppContext::new(), &talks.held, "7", &[], |cx| {
        knows(cx, &talks);
        cx.host().never::<Asked<quickchat::Quickchat>>();
        cx.open::<Quickchats>();
    });
    assert!(talks_with(&cx, 7).is_some(), "its talk is open");
    assert!(draws(&cx, CIRCLE, "quickchat-face-21"));
}

#[test]
fn its_agent_is_at_work_from_the_question_on_until_the_network_says_what_it_is_at() {
    let talks = Talks::two();
    let mut cx = stands(&talks, previous_question(TestAppContext::new()), "");
    cx.host().never::<Asked<agents_trait::Asked>>();
    talks.held.borrow_mut().push(quickchat(9, Some(QUESTION)));
    asks_and_waits(&mut cx);
    assert!(draws(&cx, CIRCLE, "thinks"));
    cx.host()
        .handle::<Submit<questions_trait::Asked>>(|_| Ok(opens(9)));
    cx.host().answer_held::<Submit<questions_trait::Asked>>();
    cx.run_until_parked();
    assert!(talks_with(&cx, 9).is_some(), "its talk is open");
    assert!(draws(&cx, CIRCLE, "thinks"), "nothing is said of it yet");
    knows(&cx, &talks);
    cx.host().answer_held::<Asked<agents_trait::Asked>>();
    cx.run_until_parked();
    assert!(!draws(&cx, CIRCLE, "thinks"), "its agent is at nothing");
}

#[test]
fn a_question_refused_once_it_was_folded_says_so_beside_it_until_that_is_seen() {
    let mut cx = stands(&Talks::two(), previous_question(TestAppContext::new()), "");
    asks_and_waits(&mut cx);
    folds(&mut cx);
    assert!(draws(&cx, CIRCLE, "thinks"));
    is_refused(&mut cx);
    assert!(draws(&cx, CIRCLE, "stopped"));
    assert!(cx.has_text(&words::not_sent(WHY)), "{:?}", cx.texts());
    cx.simulate_click(NOT_SENT);
    cx.run_until_parked();
    assert!(cx.has_text(WHY), "{:?}", cx.texts());
    let draft = cx.field_text("quickchat-draft");
    assert_eq!(draft.as_deref(), Some(QUESTION));
    folds(&mut cx);
    assert!(cx.find(NOT_SENT).is_none(), "{:?}", cx.texts());
    assert!(!draws(&cx, CIRCLE, "stopped"));
}

#[test]
fn opened_while_its_question_is_on_its_way_it_shows_that_and_no_field() {
    let mut cx = stands(&Talks::two(), previous_question(TestAppContext::new()), "");
    asks_and_waits(&mut cx);
    presses(&mut cx);
    assert!(cx.find(OPEN).is_none(), "whom it went to is settled");
    presses(&mut cx);
    assert!(cx.has_text(QUESTION), "{:?}", cx.texts());
    assert!(!recovering_question(&cx));
}

#[test]
fn a_question_with_no_answer_back_says_so_beside_the_folded_circle() {
    let mut cx = stands(&Talks::two(), previous_question(TestAppContext::new()), "");
    asks_and_waits(&mut cx);
    folds(&mut cx);
    cx.host().handle::<Submit<questions_trait::Asked>>(|_| {
        Ok(Submitted::InDoubt {
            frame: [0; 32],
            until: 1,
        })
    });
    cx.host().answer_held::<Submit<questions_trait::Asked>>();
    cx.run_until_parked();
    assert!(draws(&cx, CIRCLE, "stopped"));
    assert!(
        cx.has_text(say!(sent_but_no_answer_came)),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_question_refused_with_another_talk_in_front_is_told_there_and_led_back_to() {
    let mut cx = stands(&Talks::two(), previous_question(TestAppContext::new()), "");
    asks_and_waits(&mut cx);
    cx.host().stream::<HostRoute>().send("8".into());
    cx.run_until_parked();
    assert!(talks_with(&cx, 8).is_some());
    folds(&mut cx);
    assert!(draws(&cx, ASKED, "thinks"));
    assert!(cx.has_text(QUESTION), "{:?}", cx.texts());
    presses(&mut cx);
    assert!(cx.find(STOPPED).is_none(), "it is on its way");
    is_refused(&mut cx);
    assert_eq!(said_of(&cx, STOPPED), Some(words::not_sent(WHY)));
    folds(&mut cx);
    assert!(draws(&cx, ASKED, "stopped"));
    assert!(cx.has_text(&words::not_sent(WHY)), "{:?}", cx.texts());
    cx.simulate_click(ASKED);
    cx.run_until_parked();
    assert!(recovering_question(&cx));
    assert!(cx.has_text(WHY), "{:?}", cx.texts());
    cx.host().stream::<HostRoute>().send("8".into());
    cx.run_until_parked();
    assert!(cx.find(STOPPED).is_none(), "its reader has seen it");
}

#[test]
fn an_answer_that_came_while_it_was_folded_shows_its_first_line_until_it_is_seen() {
    let talks = Talks::two();
    talks.at_work.borrow_mut().push(7);
    let mut cx = stands(&talks, TestAppContext::new(), "7");
    assert!(talks_with(&cx, 7).is_some());
    folds(&mut cx);
    assert!(talks_with(&cx, 7).is_none());
    assert!(cx.find("quickchat-circle-answer").is_none());
    talks.answers(7, 3, "The cache was cold.\n\nIt fills again each night.");
    moves(&mut cx);
    assert!(cx.has_text("The cache was cold."), "{:?}", cx.texts());
    assert!(is_finished(&cx, CIRCLE));
    cx.simulate_click("quickchat-circle-answer");
    cx.run_until_parked();
    assert!(talks_with(&cx, 7).is_some());
    assert!(!is_finished(&cx, CIRCLE), "it is read there");
    is_read_to(&mut cx, 3);
    folds(&mut cx);
    assert!(
        cx.find("quickchat-circle-answer").is_none(),
        "{:?}",
        cx.texts()
    );
    assert!(!is_finished(&cx, CIRCLE));
}

#[test]
fn a_talk_whose_agent_is_at_work_stays_beside_the_one_in_front() {
    let talks = Talks::two();
    talks.at_work.borrow_mut().push(7);
    let mut cx = stands(&talks, TestAppContext::new(), "7");
    closes(&mut cx);
    assert!(cx.has_text("Slow release build"), "{:?}", cx.texts());
    cx.host().stream::<HostRoute>().send("8".into());
    cx.run_until_parked();
    folds(&mut cx);
    talks.answers(7, 3, "The cache was cold.");
    moves(&mut cx);
    assert!(is_finished(&cx, BESIDE_SEVEN));
    let mut cx = stands_anew(&talks, &cx);
    assert!(is_finished(&cx, BESIDE_SEVEN));
    cx.simulate_click(BESIDE_SEVEN);
    cx.run_until_parked();
    assert!(talks_with(&cx, 7).is_some());
    folds(&mut cx);
    assert!(
        cx.find("quickchat-circle-other-8").is_none(),
        "it is done with"
    );
}

#[test]
fn a_talk_opened_whole_or_closed_leaves_it_and_no_later_build_brings_it_back() {
    let talks = Talks::two();
    let opens_it_whole: fn(&mut TestAppContext) = |cx| {
        cx.simulate_press_over(BAR, WHOLE);
        cx.run_until_parked();
        assert!(cx.find(OPEN).is_none(), "it stands open in one place");
        assert!(cx.find(CIRCLE).is_some());
    };
    for (leaves, visited) in [(opens_it_whole, vec![SEVEN]), (closes, Vec::new())] {
        let mut cx = stands(&talks, TestAppContext::new(), "7");
        leaves(&mut cx);
        assert_eq!(cx.host().visited(LinkPlace::Beside), visited);
        assert!(talks_with(&cx, 7).is_none());
        let kept = cx.snapshot().expect("the view is saved");
        let mut next = TestAppContext::new();
        next.host().share_store(&cx.host());
        let here = OverAll::Here { calls: 0 };
        next = routed_where(here, next, &talks.held, "7", &[], |cx| {
            knows(cx, &talks);
            cx.restore::<Quickchats>(&kept).expect("the view is back");
        });
        assert!(
            talks_with(&next, 7).is_none(),
            "the route it had is no press"
        );
        next.host().stream::<HostRoute>().send("7".into());
        next.run_until_parked();
        assert!(talks_with(&next, 7).is_some(), "a press on its link is");
    }
}

#[test]
fn a_talk_turned_to_and_closed_while_its_agent_is_at_work_stands_beside_until_it_is_read() {
    let talks = Talks::two();
    talks.at_work.borrow_mut().push(7);
    let mut cx = stands(&talks, TestAppContext::new(), "7");
    closes(&mut cx);
    assert!(draws(&cx, BESIDE_SEVEN, "thinks"));
    talks.answers(7, 3, "The cache was cold.");
    moves(&mut cx);
    assert!(is_finished(&cx, BESIDE_SEVEN));
    cx.simulate_click(BESIDE_SEVEN);
    cx.run_until_parked();
    assert!(talks_with(&cx, 7).is_some());
    is_read_to(&mut cx, 3);
    closes(&mut cx);
    assert!(cx.find(BESIDE_SEVEN).is_none(), "it is in the history");
    presses(&mut cx);
    assert!(talks_with(&cx, 9).is_some());
}

#[test]
fn the_talk_going_stays_in_the_circle_as_it_opens_whole_and_what_is_read_there_is_read() {
    let talks = Talks::going(&[7]);
    let mut cx = stands(&talks, TestAppContext::new(), "");
    presses(&mut cx);
    cx.simulate_press_over(BAR, WHOLE);
    cx.run_until_parked();
    assert!(cx.find(OPEN).is_none());
    assert_eq!(cx.host().visited(LinkPlace::Beside), [SEVEN]);
    talks.answers(7, 3, "The cache was cold.");
    moves(&mut cx);
    assert!(is_finished(&cx, CIRCLE));
    is_read_to(&mut cx, 3);
    assert!(!is_finished(&cx, CIRCLE));
    presses(&mut cx);
    assert!(talks_with(&cx, 7).is_some());
}

#[test]
fn under_a_finger_a_press_beside_what_is_open_folds_it() {
    for touch in [true, false] {
        let mut cx = TestAppContext::new();
        cx.simulate_touch(touch);
        cx.simulate_resize(390., 780.);
        let mut cx = stands(&Talks::two(), cx, "7");
        let beside = "quickchat-circle-beside";
        assert_eq!(cx.find(beside).is_some(), touch);
        if touch {
            cx.simulate_click(beside);
            cx.run_until_parked();
            assert!(cx.find(OPEN).is_none());
            assert!(cx.find(beside).is_none(), "the page has its presses back");
        }
    }
}

#[test]
fn it_stays_where_it_is_dropped_and_keeps_its_talk_for_the_next_window() {
    let talks = Talks::two();
    let mut cx = TestAppContext::new();
    cx.simulate_resize(1440., 900.);
    let mut cx = stands(&talks, cx, "7");
    folds(&mut cx);
    cx.simulate_drag(CIRCLE, -1000., -500.);
    cx.run_until_parked();
    assert!(cx.find("quickchat-circle-drop").is_some());
    cx.simulate_release(CIRCLE);
    cx.run_until_parked();
    assert!(cx.find("quickchat-circle-drop").is_none());
    assert!(talks_with(&cx, 7).is_none(), "a drag is no press");
    let stood = Stood {
        at_left: true,
        at_top: true,
        across: 388.,
        down: 292.,
    };
    let kept = cx.host().kept::<Stood>("circle/place");
    assert_eq!(kept, Some(stood));
    let mut cx = stands_anew(&talks, &cx);
    assert!(talks_with(&cx, 7).is_none(), "a new window is folded");
    presses(&mut cx);
    assert!(talks_with(&cx, 7).is_some());
}

fn hidden(talks: &Rc<Talks>) -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(1440., 900.);
    let mut cx = stands(talks, cx, "");
    cx.simulate_drag(CIRCLE, -668., 24.);
    cx.run_until_parked();
    cx.simulate_release(CIRCLE);
    cx.run_until_parked();
    assert!(cx.find(CIRCLE).is_none());
    assert_eq!(cx.host().kept::<bool>(HIDDEN), Some(true));
    cx
}

#[test]
fn dropped_on_the_cross_it_hides_until_it_is_called() {
    let talks = Talks::two();
    let cx = hidden(&talks);
    let mut cx = stands_anew(&talks, &cx);
    assert!(cx.find(CIRCLE).is_none(), "hidden in the next window too");
    calls(&mut cx, 1);
    assert!(cx.find(CIRCLE).is_some());
    assert!(talks_with(&cx, 9).is_some());
    assert_eq!(cx.host().kept::<bool>(HIDDEN), None);
}

#[test]
fn the_cross_on_the_closed_circle_hides_it_and_a_finger_has_none() {
    let cross = "quickchat-circle-hide";
    let mut cx = stands(&Talks::two(), TestAppContext::new(), "");
    let shows_by = cx.interactivity("quickchat-circle-hides");
    let over = shows_by
        .group_hover
        .as_ref()
        .map(|shown| shown.group.clone());
    let over = over.expect("it shows as a pointer comes to the picture");
    assert!(
        draws(&cx, &over, cross) & !draws(&cx, &over, CIRCLE),
        "a pointer on the picture's grip is on nothing that holds it"
    );
    cx.simulate_click(cross);
    cx.run_until_parked();
    assert!(cx.find(CIRCLE).is_none());
    assert_eq!(cx.host().kept::<bool>(HIDDEN), Some(true));
    calls(&mut cx, 1);
    assert!(cx.find(CIRCLE).is_some() & cx.find(cross).is_none());
    let mut cx = TestAppContext::new();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 780.);
    let cx = stands(&Talks::two(), cx, "");
    assert!(cx.find(CIRCLE).is_some() & cx.find(cross).is_none());
}

#[test]
fn a_link_that_opens_it_before_it_knows_it_is_hidden_brings_it_back_for_good() {
    let cx = TestAppContext::new();
    cx.host().keep(HIDDEN, &true);
    cx.host().never::<StoreGet>();
    let mut cx = stands(&Talks::two(), cx, "7");
    assert!(
        cx.find(CIRCLE).is_none(),
        "where it stands is not known yet"
    );
    let hidden = |key: String| (key == HIDDEN).then(|| view::methods::encode(&true));
    cx.host().handle::<StoreGet>(move |key| Ok(hidden(key)));
    cx.host().answer_held::<StoreGet>();
    cx.run_until_parked();
    assert!(talks_with(&cx, 7).is_some());
    assert_eq!(cx.host().kept::<bool>(HIDDEN), None);
}

#[test]
fn a_hidden_circle_is_brought_back_from_the_history() {
    let talks = Talks::two();
    let mut circle = hidden(&talks);
    let page = TestAppContext::new();
    page.host().share_store(&circle.host());
    let mut page = elsewhere(page, &talks.held, "");
    page.simulate_click("quickchat-circle-show");
    page.run_until_parked();
    assert!(page.find("quickchat-circle-is-hidden").is_none());
    assert_eq!(page.host().kept::<bool>(HIDDEN), None);
    circle.host().stream::<StoreChanges>().send(HIDDEN.into());
    circle.run_until_parked();
    assert!(circle.find(CIRCLE).is_some());
}

#[test]
fn the_row_stood_on_in_the_history_goes_to_the_talk_new_began() {
    let talks = Talks::going(&[7]);
    let mut circle = stands(&talks, TestAppContext::new(), "");
    presses(&mut circle);
    let page = TestAppContext::new();
    page.host().share_store(&circle.host());
    let mut page = elsewhere(page, &talks.held, "");
    let selected = |page: &TestAppContext, row: &str| page.interactivity(row).aria.selected;
    let renewal = |cx: &TestAppContext| cx.host().kept::<(u64, u64)>(RENEWED);
    page.simulate_click("quickchat-row-8");
    page.run_until_parked();
    circle.host().stream::<HostRoute>().send("8".into());
    circle.run_until_parked();
    closes(&mut circle);
    presses(&mut circle);
    assert_eq!(renewal(&circle), None, "a talk looked at is no renewal");
    assert_eq!(selected(&page, "quickchat-row-8"), Some(true));
    page.simulate_click("quickchat-row-7");
    page.run_until_parked();
    assert_eq!(selected(&page, "quickchat-row-7"), Some(true));
    renews(&mut circle, &talks, &[]);
    assert_eq!(renewal(&circle), Some((7, 9)));
    page.host().stream::<StoreChanges>().send(RENEWED.into());
    block(&mut page);
    assert_eq!(
        selected(&page, "quickchat-row-9"),
        Some(true),
        "{:?}",
        page.texts()
    );
    assert_eq!(selected(&page, "quickchat-row-7"), Some(false));
}

#[test]
fn the_bar_reaches_the_whole_row_but_its_buttons_take_their_own_presses() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(1440., 900.);
    let mut cx = stands(&Talks::going(&[7]), cx, "");
    presses(&mut cx);
    let drawn = view::testing::laid::laid_within(cx.root(), cx.styles(), (1440., 900.));
    let bar = drawn.place(BAR).unwrap();
    assert_eq!(Some(bar), drawn.place("quickchat-circle-head"));
    let name = drawn.place(BY_NAME).unwrap();
    assert_eq!(Some(name), drawn.place(WHOM));
    assert!(name.width() > 0. && name.height() > 0.);
    assert!(name.right < drawn.place(RENEW).unwrap().left);
    let row = cx.node("quickchat-circle-head").children();
    let buttons = row.last().unwrap();
    assert!(buttons.interactivity().unwrap().occlude);
    assert!(
        buttons
            .children()
            .iter()
            .any(|button| button.key() == Some(CLOSE))
    );
    closes(&mut cx);
}

#[test]
fn what_is_open_goes_with_the_hand_and_turns_as_the_picture_passes_the_middle() {
    for grip in [CIRCLE, BAR, BY_NAME] {
        carries_the_talk(grip);
    }
}

fn carries_the_talk(grip: &str) {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(1440., 900.);
    let mut cx = stands(&Talks::two(), cx, "7");
    lists_the_agents(&mut cx);
    let right = |cx: &TestAppContext| drawn_px(cx.style(OPEN).inset.right);
    assert_eq!(right(&cx), Some(24.));
    pulls(&mut cx, grip, (-100., 0.));
    assert!(cx.find(CHIEF).is_none(), "the list is of where it stood");
    assert_eq!(right(&cx), Some(124.));
    pulls(&mut cx, grip, (-900., -500.));
    let given = talks_with(&cx, 7).expect("its talk is in the hand");
    let under_the_picture = Ground {
        field: 55,
        ..Ground::default()
    };
    assert_eq!(given.floats_on, Some(under_the_picture));
    let style = cx.style(OPEN);
    let stands = [style.inset.left, style.inset.top].map(drawn_px);
    assert_eq!(stands, [Some(360.), Some(264.)]);
    assert_eq!(corners(cx.style(GROUND)), [28., 0., 0., 0.].map(Some));
    lets_go(&mut cx, grip);
    assert!(cx.find("quickchat-agent-anchor").is_none());
    assert_eq!(
        cx.host().kept::<Stood>("circle/place"),
        Some(Stood {
            at_left: true,
            at_top: true,
            across: 388.,
            down: 292.,
        })
    );
    assert!(
        talks_with(&cx, 7).is_some(),
        "and stays open where it is let go"
    );
}

#[test]
fn a_bar_that_folds_lets_go_and_a_drop_by_the_name_hides_it() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(1440., 900.);
    let mut cx = stands(&Talks::two(), cx, "7");
    pulls(&mut cx, BAR, (-100., 0.));
    folds(&mut cx);
    assert!(cx.find("quickchat-circle-drop").is_none());
    presses(&mut cx);
    pulls(&mut cx, BY_NAME, (-668., 24.));
    lets_go(&mut cx, BY_NAME);
    assert!(cx.find(CIRCLE).is_none());
    assert_eq!(cx.host().kept::<bool>(HIDDEN), Some(true));
}

#[test]
fn the_bar_and_the_name_take_the_arrows_and_leave_escape_to_the_shape() {
    for grip in [BAR, BY_NAME] {
        let mut cx = TestAppContext::new();
        cx.simulate_resize(1440., 900.);
        let mut cx = stands(&Talks::two(), cx, "7");
        cx.simulate_focus(grip);
        cx.simulate_key_down(grip, "left");
        cx.run_until_parked();
        assert_eq!(drawn_px(cx.style(OPEN).inset.right), Some(40.));
        cx.simulate_key_down(grip, "escape");
        cx.run_until_parked();
        assert!(cx.find(OPEN).is_none());
    }
}

#[test]
fn a_finger_can_pull_the_bar_past_the_screen_before_the_first_question() {
    for grip in [BAR, BY_NAME] {
        let mut cx = TestAppContext::new();
        cx.simulate_touch(true);
        cx.simulate_resize(390., 780.);
        let mut cx = stands(&Talks::two(), previous_question(cx), "");
        presses(&mut cx);
        pulls(&mut cx, grip, (-500., -900.));
        lets_go(&mut cx, grip);
        assert!(recovering_question(&cx));
        assert!(cx.find(ACROSS).is_none());
        let kept = cx.host().kept::<Stood>("circle/place").unwrap();
        assert!(kept.at_left && kept.at_top);
    }
}

/// The conversation in it is drawn this tall.
fn stands_tall(cx: &mut TestAppContext, tall: f32) {
    cx.simulate_bounds("quickchat-circle-room", (900., 500.), (398., tall));
    cx.run_until_parked();
}

fn pulls(cx: &mut TestAppContext, edge: &str, by: (f64, f64)) {
    cx.simulate_drag(edge, by.0, by.1);
    cx.run_until_parked();
}

fn lets_go(cx: &mut TestAppContext, edge: &str) {
    cx.simulate_release(edge);
    cx.run_until_parked();
}

/// How wide what is open is, and how tall where it is so whatever it holds.
fn measures(cx: &TestAppContext) -> [Option<f32>; 2] {
    let size = &cx.style(OPEN).size;
    [size.width, size.height].map(drawn_px)
}

#[test]
fn a_hand_makes_the_open_talk_as_large_as_it_likes_and_it_is_that_large_again() {
    let talks = Talks::two();
    let mut cx = TestAppContext::new();
    cx.simulate_resize(1440., 900.);
    let mut cx = stands(&talks, cx, "7");
    assert_eq!(measures(&cx), [Some(400.), None]);
    stands_tall(&mut cx, 262.);
    let picture = |cx: &TestAppContext| {
        let inset = &cx.style(OPEN).inset;
        [inset.right, inset.bottom].map(drawn_px)
    };
    let stood = picture(&cx);
    pulls(&mut cx, CORNER, (-60., -80.));
    pulls(&mut cx, CORNER, (-40., -120.));
    assert_eq!(measures(&cx), [Some(500.), Some(500.)]);
    let kept = |cx: &TestAppContext| cx.host().kept::<Extent>("circle/extent");
    assert_eq!(kept(&cx), None, "it is still in the hand");
    lets_go(&mut cx, CORNER);
    pulls(&mut cx, ACROSS, (-50., 9.));
    lets_go(&mut cx, ACROSS);
    pulls(&mut cx, DOWN, (9., 20.));
    lets_go(&mut cx, DOWN);
    let made = [Some(550.), Some(480.)];
    assert_eq!(measures(&cx), made);
    assert_eq!(picture(&cx), stood, "the picture stands still");
    let [wide, tall] = made;
    assert_eq!(kept(&cx), Some(Extent { wide, tall }));
    folds(&mut cx);
    presses(&mut cx);
    assert_eq!(measures(&cx), made);
    let mut next = TestAppContext::new();
    next.host().share_store(&cx.host());
    next.simulate_resize(1440., 900.);
    let mut cx = stands(&talks, next, "");
    presses(&mut cx);
    assert!(talks_with(&cx, 7).is_some());
    assert_eq!(measures(&cx), made, "in the next window too");
}

#[test]
fn a_question_to_ask_takes_the_width_alone_and_its_talk_the_height_from_when_it_is_sent() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(1440., 900.);
    let (wide, tall) = (Some(520.), Some(600.));
    cx.host().keep("circle/extent", &Extent { wide, tall });
    let mut cx = stands(&Talks::two(), previous_question(cx), "");
    presses(&mut cx);
    assert_eq!(measures(&cx), [wide, None], "it is one field");
    let edges = |cx: &TestAppContext| [ACROSS, DOWN, CORNER].map(|edge| cx.find(edge).is_some());
    assert_eq!(edges(&cx), [true, false, false]);
    assert!(cx.find(WHOLE).is_none(), "there is no talk to open");
    asks_and_waits(&mut cx);
    assert_eq!(measures(&cx), [wide, tall]);
    assert_eq!(edges(&cx), [true; 3]);
}

#[test]
fn the_arrows_pull_an_edge_that_has_the_keys_and_a_finger_has_none() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(1440., 900.);
    let mut cx = stands(&Talks::two(), cx, "7");
    let edges = |cx: &TestAppContext| [ACROSS, DOWN, CORNER].map(|edge| cx.find(edge).is_some());
    assert_eq!(
        edges(&cx),
        [true, false, false],
        "its height is not known yet"
    );
    stands_tall(&mut cx, 262.);
    for (edge, keys) in [(ACROSS, ["left", "up"]), (DOWN, ["up", "left"])] {
        cx.simulate_focus(edge);
        for key in keys {
            cx.simulate_key_down(edge, key);
        }
        cx.run_until_parked();
    }
    let made = [Some(416.), Some(316.)];
    assert_eq!(measures(&cx), made);
    let [wide, tall] = made;
    let kept = cx.host().kept::<Extent>("circle/extent");
    assert_eq!(kept, Some(Extent { wide, tall }));
    cx.simulate_key_down(DOWN, "escape");
    cx.run_until_parked();
    assert!(cx.find(OPEN).is_none(), "Escape folds it from there too");
    let mut cx = TestAppContext::new();
    cx.simulate_touch(true);
    cx.simulate_resize(390., 780.);
    let mut cx = stands(&Talks::two(), cx, "7");
    stands_tall(&mut cx, 262.);
    assert_eq!(edges(&cx), [false; 3]);
    assert!(cx.find(WHOLE).is_some());
}

#[test]
fn an_edge_that_left_the_hand_with_its_talk_is_taken_anew_from_where_it_stands() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(1440., 900.);
    let mut cx = stands(&Talks::two(), cx, "7");
    pulls(&mut cx, ACROSS, (-3000., 0.));
    assert_eq!(measures(&cx), [Some(1400.), None], "all the room there is");
    folds(&mut cx);
    presses(&mut cx);
    pulls(&mut cx, ACROSS, (100., 0.));
    assert_eq!(measures(&cx), [Some(1300.), None]);
    lets_go(&mut cx, ACROSS);
    let kept = cx.host().kept::<Extent>("circle/extent");
    assert_eq!(kept.and_then(|made| made.wide), Some(1300.));
}

#[test]
fn an_edge_still_in_the_hand_as_its_talk_leaves_stays_where_it_was_pulled() {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(1440., 900.);
    let mut cx = stands(&Talks::two(), cx, "7");
    stands_tall(&mut cx, 262.);
    pulls(&mut cx, CORNER, (-60., -80.));
    closes(&mut cx);
    let (wide, tall) = (Some(460.), Some(380.));
    let kept = cx.host().kept::<Extent>("circle/extent");
    assert_eq!(kept, Some(Extent { wide, tall }));
}

#[test]
fn a_question_keeps_clear_of_the_name_and_a_talk_begins_right_under_it_wherever_the_picture_is() {
    for (at_left, at_top) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut cx = TestAppContext::new();
        cx.simulate_resize(1440., 900.);
        let place = Stood {
            at_left,
            at_top,
            across: 44.,
            down: 120.,
        };
        cx.host().keep("circle/place", &place);
        let mut cx = stands(&Talks::two(), previous_question(cx), "");
        presses(&mut cx);
        let clear = |cx: &TestAppContext| {
            let padding = &cx.style("quickchat-circle-head").padding;
            let sides = [padding.top, padding.bottom, padding.left, padding.right];
            sides.map(|side| drawn_px(side.map(Into::into)))
        };
        let over = Some(if at_top { 13. } else { 8. });
        let [top, foot, ..] = clear(&cx);
        assert_eq!([top, foot], [over, over]);
        cx.host().stream::<HostRoute>().send("7".into());
        cx.run_until_parked();
        assert!(talks_with(&cx, 7).is_some());
        let [top, foot, left, right] = clear(&cx);
        assert_eq!([top, foot], [over, Some(0.)]);
        let by_the_picture = [left, right].map(|end| end == Some(60.));
        assert_eq!(by_the_picture, [at_top & at_left, at_top & !at_left]);
        pulls(&mut cx, BAR, (if at_left { 20. } else { -20. }, 0.));
        lets_go(&mut cx, BAR);
        let moved = cx.host().kept::<Stood>("circle/place").unwrap();
        assert_eq!((moved.at_left, moved.at_top), (at_left, at_top));
        assert_eq!([moved.across, moved.down].map(f32::round), [64., 120.]);
    }
}

#[test]
fn no_keyboard_comes_up_by_itself_under_a_finger() {
    for touch in [true, false] {
        let mut cx = TestAppContext::new();
        cx.simulate_touch(touch);
        cx.simulate_resize(390., 780.);
        let cx = stands(&Talks::two(), cx, "7");
        let given = talks_with(&cx, 7).expect("its talk is open");
        assert_eq!(given.write.is_none(), touch);
    }
}

#[test]
fn with_no_account_it_says_what_an_agent_needs_and_leads_there() {
    let mut cx = TestAppContext::new();
    cx.open::<Quickchats>();
    cx.run_until_parked();
    let here = OverAll::Here { calls: 0 };
    cx.host().stream::<WatchOverAll>().send(here);
    cx.host().stream::<WatchKey>().send(KeyState::Locked);
    cx.host().stream::<HostSession>().send(seated(None));
    cx.run_until_parked();
    calls(&mut cx, 1);
    assert!(!recovering_question(&cx));
    let says = "Unlock this device's key to ask an agent";
    assert!(cx.has_text(says), "{:?}", cx.texts());
    cx.simulate_click("quickchat-account");
    assert_eq!(cx.host().requests::<HostShow>(), [Place::Account]);
    cx.host().stream::<WatchKey>().send(KeyState::Absent);
    cx.run_until_parked();
    assert!(cx.find(CIRCLE).is_none(), "no key opens here at all");
}

#[test]
fn only_opening_the_circle_takes_a_place_and_renewing_gives_the_next_draft_its_own() {
    for touch in [false, true] {
        let talks = Talks::two();
        let mut cx = TestAppContext::new();
        cx.simulate_touch(touch);
        let mut cx = stands(&talks, cx, "");
        cx.host().stream::<HostSession>().send(Session {
            runs_as: vec![(quickchat::PROGRAM.into(), "quick".into())],
            ..seated(Some(ORTHORY))
        });
        moves(&mut cx);
        assert!(told_quickchat(&cx).is_empty());
        presses(&mut cx);
        for id in [9, 10] {
            if id == 10 {
                renews(&mut cx, &talks, &[]);
                assert!(talks_with(&cx, 9).is_none());
            }
            let given = talks_with(&cx, id).expect("the conversation takes the first file");
            assert!(given.floats_on.is_some());
            assert_eq!(given.writes_to.as_deref(), Some("tech"));
            assert_eq!(given.write.is_none(), touch);
            if let Some(write) = given.write {
                assert_eq!(write.at.resource, quickchat::resource("quick", id));
            }
            cx.simulate_bounds("quickchat-circle-room", (900., 500.), (412., 160.));
            cx.run_until_parked();
            assert!(cx.find("quickchat-waiting").is_none());
            assert!(!recovering_question(&cx));
            folds(&mut cx);
            presses(&mut cx);
            assert!(talks_with(&cx, id).is_some());
        }
        use quickchat::Op::{GoOn, Renew};
        assert_eq!(
            told_quickchat(&cx),
            [
                GoOn { agent: TECH },
                Renew { quickchat: 9 },
                GoOn { agent: TECH }
            ]
        );
        assert!(asks(&cx).is_empty());
    }
}

#[test]
fn the_history_opens_the_same_composer_without_a_circle_and_never_asks_on_its_own() {
    for touch in [false, true] {
        let talks = Talks::two();
        let mut cx = TestAppContext::new();
        cx.simulate_touch(touch);
        let mut cx = routed_in(cx, &talks.held, "", &[], |cx| {
            knows(cx, &talks);
            cx.open::<Quickchats>();
        });
        assert!(told_quickchat(&cx).is_empty());
        for id in [9, 10] {
            assert!(!recovering_question(&cx));
            cx.simulate_click("quickchat-begin");
            cx.run_until_parked();
            let given = talk_given(&cx);
            assert!(given.story);
            assert_eq!(given.writes_to.as_deref(), Some("tech"));
            assert_eq!(
                cx.host().requests::<HostShowing>().last(),
                Some(&id.to_string())
            );
            if id == 9 {
                renews(&mut cx, &talks, &[]);
                assert_eq!(told_quickchat(&cx).len(), 2, "the history only lists");
                assert!(
                    cx.find("quickchat-row-9").is_some(),
                    "the old draft is still reachable"
                );
            }
        }
        talks.held.borrow_mut().clear();
        cx.host().stream::<HostSession>().send(seated(Some(EDDY)));
        cx.run_until_parked();
        assert!(cx.find("quickchat-talk").is_none(), "a different writer");
        assert!(asks(&cx).is_empty());
    }
}

#[test]
fn an_opening_refused_or_uncertain_checks_where_to_write_and_waits_for_an_explicit_retry() {
    for lost in [false, true] {
        let talks = Talks::two();
        let mut cx = stands(&talks, TestAppContext::new(), "");
        cx.host().handle::<Submit<quickchat::Quickchat>>(move |_| {
            Ok(if lost {
                Submitted::InDoubt {
                    frame: [0; 32],
                    until: 0,
                }
            } else {
                view::testing::refused("unauthorized", WHY)
            })
        });
        presses(&mut cx);
        moves(&mut cx);
        assert!(cx.find("quickchat-not-open").is_some(), "{:?}", cx.texts());
        assert!(!recovering_question(&cx));
        assert_eq!(told_quickchat(&cx).len(), 1);
        accepts_opening(&cx, &talks, &[]);
        if lost {
            talks.goes_on(&[7]);
            moves(&mut cx);
            assert!(talks_with(&cx, 7).is_some());
            assert_eq!(told_quickchat(&cx).len(), 1);
        } else {
            cx.simulate_click("quickchat-retry");
            cx.run_until_parked();
            assert!(talks_with(&cx, 9).is_some());
            assert_eq!(told_quickchat(&cx).len(), 2);
        }
        assert!(asks(&cx).is_empty());
    }
}

#[test]
fn a_late_opening_never_replaces_another_agents_talk_or_reopens_for_another_writer() {
    for changes_account in [false, true] {
        let talks = Talks::two();
        let mut cx = stands(&talks, TestAppContext::new(), "");
        cx.host().never::<Submit<quickchat::Quickchat>>();
        presses(&mut cx);
        assert!(cx.find("quickchat-waiting").is_some());
        assert!(!recovering_question(&cx));
        accepts_opening(&cx, &talks, &[]);
        if changes_account {
            cx.host().stream::<HostSession>().send(seated(Some(EDDY)));
            cx.run_until_parked();
        } else {
            picks(&mut cx, CHIEF);
        }
        cx.host().answer_held::<Submit<quickchat::Quickchat>>();
        cx.run_until_parked();
        if changes_account {
            assert!(cx.find(OPEN).is_none());
        } else {
            assert_eq!(
                talks_with(&cx, 9).unwrap().writes_to.as_deref(),
                Some("chief")
            );
            assert!(talks_with(&cx, 10).is_none());
        }
        assert!(asks(&cx).is_empty());
    }
}
