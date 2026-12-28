//! Who may read a secret, as an ask meets it: an account the owner picked is admitted as it asks, and
//! once let out each ask of theirs is gone, however far it had come, with nothing said twice.
use notifications_contract::{Notice, Strength};

use super::*;
use crate::state::BEHIND;

const KEVIN: u64 = 66;

fn unshared(host: &MockHost) {
    let create = Op::Create {
        name: "github".into(),
        kind: SecretKind::Value,
        label: "GitHub token".into(),
        access: Access::default(),
    };
    by(host, ORTHORY, create).unwrap();
    stored(host, VAULT).unwrap();
    held(host, VAULT, None).unwrap();
}

fn let_in(host: &MockHost, accounts: &[u64]) {
    let op = Op::Offer {
        name: "github".into(),
        accounts: accounts.to_vec(),
    };
    by(host, ORTHORY, op).unwrap();
}

fn let_out(host: &MockHost, account: u64) {
    let op = Op::Withdraw {
        name: "github".into(),
        accounts: vec![account],
    };
    by(host, ORTHORY, op).unwrap();
}

fn asks_as(host: &MockHost, account: u64, device: [u8; 32]) -> Result<(), Error> {
    signed(host, &device, Some(account), delivery("github"))
}

fn answer(id: u64) -> Op {
    let sealed = b"sealed to the phone".to_vec();
    Op::Answer { id, sealed }
}

fn may_read(host: &MockHost, account: u64) -> bool {
    let query = Query::MayRead {
        owner: ORTHORY,
        name: "github".into(),
        account,
    };
    match asked(host, query) {
        Reply::MayRead(may) => may,
        other => panic!("{other:?}"),
    }
}

fn asking(host: &MockHost) -> Vec<Option<u64>> {
    asks(host).into_iter().map(|entry| entry.ask.by).collect()
}

/// The choice its owner answers account `by`'s ask with.
fn asked_for(id: u64, by: u64) -> approvals::Op {
    let approvals::Op::Ask {
        target, signers, ..
    } = asked_of(id)
    else {
        panic!("asked_of asks a choice");
    };
    approvals::Op::Ask {
        target,
        why: format!("account {by} asks for github on a device"),
        signers,
    }
}

fn withdrawn(id: u64) -> approvals::Op {
    let key = id.to_string();
    approvals::Op::WithdrawChoice { key }
}

#[test]
fn an_account_picked_gets_the_value_with_nobody_asked_and_the_owners_own_device_still_waits() {
    let host = world();
    unshared(&host);
    let refused = asks_as(&host, KEVIN, PHONE).unwrap_err();
    assert_eq!(
        refused.message,
        "account 66 may not read this secret: its maker lets an account read it with Offer"
    );
    let_in(&host, &[KEVIN]);
    assert!(may_read(&host, KEVIN) & may_read(&host, ORTHORY));
    assert!(!may_read(&host, STRANGER));
    told(&host);
    asks_as(&host, KEVIN, PHONE).unwrap();
    assert_eq!(state(&host, 0), AskState::Admitted);
    assert_eq!(choices_alone(&host), []);
    by_node(&host, VAULT, answer(0)).unwrap();
    assert!(matches!(state(&host, 0), AskState::Answered { .. }));
    asks_as(&host, ORTHORY, TABLET).unwrap();
    assert_eq!(state(&host, 1), AskState::WaitingOwner);
    assert_eq!(choices_alone(&host), [asked_of(1)]);
}

#[test]
fn a_picked_accounts_ask_made_before_the_value_is_admitted_as_it_comes_and_asks_no_choice() {
    let host = world();
    moves::founded(&host.exec(env()), crate::upgrade::MOVES);
    github(&host);
    let_in(&host, &[KEVIN]);
    told(&host);
    asks_as(&host, KEVIN, PHONE).unwrap();
    assert_eq!(state(&host, 0), AskState::WaitingValue);
    let run = &host.exec(env());
    assert_eq!(crate::asks::index_choices_page(run, &page()).unwrap(), None);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    assert_eq!(state(&host, 0), AskState::Admitted);
    assert_eq!(choices_alone(&host), []);
}

#[test]
fn a_picked_account_asks_where_no_program_fills_the_approvals_role() {
    let host = world();
    unshared(&host);
    let_in(&host, &[KEVIN]);
    let unseated = |account: u64, device: [u8; 32]| {
        let env = Env {
            roles: MockHost::roles_with(notifications_contract::ROLE, attribution::PROGRAM),
            ..env()
        };
        let env = env.signed(device.to_vec(), Some(account));
        host.attempt(|| Secrets::execute(&host.exec(env), delivery("github")))
    };
    unseated(ORTHORY, TABLET).unwrap_err();
    unseated(KEVIN, PHONE).unwrap();
    assert_eq!(state(&host, 0), AskState::Admitted);
}

