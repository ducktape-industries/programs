//! Models against a fake host: the accounts model's Status tells, drawn with their standing and
//! the usage model holds; the menu's rename sent as model's Label; and a login's name asked of
//! the node holding it and opened for the account that added it.
use std::cell::RefCell;
use std::rc::Rc;

use model::login::{Login as Asked, Named};
use model::sign_in::{Joining, Offered, Opening, SignIn, Stage};
use model::{Account, AccountStatus, Kind, Observation, Observations, OriginOfReading, State};
use view::methods::{
    ChainDoor, ClipboardWrite, HostRandom, LinkCatch, LinkPlace, NamedChanges, StoreSecretGet,
    StoreSecretSet, Submit, Submitted,
};
use view::testing::TestAppContext;

use super::*;

mod linked;
mod two_writers;

const EDDY: u64 = 18;
const NODE_OWNER: u64 = 15;
const OWNERS: u64 = 3;
const NOON: u64 = 1_790_000_000_000;
const HOUR: u64 = 3_600_000;
const TERMS: &str = "Agents hand work to this account.";
const RUNS_AS: &str = "ducktape-industries/model";
const ROW: &str = "anthropic-claude-18-1";

type Sent = Rc<RefCell<Vec<model::Op>>>;
type SignIns = Rc<RefCell<Vec<SignIn>>>;

fn node() -> Vec<u8> {
    let signing = ed25519_dalek::SigningKey::from_bytes(&[0x0c; 32]);
    signing.verifying_key().to_bytes().to_vec()
}

fn held(name: &str, label: Option<&str>, state: State) -> AccountStatus {
    AccountStatus {
        account: Account {
            provider: "anthropic".into(),
            name: name.into(),
            node: node(),
            base: "https://api.anthropic.com".into(),
            kind: Kind::Grant,
            owner: EDDY,
            state,
        },
        registration: Some(4),
        label: label.map(str::to_owned),
        as_of: NOON,
        restricted_until: None,
        refusal_until: None,
        observations: Observations::default(),
        last_check: None,
        checking: false,
        answered: 0,
        limited: 0,
    }
}

fn seen(name: &str, used: u64) -> Observation {
    Observation {
        window: model::UsageWindow {
            name: name.into(),
            used,
            reset: NOON + HOUR,
        },
        source: OriginOfReading::ProviderReply,
        at: NOON - HOUR,
        revision: 3,
        disputed: false,
        restricts: false,
    }
}

fn way(provider: &str, provider_name: &str, way: &str, name: &str, plan: bool) -> Offered {
    Offered {
        provider: provider.into(),
        provider_name: provider_name.into(),
        way: way.into(),
        name: name.into(),
        plan,
        terms: None,
    }
}

pub(crate) fn offered_ways() -> Vec<Offered> {
    vec![
        way(
            "anthropic",
            "Anthropic",
            "claude",
            "Claude subscription",
            true,
        ),
        way("anthropic", "Anthropic", "anthropic-key", "API key", false),
        way("openai", "OpenAI", "chatgpt", "ChatGPT subscription", true),
        way("openai", "OpenAI", "openai-key", "API key", false),
        way("google", "Google", "gemini-key", "API key", false),
    ]
}

pub(crate) fn handed_ways() -> Vec<Offered> {
    let way = way(
        "antigravity",
        "Google Antigravity",
        "google-ai-plan",
        "Google AI plan",
        true,
    );
    let terms = Some(TERMS.to_owned());
    vec![Offered { terms, ..way }]
}

pub(crate) fn providers() -> Vec<Offered> {
    let mut providers: Vec<Offered> = Vec::new();
    for offered in offered_ways() {
        if !providers
            .iter()
            .any(|seen| seen.provider == offered.provider)
        {
            providers.push(offered);
        }
    }
    providers
}

fn opening(provider: &str) -> Opening {
    let back = match provider {
        "openai" => "http://localhost:1455/auth/callback",
        _ => "",
    };
    Opening {
        url: format!("https://sign-in.example/{provider}?state=drawn"),
        back: back.into(),
    }
}

fn open(refused: Option<&str>) -> Stage {
    Stage::Open {
        page: opening("anthropic"),
        refused: refused.map(str::to_owned),
    }
}

fn page<T>(items: Vec<T>) -> model::PageResponse<T> {
    model::PageResponse {
        height: 1,
        items,
        next: None,
    }
}

fn placed(program: String) -> halo_contract::Placement {
    halo_contract::Placement {
        id: 1,
        node: node(),
        program,
        code: abi::BlobId::Sha256([9; 32]),
        grants: vec![abi::role::halo::Capability::Shell],
        folder: None,
        by: EDDY,
        since: 1,
    }
}

fn holding(cx: &TestAppContext, accounts: Vec<AccountStatus>) {
    answering(cx, accounts, SignIns::default(), None);
}

fn answering(
    cx: &TestAppContext,
    accounts: Vec<AccountStatus>,
    sign_ins: SignIns,
    login: Option<Asked>,
) {
    cx.host().handle::<Query<model::Model>>(move |query| {
        Ok(match query {
            model::Query::Status { .. } => model::Reply::Status(page(accounts.clone())),
            model::Query::Order { provider } => {
                let same = accounts
                    .iter()
                    .filter(|held| held.account.provider == provider);
                model::Reply::Order(same.map(|held| held.account.name.clone()).collect())
            }
            model::Query::Owners => model::Reply::Owners(Some(OWNERS)),
            model::Query::Limits { .. } => model::Reply::Limits(page(Vec::new())),
            model::Query::Unreached { .. } => model::Reply::Unreached(page(Vec::new())),
            model::Query::Ways { .. } => model::Reply::Ways(page(offered_ways())),
            model::Query::WaysHanded { .. } => model::Reply::WaysHanded(page(handed_ways())),
            model::Query::SignIns { opener } => {
                let opened = sign_ins.borrow().clone();
                assert!(opened.iter().all(|sign_in| sign_in.opener == opener));
                model::Reply::SignIns(opened)
            }
            model::Query::Login { .. } => model::Reply::Login(login.clone()),
            other => panic!("unexpected model query: {other:?}"),
        })
    });
}

fn in_the_owners_group(cx: &TestAppContext, member: bool) {
    cx.host()
        .handle::<Query<ownership_contract::Contract>>(move |_| {
            Ok(ownership_contract::Reply::InGroup(member))
        });
}

fn seated(accounts: Vec<AccountStatus>) -> (TestAppContext, Sent) {
    let (mut cx, sent) = opened(accounts);
    seat(&mut cx);
    (cx, sent)
}

fn seat(cx: &mut TestAppContext) {
    cx.host().stream::<HostSession>().send(Session {
        account: Some(EDDY),
        signer: "ab".repeat(32),
        ..Session::default()
    });
    cx.run_until_parked();
}

