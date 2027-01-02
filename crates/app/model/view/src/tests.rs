//! AI accounts against a fake host: the accounts model's Status tells, drawn with their standing and
//! the usage model holds; the menu's rename sent as model's Label; and a login's name asked of
//! the node holding it and opened for the account that added it.
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use abi::open::Open;
use model::login::{Answer, Drawn, Request, sealed};
use model::sign_in::{Gives, WayToAdd};
use model::{Account, AccountStatus, Kind, Observation, Observations, OriginOfReading, State};
use view::methods::{
    CallLane, ChainDoor, ClipboardWrite, HostRandom, KeySign, LinkCatch, LinkPlace, StoreSecretGet,
    StoreSecretSet, Submit, Submitted,
};
use view::testing::TestAppContext;

use super::*;

mod linked;
mod screens;
mod shown;
mod talks;
mod two_writers;
mod widths;

const EDDY: u64 = 18;
const NODE_OWNER: u64 = 15;
const OWNERS: u64 = 3;
const NOON: u64 = 1_790_000_000_000;
const HOUR: u64 = 3_600_000;
const RUNS_AS: &str = "ducktape-industries/model";
const ROW: &str = "anthropic-claude-18-1";

type Sent = Rc<RefCell<Vec<model::Op>>>;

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

fn way(provider: &str, provider_name: &str, way: &str, name: &str, plan: bool) -> WayToAdd {
    WayToAdd {
        provider: provider.into(),
        provider_name: provider_name.into(),
        way: way.into(),
        name: name.into(),
        gives: match plan {
            true => Gives::Subscription,
            false => Gives::Key,
        },
        terms: None,
        blanks: Vec::new(),
    }
}

pub(crate) fn offered_ways() -> Vec<WayToAdd> {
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

pub(crate) fn providers() -> Vec<WayToAdd> {
    let mut providers: Vec<WayToAdd> = Vec::new();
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

fn opening(way: &str, state: &str) -> model::sign_in::Opening {
    let back = match way {
        "chatgpt" => "http://localhost:1455/auth/callback",
        _ => "",
    };
    model::sign_in::Opening {
        url: format!("https://sign-in.example/{way}?state={state}"),
        back: back.into(),
    }
}

fn page<T>(items: Vec<T>) -> model::PageResponse<T> {
    model::PageResponse {
        height: 1,
        items,
        next: None,
    }
}

fn placed(program: String) -> halo_role::Placement {
    halo_role::Placement {
        id: 1,
        node: node(),
        program,
        code: abi::BlobId::Sha256([9; 32]),
        grants: model::HOLDS_A_KEY.to_vec(),
        folder: None,
        by: EDDY,
        since: 1,
    }
}

/// A slot that answers everyone.
fn works(placement: halo_role::Placement) -> Open<halo_role::Working> {
    Open::of(&halo_role::Working {
        placement,
        terms: halo_role::Terms::default(),
    })
}

fn holding(cx: &TestAppContext, accounts: Vec<AccountStatus>) {
    answering(cx, accounts, &[]);
}

/// model holding `accounts`, and each of `calls`: the anthropic account that answers it and who asked.
fn answering(cx: &TestAppContext, accounts: Vec<AccountStatus>, calls: &[(&str, u64)]) {
    let calls = (1..).zip(calls).map(|(call, (name, asker))| {
        Open::of(&model_contract::CallUnderWay {
            call,
            account: model::Registered {
                provider: "anthropic".into(),
                name: (*name).into(),
                number: Some(4),
            },
            asker: Some(*asker),
        })
    });
    let calls: Vec<_> = calls.collect();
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
            model::Query::UnderWay { .. } => model::Reply::UnderWay(page(calls.clone()).into()),
            model::Query::WaysToAdd { .. } => {
                let ways = offered_ways();
                model::Reply::WaysToAdd(page(ways.iter().map(Open::of).collect()))
            }
            model::Query::SignIn { way, state, .. } => {
                model::Reply::SignIn(Some(opening(&way, &state)))
            }
            other => panic!("unexpected model query: {other:?}"),
        })
    });
}