#[test]
fn a_pick_admits_the_ask_that_waited_for_the_owner_and_takes_its_choice_back() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    WORLD.with_borrow_mut(|world| world.admitted.push((READERS, CHIEF)));
    told(&host);
    asks_as(&host, CHIEF, PHONE).unwrap();
    asks_as(&host, ORTHORY, TABLET).unwrap();
    assert_eq!(state(&host, 0), AskState::WaitingOwner);
    assert_eq!(choices_alone(&host), [asked_for(0, CHIEF), asked_of(1)]);
    let_in(&host, &[CHIEF]);
    assert_eq!(state(&host, 0), AskState::Admitted);
    assert_eq!(state(&host, 1), AskState::WaitingOwner);
    let (choices, _) = told(&host);
    assert_eq!(choices, [withdrawn(0)]);
}

#[test]
fn an_account_let_out_that_a_policy_admits_asks_its_owner_again() {
    let host = world();
    github(&host);
    WORLD.with_borrow_mut(|world| world.admitted.push((READERS, CHIEF)));
    let_in(&host, &[CHIEF]);
    asks_as(&host, CHIEF, PHONE).unwrap();
    told(&host);
    let_out(&host, CHIEF);
    assert_eq!(state(&host, 0), AskState::WaitingValue);
    let (choices, _) = told(&host);
    assert_eq!(choices, [asked_for(0, CHIEF)]);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    assert_eq!(state(&host, 0), AskState::WaitingOwner);
}

#[test]
fn letting_an_account_out_takes_its_waiting_admitted_and_answered_asks_and_no_other() {
    let host = world();
    unshared(&host);
    let_in(&host, &[KEVIN, CHIEF]);
    asks_as(&host, KEVIN, PHONE).unwrap();
    by_node(&host, VAULT, answer(0)).unwrap();
    asks_as(&host, KEVIN, TABLET).unwrap();
    asks_as(&host, CHIEF, PHONE).unwrap();
    told(&host);
    let_out(&host, KEVIN);
    assert_eq!(asking(&host), [Some(CHIEF)]);
    assert_eq!(state(&host, 2), AskState::Admitted);
    let (choices, _) = told(&host);
    assert_eq!(choices, []);
    let gone = by_node(&host, VAULT, answer(1)).unwrap_err();
    assert_eq!(gone.code, code::NOT_FOUND);
    let refused = asks_as(&host, KEVIN, PHONE).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    let_in(&host, &[KEVIN]);
    assert_eq!(asking(&host), [Some(CHIEF)], "let in anew it asks anew");
    lost(&host, VAULT).unwrap();
    asks_as(&host, KEVIN, PHONE).unwrap();
    assert_eq!(state(&host, 3), AskState::WaitingValue);
    let_out(&host, KEVIN);
    assert_eq!(asking(&host), [Some(CHIEF)]);
}

#[test]
fn an_accounts_asks_past_a_page_go_a_page_a_run_and_meanwhile_none_is_answered() {
    let host = world();
    unshared(&host);
    let_in(&host, &[KEVIN]);
    for device in 0..60 {
        asks_as(&host, KEVIN, [device; 32]).unwrap();
    }
    let_out(&host, KEVIN);
    assert_eq!(BEHIND.all(&host.query(env())).unwrap().len(), 1);
    let refused = by_node(&host, VAULT, answer(55)).unwrap_err();
    assert_eq!(
        refused.message,
        "account 66 may not read this secret: its maker lets an account read it with Offer"
    );
    by(&host, STRANGER, follow()).unwrap();
    assert_eq!(asks(&host), []);
    assert!(BEHIND.all(&host.query(env())).unwrap().is_empty());
}

#[test]
fn a_value_lost_while_readers_change_still_reaches_every_ask() {
    let host = world();
    unshared(&host);
    let_in(&host, &[KEVIN, CHIEF]);
    asks_as(&host, KEVIN, TABLET).unwrap();
    for device in 0..60 {
        asks_as(&host, CHIEF, [device; 32]).unwrap();
    }
    let_out(&host, KEVIN);
    lost(&host, VAULT).unwrap();
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    let refused = by_node(&host, VAULT, answer(60)).unwrap_err();
    assert!(refused.message.contains("a value that is gone"));
    by(&host, STRANGER, follow()).unwrap();
    assert_eq!(state(&host, 60), AskState::Admitted);
    by_node(&host, VAULT, answer(60)).unwrap();
    assert_eq!(asks_of_kevin(&host), 0);
}

fn asks_of_kevin(host: &MockHost) -> usize {
    let mine = |by: &Option<u64>| *by == Some(KEVIN);
    asking(host).iter().filter(|by| mine(by)).count()
}

