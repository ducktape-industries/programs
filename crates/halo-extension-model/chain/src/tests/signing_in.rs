//! An account joining by ops alone: a plan's sign-in from its page to its registration, a key, and the
//! ask which login an account is, each met by strangers, restarts, races and a node that left.
use contract::login::{Login, Named};
use contract::sign_in::{Joining, Opening, SignIn, SignInReport, Stage};

use super::*;

fn owner_signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn claude(label: &str) -> Joining {
    Joining::New {
        way: "claude".into(),
        label: label.into(),
    }
}

fn again(name: &str) -> Joining {
    Joining::Again { name: name.into() }
}

fn open_op(account: Joining, node: Option<[u8; 32]>, helper: Option<u64>) -> Op {
    Op::OpenSignIn {
        provider: "anthropic".into(),
        account,
        node: node.map(|node| node.to_vec()),
        helper,
    }
}

fn open(chain: &MockChain, key: &[u8], account: Joining, node: [u8; 32]) -> u64 {
    let op = open_op(account, Some(node), None);
    let number = chain.submit(owner_signed(key), PROGRAM, &op).unwrap();
    abi::decode(&number).unwrap()
}

fn finish(chain: &MockChain, key: &[u8], number: u64, returned: &str) -> Result<(), Error> {
    let op = Op::FinishSignIn {
        number,
        returned: returned.into(),
    };
    chain.submit(owner_signed(key), PROGRAM, &op).map(drop)
}

fn says(chain: &MockChain, node: [u8; 32], number: u64, report: SignInReport) -> Result<(), Error> {
    node_says(chain, node, &Op::ReportSignIn { number, report }).map(drop)
}

fn page(number: u64) -> Opening {
    Opening {
        url: format!("https://claude.example/authorize?state={number}"),
        back: String::new(),
    }
}

fn opened(chain: &MockChain, key: &[u8], account: Joining, node: [u8; 32]) -> u64 {
    let number = open(chain, key, account, node);
    says(chain, node, number, SignInReport::Opened(page(number))).unwrap();
    number
}

fn sign_ins(chain: &MockChain, opener: &[u8]) -> Vec<SignIn> {
    let asked = Query::SignIns {
        opener: account_of(chain, opener),
    };
    let Reply::SignIns(sign_ins) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("SignIns answers SignIns");
    };
    sign_ins
}

fn stage(chain: &MockChain, opener: &[u8], number: u64) -> Stage {
    let found = (sign_ins(chain, opener).into_iter()).find(|sign_in| sign_in.number == number);
    found.expect("the sign-in stands").stage
}

fn told(chain: &MockChain, node: [u8; 32]) -> Vec<u64> {
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let node = node.to_vec();
    let steps = TO_SIGN_IN.scan(&ctx, TO_SIGN_IN.prefix_of(&node)).unwrap();
    steps.into_iter().map(|(_, number)| number).collect()
}

fn statuses(chain: &MockChain) -> Vec<AccountStatus> {
    let asked = Query::Status {
        page: PageRequest::first(10),
    };
    let Reply::Status(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Status answers Status");
    };
    page.items
}

fn waits(chain: &MockChain) -> usize {
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    CHECKED_FOR.left.all(&ctx).unwrap().len()
}

fn acts_as_itself(chain: &MockChain) {
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: HARNESS.into(),
    };
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
}

fn called<T: BorshDeserialize>(chain: &MockChain, op: Op) -> T {
    chain
        .submit(owner_signed(OWNER_KEY), HARNESS, &Fake::Call(op))
        .unwrap();
    let last = answers(chain, HARNESS).pop().unwrap();
    abi::decode(&last.unwrap()).unwrap()
}

