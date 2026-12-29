use super::*;
use abi::open::Open;
use identity::{DoneFor, Entrusted, Holder, NamedOp, Op};

const MAYA: u64 = 7;
const SCOUT: u64 = 12;
const OTTO: u64 = 9;
const MERGES: (&str, &str) = ("ducktape-industries/forge", "squash_merge");
const ASKS: (&str, &str) = ("ducktape-industries/forge", "merge_ask");
const SETS: (&str, &str) = ("ducktape-industries/task", "set_status");
const VOTES: (&str, &str) = ("valset", "vote");

fn op((program, op): (&str, &str)) -> NamedOp {
    NamedOp {
        program: program.into(),
        op: op.into(),
    }
}

fn to(to: Holder, named: (&str, &str), stands: bool) -> Entrusted {
    Entrusted {
        account: MAYA,
        to,
        op: op(named),
        since: 1,
        stands,
    }
}

fn page<T>(items: Vec<T>) -> identity::PageResponse<T> {
    identity::PageResponse {
        height: 42,
        items,
        next: None,
    }
}

fn opened(
    entrusted: Vec<Entrusted>,
    done: Vec<DoneFor>,
    votes: bool,
    touch: bool,
) -> TestAppContext {
    let (mut cx, props) = seated("ready", false);
    cx.host().handle::<Query<Identity>>(move |q| {
        Ok(match q {
            identity::Query::Get { number } => {
                identity::Reply::Account(Some(maya(number, "Laptop key")))
            }
            identity::Query::Entrusted { account, .. } => {
                assert_eq!(account, MAYA);
                identity::Reply::Entrusted(page(entrusted.iter().map(Open::of).collect()))
            }
            identity::Query::DoneFor { account, .. } => {
                assert_eq!(account, MAYA);
                identity::Reply::DoneFor(page(done.iter().map(Open::of).collect()))
            }
            identity::Query::Managed { .. } => identity::Reply::Accounts(page(Vec::new())),
            q => knows(&[person(SCOUT, "Scout"), person(OTTO, "Otto")], &[], q),
        })
    });
    cx.host().handle::<Query<Valset>>(move |q| {
        Ok(match q {
            valset::Query::Membership { .. } => valset::Reply::Membership(None),
            valset::Query::Voices { key } => {
                assert_eq!(key, [0xab, 0xcd]);
                valset::Reply::Voices(votes.then(|| vec![1; 32]).into_iter().collect())
            }
            q => panic!("unexpected query: {q:?}"),
        })
    });
    cx.host()
        .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
    if touch {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
    }
    props.send(Session {
        signer: "abcd".into(),
        account: Some(MAYA),
        chain_id: "garage#0a1b2c3d".into(),
        endpoint: "http://127.0.0.1:19001".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    cx
}

#[test]
fn one_press_takes_back_all_an_agent_may_do_as_its_person() {
    let agent = Holder::Account(SCOUT);
    let entrusted = [MERGES, ASKS, SETS].map(|named| to(agent, named, true));
    for touch in [false, true] {
        let mut cx = opened(entrusted.to_vec(), Vec::new(), false, touch);
        for words in ["Scout", "Forge: Squash merge, Merge ask · Task: Set status"] {
            assert!(cx.has_text(words), "touch {touch}: {:?}", cx.texts());
        }
        cx.simulate_click("settings/acting/12/take-back");
        cx.run_until_parked();
        let taken = Op::TakeBack {
            to: agent,
            ops: [MERGES, ASKS, SETS].map(op).to_vec(),
        };
        assert_eq!(sent(&cx), [taken]);
    }
}

#[test]
fn a_person_whose_computer_votes_lets_the_owners_have_its_yes_and_takes_it_back() {
    let vote = vec![op(VOTES)];
    for touch in [false, true] {
        let mut cx = opened(Vec::new(), Vec::new(), true, touch);
        cx.simulate_click("settings/acting/votes");
        cx.run_until_parked();
        let entrusted = Op::Entrust {
            to: Holder::Owners,
            managed_by: None,
            ops: vote.clone(),
        };
        assert_eq!(sent(&cx), [entrusted]);

        let mut cx = opened(
            vec![to(Holder::Owners, VOTES, true)],
            Vec::new(),
            true,
            touch,
        );
        assert!(
            cx.find("settings/acting/owners").is_none(),
            "the switch says it"
        );
        cx.simulate_click("settings/acting/votes");
        cx.run_until_parked();
        let taken = Op::TakeBack {
            to: Holder::Owners,
            ops: vote.clone(),
        };
        assert_eq!(sent(&cx), [taken]);
    }
}

#[test]
fn who_has_no_computer_that_votes_is_offered_no_switch_and_told_how_an_agent_asks() {
    let cx = opened(Vec::new(), Vec::new(), false, false);
    assert!(cx.find("settings/acting/votes").is_none());
    assert!(
        cx.find("settings/acting/nobody").is_some(),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("settings/done").is_none());
}

#[test]
fn a_right_that_does_not_count_now_says_so_and_can_still_be_taken_back() {
    let cx = opened(
        vec![to(Holder::Account(SCOUT), MERGES, false)],
        Vec::new(),
        false,
        false,
    );
    let why = "Not in use: Scout is stopped, or somebody else manages it now.";
    assert!(cx.has_text(why), "{:?}", cx.texts());
    assert!(cx.find("settings/acting/12/take-back").is_some());
}

#[test]
fn what_was_done_as_the_person_names_who_did_it() {
    let act = |by: u64, named: (&str, &str)| DoneFor {
        account: MAYA,
        by,
        op: op(named),
        time: 1,
        height: 40,
    };
    let done = vec![act(SCOUT, MERGES), act(OTTO, VOTES)];
    for touch in [false, true] {
        let cx = opened(Vec::new(), done.clone(), true, touch);
        for words in ["Scout", "Squash merge in Forge", "Otto", "Vote in Valset"] {
            assert!(cx.has_text(words), "touch {touch}: {:?}", cx.texts());
        }
    }
}

#[test]
fn a_refused_press_says_why_where_it_was_made() {
    let mut cx = opened(Vec::new(), Vec::new(), true, false);
    let why = "This network names nobody who owns it.";
    cx.host().refuse::<Submit<Identity>>("wrong_state", why);
    cx.simulate_click("settings/acting/votes");
    cx.run_until_parked();
    assert!(
        cx.find("settings/acting/votes/refused").is_some(),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn an_agents_account_says_nothing_of_who_acts_as_it() {
    let cx = fixture("scout", false);
    assert!(cx.find("settings/acting").is_none());
}
