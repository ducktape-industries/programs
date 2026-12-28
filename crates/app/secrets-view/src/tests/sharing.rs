//! A secret shown to somebody: its owner picks who may open it and takes them off, and whoever was
//! picked finds it under Shared with you, asks for it on their device and opens it there.
use std::cell::RefCell;

use secrets::Op;

use super::*;

const KEVIN: u64 = 66;
const KEEPER: u64 = 67;
const AFAR: u64 = identity::FOREIGN | 1;
const TEAM: u64 = 41;
const DEVICE: [u8; 32] = [9; 32];

type Readers = Rc<RefCell<Vec<u64>>>;

fn face(number: u64, name: &str, kind: identity::Kind) -> identity::Face {
    identity::Face::from(identity::Profile {
        number,
        name: name.into(),
        kind,
    })
}

fn faces() -> Vec<identity::Face> {
    let agent = identity::Kind::Program {
        manager: ORTHORY,
        category: identity::Category::Agent,
        script: None,
        standing: identity::Standing::Active,
    };
    let afar = identity::Kind::Foreign {
        link: 1,
        account: 18,
    };
    vec![
        face(ORTHORY, "orthory", identity::Kind::User),
        face(KEVIN, "Kevin", identity::Kind::User),
        face(KEEPER, "keeper", agent),
        face(AFAR, "kelly", afar),
    ]
}

fn named(cx: &TestAppContext) {
    cx.host().handle::<Asked<identity::Identity>>(|query| {
        let found = identity::mock::found(&faces(), &query);
        Ok(found.unwrap_or(identity::Reply::Account(None)))
    });
    cx.host()
        .handle::<Asked<crosspond_contract::Contract>>(|_| {
            Ok(crosspond_contract::Reply::Link(None))
        });
}

/// The owner's screen over readers each Offer and Withdraw changes, read again as a block `lands`.
fn owned(readers: &Readers) -> TestAppContext {
    let read = readers.clone();
    let cx = hosting(move |query| match query {
        Query::OfferedTo { .. } => Ok(Reply::OfferedTo(page(read.borrow().clone()))),
        query => answer(query),
    });
    named(&cx);
    let held = readers.clone();
    cx.host().handle::<Submit<secrets::Secrets>>(move |op| {
        match op {
            Op::Offer { accounts, .. } => held.borrow_mut().extend(accounts),
            Op::Withdraw { accounts, .. } => {
                held.borrow_mut().retain(|held| !accounts.contains(held));
            }
            _ => {}
        }
        Ok(view::testing::applied(Vec::new()))
    });
    opened(cx, "secret/15/github")
}

fn lands(cx: &mut TestAppContext) {
    cx.host().stand::<secrets::Secrets>().moved();
    cx.run_until_parked();
}

fn open_the_people(cx: &mut TestAppContext) {
    press(cx, "secret-let-in");
    cx.simulate_bounds("secret-let-in-anchor", (24., 120.), (420., 28.));
    cx.run_until_parked();
}

