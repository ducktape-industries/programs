//! A seat whose account the chain names no more: its commands run outside HOLD, its account stays known
//! until they went well, and the accounts taken meanwhile neither wait for it nor lose it.
use abi::role::halo::{
    Ended, HOLD, LOCK, Lock, LockAsk, PROCESS, ProcessAsk, SECRETS, SecretAsk, Started, Stopped,
};
use contract::handed;
use model::{Generation, NUMBER, State};
use program::{Awaiting, Ctx, Error, MockHost, Program, QueryCtx};

use super::renewal::Chain;
use super::*;
use crate::antigravity;

struct Leaving;

impl Program for Leaving {
    const NAME: &'static str = contract::PROGRAM;
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Awaiting for Leaving {
    async fn execute(ctx: Ctx, (): ()) -> Result<(), Error> {
        antigravity::left(&ctx).await
    }
}

fn seat(name: &str, digit: &str, registration: u64) -> Account {
    Account {
        registration: Some(registration),
        name: name.to_owned(),
        service: String::new(),
        base: handed::BASE.to_owned(),
        auth: Auth::Kept {
            seat: digit.repeat(32),
        },
        headers: Vec::new(),
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Ran(String),
    Stopped,
    Held,
    Kept(Vec<String>),
}

fn leaving(kept: &[Account], named: &[&Account], forget: &str) -> (Result<(), Error>, Vec<Step>) {
    let host = MockHost::placed();
    let chain = Chain::of(&[], State::Ready);
    let ctx = chain.0.exec(MockHost::env(contract::PROGRAM));
    for account in named {
        let number = account.registration.unwrap();
        let row = Generation { number, added: 1 };
        NUMBER.put(&ctx, &account.key().unwrap(), &row);
    }
    drop(ctx);
    chain.read_by(&host);
    let secret = serde_json::to_vec(kept).unwrap();
    let mut steps = Vec::new();
    let ended = |stdout: &str| {
        abi::encode(&Ended {
            exit_code: Some(0),
            signal: None,
            stdout: stdout.as_bytes().to_vec(),
            stderr: Vec::new(),
        })
    };
    let (ran, _) = host.run_placed::<Leaving>(&(), |call| match call.target.as_str() {
        SECRETS => match abi::decode(&call.payload).unwrap() {
            SecretAsk::Get { .. } => Ok(abi::encode(&Some(secret.clone()))),
            SecretAsk::Put { value, .. } => {
                let left: Vec<Account> = serde_json::from_slice(&value).unwrap();
                steps.push(Step::Kept(left.into_iter().map(|one| one.name).collect()));
                Ok(Vec::new())
            }
            other => panic!("{other:?}"),
        },
        LOCK => match abi::decode(&call.payload).unwrap() {
            LockAsk::Take { .. } => Ok(abi::encode(&Lock::Taken)),
            LockAsk::Release { .. } => Ok(Vec::new()),
        },
        HOLD => {
            steps.push(Step::Held);
            Ok(Vec::new())
        }
        PROCESS => match abi::decode(&call.payload).unwrap() {
            ProcessAsk::RunIn { argv, .. } => {
                let verb = argv[3].clone();
                let said = match verb.as_str() {
                    "jobs" => r#"{"jobs":[7]}"#,
                    _ => forget,
                };
                steps.push(Step::Ran(verb));
                Ok(ended(said))
            }
            ProcessAsk::Held { .. } => Ok(abi::encode(&Some(Started {
                id: 1,
                pid: 1,
                log: None,
            }))),
            ProcessAsk::StopIn { .. } => {
                steps.push(Step::Stopped);
                Ok(abi::encode(&Some(Stopped {
                    stopped: true,
                    exit_code: None,
                    signal: Some(15),
                })))
            }
            other => panic!("{other:?}"),
        },
        other => panic!("{other}"),
    });
    (ran, steps)
}

#[test]
fn a_removed_seat_is_stopped_and_forgotten_before_hold_and_only_then_leaves_the_secret() {
    let (gone, stays) = (seat("gone", "0a", 3), seat("stays", "0b", 4));
    let kept = [gone, stays.clone()];
    let (ran, steps) = leaving(&kept, &[&stays], r#"{"ready":null}"#);
    ran.unwrap();
    let expected = [
        Step::Ran("jobs".to_owned()),
        Step::Stopped,
        Step::Ran("forget".to_owned()),
        Step::Held,
        Step::Kept(vec!["stays".to_owned()]),
    ];
    assert_eq!(steps, expected);
}

#[test]
fn a_seat_that_cannot_be_forgotten_stays_known_and_holds_up_no_other() {
    let gone = seat("gone", "0a", 3);
    let (ran, steps) = leaving(&[gone], &[], r#"{"failed":"no shell"}"#);
    assert_eq!(ran.unwrap_err().message, "no shell");
    assert!(!steps.contains(&Step::Held), "{steps:?}");
}

#[test]
fn accounts_taken_leave_every_seat_that_is_still_to_be_let_go() {
    let (older, newer) = (seat("eddy", "0a", 3), seat("eddy", "0b", 4));
    let (left, gone) = taking::reconciled(vec![older.clone(), account("openai", "team")], &[]);
    assert_eq!(left, std::slice::from_ref(&older));
    assert_eq!(gone, [account("openai", "team")]);
    let both = taking::merged(left, newer.clone());
    assert_eq!(both, [older, newer.clone()]);
    assert_eq!(taking::merged(vec![newer.clone()], newer.clone()), [newer]);
}