#[test]
fn a_plan_signed_in_becomes_an_account_of_its_opener_which_its_node_then_checks() {
    let chain = chain();
    let owner = account_of(&chain, OWNER_KEY);
    let number = open(&chain, OWNER_KEY, claude("Team"), NODE);
    assert_eq!(told(&chain, NODE), [number]);
    assert_eq!(stage(&chain, OWNER_KEY, number), Stage::Opening);
    let early = finish(&chain, OWNER_KEY, number, "code").unwrap_err();
    assert_eq!(early.code, code::WRONG_STATE);

    says(&chain, NODE, number, SignInReport::Opened(page(number))).unwrap();
    assert!(told(&chain, NODE).is_empty(), "each step is told once");
    let empty = finish(&chain, OWNER_KEY, number, "  ").unwrap_err();
    assert_eq!(empty.code, code::INVALID_INPUT);
    finish(&chain, OWNER_KEY, number, " code#state\n").unwrap();
    let finishing = Stage::Finishing {
        page: page(number),
        returned: "code#state".into(),
    };
    assert_eq!(stage(&chain, OWNER_KEY, number), finishing);
    assert_eq!(told(&chain, NODE), [number]);
    let twice = finish(&chain, OWNER_KEY, number, "code").unwrap_err();
    assert_eq!(twice.code, code::WRONG_STATE);

    let made = SignInReport::SignedIn(b"sealed".to_vec());
    says(&chain, NODE, number, made.clone()).unwrap();
    let [account] = statuses(&chain).try_into().unwrap();
    assert_eq!(account.label.as_deref(), Some("Team"));
    assert_eq!(account.account.owner, owner);
    assert_eq!(account.account.kind, Kind::Grant);
    assert_eq!(account.account.base, BASE);
    assert_eq!(account.account.state, State::Waiting);
    let name = account.account.name;
    assert_eq!(waiting(&chain, NODE), [(name.clone(), b"sealed".to_vec())]);
    let registered = Registered {
        provider: "anthropic".into(),
        name: name.clone(),
        number: account.registration,
    };
    assert_eq!(
        stage(&chain, OWNER_KEY, number),
        Stage::SignedIn(registered)
    );
    says(&chain, NODE, number, made).unwrap();
    assert_eq!(statuses(&chain)[0].registration, account.registration);
    took(&chain, NODE, "anthropic", &name, State::Ready).unwrap();
    assert_eq!(held(&chain)[0].state, State::Ready);
    let over = finish(&chain, OWNER_KEY, number, "code").unwrap_err();
    assert_eq!(over.code, code::WRONG_STATE);
    assert!(over.message.contains(&name), "{over}");
}

#[test]
fn a_code_that_was_not_taken_leaves_the_page_open_for_another() {
    let chain = chain();
    let number = opened(&chain, OWNER_KEY, claude("Team"), NODE);
    finish(&chain, OWNER_KEY, number, "yesterday's").unwrap();
    let refused = SignInReport::Refused("the code is too old".into());
    says(&chain, NODE, number, refused).unwrap();
    let open = Stage::Open {
        page: page(number),
        refused: Some("the code is too old".into()),
    };
    assert_eq!(stage(&chain, OWNER_KEY, number), open);
    assert!(statuses(&chain).is_empty());
    finish(&chain, OWNER_KEY, number, "today's").unwrap();
    says(&chain, NODE, number, SignInReport::SignedIn(vec![1])).unwrap();
    assert_eq!(statuses(&chain).len(), 1);
}

#[test]
fn a_sign_in_is_finished_by_its_opener_or_helper_and_said_of_by_its_node_alone() {
    let chain = chain();
    let helper = account_of(&chain, OTHER_KEY);
    let alone = opened(&chain, OWNER_KEY, claude("Alone"), NODE);
    let stranger = finish(&chain, OTHER_KEY, alone, "my own login").unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    let other_node = says(&chain, OTHER, alone, SignInReport::Failed("no".into()));
    assert_eq!(other_node.unwrap_err().code, code::UNAUTHORIZED);

    let op = open_op(claude("Helped"), Some(NODE), Some(helper));
    let number = chain.submit(owner_signed(OWNER_KEY), PROGRAM, &op).unwrap();
    let helped: u64 = abi::decode(&number).unwrap();
    says(&chain, NODE, helped, SignInReport::Opened(page(helped))).unwrap();
    finish(&chain, OTHER_KEY, helped, "code").unwrap();
    says(&chain, NODE, helped, SignInReport::SignedIn(vec![1])).unwrap();
    let [account] = statuses(&chain).try_into().unwrap();
    assert_eq!(account.account.owner, account_of(&chain, OWNER_KEY));
}

