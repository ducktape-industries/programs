//! Why no AI account answers what was asked, against a fake network: in one sentence over the field where it
//! was asked, once however many questions wait, with the one press that ends it, on a desktop and a phone.
use super::card::unfolds_on;
use super::full_width::{at_a_desk, drawn, page_wide, work};
use super::heard::{line, told};
use super::korean::{is_korean, read_in};
use super::linked::{NOW, Works, says};
use super::working::beside;
use super::*;
use agents_trait::ActivityState;
use agents_trait::mock::Mark;
use harness_provider_trait::{BackBy, LimitReached, NAME, OutOfUse, Standstill};
use view::methods::LinkPlace;

pub(super) const LINE: &str = "chat-standstill-anthropic";
const STEP: &str = "chat-standstill-anthropic-step";
const HOUR: u64 = 3_600_000;
const ME: u64 = 7;
const BO: u64 = 9;

fn out(owner: u64, back_by: BackBy, is_only_down: bool) -> OutOfUse {
    OutOfUse {
        owner,
        back_by,
        is_only_down,
        mended_at: vec!["anthropic".into(), format!("claude-{owner}-1")],
    }
}

fn signed_out(owner: u64) -> OutOfUse {
    out(owner, BackBy::SignIn, false)
}

pub(super) fn still(limited: Option<LimitReached>, out: Vec<OutOfUse>) -> Standstill {
    Standstill {
        adds_at: vec!["anthropic".into()],
        limited,
        out,
    }
}

pub(super) fn waiting(roots: &[u64], still: Standstill) -> Works {
    let works = Works::default();
    let marks = (41..).zip(roots).map(|(conversation, root)| Mark {
        at: Address::of(a_page()).threaded(Some(*root)),
        ..work(conversation, ActivityState::Preparing)
    });
    works.marks.replace(marks.collect());
    works.still.replace(Some(still));
    works
}

fn opened_with(
    works: &Works,
    touch: bool,
    full_width: bool,
) -> (TestAppContext, Entity<Conversation>) {
    match touch {
        true => drawn(full_width, page_wide(), Talk::new(), |cx| works.serve(cx)),
        false => at_a_desk(full_width, Talk::new(), |cx| works.serve(cx)),
    }
}

fn times_said(cx: &TestAppContext, said: &str) -> usize {
    let texts = cx.texts().into_iter();
    texts.filter(|text| text == said).count()
}

struct Case {
    still: Standstill,
    said: String,
    step: &'static str,
    opens: &'static [&'static str],
}

fn cases() -> Vec<Case> {
    let limit = |until| Some(LimitReached { until });
    let case = |still, said: &str, step, opens| Case {
        still,
        said: said.to_owned(),
        step,
        opens,
    };
    let (add, provider): (_, &[&str]) = ("Add an account", &["anthropic"]);
    let mine: &[&str] = &["anthropic", "claude-7-1"];
    let resets = design::moment(NOW + HOUR, NOW);
    vec![
        case(
            still(
                limit(Some(NOW + HOUR)),
                vec![signed_out(BO), signed_out(ME)],
            ),
            "Your Anthropic account is signed out. Agents answer once you sign in again.",
            "Sign in again",
            mine,
        ),
        case(
            still(None, vec![out(ME, BackBy::SignIn, true)]),
            "Your Anthropic account isn’t running. Agents answer once you sign in again.",
            "Sign in again",
            mine,
        ),
        case(
            still(None, vec![out(ME, BackBy::Key, false)]),
            "Anthropic refused your key. Agents answer once you enter a new one.",
            "Enter a new key",
            mine,
        ),
        case(
            still(None, vec![out(ME, BackBy::Key, true)]),
            "Your Anthropic key isn’t running. Agents answer once you enter it again.",
            "Enter a new key",
            mine,
        ),
        case(
            still(limit(Some(NOW + HOUR)), vec![signed_out(BO)]),
            &format!("Anthropic’s usage limit is reached. Agents answer after {resets}."),
            add,
            provider,
        ),
        case(
            still(limit(None), Vec::new()),
            "Anthropic’s usage limit is reached. Agents answer once it resets.",
            add,
            provider,
        ),
        case(
            still(None, vec![signed_out(BO)]),
            "bo’s Anthropic account is signed out. Agents answer once it’s signed in again.",
            add,
            provider,
        ),
        case(
            still(None, vec![out(BO, BackBy::Key, false)]),
            "Anthropic refused bo’s key. Agents answer once it’s replaced.",
            add,
            provider,
        ),
        case(
            still(None, vec![out(BO, BackBy::Key, true)]),
            "bo’s Anthropic account isn’t running. Agents answer once it runs again.",
            add,
            provider,
        ),
        case(
            still(None, Vec::new()),
            "This workspace has no Anthropic account. Agents answer once one is added.",
            add,
            provider,
        ),
        case(
            still(None, vec![out(ME, BackBy::Nothing, true)]),
            "No Anthropic account here works now. Agents answer once one is added.",
            add,
            provider,
        ),
    ]
}

