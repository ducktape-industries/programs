//! Taking on the votes of a validator whose key is on no account: the steps on its page, what they
//! send, and what the page says where nobody can, or something is in the way.
use identity::{Consent, Op};
use view::methods::{HostSession, Session, Submit, Submitted};
use view::testing::{applied, refused};

use super::voting::{sheet_over, submitted};
use super::*;
use crate::taking::command;
use crate::words;

const READER: u64 = 1;
const MADE: u64 = 31;
const PRINTED: &str = r#"{ "account": 31, "expires_at": 9, "key": "9c1e", "proof": "0a0b" }"#;

type Answered = Result<Submitted, Error>;

fn answers(cx: &TestAppContext, adds: impl Fn() -> Answered + 'static) {
    cx.host()
        .handle::<Submit<identity::Identity>>(move |op| match op {
            Op::CreateAgent { .. } => Ok(applied(abi::encode(&MADE))),
            _ => adds(),
        });
}

fn page_of_another(adds: impl Fn() -> Answered + 'static) -> TestAppContext {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let (mut cx, _) = sheet_over(cx, &THIS, 2, Vec::new());
    answers(&cx, adds);
    click(&mut cx, "nodes-row-1");
    cx
}

fn sent(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<identity::Identity>>()
}

fn pastes(cx: &mut TestAppContext, printed: &str) {
    cx.simulate_input("nodes-taking-printed", printed);
    click(cx, "nodes-taking-send");
}

fn adds_its_key() -> Op {
    Op::AddKey {
        scheme: abi::Scheme::Ed25519,
        label: Some("node".into()),
        consent: Consent {
            account: MADE,
            expires_at: 9,
            key: OTHER.to_vec(),
            proof: vec![10, 11],
        },
    }
}

fn makes_its_account() -> Op {
    Op::CreateAgent {
        name: "validator 9c1e".into(),
    }
}

fn made() -> identity::Profile {
    identity::Profile {
        number: MADE,
        name: "validator 9c1e".into(),
        kind: identity::Kind::Program {
            script: None,
            manager: READER,
            category: identity::Category::Agent,
            standing: identity::Standing::Active,
        },
    }
}

#[test]
fn a_validators_votes_are_taken_on_in_two_presses_and_what_its_computer_prints() {
    let mut cx = page_of_another(|| Ok(applied(Vec::new())));
    assert!(
        cx.has_text(say!(nobody_is_asked_for_its))
            && cx.has_text(say!(this_computer_votes_for_network))
    );
    click(&mut cx, "nodes-take-on");
    assert_eq!(sent(&cx), [makes_its_account()]);
    assert!(cx.has_text(&command(MADE)), "{:?}", cx.texts());
    pastes(&mut cx, PRINTED);
    assert_eq!(sent(&cx), [makes_its_account(), adds_its_key()]);
    let asks = valset::Op::TellAsked { after: None };
    assert_eq!(submitted(&cx), [asks]);
    assert!(
        cx.has_text(say!(you_vote_for_this_computer)),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("nodes-taking-printed").is_none());
    serve_identity(&cx, vec![(OTHER.to_vec(), MADE)], vec![made()]);
    cx.host().landed();
    cx.run_until_parked();
    assert!(
        !cx.has_text(say!(nobody_is_asked_for_its)),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_page_left_halfway_goes_on_with_the_account_it_made() {
    let mut cx = page_of_another(|| Ok(applied(Vec::new())));
    serve_identity(&cx, Vec::new(), vec![made()]);
    click(&mut cx, "nodes-take-on");
    assert_eq!(sent(&cx), []);
    assert!(cx.has_text(&command(MADE)), "{:?}", cx.texts());
}

#[test]
fn what_that_computer_did_not_print_stays_on_the_field_and_goes_nowhere() {
    let mut cx = page_of_another(|| Ok(applied(Vec::new())));
    click(&mut cx, "nodes-take-on");
    pastes(&mut cx, "ducktape: no such account");
    assert!(
        cx.has_text(say!(this_is_not_what_command)),
        "{:?}",
        cx.texts()
    );
    pastes(&mut cx, &PRINTED.replace("9c1e", "abcd"));
    assert!(cx.has_text(&words::another_computers("abcd")));
    assert_eq!(sent(&cx), [makes_its_account()]);
    pastes(&mut cx, PRINTED);
    assert_eq!(sent(&cx).last(), Some(&adds_its_key()));
}

#[test]
fn the_steps_and_why_a_line_is_refused_fit_a_phone_360_390_and_430_wide() {
    let mut cx = page_of_another(|| Ok(applied(Vec::new())));
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    click(&mut cx, "nodes-take-on");
    pastes(&mut cx, "ducktape: no such account");
    view::testing::sweep(&mut cx, |cx| {
        let why = cx.has_text(say!(this_is_not_what_command));
        assert!(why & cx.has_text(&command(MADE)), "{:?}", cx.texts());
    });
}

#[test]
fn a_refusal_stands_beside_the_steps_and_they_can_be_sent_again() {
    let taken = "key is on another account";
    let mut cx = page_of_another(move || Ok(refused("already_exists", taken)));
    click(&mut cx, "nodes-take-on");
    pastes(&mut cx, PRINTED);
    assert!(shows(&cx, taken), "{:?}", cx.texts());
    assert_eq!(submitted(&cx), []);
    answers(&cx, || Ok(applied(Vec::new())));
    click(&mut cx, "nodes-taking-send");
    assert!(!shows(&cx, taken) && cx.has_text(say!(you_vote_for_this_computer)));
}

#[test]
fn a_valset_that_takes_no_word_of_it_asks_from_the_next_vote_on() {
    let mut cx = page_of_another(|| Ok(applied(Vec::new())));
    cx.host()
        .handle::<Submit<Valset>>(|_| Ok(refused("unauthorized", "valset alone sends this")));
    click(&mut cx, "nodes-take-on");
    pastes(&mut cx, PRINTED);
    assert!(
        cx.has_text(say!(you_vote_for_this_computer_now)),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_computer_on_an_account_a_resident_and_a_reader_with_none_are_offered_no_press() {
    let mut cx = TestAppContext::new();
    node(&mut cx);
    let operators = super::voting::operators().to_vec();
    serve_identity(&cx, vec![(OTHER.to_vec(), 11)], operators);
    let (mut cx, _) = sheet_over(cx, &THIS, 2, Vec::new());
    click(&mut cx, "nodes-row-1");
    assert!(
        !cx.has_text(say!(nobody_is_asked_for_its)),
        "ada is asked for it"
    );
    click(&mut cx, "nodes-row-3");
    assert!(cx.has_text(say!(its_key_is_on_no)));
    assert!(cx.find("nodes-take-on").is_none());

    let mut cx = TestAppContext::new();
    node(&mut cx);
    respond(&mut cx);
    let session = cx.host().stream::<HostSession>();
    cx.open::<Nodes>();
    session.send(Session::default());
    cx.run_until_parked();
    click(&mut cx, "nodes-row-1");
    assert!(cx.has_text(say!(this_computer_votes_for_network)));
    assert!(cx.find("nodes-take-on").is_none());
}

#[test]
fn a_link_to_a_computer_opens_its_page() {
    let (mut cx, _heads) = ready();
    let routes = cx.host().stream::<view::methods::HostRoute>();
    routes.send(format!("node/{}", abi::hex(&OTHER)));
    cx.run_until_parked();
    assert!(cx.find("nodes-peer").is_some(), "{:?}", cx.texts());
}