fn has(cx: &TestAppContext, texts: &[&str]) {
    for text in texts {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
}

#[test]
fn a_person_found_by_name_may_open_a_secret_until_a_question_answered_takes_them_off() {
    let readers = Readers::default();
    let mut cx = owned(&readers);
    has(
        &cx,
        &[
            say!(who_can_open_it),
            say!(only_you),
            say!(they_find_it_on_this),
        ],
    );
    open_the_people(&mut cx);
    cx.simulate_input("secret-let-in-search", "ke");
    cx.run_until_parked();
    has(
        &cx,
        &[
            "Kevin",
            "keeper",
            say!(agent_with_a_key_of_its_own),
            say!(another_network_has_no_device),
        ],
    );
    assert!(
        cx.find("secret-let-in-15").is_none(),
        "its owner may already"
    );
    press(&mut cx, "secret-let-in-66");
    lands(&mut cx);
    let offer = Op::Offer {
        name: "github".into(),
        accounts: vec![KEVIN],
    };
    assert_eq!(sent(&cx), [offer]);
    assert!(cx.find("reader-66").is_some(), "{:?}", cx.texts());
    assert!(!cx.has_text(say!(only_you)), "{:?}", cx.texts());
    open_the_people(&mut cx);
    assert!(cx.find("secret-let-in-66").is_none(), "Kevin may already");
    cx.simulate_field_key("secret-let-in-search", "escape");
    cx.run_until_parked();

    press(&mut cx, "reader-66-off");
    has(
        &cx,
        &["Take Kevin off?", &words::take_off_said("Kevin", None)],
    );
    press(&mut cx, "reader-keep");
    assert_eq!(sent(&cx).len(), 1, "left as it was");
    assert!(cx.find("reader-off").is_none());
    press(&mut cx, "reader-66-off");
    press(&mut cx, "reader-take-off");
    lands(&mut cx);
    let withdraw = Op::Withdraw {
        name: "github".into(),
        accounts: vec![KEVIN],
    };
    assert_eq!(sent(&cx).last(), Some(&withdraw));
    has(&cx, &[say!(only_you)]);
    assert!(cx.find("reader-off").is_none());
}

#[test]
fn a_search_that_was_refused_says_so_and_never_that_nobody_matches() {
    let mut cx = owned(&Readers::default());
    open_the_people(&mut cx);
    cx.simulate_input("secret-let-in-search", "nobody");
    cx.run_until_parked();
    has(&cx, &["Nothing matches"]);
    cx.host()
        .refuse::<Asked<identity::Identity>>("unavailable", "no answer");
    cx.simulate_input("secret-let-in-search", "kevin");
    cx.run_until_parked();
    has(&cx, &["no answer"]);
    assert!(!cx.has_text("Nothing matches"), "{:?}", cx.texts());
    named(&cx);
    press(&mut cx, "secret-let-in-retry");
    has(&cx, &["Kevin"]);
}

#[test]
fn an_enter_lets_in_only_whom_the_text_typed_was_answered_with() {
    let readers = Readers::default();
    let mut cx = owned(&readers);
    let enter = |cx: &mut TestAppContext| {
        cx.simulate_submit("secret-let-in-search");
        cx.run_until_parked();
    };
    cx.host().handle::<Asked<identity::Identity>>(|query| {
        let mut found = identity::mock::found(&faces(), &query);
        if let Some(identity::Reply::Found(page)) = &mut found {
            page.next = Some(vec![1]);
        }
        Ok(found.unwrap_or(identity::Reply::Account(None)))
    });
    open_the_people(&mut cx);
    enter(&mut cx);
    cx.host().never::<Asked<identity::Identity>>();
    cx.simulate_input("secret-let-in-search", "ke");
    enter(&mut cx);
    named(&cx);
    cx.host().answer_held::<Asked<identity::Identity>>();
    cx.run_until_parked();
    has(&cx, &["Kevin", "keeper"]);
    assert!(sent(&cx).is_empty(), "nobody was picked unseen");
    enter(&mut cx);
    lands(&mut cx);
    assert_eq!(readers.borrow().len(), 1);
}

#[test]
fn a_reader_with_no_device_here_says_so_beside_their_name() {
    let readers = Readers::new(RefCell::new(vec![KEEPER, AFAR]));
    let cx = owned(&readers);
    has(
        &cx,
        &[
            "keeper",
            say!(agent_opens_with_a_key_of_its_own),
            say!(from_another_network_it_has),
        ],
    );
}

#[test]
fn a_pick_and_a_taking_off_are_done_with_the_keys_alone() {
    let readers = Readers::default();
    let mut cx = owned(&readers);
    cx.simulate_focus("secret-let-in");
    cx.simulate_key_down("secret-let-in", "down");
    cx.run_until_parked();
    cx.simulate_bounds("secret-let-in-anchor", (24., 120.), (420., 28.));
    cx.run_until_parked();
    assert_eq!(focused(&cx), "secret-let-in-search");
    cx.simulate_input("secret-let-in-search", "kevin");
    cx.run_until_parked();
    cx.simulate_submit("secret-let-in-search");
    cx.run_until_parked();
    lands(&mut cx);
    assert_eq!(*readers.borrow(), [KEVIN]);
    assert_eq!(focused(&cx), "secret-let-in");
    by_key(&mut cx, "reader-66-off");
    assert_eq!(focused(&cx), "reader-take-off");
    by_key(&mut cx, "reader-keep");
    assert_eq!(focused(&cx), "reader-66-off");
    by_key(&mut cx, "reader-66-off");
    by_key(&mut cx, "reader-take-off");
    assert!(readers.borrow().is_empty());
    assert_eq!(focused(&cx), "secret-let-in");
}

#[test]
fn a_pick_or_a_taking_off_that_is_refused_leaves_the_list_and_says_why() {
    let readers = Readers::new(RefCell::new(vec![KEVIN]));
    let mut cx = owned(&readers);
    cx.host()
        .handle::<Submit<secrets::Secrets>>(|_| Err(Error::new("unavailable", "no answer")));
    open_the_people(&mut cx);
    press(&mut cx, "secret-let-in-67");
    let said = |cx: &TestAppContext, of: &str| {
        let texts = cx.texts();
        texts.iter().any(|text| text.starts_with(of))
    };
    assert!(said(&cx, "keeper was not added: "), "{:?}", cx.texts());
    assert!(cx.find("reader-67").is_none());
    press(&mut cx, "reader-66-off");
    press(&mut cx, "reader-take-off");
    assert!(said(&cx, "Kevin was not taken off: "), "{:?}", cx.texts());
    assert!(cx.find("reader-66").is_some());
    assert!(cx.find("reader-off").is_some(), "the question stands");
    assert!(cx.lies_over_content("secrets-refused"));
    press(&mut cx, "secrets-refused-dismiss");
    assert!(!said(&cx, "Kevin was not taken off: "), "{:?}", cx.texts());
}

#[test]
fn readers_that_do_not_read_say_so_and_never_only_you() {
    let refused = |query: Query| match query {
        Query::OfferedTo { .. } => Err(Error::new("unavailable", "no answer")),
        query => answer(query),
    };
    let mut cx = opened(hosting(refused), "secret/15/github");
    has(
        &cx,
        &[&words::unread(say!(who_can_open_it_did), "no answer")],
    );
    assert!(!cx.has_text(say!(only_you)), "{:?}", cx.texts());
    cx.host().handle::<Asked<secrets::Secrets>>(answer);
    press(&mut cx, "readers-retry");
    has(&cx, &[say!(only_you)]);
}

#[test]
fn a_permission_made_earlier_is_a_reader_too_and_is_taken_off_like_one() {
    let with_policy = |query: Query| match query {
        Query::Ref { name, .. } => {
            let mut row = secret(&name).secret;
            row.access.read = Some(TEAM);
            Ok(Reply::Ref(Some(row)))
        }
        Query::OfferedTo { .. } => Ok(Reply::OfferedTo(page(vec![KEVIN]))),
        query => answer(query),
    };
    let cx = hosting(with_policy);
    named(&cx);
    cx.host()
        .handle::<Asked<ownership_contract::Contract>>(|_| {
            Ok(ownership_contract::Reply::Policy(Some(
                ownership_contract::Policy {
                    id: TEAM,
                    owner: ownership_contract::Party::Account(ORTHORY),
                    name: "release team".into(),
                    write: ownership_contract::Writers::Listed(Default::default()),
                    retired: false,
                    switched_to: None,
                },
            )))
        });
    let mut cx = opened(cx, "secret/15/github");
    has(&cx, &["release team", say!(permission_you_made_earlier)]);
    press(&mut cx, "reader-66-off");
    has(&cx, &[&words::take_off_said("Kevin", Some("release team"))]);
    press(&mut cx, "reader-keep");
    press(&mut cx, "reader-policy-41-off");
    has(&cx, &[&words::take_policy_off_said("release team")]);
    press(&mut cx, "reader-take-off");
    let off = Op::SetAccess {
        name: "github".into(),
        access: Access::default(),
    };
    assert_eq!(sent(&cx), [off]);
}

/// What the vault answered Kevin's device, or how its ask stands; none where it never asked.
type Asks = Rc<RefCell<Option<AskState>>>;

fn shared_with_kevin(state: &Asks, may: &Rc<Cell<bool>>) -> TestAppContext {
    let (state, may) = (state.clone(), may.clone());
    let mut cx = hosting(move |query| match query {
        Query::Refs { .. } => Ok(Reply::Refs(page(Vec::new()))),
        Query::OpenAsks { .. } => Ok(Reply::Asks(page(Vec::new()))),
        Query::Shared { account, .. } => {
            assert_eq!(account, KEVIN);
            let items = may.get().then(|| secret("github")).into_iter().collect();
            Ok(Reply::Shared(PageRows { items, next: None }))
        }
        Query::MayRead { .. } => Ok(Reply::MayRead(may.get())),
        Query::AsksOf { .. } => {
            let mut entry = device_ask();
            entry.ask.by = Some(KEVIN);
            entry.ask.to = To::Device {
                recipient: sealing::recipient(&DEVICE),
            };
            let asked = state.borrow().clone().map(|state| {
                entry.ask.state = state;
                entry
            });
            Ok(Reply::Asks(page(asked.into_iter().collect())))
        }
        query => answer(query),
    });
    named(&cx);
    cx.host()
        .handle::<StoreSecretGet>(|_| Ok(Some(abi::encode(&DEVICE))));
    cx.open::<Secrets>();
    seat(&mut cx, KEVIN);
    cx
}

fn moves(cx: &mut TestAppContext, state: &Asks, to: AskState) {
    *state.borrow_mut() = Some(to);
    lands(cx);
}

#[test]
fn a_secrets_name_stands_over_whose_it_is_so_neither_cuts_the_other() {
    use view::{Styled as _, div};

    let cx = shared_with_kevin(&Asks::default(), &Rc::new(Cell::new(true)));
    let [words] = cx.node("shared-15-github").children() else {
        panic!("the row holds more than its words");
    };
    let style = words.style().expect("the words are laid out");
    let column = div().flex_col().style().flex_direction;
    assert_eq!(cx.styles()[style].flex_direction, column);
    assert_eq!(words.children().len(), 2, "its name, then whose it is");
}

#[test]
fn whoever_was_let_in_finds_the_secret_and_opens_it_on_their_device() {
    let state = Asks::default();
    let mut cx = shared_with_kevin(&state, &Rc::new(Cell::new(true)));
    has(
        &cx,
        &[
            words::SHARED.said(),
            "From orthory. The github token",
            say!(pick_secret),
        ],
    );
    press(&mut cx, "shared-15-github");
    has(&cx, &["From orthory", say!(on_this_device)]);
    assert!(cx.find("secret-let-in").is_none(), "its owner alone picks");
    assert!(
        cx.find("secret-put-new").is_none(),
        "its owner alone puts one in"
    );
    press(&mut cx, "secret-ask-here");
    let asked = sent(&cx);
    let [
        Op::Ask {
            owner, name, to, ..
        },
    ] = asked.as_slice()
    else {
        panic!("{asked:?}");
    };
    let recipient = sealing::recipient(&DEVICE);
    assert_eq!((*owner, name.as_str()), (ORTHORY, "github"));
    assert_eq!(*to, To::Device { recipient });

    moves(&mut cx, &state, AskState::WaitingValue);
    has(
        &cx,
        &["No value in the vault yet. It comes here once orthory puts one in."],
    );
    moves(&mut cx, &state, AskState::Admitted);
    has(&cx, &[say!(waiting_for_vault_it_comes)]);
    let seeds = Seeds::of(&[5u8; Seeds::DRAWN]);
    let sealed = delivery::seal(recipient, &seeds, b"ghp_token").unwrap();
    moves(&mut cx, &state, AskState::Answered { sealed });
    assert!(!cx.has_text("ghp_token"), "{:?}", cx.texts());
    press(&mut cx, "here-7-show");
    has(&cx, &["ghp_token", &words::only_here(Some("orthory"))]);
    press(&mut cx, "here-7-done");
    assert_eq!(sent(&cx).last(), Some(&Op::Close { id: 7 }));
}

#[test]
fn whoever_only_a_policy_admits_waits_for_the_owners_yes() {
    let state = Asks::new(RefCell::new(Some(AskState::WaitingOwner)));
    let mut cx = shared_with_kevin(&state, &Rc::new(Cell::new(true)));
    press(&mut cx, "shared-15-github");
    has(&cx, &["Waiting for orthory to approve"]);
}

#[test]
fn a_picked_readers_ask_for_a_missing_value_asks_its_owner_for_the_value_alone() {
    let waits_for_a_value = |query: Query| match query {
        Query::OfferedTo { .. } => Ok(Reply::OfferedTo(page(vec![KEVIN]))),
        Query::OpenAsks { .. } => {
            let mut entry = device_ask();
            entry.ask.by = Some(KEVIN);
            entry.ask.state = AskState::WaitingValue;
            Ok(Reply::Asks(page(vec![entry])))
        }
        query => answer(query),
    };
    let cx = hosting(waits_for_a_value);
    named(&cx);
    let cx = opened(cx, "secret/15/github");
    has(&cx, &[&words::gets_it("Kevin")]);
    for said in [say!(approve_or_decline_it_in), say!(no_value_in_vault)] {
        assert!(!cx.has_text(said), "{said}: {:?}", cx.texts());
    }
    assert!(
        cx.find("secret-value").is_some(),
        "the value is put in here"
    );
}

#[test]
fn a_reader_taken_off_loses_the_secret_and_the_value_shown_at_once() {
    let seeds = Seeds::of(&[5u8; Seeds::DRAWN]);
    let sealed = delivery::seal(sealing::recipient(&DEVICE), &seeds, b"ghp_token").unwrap();
    let state = Asks::new(RefCell::new(Some(AskState::Answered { sealed })));
    let may = Rc::new(Cell::new(true));
    let mut cx = shared_with_kevin(&state, &may);
    press(&mut cx, "shared-15-github");
    press(&mut cx, "here-7-show");
    has(&cx, &["ghp_token"]);
    may.set(false);
    *state.borrow_mut() = None;
    lands(&mut cx);
    has(
        &cx,
        &[
            "github isn't shared with you",
            "orthory can let you open it.",
        ],
    );
    assert!(!cx.has_text("ghp_token"), "{:?}", cx.texts());
    assert!(cx.find("shared-15-github").is_none(), "{:?}", cx.texts());
    let told = heard(&cx, "secrets-opened-told");
    let said = words::not_shared("github");
    assert_eq!(told, Some((Role::Status, said)));
}

#[test]
fn a_notice_opens_the_secret_it_tells_of_and_back_lands_on_the_list_it_is_in() {
    let state = Asks::default();
    let mut cx = shared_with_kevin(&state, &Rc::new(Cell::new(true)));
    cx.simulate_resize(353., 600.);
    cx.run_until_parked();
    press(&mut cx, "shared-15-github");
    assert!(cx.find("shared-detail").is_some(), "{:?}", cx.texts());
    by_key(&mut cx, "secrets-page-back");
    assert_eq!(focused(&cx), "shared-rows");
    cx.host()
        .stream::<HostRoute>()
        .send("secret/15/github".into());
    cx.run_until_parked();
    assert!(cx.find("shared-detail").is_some(), "{:?}", cx.texts());
}

#[test]
fn what_others_share_that_does_not_read_says_so_beside_ones_own() {
    let refused = |query: Query| match query {
        Query::Shared { .. } => Err(Error::new("unavailable", "no answer")),
        query => answer(query),
    };
    let mut cx = opened(hosting(refused), "");
    has(
        &cx,
        &[
            "github",
            &words::unread(say!(what_others_share_with_you), "no answer"),
        ],
    );
    cx.host().handle::<Asked<secrets::Secrets>>(answer);
    press(&mut cx, "shared-retry");
    assert!(!cx.has_text(words::SHARED.said()), "{:?}", cx.texts());
}

#[test]
fn whoever_has_none_of_their_own_is_told_so_once_what_others_share_was_read_too() {
    let none_of_their_own = |query: Query| match query {
        Query::Refs { .. } => Ok(Reply::Refs(page(Vec::new()))),
        query => answer(query),
    };
    let refused = move |query: Query| match query {
        Query::Shared { .. } => Err(Error::new("unavailable", "no answer")),
        query => none_of_their_own(query),
    };
    let mut cx = opened(hosting(refused), "");
    assert!(!cx.has_text(say!(no_secrets_yet)), "{:?}", cx.texts());
    cx.host()
        .handle::<Asked<secrets::Secrets>>(none_of_their_own);
    press(&mut cx, "shared-retry");
    has(&cx, &[say!(no_secrets_yet)]);
}