#[test]
fn a_lapsed_account_is_signed_in_again_on_its_node_under_its_name_and_label() {
    let chain = chain();
    let first = opened(&chain, OWNER_KEY, claude("Team"), NODE);
    finish(&chain, OWNER_KEY, first, "code").unwrap();
    says(&chain, NODE, first, SignInReport::SignedIn(vec![1])).unwrap();
    say(&chain, OTHER_KEY, RIVAL, "behind");
    let before = statuses(&chain)
        .into_iter()
        .find(|account| account.label.is_some())
        .unwrap();
    let name = before.account.name.clone();
    took(&chain, NODE, "anthropic", &name, State::Ready).unwrap();
    let id = Registered {
        provider: "anthropic".into(),
        name: name.clone(),
        number: before.registration,
    };
    let lapsed = Op::Lapsed {
        account: id,
        why: "refused".into(),
    };
    node_says(&chain, NODE, &lapsed).unwrap();

    let op = open_op(again(&name), None, None);
    let not_theirs = chain
        .submit(owner_signed(OTHER_KEY), PROGRAM, &op)
        .unwrap_err();
    assert_eq!(not_theirs.code, code::UNAUTHORIZED);
    assert!(
        not_theirs.message.ends_with(" to send this op"),
        "{not_theirs}"
    );
    let number = chain.submit(owner_signed(OWNER_KEY), PROGRAM, &op).unwrap();
    let number: u64 = abi::decode(&number).unwrap();
    assert_eq!(told(&chain, NODE), [number], "the account's own node");
    says(&chain, NODE, number, SignInReport::Opened(page(number))).unwrap();
    finish(&chain, OWNER_KEY, number, "code").unwrap();
    says(&chain, NODE, number, SignInReport::SignedIn(vec![2])).unwrap();
    let after = statuses(&chain)
        .into_iter()
        .find(|account| account.account.name == name)
        .unwrap();
    assert_eq!(after.label, before.label);
    assert_ne!(after.registration, before.registration);
    assert_eq!(after.account.state, State::Waiting);
    assert_eq!(order(&chain).len(), 2);
}