fn opened(accounts: Vec<AccountStatus>) -> (TestAppContext, Sent) {
    let mut cx = TestAppContext::new();
    let sent = Sent::default();
    let ops = sent.clone();
    cx.host().handle::<Submit<model::Model>>(move |op| {
        ops.borrow_mut().push(op);
        Ok(Submitted::Applied {
            frame: [0; 32],
            until: 0,
            output: Vec::new(),
        })
    });
    holding(&cx, accounts);
    cx.host().handle::<Query<programs::Programs>>(|query| {
        Ok(match query {
            programs::Query::Program(_) => programs::Reply::Program {
                height: 1,
                entry: Some(programs::Entry {
                    code: abi::BlobId::Sha256([9; 32]),
                    program: RUNS_AS.to_owned(),
                    params: Vec::new(),
                }),
            },
            other => panic!("unexpected programs query: {other:?}"),
        })
    });
    cx.host().handle::<Query<halo_contract::Contract>>(|query| {
        Ok(match query {
            halo_contract::Query::SlotsOf { program, .. } => halo_contract::Reply::SlotsOf {
                height: 1,
                placements: vec![placed(program)],
                next: None,
            },
            halo_contract::Query::Node { key } => {
                halo_contract::Reply::Node(Some(halo_contract::Node {
                    key,
                    owner: Some(NODE_OWNER),
                    asks: None,
                    since: 1,
                }))
            }
            other => panic!("unexpected halo query: {other:?}"),
        })
    });
    cx.host().handle::<Query<identity::Identity>>(|query| {
        identity::mock::people(|_| "Mina".into(), &query)
            .ok_or_else(|| panic!("unexpected {query:?}"))
    });
    in_the_owners_group(&cx, false);
    cx.host().handle::<ChainDoor>(|_| Ok(None));
    cx.open::<Models>();
    cx.run_until_parked();
    (cx, sent)
}

fn tap(cx: &mut TestAppContext, key: &str) {
    cx.simulate_click(key);
    cx.run_until_parked();
}

#[test]
fn each_account_shows_its_name_its_standing_and_the_usage_model_holds() {
    let mut named = held("claude-18-1", Some("Eddy's Max"), State::Ready);
    named.observations.periods = vec![seen("five_hour", 370_000)];
    let why = "the token URL answered 400";
    let lapsed = held("claude-18-2", None, State::Lapsed(why.into()));
    let (cx, _) = seated(vec![named, lapsed]);
    let shown = cx.texts();
    let says = |text: &str| shown.iter().any(|said| said.contains(text));
    assert!(says("Eddy's Max"), "{shown:?}");
    assert!(says("Added by you · claude-18-1"), "{shown:?}");
    assert!(says("Ready"), "{shown:?}");
    assert!(says("5 hours"), "{shown:?}");
    assert!(says("37% used"), "{shown:?}");
    assert!(says("As of "), "{shown:?}");
    assert!(says("Signed out"), "{shown:?}");
    assert!(!says(why), "{shown:?}");
    assert!(says("Usage unknown"), "{shown:?}");
    assert!(says("Sign in again to read it."), "{shown:?}");
    assert!(!says("0% used"), "{shown:?}");
    assert!(cx.find("account-again-anthropic-claude-18-2").is_some());
    assert!(cx.find("account-again-anthropic-claude-18-1").is_none());
}

#[test]
fn a_call_an_account_answers_draws_nothing_until_a_word_of_its_row_changes() {
    let mut named = held("claude-18-1", None, State::Ready);
    named.observations.periods = vec![seen("five_hour", 370_000)];
    let (mut cx, _) = seated(vec![named.clone()]);
    let mut told = |status: &AccountStatus| {
        let renders = cx.renders();
        holding(&cx, vec![status.clone()]);
        let moved = cx.host().stand::<model::Model>().moved();
        assert!(!moved.is_empty(), "model answered Status anew");
        cx.run_until_parked();
        (cx.renders() - renders, cx.texts())
    };
    named.answered += 1;
    named.as_of += 1_000;
    assert_eq!(told(&named).0, 0, "no word of the row changed");
    named.observations.periods = vec![seen("five_hour", 380_000)];
    let (draws, shown) = told(&named);
    assert_eq!(draws, 1);
    assert!(
        shown.iter().any(|said| said.contains("38% used")),
        "{shown:?}"
    );
}

#[test]
fn a_rename_from_the_row_is_sent_as_models_label_for_that_registration() {
    let (mut cx, sent) = seated(vec![held("claude-18-1", None, State::Ready)]);
    tap(&mut cx, &format!("account-rename-{ROW}"));
    cx.simulate_input("account-rename-name", "Eddy's Max");
    tap(&mut cx, "account-rename-save");
    let account = model::Registered {
        provider: "anthropic".into(),
        name: "claude-18-1".into(),
        number: Some(4),
    };
    let label = "Eddy's Max".to_owned();
    assert_eq!(*sent.borrow(), vec![model::Op::Label { account, label }]);
    assert!(cx.find("account-rename-name").is_none(), "{:?}", cx.texts());
}

#[test]
fn an_owner_s_move_up_is_sent_as_the_account_it_passes() {
    let accounts = ["claude-18-1", "claude-18-2"].map(|name| held(name, None, State::Ready));
    let (mut cx, sent) = seated(accounts.to_vec());
    cx.simulate_touch(true);
    in_the_owners_group(&cx, true);
    cx.host().stand::<ownership_contract::Contract>().moved();
    cx.run_until_parked();
    tap(&mut cx, "account-more-anthropic-claude-18-2");
    tap(&mut cx, "account-sheet-up");
    let ahead = model::Op::Ahead {
        provider: "anthropic".into(),
        name: "claude-18-2".into(),
        of: "claude-18-1".into(),
    };
    assert_eq!(*sent.borrow(), vec![ahead]);
}

fn told(cx: &TestAppContext) -> Option<(Role, String)> {
    let told = cx
        .find("models-told")?
        .children()
        .first()?
        .interactivity()?;
    let words = told.aria.label.as_deref()?;
    Some((told.role?, words.to_owned()))
}

fn politely(words: &str) -> Option<(Role, String)> {
    Some((Role::Status, words.to_owned()))
}

#[test]
fn a_row_is_a_group_that_says_whose_its_buttons_are_and_where_it_stands() {
    let accounts = ["claude-18-1", "claude-18-2"].map(|name| held(name, None, State::Ready));
    let (cx, _) = seated(accounts.to_vec());
    let row = cx.interactivity("account-anthropic-claude-18-2");
    assert_eq!(row.role, Some(Role::Group));
    assert_eq!(row.aria.label.as_deref(), Some("claude-18-2, 2 of 2"));
}

#[test]
fn an_account_moved_from_its_menu_is_told_where_it_stands_now() {
    let accounts = ["claude-18-1", "claude-18-2"].map(|name| held(name, None, State::Ready));
    let (mut cx, _) = seated(accounts.to_vec());
    cx.simulate_touch(true);
    in_the_owners_group(&cx, true);
    cx.host().stand::<ownership_contract::Contract>().moved();
    cx.run_until_parked();
    assert_eq!(told(&cx), None);
    let [first, second] = accounts;
    holding(&cx, vec![second, first]);
    tap(&mut cx, "account-more-anthropic-claude-18-2");
    tap(&mut cx, "account-sheet-up");
    assert_eq!(told(&cx), politely("claude-18-2 is now 1 of 2"));
}

