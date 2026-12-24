//! The secrets view against a fake host: a value sealed to the vault's node opens there as
//! (secrets, value), an ask routed from its notice sends its owner to approvals, and the routes it
//! opens.
use secrets::{
    Access, AskEntry, AskRow, AskState, For, PageResponse, Query, RefRow, Reply, SecretKind,
    SecretRow, To, ValueStanding,
};
use view::methods::{HostNavigate, HostRoute, Navigation, Session};
use view::prelude::{Query as Asked, Submit};
use view::testing::TestAppContext;

use super::*;

const ORTHORY: u64 = 15;
const CHIEF: u64 = 17;
const VAULT_SEED: [u8; 32] = [11; 32];

fn vault() -> [u8; 32] {
    let signing = ed25519_dalek::SigningKey::from_bytes(&VAULT_SEED);
    signing.verifying_key().to_bytes()
}

#[test]
fn a_value_for_the_vault_opens_on_its_node_as_secrets_and_the_value() {
    let pending = delivery::Pending::from_seed([3; 32]);
    let drawn = [7u8; sealing::DRAWN];
    let seeds = sealing::seeds(&drawn).unwrap();
    let recipient = pending.recipient();
    let plain = abi::encode(&(secrets::PROGRAM.to_owned(), b"ghp_token".to_vec()));
    let sealed = delivery::seal(recipient, &seeds, &plain).unwrap();
    assert_eq!(pending.accept(&sealed).unwrap(), plain);
    assert!(sealing::seeds(&drawn[1..]).is_none());
    assert!(sealing::for_vault(&[1; 31], &seeds, b"v").is_err());
}

#[test]
fn a_delivered_value_opens_with_this_devices_key_alone() {
    let device = [9u8; 32];
    let seeds = sealing::seeds(&[5u8; sealing::DRAWN]).unwrap();
    let sealed = delivery::seal(sealing::recipient(&device), &seeds, b"ghp_token").unwrap();
    assert_eq!(sealing::opened(&device, &sealed).unwrap(), "ghp_token");
    assert!(sealing::opened(&[8u8; 32], &sealed).is_err());
}

#[test]
fn a_notice_opens_its_ask_and_the_rest_open_the_list() {
    assert_eq!(route_of("ask/7"), Route::Ask(7));
    assert_eq!(route_of("/ask/7"), Route::Ask(7));
    assert_eq!(route_of(""), Route::List);
    assert_eq!(route_of("ask/x"), Route::List);
}

fn device_ask() -> AskEntry {
    AskEntry {
        id: 7,
        ask: AskRow {
            owner: ORTHORY,
            name: "github".into(),
            to: To::Device { recipient: [3; 32] },
            why: For::Deliver,
            key: vec![3; 32],
            by: Some(CHIEF),
            state: AskState::WaitingOwner,
            at: 1,
            revision: 1,
        },
    }
}

fn page<T>(items: Vec<T>) -> PageResponse<T> {
    PageResponse {
        height: 1,
        items,
        next: None,
    }
}

fn github() -> RefRow {
    RefRow {
        owner: ORTHORY,
        name: "github".into(),
        secret: SecretRow {
            kind: SecretKind::Value,
            label: "The release token".into(),
            access: Access::default(),
            created: 1,
        },
    }
}

fn answer(query: Query) -> Result<Reply, view::prelude::Error> {
    Ok(match query {
        Query::Refs { .. } => Reply::Refs(page(vec![github()])),
        Query::Ref { .. } => Reply::Ref(Some(github().secret)),
        Query::Value { .. } => Reply::Value(ValueStanding {
            held: None,
            waiting: None,
            untaken: None,
        }),
        Query::Asks { .. } | Query::OpenAsks { .. } => Reply::Asks(page(vec![device_ask()])),
        other => panic!("unexpected secrets query: {other:?}"),
    })
}

fn routed(route: &str) -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.host().handle::<Asked<secrets::Secrets>>(answer);
    cx.host().handle::<Asked<identity::Identity>>(|query| {
        identity::mock::found(&[], &query).ok_or_else(|| panic!("unexpected {query:?}"))
    });
    cx.host()
        .handle::<view::methods::HostRandom>(|count| Ok(vec![4; count as usize]));
    cx.open::<Secrets>();
    cx.host().stream::<HostSession>().send(Session {
        account: Some(ORTHORY),
        chain_id: "duckpond-725bcad1".into(),
        ..Session::default()
    });
    cx.host().stream::<HostRoute>().send(route.into());
    cx.run_until_parked();
    cx
}