#[test]
fn a_node_left_out_is_the_only_one_that_can_hold_the_login_and_else_is_asked_for() {
    let chain = chain();
    let op = open_op(claude("Team"), None, None);
    let several = chain
        .submit(owner_signed(OWNER_KEY), PROGRAM, &op)
        .unwrap_err();
    assert_eq!(several.code, code::INVALID_INPUT);
    for node in [NODE, OTHER, RIVAL] {
        assert!(several.message.contains(&abi::hex(&node)), "{several}");
    }
    unplaced(&chain, OTHER);
    unplaced(&chain, RIVAL);
    chain.submit(owner_signed(OWNER_KEY), PROGRAM, &op).unwrap();
    assert_eq!(told(&chain, NODE).len(), 1);
    let gone = open_op(claude("Team"), Some(OTHER), None);
    let gone = chain
        .submit(owner_signed(OWNER_KEY), PROGRAM, &gone)
        .unwrap_err();
    assert_eq!(gone.code, code::WRONG_STATE);
    let needs_a_shell = Op::OpenSignIn {
        provider: handed::PROVIDER.into(),
        account: Joining::New {
            way: handed::WAY.into(),
            label: "Plan".into(),
        },
        node: None,
        helper: None,
    };
    let none = chain
        .submit(owner_signed(OWNER_KEY), PROGRAM, &needs_a_shell)
        .unwrap_err();
    assert_eq!(none.code, code::WRONG_STATE);
    assert!(none.message.contains(r#""add":["shell"]"#), "{none}");
}

#[test]
fn where_model_runs_nowhere_an_account_is_refused_with_the_op_its_nodes_owner_starts_it_by() {
    let chain = chain();
    for node in [NODE, OTHER, RIVAL] {
        unplaced(&chain, node);
    }
    let submitted = |op: &Op| chain.submit(owner_signed(OWNER_KEY), PROGRAM, op);
    let place = |node: &str| {
        format!(r#"halo's PlaceOn, {{"place_on":{{"node":"{node}","program":"{PROGRAM}"}}}}"#)
    };
    let sign_in = open_op(claude("Team"), None, None);
    let nowhere = submitted(&sign_in).unwrap_err();
    assert_eq!(nowhere.code, code::WRONG_STATE);
    assert!(nowhere.message.contains(&place("<its key>")), "{nowhere}");
    let here = submitted(&open_op(claude("Team"), Some(NODE), None)).unwrap_err();
    let new = Joining::New {
        way: "anthropic-key".into(),
        label: "Team key".into(),
    };
    let key = key_op(new, NODE);
    let sealed = submitted(&key).unwrap_err();
    for refused in [here, sealed] {
        assert_eq!(refused.code, code::WRONG_STATE);
        assert!(
            refused.message.contains(&place(&abi::hex(&NODE))),
            "{refused}"
        );
    }

    let started = halo::Op::PlaceOn {
        node: NODE.to_vec(),
        program: PROGRAM.into(),
        folder: None,
    };
    chain
        .submit(owner_signed(OWNER_KEY), halo::PROGRAM, &started)
        .unwrap();
    submitted(&key).unwrap();
    submitted(&sign_in).unwrap();
    assert_eq!(told(&chain, NODE).len(), 1);
}

#[test]
fn an_opener_keeps_its_newest_sign_ins_and_no_other_opener_loses_one() {
    let chain = chain();
    let rival = open(&chain, OTHER_KEY, claude("Rival"), NODE);
    let opened: Vec<u64> = (0..9)
        .map(|_| open(&chain, OWNER_KEY, claude("Team"), NODE))
        .collect();
    let kept = sign_ins(&chain, OWNER_KEY);
    let numbers: Vec<u64> = kept.iter().map(|sign_in| sign_in.number).collect();
    let newest: Vec<u64> = opened[1..].iter().rev().copied().collect();
    assert_eq!(numbers, newest);
    let mut names: Vec<&String> = kept.iter().map(|sign_in| &sign_in.name).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), kept.len(), "each is for an account of its own");
    says(&chain, NODE, opened[0], SignInReport::Opened(page(1))).unwrap();
    let let_go = finish(&chain, OWNER_KEY, opened[0], "code").unwrap_err();
    assert_eq!(let_go.code, code::NOT_FOUND);
    assert_eq!(stage(&chain, OTHER_KEY, rival), Stage::Opening);
}

#[test]
fn a_name_another_account_took_meanwhile_fails_the_sign_in_and_not_its_nodes_op() {
    let chain = chain();
    let number = opened(&chain, OWNER_KEY, claude("Team"), NODE);
    let name = sign_ins(&chain, OWNER_KEY)[0].name.clone();
    add_as(&chain, OTHER_KEY, RIVAL, &name, BASE).unwrap();
    finish(&chain, OWNER_KEY, number, "code").unwrap();
    says(&chain, NODE, number, SignInReport::SignedIn(vec![1])).unwrap();
    let Stage::Failed(why) = stage(&chain, OWNER_KEY, number) else {
        panic!("the name is another's");
    };
    assert!(why.contains(&name), "{why}");
    assert_eq!(statuses(&chain).len(), 1);
}

#[test]
fn a_node_that_left_ends_what_it_was_told_and_takes_no_code() {
    let chain = chain();
    let open = opened(&chain, OWNER_KEY, claude("Open"), NODE);
    let opening = open_op(claude("Opening"), Some(NODE), None);
    let opening = chain
        .submit(owner_signed(OWNER_KEY), PROGRAM, &opening)
        .unwrap();
    let opening: u64 = abi::decode(&opening).unwrap();
    unplaced(&chain, NODE);
    lost(&chain, NODE).unwrap();
    assert!(told(&chain, NODE).is_empty());
    let over = stage(&chain, OWNER_KEY, opening);
    assert!(matches!(over, Stage::Failed(_)), "{over:?}");
    let gone = finish(&chain, OWNER_KEY, open, "code").unwrap_err();
    assert_eq!(gone.code, code::WRONG_STATE);
}

#[test]
fn a_program_that_opens_one_hears_its_page_then_whether_the_account_is_ready() {
    let chain = chain();
    acts_as_itself(&chain);
    let number: u64 = called(&chain, open_op(claude("Agent"), Some(NODE), None));
    assert_eq!(waits(&chain), 1, "the page is not open yet");
    says(&chain, NODE, number, SignInReport::Opened(page(number))).unwrap();
    assert_eq!(waits(&chain), 0);
    let finish = Op::FinishSignIn {
        number,
        returned: "code".into(),
    };
    chain
        .submit(owner_signed(OWNER_KEY), HARNESS, &Fake::Call(finish))
        .unwrap();
    says(&chain, NODE, number, SignInReport::SignedIn(vec![1])).unwrap();
    assert_eq!(waits(&chain), 1, "its node has not checked it yet");
    let name = held(&chain)[0].name.clone();
    took(&chain, NODE, "anthropic", &name, State::Ready).unwrap();
    assert_eq!(waits(&chain), 0);
}

fn key_op(account: Joining, node: [u8; 32]) -> Op {
    Op::AddKey {
        provider: "anthropic".into(),
        account,
        node: node.to_vec(),
        sealed: b"sealed key".to_vec(),
    }
}

#[test]
fn a_key_joins_as_an_account_of_its_signer_or_takes_the_place_of_what_theirs_holds() {
    let chain = chain();
    let new = Joining::New {
        way: "anthropic-key".into(),
        label: "Spare".into(),
    };
    let added = chain
        .submit(owner_signed(OWNER_KEY), PROGRAM, &key_op(new, NODE))
        .unwrap();
    let added: Registered = abi::decode(&added).unwrap();
    let [account] = statuses(&chain).try_into().unwrap();
    assert_eq!(account.registration, added.number);
    assert_eq!(account.label.as_deref(), Some("Spare"));
    assert_eq!(account.account.kind, Kind::Key);
    assert_eq!(account.account.owner, account_of(&chain, OWNER_KEY));
    assert_eq!(
        waiting(&chain, NODE),
        [(added.name.clone(), b"sealed key".to_vec())]
    );
    let moved = key_op(again(&added.name), OTHER);
    let theirs = chain
        .submit(owner_signed(OTHER_KEY), PROGRAM, &moved)
        .unwrap_err();
    assert_eq!(theirs.code, code::UNAUTHORIZED);
    let again = chain
        .submit(owner_signed(OWNER_KEY), PROGRAM, &moved)
        .unwrap();
    let again: Registered = abi::decode(&again).unwrap();
    assert_eq!(again.name, added.name);
    assert_ne!(again.number, added.number);
    assert_eq!(on(&chain, OTHER), [added.name]);
    let a_plan = key_op(claude("Team"), NODE);
    let a_plan = chain
        .submit(owner_signed(OWNER_KEY), PROGRAM, &a_plan)
        .unwrap_err();
    assert_eq!(a_plan.code, code::INVALID_INPUT);
}

fn ask_op(name: &str, number: Option<u64>, to: [u8; 32]) -> Op {
    Op::AskLogin {
        account: Registered {
            provider: "anthropic".into(),
            name: name.into(),
            number,
        },
        to,
    }
}

fn login_of(chain: &MockChain, name: &str) -> Option<Login> {
    let asked = Query::Login {
        provider: "anthropic".into(),
        name: name.into(),
    };
    let Reply::Login(login) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Login answers Login");
    };
    login
}

