//! A login's renewal on its node: the provider's answer is kept ahead of anything else, model is told
//! which access the node holds, and a call the provider refused names the access it was sent with.
use std::collections::BTreeMap;

use abi::role::halo::http::Opened;
use abi::role::halo::{
    HOLD, HTTP_NEXT, HTTP_OPEN, LAND, LOCK, Lock, LockAsk, PLACEMENT, Row, Rows, SECRETS, SecretAsk,
};
use model::{ACCESS, ACCOUNTS, Kept, LAPSES, Lapse, RENEWALS, State, VERIFIED};
use program::{Awaiting, Ctx, Error, MockHost, Program, QueryCtx};

use super::*;
use crate::answer::refusal;

const DUE: u64 = 50_000;
const RENEWED: u64 = 3_600_000;
const WHY: &str = "the model answered 401";

struct Renewing;

impl Program for Renewing {
    const NAME: &'static str = contract::PROGRAM;
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Awaiting for Renewing {
    async fn execute(ctx: Ctx, (): ()) -> Result<(), Error> {
        let renewal = accounts::renew(&ctx).await;
        accounts::announced(&ctx, &renewal).await
    }
}

fn login(name: &str, expires_at: u64) -> Account {
    let grant = Grant {
        expires_at,
        ..grant(false)
    };
    Account {
        auth: Auth::Grant(grant),
        ..account("anthropic", name)
    }
}

pub(super) struct Chain(pub(super) MockHost);

impl Chain {
    pub(super) fn of(logins: &[Account], state: State) -> Chain {
        let chain = Chain(MockHost::default());
        let ctx = chain.0.exec(MockHost::env(contract::PROGRAM));
        for login in logins {
            let key = login.key();
            let row = (vec![7_u8; 32], &login.base, login.kind(), 1_u64, &state);
            let kept: Kept = abi::decode(&abi::encode(&row)).unwrap();
            ACCOUNTS.put(&ctx, &key, &kept);
            VERIFIED.insert(&ctx, &key);
        }
        chain
    }

    fn knows(self, login: &Account, ends: u64, renews_at: Option<u64>) -> Chain {
        let ctx = self.0.exec(MockHost::env(contract::PROGRAM));
        let key = login.key();
        ACCESS.put(&ctx, &key, &ends);
        if let Some(at) = renews_at {
            RENEWALS.put(&ctx, &key, &at);
        }
        self
    }

    fn lapsed_by(self, login: &Account, lapse: Lapse) -> Chain {
        let ctx = self.0.exec(MockHost::env(contract::PROGRAM));
        LAPSES.put(&ctx, &login.key(), &lapse);
        self
    }