fn in_the_owners_group(cx: &TestAppContext, member: bool) {
    cx.host()
        .handle::<Query<ownership_role::Contract>>(move |query| {
            let ownership_role::Query::GroupWith {
                members: ownership_role::WhichMembers::These(asked),
                ..
            } = query
            else {
                panic!("unexpected ownership query: {query:?}");
            };
            let owners = ownership_role::Grouped {
                id: OWNERS,
                name: "owners".into(),
                manager: ownership_role::Party::Account(EDDY),
                members: ownership_role::PageRows {
                    items: if member { asked } else { Vec::new() },
                    next: None,
                },
            };
            Ok(ownership_role::Reply::GroupWith(Some(Open::of(&owners))))
        });
}

fn seated(accounts: Vec<AccountStatus>) -> (TestAppContext, Sent) {
    let (mut cx, sent) = opened(accounts);
    seat(&mut cx);
    (cx, sent)
}

fn frame(cx: &mut TestAppContext, layout: FrameLayout) {
    cx.host()
        .stream::<view::methods::FramingGiven>()
        .send(view::methods::Framing {
            layout,
            ..Default::default()
        });
    cx.run_until_parked();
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
    opened_with_tab(accounts, true)
}

fn opened_with_tab(accounts: Vec<AccountStatus>, tab: bool) -> (TestAppContext, Sent) {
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
    cx.host().fills(abi::role::HALO, Some("halo"));
    let lines = view::wire::manifest::LINES.map(|line| match line {
        "places" if tab => "accounts icons/key-round.svg AI accounts,",
        "places" => "stats icons/chart-column.svg Stats,",
        _ => "",
    });
    cx.host().carries(
        program::view::MANIFEST_SECTION,
        &[(harness_contract::PROGRAM, lines.join("\n").as_bytes())],
    );
    cx.host().handle::<Query<programs_role::Contract>>(|query| {
        Ok(match query {
            programs_role::Query::Program(_) => programs_role::Reply::Program {
                height: 1,
                entry: Some(programs_role::Entry {
                    code: abi::BlobId::Sha256([9; 32]),
                    program: RUNS_AS.to_owned(),
                    params: Vec::new(),
                }),
            },
            other => panic!("unexpected programs query: {other:?}"),
        })
    });
    cx.host().handle::<Query<halo_role::Contract>>(|query| {
        Ok(match query {
            halo_role::Query::Slots { program, .. } => halo_role::Reply::Slots {
                slots: vec![works(placed(program))],
                next: None,
            },
            halo_role::Query::Node { key } => halo_role::Reply::Node(Some(halo_role::Node {
                key,
                owner: Some(NODE_OWNER),
                asks: None,
                since: 1,
            })),
            other => panic!("unexpected halo query: {other:?}"),
        })
    });
    cx.host().handle::<Query<identity_role::Contract>>(|query| {
        identity_role::mock::people(|_| "Mina".into(), &query)
            .ok_or_else(|| panic!("unexpected {query:?}"))
    });
    in_the_owners_group(&cx, false);
    cx.host().handle::<ChainDoor>(|_| Ok(None));
    cx.open::<Models>();
    frame(&mut cx, FrameLayout::Fill);
    (cx, sent)
}

fn tap(cx: &mut TestAppContext, key: &str) {
    cx.simulate_click(key);
    cx.run_until_parked();
}

/// Opens the menu under `opener`, for a pointer or as a finger's sheet, and answers the id its `item` has.
fn opens(cx: &mut TestAppContext, opener: &str, item: &str) -> String {
    tap(cx, opener);
    if cx.find("account-sheet-head").is_some() {
        return format!("account-sheet-{item}");
    }
    cx.simulate_bounds("account-menu-anchor", (24., 120.), (28., 28.));
    cx.run_until_parked();
    cx.assert_anchored(MENU, view::wire::Anchor::TopLeft, [24., 152.]);
    format!("{MENU}/{item}")
}