#[test]
fn how_a_write_ended_is_told_whether_it_landed_or_was_refused() {
    let (mut cx, _) = seated(vec![held("claude-18-1", None, State::Ready)]);
    renamed(&mut cx, "Eddy's Max");
    assert_eq!(told(&cx), politely("Account renamed"));
    cx.host().handle::<Submit<model::Model>>(|_| {
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 9,
            refusal: Error::new("unauthorized", "only its registrant names it"),
        })
    });
    renamed(&mut cx, "Work");
    let (role, why) = told(&cx).expect("why it was refused");
    assert_eq!(role, Role::Alert);
    assert!(why.contains("only its registrant names it"), "{why}");
}

#[test]
fn the_login_asked_for_is_told_as_its_node_answers() {
    let (mut cx, _) = seated(vec![held("claude-18-1", None, State::Ready)]);
    names_the_login(&cx);
    tap(&mut cx, &format!("account-email-{ROW}"));
    assert_eq!(told(&cx), politely("eddy@example.com · only you see this"));
}

fn renamed(cx: &mut TestAppContext, to: &str) {
    tap(cx, &format!("account-rename-{ROW}"));
    cx.simulate_input("account-rename-name", to);
    tap(cx, "account-rename-save");
}

#[test]
fn a_write_refused_once_its_form_is_closed_says_so_on_the_page_and_on_no_other_form() {
    let (mut cx, _) = seated(vec![held("claude-18-1", None, State::Ready)]);
    cx.host().never::<Submit<model::Model>>();
    renamed(&mut cx, "Eddy's Max");
    tap(&mut cx, "account-rename-cancel");
    assert!(cx.find("account-renaming").is_none(), "{:?}", cx.texts());
    tap(&mut cx, "accounts-add");
    cx.host().handle::<Submit<model::Model>>(|_| {
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 9,
            refusal: Error::new("unauthorized", "only its registrant names it"),
        })
    });
    cx.host().answer_held::<Submit<model::Model>>();
    cx.run_until_parked();
    assert!(cx.lies_over_content("accounts-problem"));
    assert!(cx.find("account-adding").is_some());
    assert!(cx.find("account-problem").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_write_refused_while_its_form_is_open_says_so_there_and_is_sent_again_by_a_press() {
    let (mut cx, sent) = seated(vec![held("claude-18-1", None, State::Ready)]);
    let ops = sent.clone();
    cx.host().handle::<Submit<model::Model>>(move |op| {
        ops.borrow_mut().push(op);
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 9,
            refusal: Error::new("unauthorized", "only its registrant names it"),
        })
    });
    renamed(&mut cx, "Eddy's Max");
    assert!(cx.find("account-problem").is_some(), "{:?}", cx.texts());
    assert!(cx.find("accounts-problem").is_none());
    tap(&mut cx, "account-rename-save");
    assert_eq!(sent.borrow().len(), 2);
}

#[test]
fn an_account_is_removed_only_once_its_removal_is_confirmed() {
    let (mut cx, sent) = seated(vec![held("claude-18-1", None, State::Ready)]);
    cx.simulate_touch(true);
    cx.run_until_parked();
    tap(&mut cx, &format!("account-more-{ROW}"));
    tap(&mut cx, "account-sheet-remove");
    assert!(sent.borrow().is_empty());
    assert!(cx.has_text("Remove claude-18-1?"), "{:?}", cx.texts());
    tap(&mut cx, "account-remove-confirm");
    let removed = model::Op::Remove {
        provider: "anthropic".into(),
        name: "claude-18-1".into(),
    };
    assert_eq!(*sent.borrow(), vec![removed]);
}

fn answers_the_login(cx: &TestAppContext, named: Option<Named>) {
    cx.host()
        .handle::<HostRandom>(|count| Ok(vec![4; count as usize]));
    let to = delivery::public(&[4; delivery::KEY]);
    let asked = Asked { to, named };
    let accounts = vec![held("claude-18-1", None, State::Ready)];
    answering(cx, accounts, SignIns::default(), Some(asked));
}

fn email() -> Named {
    let seeds = delivery::Seeds {
        ephemeral: [8; delivery::KEY],
        file_key: [5; delivery::FILE_KEY],
        nonce: [6; delivery::PAYLOAD_NONCE],
    };
    let to = delivery::public(&[4; delivery::KEY]);
    Named::Sealed(delivery::seal(to, &seeds, b"eddy@example.com").unwrap())
}

fn names_the_login(cx: &TestAppContext) {
    answers_the_login(cx, Some(email()));
}

#[test]
fn a_login_is_asked_of_model_and_shown_once_its_node_has_answered() {
    let (mut cx, sent) = seated(vec![held("claude-18-1", None, State::Ready)]);
    let wrote = cx.host().stream::<NamedChanges>();
    answers_the_login(&cx, None);
    tap(&mut cx, &format!("account-email-{ROW}"));
    let account = model::Registered {
        provider: "anthropic".into(),
        name: "claude-18-1".into(),
        number: Some(4),
    };
    let to = delivery::public(&[4; delivery::KEY]);
    assert_eq!(*sent.borrow(), [model::Op::AskLogin { account, to }]);
    assert!(
        shows(&cx, say!(asking_its_node_which_login)),
        "{:?}",
        cx.texts()
    );
    names_the_login(&cx);
    wrote.send(None);
    cx.run_until_parked();
    assert!(says(&cx, "eddy@example.com"), "{:?}", cx.texts());
}

#[test]
fn a_login_asked_again_from_elsewhere_is_waited_for_no_more() {
    let (mut cx, _) = seated(vec![held("claude-18-1", None, State::Ready)]);
    answers_the_login(&cx, None);
    let elsewhere = Asked {
        to: [1; delivery::KEY],
        named: None,
    };
    let accounts = vec![held("claude-18-1", None, State::Ready)];
    answering(&cx, accounts, SignIns::default(), Some(elsewhere));
    tap(&mut cx, &format!("account-email-{ROW}"));
    assert!(says(&cx, "asked again elsewhere"), "{:?}", cx.texts());
}

#[test]
fn the_account_that_added_a_login_is_shown_the_name_its_node_sealed_to_it() {
    let (mut cx, _) = seated(vec![held("claude-18-1", None, State::Ready)]);
    names_the_login(&cx);
    tap(&mut cx, &format!("account-email-{ROW}"));
    let shown = cx.texts();
    let named = "eddy@example.com · only you see this";
    assert!(shown.iter().any(|said| said == named), "{shown:?}");
    assert!(cx.find(&format!("account-email-{ROW}")).is_none());
    assert_eq!(cx.host().requests::<StoreSecretSet>().len(), 1);
}

#[test]
fn an_email_told_before_the_kept_ones_are_read_is_kept_beside_them() {
    let (mut cx, _) = seated(vec![held("claude-18-1", None, State::Ready)]);
    cx.host().never::<StoreSecretGet>();
    cx.host().stream::<HostSession>().send(Session {
        account: Some(EDDY),
        signer: "cd".repeat(32),
        ..Session::default()
    });
    cx.run_until_parked();
    let account = |name: &str| model::Registered {
        provider: "anthropic".into(),
        name: name.into(),
        number: Some(4),
    };
    let kept = vec![(account("claude-18-7"), "kept@example.com".to_owned())];
    let stored = borsh::to_vec(&kept).unwrap();
    cx.host()
        .handle::<StoreSecretGet>(move |_| Ok(Some(stored.clone())));
    names_the_login(&cx);
    tap(&mut cx, &format!("account-email-{ROW}"));
    let written = cx.host().requests::<StoreSecretSet>();
    let (_, written) = written.last().expect("the email is kept");
    let written: Kept = borsh::from_slice(written.as_ref().unwrap()).unwrap();
    let both = [
        kept[0].clone(),
        (account("claude-18-1"), "eddy@example.com".to_owned()),
    ];
    assert_eq!(written, both);
}