    pub(super) fn read_by(self, node: &MockHost) {
        let rows: program::Sibling = Box::new(move |_, request| {
            let scan: abi::Scan = abi::decode(request).map_err(program::kernel::error_from)?;
            let held = self.0.borrow();
            let admitted = held.state.iter().filter(|(key, _)| scan.admits(key));
            let rows = admitted
                .map(|(key, value)| Row {
                    key: key.clone(),
                    value: value.clone(),
                })
                .collect();
            Ok(abi::encode(&Rows { rows, next: None }))
        });
        let program = contract::PROGRAM.to_owned();
        node.borrow_mut().siblings.insert(program, rows);
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Locked,
    Unlocked,
    Asked,
    Held,
    Read,
    Kept,
    Told(Op),
}

struct Node {
    lock: Lock,
    status: u16,
    now: u64,
}

const FREE: Node = Node {
    lock: Lock::Taken,
    status: 200,
    now: 0,
};

fn renewal(logins: &[Account], chain: Chain, node: Node) -> Vec<Step> {
    with_secrets(logins, chain, node, &mut BTreeMap::new())
}

fn with_secrets(
    logins: &[Account],
    chain: Chain,
    node: Node,
    secrets: &mut BTreeMap<String, Vec<u8>>,
) -> Vec<Step> {
    let host = MockHost::placed();
    chain.read_by(&host);
    let accounts = serde_json::to_vec(logins).unwrap();
    secrets.insert(accounts::ACCOUNTS.to_owned(), accounts);
    let tokens = br#"{"access_token":"new","expires_in":3600}"#.to_vec();
    let mut body = [Some(tokens), None].into_iter().cycle();
    let mut steps = Vec::new();
    let mut answer = |call: &program::Called| match call.target.as_str() {
        SECRETS => match abi::decode(&call.payload).unwrap() {
            SecretAsk::Get { name } => {
                steps.push(Step::Read);
                Ok(abi::encode(&secrets.get(&name)))
            }
            SecretAsk::Put { name, value } => {
                steps.push(Step::Kept);
                secrets.insert(name, value);
                Ok(Vec::new())
            }
            other => panic!("{other:?}"),
        },
        LOCK => match abi::decode(&call.payload).unwrap() {
            LockAsk::Take { .. } => {
                steps.push(Step::Locked);
                Ok(abi::encode(&node.lock))
            }
            LockAsk::Release { .. } => {
                steps.push(Step::Unlocked);
                Ok(Vec::new())
            }
        },
        HTTP_OPEN => {
            steps.push(Step::Asked);
            Ok(abi::encode(&Opened {
                status: node.status,
                headers: Vec::new(),
                stream: 1,
            }))
        }
        HTTP_NEXT => Ok(abi::encode(&body.next().unwrap())),
        PLACEMENT => Ok(signing_in::placement()),
        HOLD => {
            steps.push(Step::Held);
            Ok(Vec::new())
        }
        LAND => {
            let (_, op): (String, Vec<u8>) = abi::decode(&call.payload).unwrap();
            steps.push(Step::Told(abi::decode(&op).unwrap()));
            Ok(Vec::new())
        }
        other => panic!("{other}"),
    };
    let (ran, _) = host.run_placed_as_time_goes::<Renewing>(&(), |call, env| {
        env.time = node.now;
        answer(call)
    });
    ran.unwrap();
    steps
}

fn told(steps: Vec<Step>) -> Vec<Op> {
    let told = steps.into_iter().filter_map(|step| match step {
        Step::Told(op) => Some(op),
        _ => None,
    });
    told.collect()
}

fn holds(login: &Account, ends: u64, renews_at: u64) -> Op {
    Op::Holds {
        account: login.registered(),
        ends,
        renews_at,
    }
}

fn first_renewal(login: &Account) -> Op {
    Op::Renewed {
        account: login.registered(),
        number: 1,
        ends: RENEWED,
        renews_at: RENEWED - 60_000,
    }
}

fn early(login: &Account, ends: u64) -> Chain {
    Chain::of(std::slice::from_ref(login), State::Lapsed(WHY.to_owned()))
        .knows(login, ends, Some(ends - 60_000))
        .lapsed_by(login, Lapse::Early(model::Access::Until(ends)))
}

#[test]
fn a_refusal_renews_once_even_if_the_access_had_days_left_and_the_new_one_ends_sooner() {
    for ends in [RENEWED, 8 * 24 * RENEWED] {
        let logins = [login("a", ends)];
        let login = &logins[0];
        let mut secrets = BTreeMap::new();
        let steps = with_secrets(&logins, early(login, ends), FREE, &mut secrets);
        assert!(steps.contains(&Step::Asked));
        assert_eq!(told(steps), [first_renewal(login)]);
        let again = with_secrets(&logins, early(login, ends), FREE, &mut secrets);
        assert!(
            !again.contains(&Step::Asked),
            "the announcement has not landed yet"
        );
        assert_eq!(told(again), [first_renewal(login)]);
    }
}

#[test]
fn an_early_renewal_belongs_to_the_run_that_holds_the_lock_and_its_refusal_lapses_the_login() {
    let logins = [login("a", RENEWED)];
    let login = &logins[0];
    let busy = Node {
        lock: Lock::Busy,
        ..FREE
    };
    let steps = renewal(&logins, early(login, RENEWED), busy);
    assert!(!steps.contains(&Step::Asked));
    assert!(told(steps).is_empty());
    let refused = Node {
        status: 401,
        ..FREE
    };
    let mut secrets = BTreeMap::new();
    let steps = with_secrets(&logins, early(login, RENEWED), refused, &mut secrets);
    let answer = told(steps);
    assert!(
        matches!(answer.as_slice(), [Op::Lapsed { account, .. }] if *account == login.registered())
    );
    let again = with_secrets(&logins, early(login, RENEWED), FREE, &mut secrets);
    assert!(!again.contains(&Step::Asked));
    assert_eq!(told(again), answer);
}

#[test]
fn an_unanswered_early_renewal_is_reported_after_restart_without_asking_again() {
    for number in [None, Some(2)] {
        let mut held = login("a", RENEWED);
        let Auth::Grant(grant) = &mut held.auth else {
            unreachable!()
        };
        grant.renewal = number;
        let access = grant.id();
        let logins = [held];
        let login = &logins[0];
        let early = || early(login, RENEWED).lapsed_by(login, Lapse::Early(access));
        let mut secrets = BTreeMap::new();
        let unavailable = Node {
            status: 503,
            ..FREE
        };
        let steps = with_secrets(&logins, early(), unavailable, &mut secrets);
        assert!(steps.contains(&Step::Asked));
        let outcome = Op::Unrenewed {
            account: login.registered(),
            number,
            ends: RENEWED,
            renews_at: RENEWED - 60_000,
        };
        assert_eq!(told(steps).as_slice(), std::slice::from_ref(&outcome));
        let again = with_secrets(&logins, early(), FREE, &mut secrets);
        assert!(!again.contains(&Step::Asked));
        assert_eq!(told(again), [outcome]);
    }
}

#[test]
fn the_ordinary_renewal_still_runs_after_an_unanswered_early_one() {
    let logins = [login("a", RENEWED)];
    let login = &logins[0];
    let mut secrets = BTreeMap::new();
    let unavailable = Node {
        status: 429,
        ..FREE
    };
    let steps = with_secrets(&logins, early(login, RENEWED), unavailable, &mut secrets);
    assert!(matches!(told(steps).as_slice(), [Op::Unrenewed { .. }]));
    let settled = || early(login, RENEWED).lapsed_by(login, Lapse::Access(RENEWED));
    let again = with_secrets(&logins, settled(), FREE, &mut secrets);
    assert!(!again.contains(&Step::Asked));
    assert!(told(again).is_empty());
    let ordinary = Node {
        now: RENEWED - 60_000,
        ..FREE
    };
    let due = with_secrets(&logins, settled(), ordinary, &mut secrets);
    assert!(due.contains(&Step::Asked));
    assert!(matches!(
        told(due).as_slice(),
        [Op::Renewed { number: 1, .. }]
    ));
}

#[test]
fn a_renewed_access_is_kept_before_any_other_login_is_read_and_told_with_when_it_ends() {
    let renewed = login("a", DUE);
    let other = login("b", RENEWED);
    let logins = [renewed.clone(), other.clone()];
    let chain = Chain::of(&logins, State::Ready)
        .knows(&renewed, DUE, None)
        .knows(&other, RENEWED, Some(RENEWED - 60_000));
    let steps = renewal(&logins, chain, FREE);
    let asked = steps.iter().position(|step| *step == Step::Asked).unwrap();
    let after = &steps[asked + 1..asked + 6];
    let kept_first = [
        Step::Held,
        Step::Read,
        Step::Read,
        Step::Kept,
        Step::Unlocked,
    ];
    assert_eq!(after, kept_first, "the accounts, then this login's grant");
    let known = first_renewal(&renewed);
    assert_eq!(told(steps), [known]);
}

#[test]
fn a_login_another_run_is_renewing_is_not_told_of() {
    let logins = [login("a", DUE)];
    let chain = Chain::of(&logins, State::Ready).knows(&logins[0], DUE, None);
    let busy = Node {
        lock: Lock::Busy,
        ..FREE
    };
    let steps = renewal(&logins, chain, busy);
    assert!(!steps.contains(&Step::Asked));
    assert!(told(steps).is_empty());
}

#[test]
fn a_renewal_its_provider_does_not_answer_is_told_with_the_access_still_held() {
    let logins = [login("a", DUE)];
    let chain = Chain::of(&logins, State::Ready).knows(&logins[0], DUE, None);
    let unavailable = Node {
        status: 503,
        ..FREE
    };
    let steps = renewal(&logins, chain, unavailable);
    assert!(!steps.contains(&Step::Kept));
    assert_eq!(told(steps), [holds(&logins[0], DUE, 60_000)]);
}

#[test]
fn a_login_whose_tokens_would_come_from_inside_the_computer_asks_nothing_there() {
    let mut inside = login("a", DUE);
    if let Auth::Grant(grant) = &mut inside.auth {
        grant.token_url = "http://127.0.0.1:9009/token".to_owned();
    }
    let logins = [inside];
    let chain = Chain::of(&logins, State::Ready).knows(&logins[0], DUE, None);
    let steps = renewal(&logins, chain, FREE);
    assert!(!steps.contains(&Step::Asked) && !steps.contains(&Step::Kept));
}

#[test]
fn a_login_is_renewed_only_once_the_moment_its_node_said_has_come() {
    let logins = [login("a", DUE)];
    let said = Chain::of(&logins, State::Ready).knows(&logins[0], DUE, Some(1));
    let steps = renewal(&logins, said, FREE);
    assert!(!steps.contains(&Step::Asked), "model would call it settled");
    let come = Chain::of(&logins, State::Ready).knows(&logins[0], DUE, Some(0));
    assert!(renewal(&logins, come, FREE).contains(&Step::Asked));
}

#[test]
fn a_login_lapsed_by_its_access_is_renewed_and_one_refused_itself_is_not() {
    let logins = [login("a", DUE)];
    let lapsed = || Chain::of(&logins, State::Lapsed(WHY.to_owned()));
    let by_its_access = lapsed().lapsed_by(&logins[0], Lapse::Access(DUE));
    let steps = renewal(&logins, by_its_access, FREE);
    assert_eq!(told(steps), [first_renewal(&logins[0])]);
    let before_lapses_were_kept = renewal(&logins, lapsed(), FREE);
    assert!(before_lapses_were_kept.contains(&Step::Asked));
    let itself = lapsed().lapsed_by(&logins[0], Lapse::Account);
    let steps = renewal(&logins, itself, FREE);
    assert!(!steps.contains(&Step::Asked));
    assert!(told(steps).is_empty());
}

#[test]
fn a_refused_login_names_its_access_and_every_other_refusal_is_of_the_account() {
    let of_the_account = Report::Refused {
        why: WHY.to_owned(),
    };
    let of_its_access = Report::RefusedAccess {
        why: WHY.to_owned(),
        ends: DUE,
    };
    let held = login("a", DUE);
    assert_eq!(refusal(&held, 401, WHY.to_owned()), of_its_access);
    assert_eq!(refusal(&held, 403, WHY.to_owned()), of_the_account);
    let mut replacement = held.clone();
    if let Auth::Grant(grant) = &mut replacement.auth {
        grant.renewal = Some(2);
    }
    let refused = Report::RefusedRenewal {
        why: WHY.to_owned(),
        number: 2,
    };
    assert_eq!(refusal(&replacement, 401, WHY.to_owned()), refused);
    let key = account("anthropic", "a");
    assert_eq!(refusal(&key, 401, WHY.to_owned()), of_the_account);
}