#[test]
fn a_policy_that_stops_admitting_ends_an_ask_it_had_let_through() {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    WORLD.with_borrow_mut(|world| world.admitted.push((READERS, CHIEF)));
    asks_as(&host, CHIEF, PHONE).unwrap();
    asks_as(&host, CHIEF, TABLET).unwrap();
    by(&host, ORTHORY, Op::Approve { id: 0 }).unwrap();
    WORLD.with_borrow_mut(|world| world.admitted.retain(|(_, account)| *account != CHIEF));
    let refused = by(&host, ORTHORY, Op::Approve { id: 1 }).unwrap_err();
    assert_eq!(
        refused.message,
        "account 17 may not read this secret: its maker lets an account read it with Offer"
    );
    let refused = by_node(&host, VAULT, answer(0)).unwrap_err();
    assert_eq!(
        refused.message,
        "account 17 may not read this secret: its maker lets an account read it with Offer"
    );
    let why = refused.message;
    by_node(&host, VAULT, Op::Unanswerable { id: 0, why }).unwrap();
    assert!(matches!(state(&host, 0), AskState::Failed { .. }));
}

#[test]
fn a_policy_taken_off_ends_the_asks_it_alone_admitted() {
    let host = world();
    github(&host);
    WORLD.with_borrow_mut(|world| world.admitted.push((READERS, CHIEF)));
    let_in(&host, &[KEVIN]);
    asks_as(&host, CHIEF, PHONE).unwrap();
    asks_as(&host, KEVIN, TABLET).unwrap();
    let off = Op::SetAccess {
        name: "github".into(),
        access: Access::default(),
    };
    by(&host, ORTHORY, off).unwrap();
    assert_eq!(asking(&host), [Some(KEVIN)]);
}

#[test]
fn an_offer_from_before_it_let_anyone_read_lets_no_one_read_after_the_upgrade() {
    let host = world();
    unshared(&host);
    let of_secret = store::Set::<(u64, String, u64)>::new("o/");
    of_secret.insert(&host.exec(env()), &(ORTHORY, "github".into(), KEVIN));
    let to_account = store::Set::<(u64, u64, String)>::new("t/");
    to_account.insert(&host.exec(env()), &(KEVIN, ORTHORY, "github".into()));
    assert!(!may_read(&host, KEVIN));
    moves::walked(|| host.exec(env()), crate::upgrade::MOVES);
    assert!(!may_read(&host, KEVIN));
    let left = |prefix: &str| {
        let kept = host.query(env()).scan(::program::Range::prefix(prefix));
        kept.len()
    };
    assert_eq!([left("o/"), left("t/")], [0, 0]);
}

mod notices {
    use ::program::{MockChain, Origin};
    use notifications_contract::Words;

    use super::*;

    const SEAT: &str = "notices";

    fn chain() -> MockChain {
        let roles = MockHost::roles_with(notifications_contract::ROLE, SEAT);
        let mut chain = MockChain::founded(roles);
        chain.seat::<attribution::Attribution>(SEAT);
        chain.seat::<Secrets>(PROGRAM);
        chain.register(SEAT, 901);
        chain.register(PROGRAM, 902);
        for account in [ORTHORY, KEVIN] {
            chain.hold(account.to_be_bytes(), account);
        }
        identity_contract::mock::answer_identity(&chain);
        chain
    }

    fn send(chain: &MockChain, op: Op) {
        let signed = Origin::Signed(ORTHORY.to_be_bytes().to_vec());
        chain.submit(signed, PROGRAM, &op).map(drop).unwrap();
    }

    fn notices(chain: &MockChain) -> Vec<Notice> {
        let query = notifications_contract::Query::LiveNotices {
            recipient: KEVIN,
            page: notifications_contract::PageRequest::first(8),
        };
        match chain.query(SEAT, &query).unwrap() {
            notifications_contract::Reply::Notices(page) => page.items,
            other => panic!("{other:?}"),
        }
    }

    fn words(chain: &MockChain, seq: u64) -> Words {
        let query = notifications_contract::Query::Worded { seq };
        let read = chain.query(SEAT, &query).unwrap();
        let notifications_contract::Reply::Worded(Some(worded)) = read else {
            panic!("Worded answers the notice");
        };
        worded.words.expect("secrets words who may read a secret")
    }

    #[test]
    fn an_account_let_in_is_told_once_whose_secret_it_opens_until_it_is_let_out() {
        let chain = chain();
        let name = "anthropic/key";
        let create = Op::Create {
            name: name.into(),
            kind: SecretKind::Value,
            label: "Anthropic key".into(),
            access: Access::default(),
        };
        send(&chain, create);
        let offer = Op::Offer {
            name: name.into(),
            accounts: vec![KEVIN],
        };
        send(&chain, offer.clone());
        send(&chain, offer.clone());
        let told = notices(&chain);
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].strength, Strength::Alert);
        let read = words(&chain, told[0].change.seq);
        assert_eq!(read.title, "account 15 lets you open anthropic/key");
        assert_eq!(read.body, "Anthropic key");
        let link = "@ducktape-industries/secrets/secret/15/anthropic/key";
        assert_eq!(read.link.as_deref(), Some(link));
        let withdraw = Op::Withdraw {
            name: name.into(),
            accounts: vec![KEVIN],
        };
        send(&chain, withdraw);
        assert!(notices(&chain).is_empty());
        send(&chain, offer);
        assert_eq!(notices(&chain).len(), 1, "let in anew it is told anew");
    }
}