#[test]
fn the_line_says_why_nobody_answers_and_its_press_opens_what_ends_it() {
    let model_holds_the_ask = ActivityState::Preparing;
    let it_is_asked_again = ActivityState::Retrying;
    for state in [model_holds_the_ask, it_is_asked_again] {
        for (touch, full_width) in [(false, false), (false, true), (true, false), (true, true)] {
            for case in cases() {
                let works = waiting(&[2], case.still);
                works.marks.borrow_mut()[0].state = state;
                let (mut cx, _view) = opened_with(&works, touch, full_width);
                assert_eq!(says(&cx, LINE), [case.said.as_str(), case.step]);
                cx.simulate_click(STEP);
                cx.run_until_parked();
                let link = ducklink::mint(&session().chain_id, NAME, case.opens);
                let opened = cx.host().visited(LinkPlace::Beside);
                assert_eq!(opened, link.into_iter().collect::<Vec<_>>());
            }
        }
    }
}

#[test]
fn the_same_press_opens_the_providers_path_in_the_tab_when_harness_holds_the_agents_seat() {
    for touch in [false, true] {
        for case in cases() {
            let works = waiting(&[2], case.still);
            let serve = |cx: &mut TestAppContext| {
                works.serve(cx);
                cx.host()
                    .fills(agents_trait::NAME, Some(harness_contract::PROGRAM));
            };
            let (mut cx, _view) = match touch {
                true => drawn(false, page_wide(), Talk::new(), serve),
                false => at_a_desk(false, Talk::new(), serve),
            };
            cx.simulate_click(STEP);
            cx.run_until_parked();
            let mut path = vec!["accounts"];
            path.extend_from_slice(case.opens);
            let link = ducklink::mint(&session().chain_id, harness_contract::PROGRAM, &path);
            assert_eq!(cx.host().visited(LinkPlace::Beside), [link.unwrap()]);
        }
    }
}

#[test]
fn the_line_is_korean_for_a_korean_reader() {
    for case in cases() {
        let works = waiting(&[2], case.still);
        let asked = works.marks.take();
        let (mut cx, _view) = opened_with(&works, false, false);
        read_in(&mut cx, "ko-KR");
        works.marks.replace(asked);
        cx.host().stand::<agents_trait::Asked>().moved();
        cx.run_until_parked();
        assert_ne!(says(&cx, LINE)[0], case.said);
        is_korean(&cx);
    }
}

#[test]
fn an_account_answers_again_and_the_line_goes_with_the_word_beside_the_question() {
    for touch in [false, true] {
        let works = waiting(&[2], still(None, vec![signed_out(BO)]));
        let mark = beside("m2", &works.marks.borrow()[0]);
        let (mut cx, _view) = opened_with(&works, touch, false);
        assert_eq!(line(&cx, &mark), "ada · waiting for an AI account");
        works.still.replace(None);
        cx.host().stand::<agents_trait::Asked>().moved();
        cx.run_until_parked();
        assert!(cx.find(LINE).is_none(), "touch {touch}");
        assert_eq!(line(&cx, &mark), "ada · thinking");
    }
}

#[test]
fn it_is_said_once_however_many_questions_wait_and_with_a_thread_open_below_its_message() {
    for touch in [false, true] {
        let none = still(None, Vec::new());
        let (mut cx, view) = opened_with(&waiting(&[2, 2, 3], none), touch, false);
        let said = says(&cx, LINE).remove(0);
        assert_eq!(times_said(&cx, &said), 1, "touch {touch}");
        cx.update(&view, |chat, _, cx| {
            chat.toggle_thread(InThread::under(2), cx);
        });
        cx.run_until_parked();
        assert_eq!(times_said(&cx, &said), 1, "touch {touch}");
        assert!(told(&cx).contains(&said), "{:?}", told(&cx));
    }
}

#[test]
fn a_thread_that_fills_its_pane_says_it_of_the_questions_asked_in_it_alone() {
    for touch in [false, true] {
        for (root, is_asked_here) in [(2, true), (3, false)] {
            let works = waiting(&[root], still(None, Vec::new()));
            let thread = a_whole_page_thread(2);
            let (mut cx, view) = drawn(false, thread, Talk::new(), |cx| works.serve(cx));
            cx.simulate_touch(touch);
            cx.run_until_parked();
            view.read(|chat| assert_eq!(chat.alone(), Some(2)));
            assert_eq!(cx.find(LINE).is_some(), is_asked_here, "touch {touch}");
            let heard = told(&cx);
            let is_heard = heard.iter().any(|said| said.contains("Anthropic account"));
            assert_eq!(is_heard, is_asked_here, "{heard:?}");
        }
    }
}

#[test]
fn a_card_of_one_message_leaves_it_to_the_room() {
    let works = waiting(&[2], still(None, Vec::new()));
    let (cx, _view) = unfolds_on(&Talk::new(), 2, |cx| works.serve(cx));
    assert!(cx.has_text("hi there"), "{:?}", cx.texts());
    assert!(cx.find(LINE).is_none());
}

#[test]
fn an_agent_is_heard_answering_once_an_account_is_back_and_not_while_none_is() {
    let heard = |cx: &TestAppContext| {
        let told = told(cx).into_iter();
        told.filter(|said| said == "ada is answering").count()
    };
    for touch in [false, true] {
        let works = waiting(&[3], still(None, vec![signed_out(BO)]));
        let (mut cx, _view) = opened_with(&works, touch, false);
        assert_eq!(heard(&cx), 0, "touch {touch}: {:?}", told(&cx));
        works.still.replace(None);
        cx.host().stand::<agents_trait::Asked>().moved();
        cx.run_until_parked();
        assert_eq!(heard(&cx), 1, "touch {touch}: {:?}", told(&cx));
    }
}