#[test]
fn an_email_on_its_way_to_this_device_is_kept_unless_another_account_is_here() {
    for (here, kept) in [(None, 1), (Some(EDDY + 1), 0)] {
        let (mut cx, _) = seated(vec![held("claude-18-1", None, State::Ready)]);
        names_the_login(&cx);
        cx.host().never::<StoreSecretGet>();
        tap(&mut cx, &format!("account-email-{ROW}"));
        assert!(cx.host().requests::<StoreSecretSet>().is_empty());
        cx.host().stream::<HostSession>().send(Session {
            account: here,
            ..Session::default()
        });
        cx.run_until_parked();
        cx.host().handle::<StoreSecretGet>(|_| Ok(None));
        cx.host().answer_held::<StoreSecretGet>();
        cx.run_until_parked();
        let written = cx.host().requests::<StoreSecretSet>();
        assert_eq!(written.len(), kept, "{here:?} is here");
    }
}

#[test]
fn an_email_told_once_is_kept_on_this_device_and_shown_without_a_press() {
    let (mut cx, _) = seated(vec![held("claude-18-1", None, State::Ready)]);
    let account = model::Registered {
        provider: "anthropic".into(),
        name: "claude-18-1".into(),
        number: Some(4),
    };
    let kept = borsh::to_vec(&vec![(account, "eddy@example.com".to_owned())]).unwrap();
    cx.host()
        .handle::<StoreSecretGet>(move |_| Ok(Some(kept.clone())));
    cx.host().stream::<HostSession>().send(Session {
        account: Some(EDDY),
        signer: "cd".repeat(32),
        ..Session::default()
    });
    cx.run_until_parked();
    let named = "eddy@example.com · only you see this";
    assert!(cx.has_text(named), "{:?}", cx.texts());
    assert!(cx.find(&format!("account-email-{ROW}")).is_none());
}

#[test]
fn a_limited_account_says_when_its_limit_ends_once() {
    let mut limited = held("claude-18-1", None, State::Ready);
    limited.observations.periods = vec![seen("seven_day", 1_000_000)];
    limited.restricted_until = Some(NOON + HOUR);
    limited.refusal_until = Some(NOON + HOUR);
    let (cx, _) = seated(vec![limited]);
    let at = design::moment(NOON + HOUR, NOON);
    let shown = cx.texts();
    let times = shown.iter().filter(|said| said.contains(&at)).count();
    assert_eq!(times, 1, "{shown:?}");
    assert!(cx.has_text("Limited"), "{shown:?}");
}

#[test]
fn one_who_did_not_add_an_account_is_offered_neither_its_name_nor_its_login() {
    let mut theirs = held("claude-16-1", None, State::Ready);
    theirs.account.owner = 16;
    let (mut cx, _) = seated(vec![theirs]);
    assert!(cx.has_text("Added by Mina"), "{:?}", cx.texts());
    assert!(cx.find("account-rename-anthropic-claude-16-1").is_none());
    assert!(cx.find("account-email-anthropic-claude-16-1").is_none());
    cx.simulate_touch(true);
    cx.run_until_parked();
    let menu = "account-more-anthropic-claude-16-1";
    assert!(cx.find(menu).is_none(), "model takes no act of theirs");
    in_the_owners_group(&cx, true);
    let mut last = held("claude-18-1", None, State::Ready);
    last.account.owner = EDDY;
    let mut first = held("claude-16-1", None, State::Ready);
    first.account.owner = 16;
    holding(&cx, vec![first, last]);
    cx.host().stand::<ownership_contract::Contract>().moved();
    cx.host().stand::<model::Model>().moved();
    cx.run_until_parked();
    tap(&mut cx, menu);
    assert!(cx.find("account-sheet-down").is_some(), "{:?}", cx.texts());
    assert!(cx.find("account-sheet-remove").is_none());
}

#[test]
fn an_account_out_of_use_says_to_others_who_can_mend_it() {
    let out_of_use = |kind: Kind| {
        let mut theirs = held("theirs", None, State::Lapsed("revoked".into()));
        theirs.account.owner = 16;
        theirs.account.kind = kind;
        seated(vec![theirs]).0
    };
    let signed_out = out_of_use(Kind::Grant);
    assert!(shows(&signed_out, "Mina can sign it in again."));
    assert!(signed_out.find("account-again-anthropic-theirs").is_none());
    let key_refused = out_of_use(Kind::Key);
    assert!(shows(&key_refused, "Key refused"));
    assert!(shows(&key_refused, "Mina can give it a new key."));
}

#[test]
fn a_key_its_provider_refused_is_replaced_from_its_row() {
    let mut refused = held(
        "anthropic-key-18-1",
        Some("Work"),
        State::Lapsed("401".into()),
    );
    refused.account.kind = Kind::Key;
    let (mut cx, sent) = seated(vec![refused]);
    cx.host()
        .handle::<HostRandom>(|count| Ok(vec![4; count as usize]));
    assert!(shows(&cx, "Enter a new key"), "{:?}", cx.texts());
    tap(&mut cx, "account-again-anthropic-anthropic-key-18-1");
    assert!(shows(&cx, "New key: Work"), "{:?}", cx.texts());
    cx.simulate_input("account-key", "sk-live");
    cx.run_until_parked();
    tap(&mut cx, "account-add");
    let sent = sent.borrow();
    let added = matches!(sent.as_slice(), [model::Op::AddKey { account: Joining::Again { name }, .. }]
        if name == "anthropic-key-18-1");
    assert!(added, "{sent:?}");
}

const NOT_IN_THE_GROUP: &str = "only the owners group orders them";

#[test]
fn a_move_is_on_its_way_on_its_row_and_says_there_why_it_was_refused() {
    let mut cx = moving_up();
    let on_the_row = "account-said-anthropic-claude-18-2";
    assert!(cx.find(on_the_row).is_some(), "{:?}", cx.texts());
    assert!(cx.find(&format!("account-said-{ROW}")).is_none());
    refuses_what_is_held(&mut cx);
    assert!(cx.find(on_the_row).is_some(), "{:?}", cx.texts());
    assert!(cx.find("accounts-problem").is_none());
    let (role, why) = told(&cx).expect("why it was refused");
    assert_eq!(role, Role::Alert);
    assert!(why.contains(NOT_IN_THE_GROUP), "{why}");
    cx.simulate_touch(false);
    cx.run_until_parked();
    tap(&mut cx, "account-rename-anthropic-claude-18-1");
    assert!(cx.find(on_the_row).is_none(), "the next act puts it away");
}

