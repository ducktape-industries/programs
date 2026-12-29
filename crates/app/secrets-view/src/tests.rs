//! The secrets view against a fake host: a value sealed to the vault's node opens there as its own
//! secret's, an ask routed from its notice sends its owner to approvals, and what is typed, read or
//! being sent for one secret or one account never reaches another.
use std::cell::Cell;
use std::rc::Rc;

use abi::role::halo::{Bound, Sealed};
use delivery::Seeds;
use secrets::{
    Access, AskEntry, AskRow, AskState, For, NodeValue, PageResponse, PageRows, Query, RefRow,
    Reply, SecretKind, SecretRow, To, ValueStanding,
};
use view::methods::{
    ClipboardWrite, HostNavigate, HostRandom, HostRoute, Navigation, Session, StoreSecretGet,
    StoreSecretSet,
};
use view::prelude::{Query as Asked, Submit};
use view::testing::TestAppContext;

use super::*;

mod sharing;

const ORTHORY: u64 = 15;
const CHIEF: u64 = 17;
const VAULT_SEED: [u8; 32] = [11; 32];

fn plain_for(name: &str, value: &[u8]) -> Vec<u8> {
    let bound = Bound {
        to: secrets::bound_to(ORTHORY, name),
        value: value.to_vec(),
    };
    abi::encode(&Sealed {
        program: secrets::PROGRAM.to_owned(),
        value: abi::encode(&bound),
    })
}

fn vault() -> [u8; 32] {
    let signing = ed25519_dalek::SigningKey::from_bytes(&VAULT_SEED);
    signing.verifying_key().to_bytes()
}

#[test]
fn a_value_for_the_vault_opens_on_its_node_as_secrets_and_the_value_of_its_secret() {
    let seeds = Seeds::of(&[7u8; Seeds::DRAWN]);
    let github = (ORTHORY, "github");
    let sealed = sealing::for_vault(&vault(), &seeds, github, b"ghp_token".to_vec()).unwrap();
    let opened = delivery::open_as_node(&VAULT_SEED, &sealed).unwrap();
    assert_eq!(opened, plain_for("github", b"ghp_token"));
    assert!(sealing::for_vault(&[1; 31], &seeds, github, b"v".to_vec()).is_err());
}