fn named(chain: &MockChain, node: [u8; 32], to: [u8; 32], sealed: &[u8]) -> Result<(), Error> {
    let account = Registered {
        provider: "anthropic".into(),
        name: "a".into(),
        number: statuses(chain)[0].registration,
    };
    let op = Op::ReportLogin {
        account,
        to,
        named: Named::Sealed(sealed.to_vec()),
    };
    node_says(chain, node, &op).map(drop)
}

#[test]
fn which_login_an_account_is_goes_to_the_key_its_owner_named_last() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    let (first, second) = ([1; 32], [2; 32]);
    let ask = |key: &[u8], to| {
        let op = ask_op("a", None, to);
        chain.submit(owner_signed(key), PROGRAM, &op).map(drop)
    };
    assert_eq!(login_of(&chain, "a"), None);
    assert_eq!(ask(OTHER_KEY, first).unwrap_err().code, code::UNAUTHORIZED);
    ask(OWNER_KEY, first).unwrap();
    ask(OWNER_KEY, second).unwrap();
    let unanswered = Login {
        to: second,
        named: None,
    };
    assert_eq!(login_of(&chain, "a"), Some(unanswered.clone()));
    named(&chain, NODE, first, b"to the first key").unwrap();
    assert_eq!(login_of(&chain, "a"), Some(unanswered));
    assert_eq!(
        named(&chain, OTHER, second, b"forged").unwrap_err().code,
        code::UNAUTHORIZED
    );
    named(&chain, NODE, second, b"sealed").unwrap();
    let answered = Login {
        to: second,
        named: Some(Named::Sealed(b"sealed".to_vec())),
    };
    assert_eq!(login_of(&chain, "a"), Some(answered.clone()));
    named(&chain, NODE, second, b"said twice").unwrap();
    assert_eq!(login_of(&chain, "a"), Some(answered));
    add_as(&chain, OWNER_KEY, NODE, "a", BASE).unwrap();
    assert_eq!(login_of(&chain, "a"), None, "another login may stand there");
}