fn choose(cx: &mut TestAppContext, opener: &str, item: &str) {
    let item = opens(cx, opener, item);
    tap(cx, &item);
}

fn act(cx: &mut TestAppContext, row: &str, act: &str) {
    choose(cx, &format!("account-more-{row}"), act);
}

fn offers(cx: &mut TestAppContext, row: &str, act: &str) -> bool {
    let item = opens(cx, &format!("account-more-{row}"), act);
    cx.find(&item).is_some()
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
    assert!(says("63% left"), "{shown:?}");
    assert!(says("As of "), "{shown:?}");
    assert!(says("Signed out"), "{shown:?}");
    assert!(!says(why), "{shown:?}");
    assert!(says("Usage unknown"), "{shown:?}");
    assert!(says("Sign in again to read it."), "{shown:?}");
    assert!(cx.find("account-usage-anthropic-claude-18-2").is_none());
    assert!(cx.find("account-again-anthropic-claude-18-2").is_some());
    assert!(cx.find("account-again-anthropic-claude-18-1").is_none());
}

#[test]
fn accounts_of_many_providers_are_read_as_soon_as_those_of_one() {
    let waited = |providers: &[&str]| {
        let accounts = providers.iter().map(|provider| {
            let mut account = held("work", None, State::Ready);
            account.account.provider = (*provider).to_owned();
            account
        });
        let (cx, _) = seated(accounts.collect());
        let asked = cx.host().requests::<Query<model::Model>>().into_iter();
        let orders = asked.filter_map(|asked| match asked {
            model::Query::Order { provider } => Some(provider),
            _ => None,
        });
        let orders: BTreeSet<String> = orders.collect();
        assert_eq!(orders.len(), providers.len(), "{orders:?}");
        cx.reports().len()
    };
    assert_eq!(
        waited(&["anthropic"]),
        waited(&["anthropic", "google", "openai"]),
        "each provider's order is asked while the others answer"
    );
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
        shown.iter().any(|said| said.contains("62% left")),
        "{shown:?}"
    );
}

#[test]
fn a_rename_from_the_row_is_sent_as_models_label_for_that_registration() {
    let (mut cx, sent) = seated(vec![held("claude-18-1", None, State::Ready)]);
    act(&mut cx, ROW, "rename");
    cx.assert_fitted_sheet("account-form");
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
    cx.host().stand::<ownership_role::Contract>().moved();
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
    cx.host().stand::<ownership_role::Contract>().moved();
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
    act(&mut cx, ROW, "email");
    assert_eq!(told(&cx), politely("eddy@example.com · only you see this"));
}

fn renamed(cx: &mut TestAppContext, to: &str) {
    act(cx, ROW, "rename");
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
    cx.assert_fitted_sheet("account-sheet");
    tap(&mut cx, "account-sheet-remove");
    cx.assert_fitted_sheet("account-form");
    assert!(sent.borrow().is_empty());
    assert!(cx.has_text("Remove claude-18-1?"), "{:?}", cx.texts());
    tap(&mut cx, "account-remove-confirm");
    let removed = model::Op::Remove {
        provider: "anthropic".into(),
        name: "claude-18-1".into(),
    };
    assert_eq!(*sent.borrow(), vec![removed]);
}

fn names_the_login(cx: &TestAppContext) {
    cx.host()
        .handle::<HostRandom>(|count| Ok(vec![4; count as usize]));
    cx.host().handle::<KeySign>(|_| Ok(vec![7; 64]));
    cx.host().handle::<CallLane>(|call| {
        assert_eq!(call.lane, format!("{RUNS_AS}/login"));
        assert_eq!(call.node, node());
        let asked: Request = borsh::from_slice(&call.body).unwrap();
        let drawn = Drawn {
            key: [5; 32],
            nonce: [6; 24],
            ephemeral: [8; 32],
        };
        let named = sealed(&asked.to, &asked.account, EDDY, "eddy@example.com", &drawn);
        Ok(borsh::to_vec(&Answer::Named(named.unwrap())).unwrap())
    });
}