#[test]
fn a_delivered_value_opens_with_this_devices_key_alone() {
    let device = [9u8; 32];
    let seeds = Seeds::of(&[5u8; Seeds::DRAWN]);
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
    assert_eq!(route_of("secret/x/github"), Route::List);
    let slashed = Route::Secret {
        owner: ORTHORY,
        name: "ci/deploy key".into(),
    };
    assert_eq!(route_of(&slashed.path()), slashed);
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

fn secret(name: &str) -> RefRow {
    RefRow {
        owner: ORTHORY,
        name: name.into(),
        secret: SecretRow {
            kind: SecretKind::Value,
            label: format!("The {name} token"),
            access: Access::default(),
            created: 1,
        },
    }
}

fn answer(query: Query) -> Result<Reply, view::prelude::Error> {
    Ok(match query {
        Query::Refs { .. } => Reply::Refs(page(vec![secret("aws"), secret("github")])),
        Query::Ref { name, .. } => Reply::Ref(Some(secret(&name).secret)),
        Query::Vault => Reply::Vault(Some(vault().to_vec())),
        Query::Value { .. } => Reply::Value(ValueStanding {
            held: Some(NodeValue {
                node: vault().to_vec(),
                value: 1,
            }),
            waiting: None,
            untaken: None,
        }),
        Query::AsksOf { .. } => Reply::Asks(page(Vec::new())),
        Query::OpenAsks { .. } => Reply::Asks(page(vec![device_ask()])),
        Query::Shared { .. } => Reply::Shared(PageRows {
            items: Vec::new(),
            next: None,
        }),
        Query::OfferedTo { .. } => Reply::OfferedTo(page(Vec::new())),
        Query::MayRead { owner, account, .. } => Reply::MayRead(owner == account),
        other => panic!("unexpected secrets query: {other:?}"),
    })
}

fn valueless(untaken: Option<&'static str>) -> impl Fn(Query) -> Result<Reply, Error> {
    move |query| match query {
        Query::Value { .. } => Ok(Reply::Value(ValueStanding {
            held: None,
            waiting: None,
            untaken: untaken.map(str::to_owned),
        })),
        Query::OpenAsks { .. } => {
            let mut wants = device_ask();
            wants.ask.state = AskState::WaitingValue;
            Ok(Reply::Asks(page(vec![wants])))
        }
        query => answer(query),
    }
}

fn hosting(
    answer: impl FnMut(Query) -> Result<Reply, view::prelude::Error> + 'static,
) -> TestAppContext {
    let cx = TestAppContext::new();
    cx.host().handle::<Asked<secrets::Secrets>>(answer);
    cx.host().handle::<Asked<identity::Identity>>(|query| {
        identity::mock::found(&[], &query).ok_or_else(|| panic!("unexpected {query:?}"))
    });
    cx.host()
        .handle::<Asked<approvals_contract::Contract>>(|query| match query {
            approvals_contract::Query::Choice { program, key } => {
                assert_eq!((program.as_str(), key.as_str()), (secrets::PROGRAM, "7"));
                Ok(approvals_contract::Reply::Choice(Some(41)))
            }
            other => panic!("unexpected approvals query: {other:?}"),
        });
    cx.host()
        .handle::<HostRandom>(|count| Ok(vec![4; count as usize]));
    cx.host()
        .handle::<Submit<secrets::Secrets>>(|_| Ok(view::testing::applied(Vec::new())));
    cx
}

fn seat(cx: &mut TestAppContext, account: u64) {
    told(cx, Some(account));
}

fn told(cx: &mut TestAppContext, account: Option<u64>) {
    cx.host().stream::<HostSession>().send(Session {
        account,
        chain_id: "example#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.run_until_parked();
}

fn opened(mut cx: TestAppContext, route: &str) -> TestAppContext {
    cx.open::<Secrets>();
    seat(&mut cx, ORTHORY);
    cx.host().stream::<HostRoute>().send(route.into());
    cx.run_until_parked();
    cx
}

fn routed(route: &str) -> TestAppContext {
    opened(hosting(answer), route)
}

fn press(cx: &mut TestAppContext, name: &str) {
    cx.simulate_click(name);
    cx.run_until_parked();
}

fn sent(cx: &TestAppContext) -> Vec<secrets::Op> {
    cx.host().requests::<Submit<secrets::Secrets>>()
}

#[test]
fn an_ask_opened_from_its_notice_offers_no_verb_and_points_to_approvals() {
    let cx = routed("ask/7");
    assert!(
        cx.has_text("account 17 asks for github on a device"),
        "{:?}",
        cx.texts()
    );
    assert!(
        cx.has_text(say!(approve_or_decline_it_in)),
        "{:?}",
        cx.texts()
    );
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
fn on_a_phone_back_from_a_notices_ask_is_the_phones_and_the_list_is_named_beside_it() {
    let mut cx = routed("ask/7");
    cx.simulate_touch(true);
    cx.run_until_parked();
    cx.simulate_click("secrets-page-back");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<HostNavigate>().last(),
        Some(&Navigation::Back)
    );
    assert!(cx.find("secrets-list").is_none(), "{:?}", cx.texts());
    cx.simulate_click("secrets-page-list");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<HostNavigate>().last(),
        Some(&Navigation::Visit(Vec::new()))
    );
    assert!(cx.find("secrets-list").is_some(), "{:?}", cx.texts());
}

#[test]
fn on_a_desktop_a_notices_ask_stands_beside_the_list() {
    let cx = routed("ask/7");
    assert!(cx.find("secret-github").is_some(), "{:?}", cx.texts());
    assert!(
        cx.has_text(say!(approve_or_decline_it_in)),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn an_ask_that_is_gone_says_so() {
    let cx = routed("ask/8");
    assert!(
        cx.has_text(say!(this_ask_is_answered_or)),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn an_ask_for_a_secret_with_no_value_takes_one_there_sealed_to_the_vault() {
    let mut cx = opened(hosting(valueless(None)), "ask/7");
    let asks = "account 17 asks for github on a device";
    assert!(cx.has_text(asks), "{:?}", cx.texts());
    assert!(cx.has_text(say!(no_value_in_vault)), "{:?}", cx.texts());
    cx.simulate_input("secret-value", "ghp_token");
    cx.simulate_click("secret-put");
    cx.run_until_parked();
    let sent = sent(&cx);
    let [secrets::Op::Store { name, node, sealed }] = sent.as_slice() else {
        panic!("{sent:?}");
    };
    assert_eq!(
        (name.as_str(), node.as_slice()),
        ("github", vault().as_slice())
    );
    let opened = delivery::open_as_node(&VAULT_SEED, sealed).unwrap();
    assert_eq!(opened, plain_for("github", b"ghp_token"));
    let typed = sealed.windows(9).any(|window| window == b"ghp_token");
    assert!(!typed);
}

#[test]
fn a_secret_picked_on_the_list_the_view_opened_on_is_a_visit_over_it() {
    let mut cx = hosting(answer);
    cx.open::<Secrets>();
    seat(&mut cx, ORTHORY);
    press(&mut cx, "secret-github");
    let steps = cx.host().requests::<HostNavigate>();
    assert_eq!(steps, [Navigation::Visit(b"secret/15/github".to_vec())]);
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

#[test]
fn a_typed_value_is_never_put_for_another_secret() {
    let mut cx = routed("");
    press(&mut cx, "secret-github");
    press(&mut cx, "secret-put-new");
    cx.simulate_input("secret-value", "ghp_token");
    press(&mut cx, "secret-aws");
    press(&mut cx, "secret-put-new");
    let put = cx.interactivity("secret-put");
    assert!(put.on_click.is_none(), "nothing was typed for aws");
    cx.simulate_input("secret-value", "aws_token");
    press(&mut cx, "secret-put");
    let sent = sent(&cx);
    let [secrets::Op::Store { name, sealed, .. }] = sent.as_slice() else {
        panic!("{sent:?}");
    };
    assert_eq!(name, "aws");
    let opened = delivery::open_as_node(&VAULT_SEED, sealed).unwrap();
    assert_eq!(opened, plain_for("aws", b"aws_token"));
}

#[test]
fn a_secret_is_a_place_of_the_windows_history_and_no_other_account_opens_it_there() {
    let mut cx = routed("");
    let last = |cx: &TestAppContext| cx.host().requests::<HostNavigate>().pop();
    press(&mut cx, "secret-github");
    let place = b"secret/15/github".to_vec();
    assert_eq!(last(&cx), Some(Navigation::Visit(place)));
    seat(&mut cx, CHIEF);
    assert!(cx.find("secret-detail").is_none(), "{:?}", cx.texts());
    assert!(
        cx.has_text("github isn't shared with you"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("secret-ask-here").is_none(), "{:?}", cx.texts());
}

#[test]
fn the_last_accounts_secrets_are_gone_before_the_next_ones_are_read() {
    let mut cx = routed("");
    assert!(cx.has_text("github"));
    cx.host().never::<Asked<secrets::Secrets>>();
    seat(&mut cx, CHIEF);
    assert!(!cx.has_text("github"), "{:?}", cx.texts());
    assert!(cx.is_reading(say!(reading)));
}

#[test]
fn a_value_one_account_was_putting_is_not_sent_by_the_next() {
    let mut cx = routed("secret/15/github");
    press(&mut cx, "secret-put-new");
    cx.simulate_input("secret-value", "ghp_token");
    cx.host().never::<HostRandom>();
    press(&mut cx, "secret-put");
    seat(&mut cx, CHIEF);
    cx.host()
        .handle::<HostRandom>(|count| Ok(vec![4; count as usize]));
    cx.host().answer_held::<HostRandom>();
    cx.run_until_parked();
    assert!(sent(&cx).is_empty());
}

#[test]
fn a_typed_value_waits_for_its_account_to_be_told_again() {
    let mut cx = routed("secret/15/github");
    let key = cx.host().stream::<WatchKey>();
    key.send(KeyState::Open("0102".into()));
    press(&mut cx, "secret-put-new");
    cx.simulate_input("secret-value", "ghp_token");
    told(&mut cx, None);
    assert!(cx.find("secrets-nobody").is_some(), "{:?}", cx.texts());
    assert!(cx.find("secret-detail").is_none());
    seat(&mut cx, ORTHORY);
    press(&mut cx, "secret-put");
    assert_eq!(sent(&cx).len(), 1, "{:?}", cx.texts());
}

#[test]
fn a_link_opened_before_an_account_is_told_opens_its_secret_once_one_is() {
    let mut cx = hosting(answer);
    cx.open::<Secrets>();
    told(&mut cx, None);
    cx.host()
        .stream::<HostRoute>()
        .send("secret/15/github".into());
    cx.run_until_parked();
    seat(&mut cx, ORTHORY);
    assert!(cx.find("secret-detail").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_refusal_that_lands_on_another_secret_names_the_one_it_is_of() {
    let mut cx = routed("secret/15/github");
    press(&mut cx, "secret-put-new");
    cx.simulate_input("secret-value", "ghp_token");
    cx.host().never::<Submit<secrets::Secrets>>();
    press(&mut cx, "secret-put");
    press(&mut cx, "secret-aws");
    cx.host()
        .handle::<Submit<secrets::Secrets>>(|_| Err(Error::new("invalid_input", "too long")));
    cx.host().answer_held::<Submit<secrets::Secrets>>();
    cx.run_until_parked();
    let said = cx.texts().into_iter().find(|text| text.contains("oo long"));
    assert!(
        said.as_ref()
            .is_some_and(|said| said.starts_with("github: ")),
        "{said:?}"
    );
}

#[test]
fn a_secret_made_after_its_form_was_left_takes_no_form_opened_since() {
    let mut cx = routed("");
    press(&mut cx, "secret-new");
    cx.simulate_input("secret-new-name", "npm");
    cx.host().never::<Submit<secrets::Secrets>>();
    press(&mut cx, "secret-make");
    press(&mut cx, "secret-aws");
    press(&mut cx, "secret-new");
    cx.simulate_input("secret-new-name", "pypi");
    cx.host()
        .handle::<Submit<secrets::Secrets>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host().answer_held::<Submit<secrets::Secrets>>();
    cx.run_until_parked();
    assert_eq!(cx.field_text("secret-new-name").as_deref(), Some("pypi"));
    assert!(cx.has_text("The aws token"), "{:?}", cx.texts());
}

#[test]
fn a_list_that_is_refused_and_a_secret_that_is_gone_say_so() {
    let refused = |query: Query| match query {
        Query::Refs { .. } => Err(Error::new("unauthorized", "not yours to read")),
        query => answer(query),
    };
    let mut cx = opened(hosting(refused), "");
    let said = words::unread(say!(your_secrets_did_not_read), "not yours to read");
    assert!(cx.has_text(&said), "{:?}", cx.texts());
    cx.host().handle::<Asked<secrets::Secrets>>(answer);
    press(&mut cx, "secrets-retry");
    assert!(cx.find("secret-github").is_some(), "{:?}", cx.texts());
    let gone = |query: Query| match query {
        Query::Ref { .. } => Ok(Reply::Ref(None)),
        query => answer(query),
    };
    let cx = opened(hosting(gone), "secret/15/github");
    assert!(cx.has_text(say!(you_have_no_secret_of)), "{:?}", cx.texts());
}

#[test]
fn a_device_whose_key_store_refuses_still_shows_the_secrets() {
    let cx = hosting(answer);
    cx.host().refuse::<StoreSecretGet>("unavailable", "locked");
    let cx = opened(cx, "secret/15/github");
    assert!(cx.has_text("The github token"), "{:?}", cx.texts());
    let said = words::unread(say!(what_this_device_asked_for), "locked");
    assert!(cx.has_text(&said), "{:?}", cx.texts());
    assert!(cx.find("secret-ask-here").is_none());
}

#[test]
fn secrets_past_the_first_page_are_read_when_asked_for() {
    let paged = |query: Query| match query {
        Query::Refs { page: asked, .. } => Ok(Reply::Refs(match asked.after {
            None => PageResponse {
                next: Some(vec![1]),
                ..page(vec![secret("aws")])
            },
            Some(_) => page(vec![secret("github")]),
        })),
        query => answer(query),
    };
    let mut cx = opened(hosting(paged), "");
    assert!(cx.find("secret-github").is_none());
    assert!(cx.has_text(say!(pick_secret)), "{:?}", cx.texts());
    press(&mut cx, "secrets-more");
    assert!(cx.find("secret-aws").is_some());
    assert!(cx.find("secret-github").is_some());
    assert!(cx.find("secrets-more").is_none());
}

#[test]
fn with_none_open_the_pane_says_there_are_none_only_of_an_empty_list() {
    let cx = routed("");
    assert!(cx.find("secret-aws").is_some());
    assert!(cx.has_text(say!(pick_secret)), "{:?}", cx.texts());
    assert!(!cx.has_text(say!(no_secrets_yet)), "{:?}", cx.texts());

    let none = |query: Query| match query {
        Query::Refs { .. } => Ok(Reply::Refs(page(Vec::new()))),
        query => answer(query),
    };
    let mut cx = opened(hosting(none), "");
    assert!(cx.has_text(say!(no_secrets_yet)), "{:?}", cx.texts());
    assert!(!cx.has_text(say!(pick_secret)), "{:?}", cx.texts());
    let hints = |cx: &TestAppContext| {
        let texts = cx.texts();
        texts
            .iter()
            .filter(|text| *text == say!(make_one_then_put_its))
            .count()
    };
    assert_eq!(hints(&cx), 1, "said once beside the list: {:?}", cx.texts());
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    assert_eq!(hints(&cx), 1, "said in the list alone: {:?}", cx.texts());
}

#[test]
fn each_field_of_a_new_secret_says_what_goes_in_it() {
    let mut cx = routed("");
    press(&mut cx, "secret-new");
    cx.simulate_input(say!(name_like_github), "npm");
    cx.simulate_input(say!(what_it_is_in_few), "publishes the package");
    assert_eq!(cx.field_text("secret-new-name").as_deref(), Some("npm"));
    let label = cx.field_text("secret-new-label");
    assert_eq!(label.as_deref(), Some("publishes the package"));
}

#[test]
fn an_ask_of_this_device_past_the_first_page_is_not_offered_again() {
    let device = [9u8; 32];
    let here = move |query: Query| match query {
        Query::AsksOf { page: asked, .. } => Ok(Reply::Asks(match asked.after {
            None => PageResponse {
                next: Some(vec![1]),
                ..page(Vec::new())
            },
            Some(_) => {
                let mut mine = device_ask();
                mine.ask.by = Some(ORTHORY);
                mine.ask.to = To::Device {
                    recipient: sealing::recipient(&device),
                };
                page(vec![mine])
            }
        })),
        query => answer(query),
    };
    let cx = hosting(here);
    cx.host()
        .handle::<StoreSecretGet>(move |_| Ok(Some(abi::encode(&device))));
    let cx = opened(cx, "secret/15/github");
    assert!(
        cx.has_text(say!(waiting_for_your_approval)),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("secret-ask-here").is_none());
}

#[test]
fn reading_makes_no_device_key_and_asking_does() {
    let kept = Rc::new(Cell::new(0));
    let cx = hosting(answer);
    let made = kept.clone();
    cx.host().handle::<StoreSecretSet>(move |_| {
        made.set(made.get() + 1);
        Ok(())
    });
    let mut cx = opened(cx, "secret/15/github");
    assert_eq!(kept.get(), 0);
    press(&mut cx, "secret-ask-here");
    assert_eq!(kept.get(), 1);
    assert!(matches!(sent(&cx).as_slice(), [secrets::Op::Ask { .. }]));
}

fn focused(cx: &TestAppContext) -> &str {
    let node = cx.focused().and_then(view::wire::Node::key);
    node.unwrap_or_default()
}

fn heard(cx: &TestAppContext, place: &str) -> Option<(Role, String)> {
    let told = cx.node(place).children().first()?.interactivity()?;
    let words = told.aria.label.as_deref().unwrap_or_default().to_owned();
    Some((told.role.expect("a told thing has a role"), words))
}

fn by_key(cx: &mut TestAppContext, key: &str) {
    cx.simulate_focus(key);
    cx.simulate_enter(key);
    cx.run_until_parked();
}

#[test]
fn the_list_is_one_tab_stop_and_enter_opens_the_secret_the_arrows_are_at() {
    let mut cx = routed("");
    cx.simulate_focus("secrets-rows");
    cx.simulate_key_down("secrets-rows", "down");
    let met = &cx.interactivity("secret-github").aria;
    assert!(met.active_descendant);
    assert_eq!(met.label.as_deref(), Some("github. The github token"));
    cx.simulate_key_down("secrets-rows", "enter");
    cx.run_until_parked();
    assert_eq!(
        focused(&cx),
        "secrets-rows",
        "the next one is an arrow away"
    );
    let opened = format!("github. {}", say!(kept_by_vault));
    assert_eq!(
        heard(&cx, "secrets-opened-told"),
        Some((Role::Status, opened))
    );
    cx.simulate_tab(true);
    assert_eq!(focused(&cx), "secret-new");
}

#[test]
fn a_secret_is_made_and_its_value_put_in_with_the_keys_alone() {
    let mut cx = routed("");
    by_key(&mut cx, "secret-new");
    assert_eq!(focused(&cx), "secret-new-name");
    cx.simulate_input("secret-new-name", "npm");
    by_key(&mut cx, "secret-make");
    assert_eq!(focused(&cx), "secret-put-new");
    by_key(&mut cx, "secret-put-new");
    assert_eq!(focused(&cx), "secret-value");
    by_key(&mut cx, "secret-put-cancel");
    assert_eq!(focused(&cx), "secret-put-new");
    by_key(&mut cx, "secret-put-new");
    cx.simulate_input("secret-value", "npm_token");
    by_key(&mut cx, "secret-put");
    assert_eq!(focused(&cx), "secret-put-new");
    let sent = sent(&cx);
    let [secrets::Op::Create { .. }, secrets::Op::Store { name, .. }] = sent.as_slice() else {
        panic!("{sent:?}");
    };
    assert_eq!(name, "npm");
}

#[test]
fn what_a_press_opens_to_be_typed_in_has_the_keys() {
    let mut cx = routed("");
    press(&mut cx, "secret-new");
    assert_eq!(focused(&cx), "secret-new-name");
    cx.simulate_input("secret-new-name", "npm");
    press(&mut cx, "secret-make");
    press(&mut cx, "secret-put-new");
    assert_eq!(focused(&cx), "secret-value");
}

#[test]
fn a_secret_that_is_made_late_leaves_the_keys_where_the_person_went_on() {
    let mut cx = routed("");
    cx.simulate_resize(1180., 760.);
    cx.run_until_parked();
    by_key(&mut cx, "secret-new");
    cx.simulate_input("secret-new-name", "npm");
    cx.host().never::<Submit<secrets::Secrets>>();
    by_key(&mut cx, "secret-make");
    cx.simulate_mouse_down("secrets-rows", MouseDownEvent::default());
    assert_eq!(focused(&cx), "secrets-rows");
    cx.host()
        .handle::<Submit<secrets::Secrets>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host().answer_held::<Submit<secrets::Secrets>>();
    cx.run_until_parked();
    assert!(cx.find("secret-put-new").is_some(), "{:?}", cx.texts());
    assert_eq!(focused(&cx), "secrets-rows");
}

#[test]
fn a_refusal_is_told_at_once_and_an_ask_that_comes_when_it_comes() {
    let asks = Rc::new(Cell::new(false));
    let asked = asks.clone();
    let mut cx = opened(
        hosting(move |query| match query {
            Query::OpenAsks { .. } if !asked.get() => Ok(Reply::Asks(page(Vec::new()))),
            query => answer(query),
        }),
        "secret/15/github",
    );
    cx.host()
        .handle::<Submit<secrets::Secrets>>(|_| Err(Error::new("invalid_input", "too long")));
    by_key(&mut cx, "secret-ask-here");
    let (role, why) = heard(&cx, "secrets-refused-told").expect("why it was refused");
    assert_eq!(role, Role::Alert);
    assert!(why.contains("oo long"), "{why}");
    assert_eq!(heard(&cx, "secrets-asked-told"), None);
    asks.set(true);
    cx.host().stand::<secrets::Secrets>().moved();
    cx.run_until_parked();
    let (_, came) = heard(&cx, "secrets-asked-told").expect("the ask");
    assert!(
        came.starts_with("github is asked for on a device"),
        "{came}"
    );
}

#[test]
fn a_name_the_reader_has_already_is_said_to_be_theirs() {
    let mut cx = routed("");
    by_key(&mut cx, "secret-new");
    cx.simulate_input("secret-new-name", "github");
    let refused = "account 15 already has a secret named github";
    cx.host()
        .refuse::<Submit<secrets::Secrets>>("already_exists", refused);
    by_key(&mut cx, "secret-make");
    let (_, why) = heard(&cx, "secrets-refused-told").expect("why it was refused");
    assert_eq!(why, "You already have a secret named github.");
}

#[test]
fn a_value_on_this_device_is_hidden_from_a_reader_until_shown_and_its_copy_is_told() {
    let device = [9u8; 32];
    let seeds = Seeds::of(&[5u8; Seeds::DRAWN]);
    let sealed = delivery::seal(sealing::recipient(&device), &seeds, b"ghp_token").unwrap();
    let here = move |query: Query| match query {
        Query::AsksOf { .. } => {
            let mut mine = device_ask();
            mine.ask.by = Some(ORTHORY);
            mine.ask.to = To::Device {
                recipient: sealing::recipient(&device),
            };
            let sealed = sealed.clone();
            mine.ask.state = AskState::Answered { sealed };
            Ok(Reply::Asks(page(vec![mine])))
        }
        query => answer(query),
    };
    let cx = hosting(here);
    cx.host()
        .handle::<StoreSecretGet>(move |_| Ok(Some(abi::encode(&device))));
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    let mut cx = opened(cx, "secret/15/github");
    let named = |cx: &TestAppContext| cx.interactivity("here-value").aria.label.clone();
    assert_eq!(named(&cx).as_deref(), Some(say!(value_not_shown)));
    let place = "secret-did-told-github";
    by_key(&mut cx, "here-7-copy");
    assert_eq!(cx.host().requests::<ClipboardWrite>(), ["ghp_token"]);
    assert_eq!(cx.answers(), [(1, say!(copied))]);
    assert_eq!(focused(&cx), "here-7-copy");
    by_key(&mut cx, "here-7-show");
    assert_eq!(
        heard(&cx, place),
        Some((Role::Status, say!(value_is_shown).to_owned()))
    );
    assert_eq!(named(&cx).as_deref(), Some("ghp_token"));
    assert!(cx.has_text(say!(hide)), "{:?}", cx.texts());
    by_key(&mut cx, "here-7-show");
    assert_eq!(named(&cx).as_deref(), Some(say!(value_not_shown)));
}

#[test]
fn an_ask_opens_approvals_where_it_is_answered() {
    let mut cx = routed("ask/7");
    press(&mut cx, "ask-7-approvals");
    let visits = cx.host().requests::<view::methods::LinkVisit>();
    let link = &visits.last().expect("a link was opened").link;
    assert!(link.ends_with("ducktape-industries/approvals/41"), "{link}");
}

#[test]
fn where_approvals_names_no_request_an_ask_still_opens_its_list() {
    let cx = hosting(answer);
    cx.host()
        .handle::<Asked<approvals_contract::Contract>>(|_| {
            Err(Error::new("invalid_input", "no such query"))
        });
    let mut cx = opened(cx, "ask/7");
    press(&mut cx, "ask-7-approvals");
    let visits = cx.host().requests::<view::methods::LinkVisit>();
    let link = &visits.last().expect("a link was opened").link;
    assert!(link.ends_with("ducktape-industries/approvals"), "{link}");
}

#[test]
fn a_secret_no_value_was_put_in_offers_no_way_to_get_one_and_says_nothing_was_lost() {
    let nothing_asked = |query: Query| match query {
        Query::OpenAsks { .. } => Ok(Reply::Asks(page(Vec::new()))),
        query => valueless(None)(query),
    };
    let cx = opened(hosting(nothing_asked), "secret/15/github");
    assert!(cx.has_text(say!(no_value_in_vault)), "{:?}", cx.texts());
    assert!(cx.has_text(say!(put_a_value)), "{:?}", cx.texts());
    assert!(
        cx.has_text(say!(put_its_value_in_first)),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("secret-ask-here").is_none(), "{:?}", cx.texts());
    assert_eq!(heard(&cx, "secrets-refused-told"), None);
}

#[test]
fn a_value_that_was_lost_says_why_where_it_is_put_in_again() {
    let why = "the node that kept it lost it";
    let cx = opened(hosting(valueless(Some(why))), "secret/15/github");
    assert!(cx.has_text(&words::untaken(why)), "{:?}", cx.texts());
    assert!(cx.find("secret-value").is_some(), "{:?}", cx.texts());
    assert!(cx.find("secret-ask-here").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_secret_is_drawn_once_with_where_its_value_stands() {
    let holds_back = |query: &Query| matches!(query, Query::Value { .. });
    let cx = hosting(answer);
    cx.host()
        .handle_or_hold::<Asked<secrets::Secrets>>(move |query| match holds_back(&query) {
            true => None,
            false => Some(answer(query)),
        });
    let mut cx = opened(cx, "secret/15/github");
    assert!(cx.is_reading(say!(reading)), "{:?}", cx.texts());
    assert!(cx.find("secret-put-new").is_none(), "{:?}", cx.texts());
    cx.host().handle::<Asked<secrets::Secrets>>(answer);
    cx.host().answer_held::<Asked<secrets::Secrets>>();
    cx.run_until_parked();
    assert!(cx.has_text(say!(kept_by_vault)), "{:?}", cx.texts());
    assert!(cx.has_text(words::PUT_NEW.said()), "{:?}", cx.texts());
}

#[test]
fn a_new_secret_waits_for_its_name_and_can_be_left() {
    let mut cx = routed("");
    press(&mut cx, "secret-new");
    press(&mut cx, "secret-new-cancel");
    assert!(cx.find("secret-new-name").is_none(), "{:?}", cx.texts());
    assert!(sent(&cx).is_empty());
}

#[test]
fn a_pane_with_no_room_for_both_shows_the_list_and_what_is_open_one_at_a_time() {
    let mut cx = routed("");
    let is_listed = |cx: &TestAppContext| cx.find("secrets-list").is_some();
    cx.simulate_resize(353., 600.);
    press(&mut cx, "secret-github");
    assert!(!is_listed(&cx), "{:?}", cx.texts());
    press(&mut cx, "secrets-page-back");
    assert!(is_listed(&cx), "{:?}", cx.texts());
    press(&mut cx, "secret-github");
    cx.simulate_resize(900., 600.);
    cx.run_until_parked();
    assert!(is_listed(&cx), "beside each other where both fit");
    assert!(cx.find("secrets-page-back").is_none());

    cx.simulate_touch(true);
    cx.simulate_resize(125., 270.);
    cx.run_until_parked();
    assert_eq!(cx.cut(), Vec::<String>::new());
}

#[test]
fn whoever_only_reads_is_told_so_and_led_to_no_account() {
    let mut cx = hosting(answer);
    cx.open::<Secrets>();
    told(&mut cx, None);
    assert!(cx.is_reading(say!(reading)), "{:?}", cx.texts());
    cx.host().stream::<WatchKey>().send(KeyState::Absent);
    cx.run_until_parked();
    assert!(cx.has_text("You can only read here."), "{:?}", cx.texts());
    assert!(cx.find("secrets-nobody-account").is_none());
}