#[test]
fn an_ask_opened_from_its_notice_offers_no_verb_and_points_to_approvals() {
    let cx = routed("ask/7");
    assert!(
        cx.has_text("account 17 asks for github on a device"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text(words::ANSWER_IN_APPROVALS), "{:?}", cx.texts());
    assert!(!cx.has_text("Allow once"), "{:?}", cx.texts());
    assert!(cx.host().requests::<Submit<secrets::Secrets>>().is_empty());
}

#[test]
fn on_a_phone_every_page_has_a_title_row_and_a_secrets_back_shows_the_list() {
    let mut cx = routed("");
    assert!(cx.find("secrets-page").is_none());
    cx.simulate_touch(true);
    cx.run_until_parked();
    assert!(cx.find("secrets-page-title").is_some());
    assert!(cx.find("secrets-page-back").is_none(), "the first page");
    assert_eq!(cx.back_handler(), None);
    cx.simulate_click("secret-github");
    cx.run_until_parked();
    assert!(cx.find("secrets-list").is_none(), "{:?}", cx.texts());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("secrets-list").is_some(), "{:?}", cx.texts());
    cx.simulate_click("secret-github");
    cx.run_until_parked();
    cx.simulate_click("secrets-page-back");
    cx.run_until_parked();
    assert!(cx.find("secrets-list").is_some(), "{:?}", cx.texts());
}

#[test]
fn on_a_phone_back_from_a_notices_ask_is_the_phones() {
    let mut cx = routed("ask/7");
    cx.simulate_touch(true);
    cx.run_until_parked();
    cx.simulate_click("secrets-page-back");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<HostNavigate>().last(),
        Some(&Navigation::Back)
    );
}

#[test]
fn an_ask_that_is_gone_says_so() {
    let cx = routed("ask/8");
    assert!(cx.has_text(words::NO_ASK), "{:?}", cx.texts());
}

#[test]
fn a_value_put_again_for_a_lost_ask_is_sealed_to_the_vault() {
    let mut cx = TestAppContext::new();
    cx.host().handle::<Asked<secrets::Secrets>>(|query| {
        Ok(match query {
            Query::Refs { .. } => Reply::Refs(page(Vec::new())),
            Query::Asks { .. } | Query::OpenAsks { .. } => {
                let mut lost = device_ask();
                lost.ask.state = AskState::WaitingValue;
                Reply::Asks(page(vec![lost]))
            }
            Query::Vault => Reply::Vault(Some(vault().to_vec())),
            other => panic!("unexpected secrets query: {other:?}"),
        })
    });
    cx.host().handle::<Asked<identity::Identity>>(|query| {
        identity::mock::found(&[], &query).ok_or_else(|| panic!("unexpected {query:?}"))
    });
    cx.host()
        .handle::<view::methods::HostRandom>(|count| Ok(vec![4; count as usize]));
    cx.host()
        .handle::<Submit<secrets::Secrets>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.open::<Secrets>();
    cx.host().stream::<HostSession>().send(Session {
        account: Some(ORTHORY),
        chain_id: "duckpond-725bcad1".into(),
        ..Session::default()
    });
    cx.host().stream::<HostRoute>().send("ask/7".into());
    cx.run_until_parked();
    assert!(cx.has_text("Put github again"), "{:?}", cx.texts());
    cx.simulate_input("secret-value", "ghp_token");
    cx.simulate_click("secret-put");
    cx.run_until_parked();
    let sent = cx.host().requests::<Submit<secrets::Secrets>>();
    let [secrets::Op::Store { name, node, sealed }] = sent.as_slice() else {
        panic!("{sent:?}");
    };
    assert_eq!(
        (name.as_str(), node.as_slice()),
        ("github", vault().as_slice())
    );
    let opened = delivery::open_as_node(&VAULT_SEED, sealed).unwrap();
    let plain = abi::encode(&(secrets::PROGRAM.to_owned(), b"ghp_token".to_vec()));
    assert_eq!(opened, plain);
    let typed = sealed.windows(9).any(|window| window == b"ghp_token");
    assert!(!typed);
}

#[test]
fn an_ask_is_a_place_of_the_windows_history_and_the_list_is_returned_to() {
    use view::methods::{HostNavigate, HostReturn, Navigation};
    let mut cx = routed("ask/7");
    let last = |cx: &TestAppContext| cx.host().requests::<HostNavigate>().pop();
    assert_eq!(last(&cx), Some(Navigation::Visit(b"ask/7".to_vec())));
    cx.host().stream::<HostReturn>().send(Vec::new());
    cx.run_until_parked();
    assert_eq!(last(&cx), Some(Navigation::Replace(Vec::new())));
    cx.host().stream::<HostReturn>().send(b"ask/7".to_vec());
    cx.run_until_parked();
    assert_eq!(last(&cx), Some(Navigation::Replace(b"ask/7".to_vec())));
}