#[test]
fn the_account_that_added_a_login_is_shown_the_name_its_node_sealed_to_it() {
    let (mut cx, _) = seated(vec![held("claude-18-1", None, State::Ready)]);
    names_the_login(&cx);
    act(&mut cx, ROW, "email");
    let shown = cx.texts();
    let named = "eddy@example.com · only you see this";
    assert!(shown.iter().any(|said| said == named), "{shown:?}");
    assert!(!offers(&mut cx, ROW, "email"));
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
    act(&mut cx, ROW, "email");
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
        act(&mut cx, ROW, "email");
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
    assert!(!offers(&mut cx, ROW, "email"));
}

#[test]
fn a_row_says_when_its_limit_ends_once() {
    let mut limited = held("claude-18-1", None, State::Ready);
    limited.observations.periods = vec![seen("seven_day", 1_000_000)];
    let at = limits_view::moment(NOON + HOUR, NOON);
    for until in [NOON + HOUR, NOON + 2 * HOUR] {
        limited.restricted_until = Some(until);
        limited.refusal_until = Some(until);
        let (cx, _) = seated(vec![limited.clone()]);
        let back = limits_view::moment(until, NOON);
        assert!(cx.has_text(&format!("Fills up again {back}")));
        let account = cx.node(&format!("account-{ROW}"));
        let row = view::testing::laid::laid(account, cx.styles(), 360.);
        let words = row.said();
        let times = |at: &str| words.iter().filter(|word| word.says.contains(at)).count();
        assert_eq!(times(&at), 1, "{words:?}");
        assert_eq!(times(&back), 1, "{words:?}");
        assert!(cx.has_text("Limited"), "{words:?}");
    }
    limited.observations.periods.clear();
    limited.restricted_until = Some(NOON + HOUR);
    limited.refusal_until = None;
    let (cx, _) = seated(vec![limited]);
    assert!(cx.has_text(&format!("Back {at}")));
}

#[test]
fn one_who_did_not_add_an_account_is_offered_neither_its_name_nor_its_login() {
    let mut theirs = held("claude-16-1", None, State::Ready);
    theirs.account.owner = 16;
    let (mut cx, _) = seated(vec![theirs]);
    assert!(cx.has_text("Added by Mina"), "{:?}", cx.texts());
    let menu = "account-more-anthropic-claude-16-1";
    assert!(cx.find(menu).is_none(), "nor under a pointer");
    cx.simulate_touch(true);
    cx.run_until_parked();
    assert!(cx.find(menu).is_none(), "model takes no act of theirs");
    in_the_owners_group(&cx, true);
    let mut last = held("claude-18-1", None, State::Ready);
    last.account.owner = EDDY;
    let mut first = held("claude-16-1", None, State::Ready);
    first.account.owner = 16;
    holding(&cx, vec![first, last]);
    cx.host().stand::<ownership_role::Contract>().moved();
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
    cx.host().handle::<CallLane>(|_| {
        let made = model::sign_in::Answer::Made {
            base: "https://api.anthropic.com".into(),
            kind: Kind::Key,
            sealed: vec![1, 2, 3],
        };
        Ok(borsh::to_vec(&made).unwrap())
    });
    assert!(shows(&cx, "Enter a new key"), "{:?}", cx.texts());
    tap(&mut cx, "account-again-anthropic-anthropic-key-18-1");
    assert!(shows(&cx, "New key: Work"), "{:?}", cx.texts());
    cx.simulate_input("account-key", "sk-live");
    cx.run_until_parked();
    tap(&mut cx, "account-add");
    let sent = sent.borrow();
    let added = matches!(sent.as_slice(), [model::Op::Join { provider, name, kind: Kind::Key, label: None, .. }]
        if provider == "anthropic" && name == "anthropic-key-18-1");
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
    act(&mut cx, ROW, "rename");
    assert!(cx.find(on_the_row).is_none(), "the next act puts it away");
}