fn refuses_what_is_held(cx: &mut TestAppContext) {
    cx.host().handle::<Submit<model::Model>>(|_| {
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 9,
            refusal: Error::new("unauthorized", NOT_IN_THE_GROUP),
        })
    });
    cx.host().answer_held::<Submit<model::Model>>();
    cx.run_until_parked();
}

/// Two accounts under a finger, the second's first move up still on its way.
fn moving_up() -> TestAppContext {
    let both = ["claude-18-1", "claude-18-2"].map(|name| held(name, None, State::Ready));
    let (mut cx, _) = seated(both.to_vec());
    in_the_owners_group(&cx, true);
    cx.host().stand::<ownership_contract::Contract>().moved();
    cx.run_until_parked();
    cx.simulate_touch(true);
    cx.host().never::<Submit<model::Model>>();
    cx.run_until_parked();
    tap(&mut cx, "account-more-anthropic-claude-18-2");
    tap(&mut cx, "account-sheet-up");
    cx
}

#[test]
fn a_refusal_still_to_come_is_said_whatever_is_pressed_meanwhile() {
    let on_the_row = "account-said-anthropic-claude-18-2";
    let is_refused = |cx: &TestAppContext| {
        let mut said = cx.texts().into_iter();
        said.any(|words| words.contains(NOT_IN_THE_GROUP))
    };
    let mut twice = moving_up();
    twice.host().handle::<Submit<model::Model>>(|_| {
        Ok(Submitted::Applied {
            frame: [0; 32],
            until: 0,
            output: Vec::new(),
        })
    });
    tap(&mut twice, "account-more-anthropic-claude-18-2");
    tap(&mut twice, "account-sheet-up");
    assert!(twice.find(on_the_row).is_some(), "the first is on its way");
    let mut other = moving_up();
    tap(&mut other, &format!("account-more-{ROW}"));
    tap(&mut other, "account-sheet-down");
    let mut form = moving_up();
    tap(&mut form, "accounts-add");
    tap(&mut form, "account-cancel");
    for mut cx in [twice, other, form] {
        assert!(!is_refused(&cx), "{:?}", cx.texts());
        refuses_what_is_held(&mut cx);
        assert!(cx.find(on_the_row).is_some(), "{:?}", cx.texts());
        assert!(is_refused(&cx), "{:?}", cx.texts());
    }
    let mut gone = moving_up();
    holding(&gone, vec![held("claude-18-1", None, State::Ready)]);
    gone.host().stand::<model::Model>().moved();
    gone.run_until_parked();
    refuses_what_is_held(&mut gone);
    assert!(
        gone.find("accounts-problem").is_some(),
        "{:?}",
        gone.texts()
    );
    assert!(is_refused(&gone), "{:?}", gone.texts());
    assert!(gone.lies_over_content("accounts-problem"));
    tap(&mut gone, "accounts-problem-dismiss");
    assert!(gone.find("accounts-problem").is_none());
    assert!(!is_refused(&gone), "{:?}", gone.texts());
}

#[test]
fn a_usage_read_that_failed_is_asked_for_again_from_its_row() {
    let mut unread = held("claude-18-1", None, State::Ready);
    unread.last_check = Some((NOON, model::Reading::Unread("timed out".into())));
    let (mut cx, sent) = seated(vec![unread.clone()]);
    let again = format!("account-reread-{ROW}");
    unread.checking = true;
    holding(&cx, vec![unread]);
    tap(&mut cx, &again);
    assert!(matches!(sent.borrow().as_slice(), [model::Op::AskUsage]));
    assert!(shows(&cx, "Reading it now."), "{:?}", cx.texts());
    assert!(cx.find(&again).is_none());
}

#[test]
fn the_accounts_that_could_not_be_read_are_read_again_by_a_press() {
    let (mut cx, _) = seated(vec![held("claude-18-1", None, State::Ready)]);
    cx.host()
        .refuse::<Query<model::Model>>("unavailable", "The node is away.");
    cx.open::<Models>();
    cx.run_until_parked();
    assert!(shows(&cx, "The node is away."), "{:?}", cx.texts());
    holding(&cx, vec![held("claude-18-1", None, State::Ready)]);
    tap(&mut cx, "accounts-retry");
    assert!(cx.find(&format!("account-{ROW}")).is_some());
}

fn with_model_on(cx: &TestAppContext, nodes: &'static [u8]) {
    cx.host()
        .handle::<Query<halo_contract::Contract>>(move |query| {
            Ok(match query {
                halo_contract::Query::SlotsOf { program, .. } => {
                    let placements = nodes.iter().map(|at| halo_contract::Placement {
                        node: vec![*at; 32],
                        ..placed(program.clone())
                    });
                    halo_contract::Reply::SlotsOf {
                        height: 1,
                        placements: placements.collect(),
                        next: None,
                    }
                }
                halo_contract::Query::Node { .. } => halo_contract::Reply::Node(None),
                other => panic!("unexpected halo query: {other:?}"),
            })
        });
    cx.host().stand::<halo_contract::Contract>().moved();
}