#[test]
fn an_ask_its_node_left_unanswered_ends_and_one_of_a_removed_account_is_gone() {
    let chain = chain();
    acts_as_itself(&chain);
    let new = Joining::New {
        way: "anthropic-key".into(),
        label: "Agent".into(),
    };
    let account: Registered = called(&chain, key_op(new, NODE));
    took(&chain, NODE, "anthropic", &account.name, State::Ready).unwrap();
    let ask = || {
        let op = Fake::Call(ask_op(&account.name, account.number, [1; 32]));
        chain.submit(owner_signed(OWNER_KEY), HARNESS, &op).unwrap();
        assert!(answers(&chain, HARNESS).pop().unwrap().is_ok());
    };
    ask();
    assert_eq!(waits(&chain), 1);
    ask();
    assert_eq!(waits(&chain), 1, "the ask before it was let go");
    unplaced(&chain, NODE);
    lost(&chain, NODE).unwrap();
    assert_eq!(waits(&chain), 0);
    let left = login_of(&chain, &account.name).unwrap();
    assert!(matches!(left.named, Some(Named::Unnamed(_))), "{left:?}");
    let remove = Op::Remove {
        provider: "anthropic".into(),
        name: account.name.clone(),
    };
    chain
        .submit(owner_signed(OWNER_KEY), HARNESS, &Fake::Call(remove))
        .unwrap();
    assert_eq!(login_of(&chain, &account.name), None);
}

#[test]
fn an_upgrade_closes_the_lanes_a_sign_in_went_over() {
    let chain = chain();
    let lanes = ["login", "sign-in"].map(|lane| format!("{PROGRAM}/{lane}"));
    for name in &lanes {
        let open = halo::Op::Open {
            name: name.clone(),
            cap: halo::Class::Client,
        };
        chain
            .submit(Origin::Program(PROGRAM.into()), halo::PROGRAM, &open)
            .unwrap();
    }
    chain
        .upgrade(PROGRAM, ::program::BlobId::Sha256([7; 32]))
        .unwrap();
    for name in lanes {
        let asked = halo::Query::Lane { name };
        let listed: halo::Reply = chain.query(halo::PROGRAM, &asked).unwrap();
        assert!(matches!(listed, halo::Reply::Lane(None)), "{listed:?}");
    }
}