#[test]
fn a_move_is_on_its_way_until_the_new_order_shows() {
    let on_the_row = "account-said-anthropic-claude-18-2";
    let mut cx = moving_up();
    cx.host().never::<Query<model::Model>>();
    cx.host()
        .handle::<Submit<model::Model>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host().answer_held::<Submit<model::Model>>();
    cx.run_until_parked();
    assert!(cx.find(on_the_row).is_some(), "{:?}", cx.texts());
    let moved = ["claude-18-2", "claude-18-1"].map(|name| held(name, None, State::Ready));
    holding(&cx, moved.to_vec());
    cx.host().answer_held::<Query<model::Model>>();
    cx.run_until_parked();
    assert!(cx.find(on_the_row).is_none(), "{:?}", cx.texts());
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
    cx.host().stand::<ownership_role::Contract>().moved();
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
    assert!(
        shows(&cx, "Usage unknown · Reading it now."),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find(&again).is_none());
}

#[test]
fn the_accounts_that_could_not_be_read_are_read_again_by_a_press() {
    let (mut cx, _) = seated(vec![held("claude-18-1", None, State::Ready)]);
    cx.host()
        .refuse::<Query<model::Model>>("unavailable", "The node is away.");
    cx.open::<Models>();
    frame(&mut cx, FrameLayout::Fill);
    assert!(shows(&cx, "The node is away."), "{:?}", cx.texts());
    holding(&cx, vec![held("claude-18-1", None, State::Ready)]);
    tap(&mut cx, "accounts-retry");
    assert!(cx.find(&format!("account-{ROW}")).is_some());
}

fn with_model_on(cx: &TestAppContext, nodes: &'static [u8]) {
    with_model_let(cx, nodes, model::HOLDS_A_KEY.to_vec());
}

fn with_model_let(cx: &TestAppContext, nodes: &'static [u8], grants: Vec<halo_role::Capability>) {
    cx.host()
        .handle::<Query<halo_role::Contract>>(move |query| {
            Ok(match query {
                halo_role::Query::Slots { program, .. } => {
                    let slots = nodes.iter().map(|at| {
                        works(halo_role::Placement {
                            node: vec![*at; 32],
                            grants: grants.clone(),
                            ..placed(program.clone())
                        })
                    });
                    halo_role::Reply::Slots {
                        slots: slots.collect(),
                        next: None,
                    }
                }
                halo_role::Query::Node { .. } => halo_role::Reply::Node(None),
                other => panic!("unexpected halo query: {other:?}"),
            })
        });
    cx.host().stand::<halo_role::Contract>().moved();
}

#[test]
fn an_account_is_added_only_where_a_node_can_hold_it_and_the_form_says_what_to_do_until_then() {
    let (mut cx, _) = seated(Vec::new());
    cx.host()
        .refuse::<Query<halo_role::Contract>>("unavailable", "The node is away.");
    cx.open::<Models>();
    frame(&mut cx, FrameLayout::Fill);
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

    let of_a_server_inside_it = vec![halo_role::Capability::Loopback];
    with_model_let(&cx, &[1], of_a_server_inside_it);
    tap(&mut cx, "account-node-retry");
    assert_eq!(asks(&cx), [false; 3], "it can hold no key");
    with_model_on(&cx, &[]);
    cx.run_until_parked();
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
    assert!(shows(&cx, "01010101…0101"), "{:?}", cx.texts());

    with_model_on(&cx, &[1, 2]);
    cx.run_until_parked();
    assert!(cx.find("account-node").is_some());
}

#[test]
fn a_login_its_provider_did_not_name_says_so_in_its_own_column_without_the_nodes_reason() {
    let (mut cx, _) = seated(vec![held("claude-18-1", None, State::Ready)]);
    cx.host()
        .handle::<HostRandom>(|count| Ok(vec![4; count as usize]));
    cx.host().handle::<KeySign>(|_| Ok(vec![7; 64]));
    let why = "the grant of claude-18-1 expired at 1796208740990 ms";
    let unnamed = borsh::to_vec(&Answer::Unnamed(why.into())).unwrap();
    cx.host().handle::<CallLane>(move |_| Ok(unnamed.clone()));
    act(&mut cx, ROW, "email");
    let shown = cx.texts();
    let said = |text: &str| shown.iter().any(|line| line.contains(text));
    assert!(
        said("Its provider didn't say which login this is."),
        "{shown:?}"
    );
    assert!(!said("1796208740990"), "{shown:?}");
    assert!(cx.find(&format!("account-login-{ROW}")).is_some());
}