#[test]
fn an_account_is_added_only_where_a_node_can_hold_it_and_the_form_says_what_to_do_until_then() {
    let (mut cx, _) = seated(Vec::new());
    cx.host()
        .refuse::<Query<halo_contract::Contract>>("unavailable", "The node is away.");
    cx.open::<Models>();
    cx.host().stream::<HostSession>().send(Session {
        account: Some(EDDY),
        signer: "ab".repeat(32),
        chain_id: "garage#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    tap(&mut cx, "accounts-add");
    assert!(shows(&cx, "The node is away."), "{:?}", cx.texts());
    let fields = ["account-provider", "account-label", "account-add"];
    let asks = |cx: &TestAppContext| fields.map(|field| cx.find(field).is_some());
    assert_eq!(asks(&cx), [false; 3]);

    with_model_on(&cx, &[]);
    tap(&mut cx, "account-node-retry");
    assert_eq!(asks(&cx), [false; 3]);
    tap(&mut cx, "account-open-nodes");
    assert_eq!(
        cx.host().visited(LinkPlace::Here),
        ["duck://garage-0a1b2c3d/halo"]
    );

    with_model_on(&cx, &[1]);
    cx.run_until_parked();
    assert_eq!(asks(&cx), [true; 3]);
    assert!(
        cx.find("account-node").is_none(),
        "nothing to choose between"
    );
    assert!(shows(&cx, "0101"), "{:?}", cx.texts());

    with_model_on(&cx, &[1, 2]);
    cx.run_until_parked();
    assert!(cx.find("account-node").is_some());
}

#[test]
fn a_login_its_provider_did_not_name_says_so_in_its_own_column_without_the_nodes_reason() {
    let (mut cx, _) = seated(vec![held("claude-18-1", None, State::Ready)]);
    let why = "the grant of claude-18-1 expired at 1796208740990 ms";
    answers_the_login(&cx, Some(Named::Unnamed(why.into())));
    tap(&mut cx, &format!("account-email-{ROW}"));
    let shown = cx.texts();
    let said = |text: &str| shown.iter().any(|line| line.contains(text));
    assert!(
        said("Its provider didn't say which login this is."),
        "{shown:?}"
    );
    assert!(!said("1796208740990"), "{shown:?}");
    let column = cx.style(&format!("account-who-{ROW}"));
    assert_eq!(format!("{:?}", column.flex_direction), "Some(Column)");
}

#[test]
fn under_a_finger_a_rows_head_holds_its_name_and_menu_and_sign_in_again_goes_under_it() {
    let lapsed = held("claude-18-2", None, State::Lapsed("revoked".into()));
    let (mut cx, _) = seated(vec![lapsed]);
    cx.simulate_touch(true);
    cx.run_until_parked();
    assert!(cx.find("account-rename-anthropic-claude-18-2").is_none());
    assert!(cx.find("account-again-anthropic-claude-18-2").is_some());
    tap(&mut cx, "account-more-anthropic-claude-18-2");
    assert!(
        cx.find("account-sheet-rename").is_some(),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn under_a_finger_in_large_letters_a_rows_menu_goes_under_its_name() {
    let (mut cx, _) = seated(vec![held("claude-18-1", Some("Eddy's Max"), State::Ready)]);
    cx.simulate_touch(true);
    for (width, is_wrapped) in [(320., false), (319., true)] {
        cx.simulate_resize(width, 600.);
        cx.run_until_parked();
        let account = cx.find("account-anthropic-claude-18-1").expect("its row");
        let head = account.children()[0].style().expect("its head");
        let wraps = cx.styles()[head].flex_wrap;
        assert_eq!(wraps.is_some(), is_wrapped, "{width}");
    }
}

fn open_picker(cx: &mut TestAppContext, picker: &str) {
    tap(cx, picker);
    cx.simulate_bounds(&format!("{picker}-anchor"), (24., 120.), (420., 28.));
    cx.run_until_parked();
    assert!(
        cx.find(&format!("{picker}-search")).is_some(),
        "{:?}",
        cx.texts()
    );
}

fn says(cx: &TestAppContext, part: &str) -> bool {
    cx.texts().iter().any(|said| said.contains(part))
}

fn shows(cx: &TestAppContext, words: &str) -> bool {
    cx.texts().iter().any(|said| said == words)
}

fn every_provider_is_picked_from_its_picker(cx: &mut TestAppContext) {
    tap(cx, "accounts-add");
    for offered in providers() {
        open_picker(cx, "account-provider");
        tap(cx, &format!("account-provider-{}", offered.provider));
        assert!(cx.find("account-provider-search").is_none());
        assert!(shows(cx, &offered.provider_name), "{:?}", cx.texts());
        let mut ways = offered_ways();
        ways.retain(|way| way.provider == offered.provider);
        for way in &ways {
            let shown = cx.find(&format!("account-way-{}", way.way)).is_some();
            assert_eq!(shown, ways.len() > 1, "{}: {:?}", way.way, cx.texts());
        }
    }
    assert!(cx.find("account-key").is_some());
}

#[test]
fn every_provider_is_reached_from_the_picker_however_many_there_are() {
    let (mut cx, _) = seated(Vec::new());
    every_provider_is_picked_from_its_picker(&mut cx);
}

#[test]
fn under_a_finger_every_provider_is_reached_from_the_picker_too() {
    let (mut cx, _) = seated(Vec::new());
    cx.simulate_touch(true);
    cx.run_until_parked();
    every_provider_is_picked_from_its_picker(&mut cx);
}

#[test]
fn words_typed_narrow_the_providers_and_enter_picks_the_one_left() {
    let (mut cx, _) = seated(Vec::new());
    tap(&mut cx, "accounts-add");
    open_picker(&mut cx, "account-provider");
    cx.simulate_input("account-provider-search", "chatgpt");
    cx.run_until_parked();
    assert!(cx.find("account-provider-openai").is_some());
    assert!(cx.find("account-provider-anthropic").is_none());
    assert!(cx.find("account-provider-google").is_none());
    for typed in ["the harb", "the harbo", "the harbor"] {
        cx.simulate_input("account-provider-search", typed);
        cx.run_until_parked();
        assert!(shows(&cx, "Nothing matches"), "{:?}", cx.texts());
    }
    cx.simulate_input("account-provider-search", "chatgpt");
    cx.run_until_parked();
    cx.simulate_submit("account-provider-search");
    cx.run_until_parked();
    assert!(cx.find("account-provider-search").is_none());
    assert!(shows(&cx, "OpenAI"), "{:?}", cx.texts());
    assert!(shows(&cx, "ChatGPT subscription"), "{:?}", cx.texts());
}

#[test]
fn the_arrows_walk_the_providers_and_escape_closes_the_picker_with_nothing_picked() {
    let (mut cx, _) = seated(Vec::new());
    tap(&mut cx, "accounts-add");
    open_picker(&mut cx, "account-provider");
    cx.simulate_field_key("account-provider-search", "escape");
    cx.run_until_parked();
    assert!(cx.find("account-provider-search").is_none());
    assert!(shows(&cx, "Anthropic"), "{:?}", cx.texts());
    open_picker(&mut cx, "account-provider");
    for _ in providers().iter().chain(&handed_ways()) {
        cx.simulate_field_key("account-provider-search", "down");
        cx.run_until_parked();
    }
    cx.simulate_submit("account-provider-search");
    cx.run_until_parked();
    let last = handed_ways().pop().map(|last| last.provider_name);
    assert!(shows(&cx, &last.unwrap_or_default()), "{:?}", cx.texts());
}

#[test]
fn a_provider_with_two_ways_offers_both_and_its_key_way_asks_for_the_key() {
    let (mut cx, _) = seated(Vec::new());
    tap(&mut cx, "accounts-add");
    assert!(shows(&cx, "Claude subscription"), "{:?}", cx.texts());
    assert!(shows(&cx, "API key"), "{:?}", cx.texts());
    assert!(cx.find("account-key").is_none());
    tap(&mut cx, "account-way-anthropic-key");
    assert!(cx.find("account-key").is_some());
}

#[test]
fn the_node_is_named_by_whom_it_belongs_to_and_picked_from_its_picker_where_there_are_more() {
    let (mut cx, _) = seated(Vec::new());
    tap(&mut cx, "accounts-add");
    assert!(shows(&cx, "Mina's node"), "{:?}", cx.texts());
    assert!(shows(&cx, &words::short(&node())), "{:?}", cx.texts());
    with_model_on(&cx, &[1, 2]);
    cx.run_until_parked();
    assert!(shows(&cx, "0101"), "{:?}", cx.texts());
    open_picker(&mut cx, "account-node");
    tap(&mut cx, "account-node-1");
    assert!(cx.find("account-node-search").is_none());
    assert!(shows(&cx, "0202"), "{:?}", cx.texts());
}

#[test]
fn the_picker_opens_on_the_provider_picked_so_enter_twice_keeps_it() {
    let (mut cx, _) = seated(Vec::new());
    tap(&mut cx, "accounts-add");
    open_picker(&mut cx, "account-provider");
    tap(&mut cx, "account-provider-openai");
    cx.simulate_key_down("account-provider", "enter");
    cx.simulate_bounds("account-provider-anchor", (24., 120.), (420., 28.));
    cx.run_until_parked();
    cx.simulate_submit("account-provider-search");
    cx.run_until_parked();
    assert!(cx.find("account-provider-search").is_none());
    assert!(shows(&cx, "OpenAI"), "{:?}", cx.texts());
    assert!(shows(&cx, "ChatGPT subscription"), "{:?}", cx.texts());
}

#[test]
fn pressing_the_picker_while_its_list_is_open_closes_it() {
    let (mut cx, _) = seated(Vec::new());
    tap(&mut cx, "accounts-add");
    open_picker(&mut cx, "account-provider");
    tap(&mut cx, "account-provider");
    assert!(cx.find("account-provider-search").is_none());
    assert!(shows(&cx, "Anthropic"), "{:?}", cx.texts());
}

fn signing_in(cx: &TestAppContext, sent: &Sent, accounts: Vec<AccountStatus>) -> SignIns {
    let sign_ins = SignIns::default();
    answering(cx, accounts, sign_ins.clone(), None);
    let (ops, opened) = (sent.clone(), sign_ins.clone());
    cx.host().handle::<Submit<model::Model>>(move |op| {
        let mut opened = opened.borrow_mut();
        let output = match &op {
            model::Op::OpenSignIn { provider, node, .. } => {
                let number = opened.len() as u64 + 1;
                let row = SignIn {
                    number,
                    opener: EDDY,
                    helper: None,
                    node: node.clone().expect("the form names the node"),
                    provider: provider.clone(),
                    way: "a way".into(),
                    name: "a name".into(),
                    stage: Stage::Opening,
                };
                opened.insert(0, row);
                borsh::to_vec(&number).unwrap()
            }
            model::Op::FinishSignIn { number, returned } => {
                let row = opened.iter_mut().find(|row| row.number == *number);
                let row = row.expect("a sign-in that was opened");
                let Stage::Open { page, .. } = row.stage.clone() else {
                    panic!("{:?} takes no code", row.stage);
                };
                let returned = returned.clone();
                row.stage = Stage::Finishing { page, returned };
                Vec::new()
            }
            _ => Vec::new(),
        };
        ops.borrow_mut().push(op);
        Ok(Submitted::Applied {
            frame: [0; 32],
            until: 0,
            output,
        })
    });
    sign_ins
}

fn node_says(cx: &mut TestAppContext, sign_ins: &SignIns, stage: Stage) {
    sign_ins.borrow_mut()[0].stage = stage;
    cx.host().stand::<model::Model>().moved();
    cx.run_until_parked();
}

fn in_the_pool() -> Stage {
    Stage::SignedIn(model::Registered {
        provider: "anthropic".into(),
        name: "claude-18-2".into(),
        number: Some(9),
    })
}

#[test]
fn a_sign_in_pressed_through_catches_its_return_and_ends_once_the_account_is_in_the_pool() {
    let (mut cx, sent) = seated(Vec::new());
    let sign_ins = signing_in(&cx, &sent, Vec::new());
    cx.host().handle::<LinkCatch>(|ask| {
        assert_eq!(ask.url, opening("openai").url);
        Ok(format!("{}?code=c0de&state=drawn", ask.back))
    });
    tap(&mut cx, "accounts-add");
    open_picker(&mut cx, "account-provider");
    tap(&mut cx, "account-provider-openai");
    cx.simulate_input("account-label", "Work ChatGPT");
    cx.run_until_parked();
    tap(&mut cx, "account-add");
    let opened = model::Op::OpenSignIn {
        provider: "openai".into(),
        account: Joining::New {
            way: "chatgpt".into(),
            label: "Work ChatGPT".into(),
        },
        node: Some(node()),
        helper: None,
    };
    assert_eq!(*sent.borrow(), [opened]);
    assert!(cx.find("account-open").is_none(), "{:?}", cx.texts());
    let page = opening("openai");
    node_says(
        &mut cx,
        &sign_ins,
        Stage::Open {
            page,
            refused: None,
        },
    );
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    tap(&mut cx, "account-page");
    let copied = cx.host().requests::<ClipboardWrite>();
    assert_eq!(copied, [opening("openai").url]);
    assert!(shows(&cx, "https://sign-in.example/openai"));
    tap(&mut cx, "account-open");
    assert_eq!(cx.host().requests::<LinkCatch>().len(), 1);
    let finished = model::Op::FinishSignIn {
        number: 1,
        returned: format!("{}?code=c0de&state=drawn", opening("openai").back),
    };
    assert_eq!(sent.borrow().last(), Some(&finished));
    assert!(cx.find("account-adding").is_some(), "its node trades it");
    node_says(&mut cx, &sign_ins, in_the_pool());
    assert!(cx.find("account-adding").is_none(), "{:?}", cx.texts());
    assert_eq!(told(&cx), politely("Account added"));
}

#[test]
fn a_code_its_page_would_give_again_says_why_and_is_pasted_anew_on_the_same_page() {
    let (mut cx, sent) = seated(Vec::new());
    let sign_ins = signing_in(&cx, &sent, Vec::new());
    tap(&mut cx, "accounts-add");
    cx.simulate_input("account-label", "Work Claude");
    cx.run_until_parked();
    tap(&mut cx, "account-add");
    node_says(&mut cx, &sign_ins, open(None));
    cx.simulate_input("account-pasted", "old");
    cx.run_until_parked();
    tap(&mut cx, "account-finish");
    node_says(&mut cx, &sign_ins, open(Some("the code is old")));
    assert!(shows(&cx, "The code is old"), "{:?}", cx.texts());
    cx.simulate_input("account-pasted", "c0de");
    cx.run_until_parked();
    tap(&mut cx, "account-finish");
    let codes = sent.borrow();
    let codes = codes.iter().filter_map(|op| match op {
        model::Op::FinishSignIn { number, returned } => Some((*number, returned.as_str())),
        _ => None,
    });
    assert_eq!(codes.collect::<Vec<_>>(), [(1, "old"), (1, "c0de")]);
}

#[test]
fn a_sign_in_open_as_its_window_went_goes_on_in_the_next_one() {
    let (mut cx, sent) = seated(Vec::new());
    let sign_ins = signing_in(&cx, &sent, Vec::new());
    tap(&mut cx, "accounts-add");
    cx.simulate_input("account-label", "Work Claude");
    cx.run_until_parked();
    tap(&mut cx, "account-add");
    node_says(&mut cx, &sign_ins, open(None));
    let left = cx.snapshot().expect("the view is saved");
    cx.restore::<Models>(&left).expect("the view is restored");
    cx.host().stream::<HostSession>().send(Session {
        account: Some(EDDY),
        signer: "ab".repeat(32),
        ..Session::default()
    });
    cx.run_until_parked();
    assert!(cx.find("account-pasted").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_key_being_typed_is_never_in_the_views_saved_state() {
    let (mut cx, _) = seated(Vec::new());
    tap(&mut cx, "accounts-add");
    open_picker(&mut cx, "account-provider");
    tap(&mut cx, "account-provider-openai");
    tap(&mut cx, "account-way-openai-key");
    cx.simulate_input("account-label", "Work OpenAI");
    cx.simulate_input("account-key", "sk-live");
    cx.run_until_parked();
    let saved = cx.snapshot().expect("the view is saved");
    let holds = |text: &[u8]| saved.windows(text.len()).any(|part| part == text);
    assert!(holds(b"Work OpenAI"));
    assert!(!holds(b"sk-live"));
}

fn field(cx: &TestAppContext, name: &str) -> (bool, String) {
    let view::wire::Node::Field {
        options,
        placeholder,
        ..
    } = cx.node(name)
    else {
        panic!("{name} is a field");
    };
    (options.invalid.is_some(), placeholder.clone())
}

#[test]
fn a_field_left_empty_says_so_where_it_is_until_it_is_filled() {
    let (mut cx, sent) = seated(Vec::new());
    tap(&mut cx, "accounts-add");
    open_picker(&mut cx, "account-provider");
    tap(&mut cx, "account-provider-openai");
    tap(&mut cx, "account-way-openai-key");
    assert_eq!(field(&cx, "account-key"), (false, String::new()));
    assert!(!field(&cx, "account-label").0);
    tap(&mut cx, "account-add");
    assert!(field(&cx, "account-label").0);
    assert!(shows(&cx, "Give the account a name."), "{:?}", cx.texts());
    let said = cx.interactivity("account-label-problem");
    assert_eq!(said.role, Some(view::Role::Alert));
    assert!(cx.find("account-problem").is_none(), "{:?}", cx.texts());
    cx.simulate_input("account-label", "Work OpenAI");
    cx.run_until_parked();
    assert!(!field(&cx, "account-label").0);
    tap(&mut cx, "account-add");
    assert!(field(&cx, "account-key").0);
    assert!(shows(&cx, "Paste the API key."), "{:?}", cx.texts());
    assert!(sent.borrow().is_empty());
}

fn continue_with_a_key(cx: &mut TestAppContext) {
    cx.host()
        .handle::<HostRandom>(|count| Ok(vec![4; count as usize]));
    tap(cx, "accounts-add");
    open_picker(cx, "account-provider");
    tap(cx, "account-provider-openai");
    tap(cx, "account-way-openai-key");
    cx.simulate_input("account-label", "Work OpenAI");
    cx.simulate_input("account-key", " sk-live ");
    cx.run_until_parked();
    tap(cx, "account-add");
}

#[test]
fn a_key_goes_to_model_sealed_to_the_node_for_its_owner_and_provider_alone() {
    let (mut cx, sent) = seated(Vec::new());
    continue_with_a_key(&mut cx);
    let ops = sent.borrow();
    let [
        model::Op::AddKey {
            sealed,
            node: to,
            account,
            ..
        },
    ] = ops.as_slice()
    else {
        panic!("{ops:?}");
    };
    assert_eq!(*to, node());
    let named = Joining::New {
        way: "openai-key".into(),
        label: "Work OpenAI".into(),
    };
    assert_eq!(*account, named);
    let opened = delivery::open_as_node(&[0x0c; 32], sealed).expect("the node opens it");
    let (program, bound): (String, Vec<u8>) = borsh::from_slice(&opened).unwrap();
    assert_eq!(program, RUNS_AS);
    let bound: model::sign_in::Bound = borsh::from_slice(&bound).unwrap();
    assert_eq!(bound.bound_to, model::sign_in::bound_to(EDDY, "openai"));
    assert_eq!(bound.value, b"sk-live");
    assert!(cx.find("account-adding").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_form_whose_node_never_opens_the_page_is_closed_and_the_rest_goes_on() {
    let (mut cx, sent) = seated(vec![held("claude-18-1", None, State::Ready)]);
    let accounts = vec![held("claude-18-1", None, State::Ready)];
    let sign_ins = signing_in(&cx, &sent, accounts);
    tap(&mut cx, "accounts-add");
    cx.simulate_input("account-label", "Work Claude");
    cx.run_until_parked();
    tap(&mut cx, "account-add");
    tap(&mut cx, "account-cancel");
    assert!(cx.find("account-adding").is_none(), "{:?}", cx.texts());
    renamed(&mut cx, "Eddy's Max");
    node_says(&mut cx, &sign_ins, open(None));
    assert!(cx.find("account-open").is_none(), "{:?}", cx.texts());
    let ops = sent.borrow();
    assert!(
        matches!(
            ops.as_slice(),
            [model::Op::OpenSignIn { .. }, model::Op::Label { .. }]
        ),
        "{ops:?}"
    );
}

#[test]
fn a_key_model_refuses_says_why_and_leaves_the_form_open() {
    let (mut cx, _) = seated(Vec::new());
    cx.host().handle::<Submit<model::Model>>(|_| {
        Ok(Submitted::Refused {
            frame: [0; 32],
            until: 9,
            refusal: Error::new("wrong_state", "the node runs model no more"),
        })
    });
    continue_with_a_key(&mut cx);
    assert!(says(&cx, "runs model no more"), "{:?}", cx.texts());
    assert!(cx.find("account-key").is_some(), "{:?}", cx.texts());
}

#[test]
fn an_account_handed_work_whose_page_took_its_one_code_is_begun_on_a_new_page() {
    let (mut cx, sent) = seated(Vec::new());
    let sign_ins = signing_in(&cx, &sent, Vec::new());
    tap(&mut cx, "accounts-add");
    open_picker(&mut cx, "account-provider");
    tap(&mut cx, "account-provider-antigravity");
    assert!(shows(&cx, TERMS), "{:?}", cx.texts());
    cx.simulate_input("account-label", "Eddy's Ultra");
    cx.run_until_parked();
    let waits = say!(node_is_opening_sign_in);
    assert!(!shows(&cx, waits), "{:?}", cx.texts());
    tap(&mut cx, "account-add");
    assert!(shows(&cx, waits), "{:?}", cx.texts());
    node_says(&mut cx, &sign_ins, open(None));
    assert!(!shows(&cx, waits), "{:?}", cx.texts());
    assert!(shows(&cx, TERMS), "{:?}", cx.texts());
    cx.simulate_input("account-pasted", "wr0ng");
    cx.run_until_parked();
    tap(&mut cx, "account-finish");
    let failed = Stage::Failed("the code was refused".into());
    node_says(&mut cx, &sign_ins, failed);
    assert!(shows(&cx, "The code was refused"), "{:?}", cx.texts());
    assert!(
        cx.find("account-pasted").is_none(),
        "its page took one code"
    );
    tap(&mut cx, "account-add");
    node_says(&mut cx, &sign_ins, open(None));
    assert!(!shows(&cx, "The code was refused"), "{:?}", cx.texts());
    assert_eq!(field(&cx, "account-pasted"), (false, String::new()));
    node_says(&mut cx, &sign_ins, in_the_pool());
    assert!(cx.find("account-adding").is_none(), "{:?}", cx.texts());
}

#[test]
fn an_account_handed_work_says_it_is_no_agents_model_and_shows_no_email_to_read() {
    let mut plan = held("google-ai-plan-18-1", None, State::Ready);
    plan.account.provider = "antigravity".into();
    let (cx, _) = seated(vec![plan]);
    let line = "Agents hand work to this account. It is never an agent's own model.";
    assert!(shows(&cx, line), "{:?}", cx.texts());
    assert!(shows(&cx, "Google Antigravity"), "{:?}", cx.texts());
    assert!(!shows(&cx, "Show email"), "{:?}", cx.texts());
    let (cx, _) = seated(vec![held("claude-18-1", None, State::Ready)]);
    assert!(!shows(&cx, line), "{:?}", cx.texts());
}