#[test]
fn under_a_finger_a_rows_head_holds_its_name_and_menu_and_sign_in_again_goes_under_it() {
    let lapsed = held("claude-18-2", None, State::Lapsed("revoked".into()));
    let (mut cx, _) = seated(vec![lapsed]);
    cx.simulate_touch(true);
    cx.run_until_parked();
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
        let row = account.style().expect("its row");
        let wraps = cx.styles()[row].flex_wrap;
        assert_eq!(wraps.is_some(), is_wrapped, "{width}");
        let row = view::testing::laid::laid(account, cx.styles(), 200.);
        let menu = row.place(&format!("account-more-{ROW}")).expect("its menu");
        let name = row.place(&format!("account-who-{ROW}")).expect("its name");
        assert_eq!(
            menu.top >= name.bottom,
            is_wrapped,
            "{width}: {menu:?} {name:?}"
        );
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

fn shows(cx: &TestAppContext, words: &str) -> bool {
    cx.texts().iter().any(|said| said == words)
}

fn every_provider_is_picked_from_its_picker(cx: &mut TestAppContext) {
    tap(cx, "accounts-add");
    cx.assert_steady_sheet("account-form");
    for offered in providers() {
        open_picker(cx, "account-provider");
        tap(cx, &format!("account-provider-{}", offered.provider));
        cx.assert_steady_sheet("account-form");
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
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
    tap(&mut cx, "accounts-add");
    open_picker(&mut cx, "account-provider");
    cx.simulate_input("account-provider-search", "chatgpt");
    cx.run_until_parked();
    assert!(cx.find("account-provider-openai").is_some());
    assert!(cx.find("account-provider-anthropic").is_none());
    assert!(cx.find("account-provider-google").is_none());
    cx.assert_steady_sheet("account-form");
    for typed in ["the harb", "the harbo", "the harbor"] {
        cx.simulate_input("account-provider-search", typed);
        cx.run_until_parked();
        assert!(shows(&cx, "Nothing matches"), "{:?}", cx.texts());
        cx.assert_steady_sheet("account-form");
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
    for _ in providers() {
        cx.simulate_field_key("account-provider-search", "down");
        cx.run_until_parked();
    }
    cx.simulate_submit("account-provider-search");
    cx.run_until_parked();
    let last = providers().pop().map(|last| last.provider_name);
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
    assert!(shows(&cx, "Mina's computer"), "{:?}", cx.texts());
    let called = design::short_hex(&abi::hex(&node()));
    assert!(shows(&cx, &called), "{:?}", cx.texts());
    with_model_on(&cx, &[1, 2]);
    cx.run_until_parked();
    assert!(shows(&cx, "01010101…0101"), "{:?}", cx.texts());
    open_picker(&mut cx, "account-node");
    tap(&mut cx, "account-node-1");
    assert!(cx.find("account-node-search").is_none());
    assert!(shows(&cx, "02020202…0202"), "{:?}", cx.texts());
}

#[test]
fn a_node_of_the_readers_is_called_as_the_apps_card_calls_it() {
    let (mut cx, _) = opened(Vec::new());
    cx.host().stream::<HostSession>().send(Session {
        account: Some(NODE_OWNER),
        signer: "ab".repeat(32),
        ..Session::default()
    });
    cx.run_until_parked();
    tap(&mut cx, "accounts-add");
    assert!(shows(&cx, "Your computer"), "{:?}", cx.texts());
    let called = design::fingerprint(&node());
    assert!(shows(&cx, &called), "{:?}", cx.texts());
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

#[test]
fn a_sign_in_pressed_through_catches_its_return_and_registers_what_the_node_made() {
    let (mut cx, sent) = seated(Vec::new());
    cx.host()
        .handle::<HostRandom>(|count| Ok(vec![4; count as usize]));
    let drawn = [4; model::sign_in::DRAWN];
    let state = model::sign_in::Begun::new(&drawn).unwrap().state;
    cx.host().handle::<LinkCatch>(move |ask| {
        assert!(ask.url.contains(&format!("state={state}")), "{}", ask.url);
        Ok(format!("{}?code=c0de&state={state}", ask.back))
    });
    cx.host().handle::<CallLane>(|call| {
        assert_eq!(call.lane, format!("{RUNS_AS}/sign-in"));
        assert_eq!(call.node, node());
        let asked: model::sign_in::Request = borsh::from_slice(&call.body).unwrap();
        assert!(!asked.sealed.is_empty());
        let made = model::sign_in::Answer::Made {
            base: "https://chatgpt.com/backend-api/codex".into(),
            kind: Kind::Grant,
            sealed: vec![1, 2, 3],
        };
        Ok(borsh::to_vec(&made).unwrap())
    });
    tap(&mut cx, "accounts-add");
    open_picker(&mut cx, "account-provider");
    tap(&mut cx, "account-provider-openai");
    cx.simulate_input("account-label", "Work ChatGPT");
    cx.run_until_parked();
    tap(&mut cx, "account-add");
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    tap(&mut cx, "account-page");
    let copied = cx.host().requests::<ClipboardWrite>();
    let page = "https://sign-in.example/chatgpt?state=";
    assert!(copied[0].starts_with(page), "{copied:?}");
    assert!(shows(&cx, "https://sign-in.example/chatgpt"));
    tap(&mut cx, "account-open");
    assert_eq!(cx.host().requests::<LinkCatch>().len(), 1);
    let ops = sent.borrow();
    let registered = ops.iter().any(|op| {
        matches!(op, model::Op::Join { provider, name, sealed, label: Some(label), .. }
            if provider == "openai" && name == "chatgpt-18-1" && sealed == &[1, 2, 3] && label == "Work ChatGPT")
    });
    assert!(registered, "{ops:?}");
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
    cx.simulate_input("account-key", "sk-live");
    cx.run_until_parked();
    tap(cx, "account-add");
}

#[test]
fn a_form_waiting_on_a_node_that_does_not_answer_is_closed_and_the_rest_goes_on() {
    let (mut cx, sent) = seated(vec![held("claude-18-1", None, State::Ready)]);
    cx.host().never::<CallLane>();
    continue_with_a_key(&mut cx);
    let waits = say!(waiting_for_node_that_holds);
    assert!(shows(&cx, waits), "{:?}", cx.texts());
    tap(&mut cx, "account-cancel");
    assert!(cx.find("account-adding").is_none(), "{:?}", cx.texts());
    renamed(&mut cx, "Eddy's Max");
    cx.host().handle::<CallLane>(|_| {
        let made = model::sign_in::Answer::Made {
            base: "https://api.openai.com".into(),
            kind: Kind::Key,
            sealed: vec![1, 2, 3],
        };
        Ok(borsh::to_vec(&made).unwrap())
    });
    cx.host().answer_held::<CallLane>();
    cx.run_until_parked();
    let ops = sent.borrow();
    assert!(
        matches!(ops.as_slice(), [model::Op::Label { .. }]),
        "{ops:?}"
    );
}

#[test]
fn a_node_that_could_not_make_the_account_says_why_and_registers_nothing() {
    let (mut cx, sent) = seated(Vec::new());
    cx.host().handle::<CallLane>(|_| {
        let failed = model::sign_in::Answer::Failed("the key was refused".into());
        Ok(borsh::to_vec(&failed).unwrap())
    });
    continue_with_a_key(&mut cx);
    assert!(shows(&cx, "The key was refused"), "{:?}", cx.texts());
    assert!(sent.borrow().is_empty());
}
