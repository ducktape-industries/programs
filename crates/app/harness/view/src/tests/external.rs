//! An account run elsewhere, with or without a recorded conversation, from both lists.
use super::*;
use identity_role::{Answering, Category, Change, Control, Life, Op, Ownership, Party};
use view::methods::refusal::CONSENT_REFUSED;

fn opened(net: Net, touch: bool) -> (TestAppContext, Shared) {
    if touch {
        roster::on_a_phone(net)
    } else {
        seated(net, EDDY)
    }
}

fn request(account: u64) -> Op {
    Op::AddKey {
        scheme: abi::Scheme::Ed25519,
        label: Some("sandbox".into()),
        consent: identity_role::Consent {
            key: vec![0x51; 32],
            account,
            expires_at: 500,
            proof: vec![0x52; 64],
        },
    }
}

#[test]
fn only_account_picks_the_managed_agents_photo() {
    use view::methods::{LinkPlace, LinkVisit, Visit};
    for touch in [false, true] {
        for who in [SCOUT, PAGER] {
            let (mut cx, _) = opened(Net::default(), touch);
            cx.host().stream::<HostRoute>().send(who.to_string());
            cx.run_until_parked();
            match (who, touch) {
                (PAGER, _) => presses(&mut cx, &["agent-photo"]),
                (_, true) => presses(&mut cx, &["agent-actions", "agent-sheet-photo"]),
                (_, false) => {
                    open_menu(&mut cx);
                    presses(&mut cx, &["agent-menu/photo"]);
                }
            }
            let link = format!("duck://garage-0a1b2c3d/@acme/settings/photo/{who}");
            assert_eq!(
                cx.host().requests::<LinkVisit>(),
                [Visit::to(link, LinkPlace::Card)]
            );
            assert!(cx.host().requests::<view::methods::FilePick>().is_empty());
        }
    }
}

#[test]
fn connecting_makes_only_the_account_then_accepts_a_request_for_that_account_alone() {
    for touch in [false, true] {
        let (mut cx, shared) = opened(Net::default(), touch);
        identity_takes(&cx);
        presses(&mut cx, &["agents-create", "external-connect"]);
        assert!(cx.find("create-name").is_none());
        cx.simulate_input("external-name", "Rover");
        shared
            .borrow_mut()
            .accounts
            .push(agent(ROVER, "Rover", EDDY, false));
        presses(&mut cx, &["external-create"]);
        let made = made_agent("Rover", Vec::new());
        for invalid in ["zz".into(), abi::hex(&abi::encode(&request(PAGER)))] {
            cx.simulate_input("external-key", &invalid);
            presses(&mut cx, &["external-add-key"]);
            assert!(
                cx.has_text("Paste a key request signed for account 31."),
                "{:?}",
                cx.texts()
            );
            assert_eq!(
                cx.host().requests::<Submit<Identity>>(),
                std::slice::from_ref(&made)
            );
        }
        let add = request(ROVER);
        cx.simulate_input("external-key", &abi::hex(&abi::encode(&add)));
        cx.host()
            .refuse::<Submit<Identity>>(CONSENT_REFUSED, "declined");
        presses(&mut cx, &["external-add-key"]);
        identity_takes(&cx);
        presses(&mut cx, &["external-add-key"]);
        assert_eq!(
            cx.host().requests::<Submit<Identity>>(),
            [made, add.clone(), add]
        );
    }
}

#[test]
fn leaving_while_the_account_is_made_does_not_open_it_over_another() {
    let (mut cx, _) = seated(Net::default(), EDDY);
    cx.host().never::<Submit<Identity>>();
    presses(&mut cx, &["agents-create", "external-connect"]);
    cx.simulate_input("external-name", "Rover");
    presses(&mut cx, &["external-create"]);
    cx.host().stream::<HostRoute>().send(ATLAS.to_string());
    cx.run_until_parked();
    identity_takes(&cx);
    cx.host().answer_held::<Submit<Identity>>();
    cx.run_until_parked();
    assert!(cx.find("agent-head").is_some(), "{:?}", cx.texts());
    assert!(cx.find("external-key").is_none());
}

#[test]
fn without_a_record_the_account_needs_no_work_or_usage_and_can_be_run_here() {
    for touch in [false, true] {
        let (mut cx, _) = opened(Net::default(), touch);
        presses(&mut cx, &["agent-19"]);
        assert!(cx.find("everyone").is_none(), "the page took its place");
        assert!(cx.find("external-key").is_some(), "{:?}", cx.texts());
        assert!(cx.find("agent-tab-conversations").is_none());
        for asked in cx.host().requests::<Query<harness::Harness>>() {
            let unnecessary = matches!(
                asked,
                harness::Query::AgentNow { agent: PAGER }
                    | harness::Query::ToolKinds { agent: PAGER }
                    | harness::Query::SessionNumbers { agent: PAGER, .. }
                    | harness::Query::UsageThreadHours { agent: PAGER, .. }
            );
            assert!(!unnecessary, "{asked:?}");
        }
        presses(&mut cx, &["external-run"]);
        assert!(cx.has_text("Run Pager here"), "{:?}", cx.texts());
        assert!(cx.find("external-connect").is_none());
    }
}

#[test]
fn the_account_name_and_key_form_belong_to_the_open_agent_and_reader() {
    for touch in [false, true] {
        let (mut cx, _) = opened(Net::default(), touch);
        let change = |cx: &mut TestAppContext, account| {
            cx.host().stream::<HostSession>().send(Session {
                account: Some(account),
                chain_id: "garage#0a1b2c3d".into(),
                ..Session::default()
            });
            cx.run_until_parked();
        };
        cx.host().stream::<HostRoute>().send(PAGER.to_string());
        cx.run_until_parked();
        cx.simulate_input("external-key", "draft");
        presses(&mut cx, &["agent-rename"]);
        assert_eq!(cx.field_text("agent-rename-name").as_deref(), Some("Pager"));
        change(&mut cx, ADA);
        assert!(cx.find("external-key").is_none());
        assert!(cx.find("agent-rename-name").is_none());
        change(&mut cx, EDDY);
        assert_eq!(cx.field_text("external-key").as_deref(), Some(""));
        assert!(cx.find("agent-rename-name").is_none());
        cx.host().stream::<HostRoute>().send(SCOUT.to_string());
        cx.run_until_parked();
        let suspend = if touch {
            presses(&mut cx, &["agent-actions"]);
            "agent-sheet-suspend"
        } else {
            open_menu(&mut cx);
            "agent-menu/suspend"
        };
        assert!(cx.find(suspend).is_some());
        change(&mut cx, ADA);
        assert!(cx.find(suspend).is_none());
        change(&mut cx, EDDY);
        assert!(cx.find(suspend).is_none());
    }
}

#[test]
fn the_list_stays_open_when_the_managed_accounts_are_refused() {
    for touch in [false, true] {
        let net = Net {
            refuses_managed: true,
            ..Net::default()
        };
        let (mut cx, shared) = opened(net, touch);
        assert!(cx.find("agent-12").is_some(), "{:?}", cx.texts());
        assert!(cx.find("agent-19").is_none());
        shared.borrow_mut().refuses_managed = false;
        presses(&mut cx, &["managed-agents-retry"]);
        assert!(cx.find("agent-19").is_some(), "{:?}", cx.texts());
        assert!(cx.find("managed-agents-retry").is_none());
    }
}

#[test]
fn a_record_is_on_the_same_page_as_its_account_and_never_adds_a_second_row() {
    for touch in [false, true] {
        let mut net = Net::default();
        net.accounts[2] = agent(SCOUT, "Scout", EDDY, false);
        net.setups[0].configured = Configured::External;
        net.setups[0].path.clear();
        let (mut cx, _) = opened(net, touch);
        assert!(cx.find("agent-12").is_some(), "{:?}", cx.texts());
        assert!(!cx.has_text("account 12"), "{:?}", cx.texts());
        presses(&mut cx, &["agent-12", "agent-tab-conversations"]);
        assert!(cx.find("external-key").is_some());
        assert!(cx.find("thread-7").is_some());
    }
}

#[test]
fn only_the_managers_living_agents_are_added_and_taking_one_on_needs_no_script() {
    let mut net = Net::default();
    net.accounts.push(agent(50, "Not mine", ADA, false));
    for (number, category, life) in [
        (51, Category::Computer, Life::Active { keys: Vec::new() }),
        (52, Category::Resource, Life::Active { keys: Vec::new() }),
        (53, Category::Agent, Life::Revoked),
        (54, Category::Agent, Life::Suspended { keys: Vec::new() }),
    ] {
        net.accounts.push(account(
            number,
            &format!("Other {number}"),
            Control::Program {
                manager: EDDY,
                category,
                life,
                script: None,
            },
        ));
    }
    let mut other = agent(55, "Elsewhere", EDDY, true);
    if let Control::Program {
        script: Some(script),
        ..
    } = &mut other.control
    {
        script.calls = "acme/elsewhere".into();
    }
    net.accounts.push(other);
    let (mut cx, _) = seated(net, EDDY);
    for n in 50..=53 {
        assert!(cx.find(&format!("agent-{n}")).is_none());
    }
    presses(&mut cx, &["agent-54"]);
    assert!(cx.find("agent-resume").is_some(), "{:?}", cx.texts());
    presses(&mut cx, &["agent-55"]);
    assert!(cx.find("external-key").is_some());
    assert!(cx.find("external-run").is_none());
    cx.host().stream::<HostRoute>().send("50".into());
    cx.run_until_parked();
    assert!(cx.find("external-key").is_none());
}

#[test]
fn the_first_person_narrows_anyone_and_only_the_latest_lookup_can_be_added() {
    for touch in [false, true] {
        let mut net = Net::default();
        net.answers.push((PAGER, Ownership::Anyone));
        let (mut cx, _) = opened(net, touch);
        identity_takes(&cx);
        presses(&mut cx, &["agent-19"]);
        assert!(cx.has_text(WARNING));
        presses(&mut cx, &["external-answers-1"]);
        assert!(!cx.has_text(WARNING));
        assert!(cx.has_text(
            "Until you add a person or program, anyone on the workspace can give this agent work."
        ));
        assert!(cx.host().requests::<Submit<Identity>>().is_empty());
        cx.simulate_input("external-person", "Eddy");
        cx.simulate_input("external-person", "Ada");
        cx.run_until_parked();
        presses(&mut cx, &["external-add-person"]);
        let add = Change::Answers(Answering::NarrowedTo(Party::Account(ADA)));
        assert_eq!(
            cx.host().requests::<Submit<Identity>>(),
            [set(PAGER, vec![add])]
        );
    }
}

const ANYONE: &str = "external-answers-2";
const WARNING: &str = "Anyone on the workspace can tell this agent what to do.";
const REMOVE_ADA: &str = "external-remove-account-8";
const REMOVE_SELF: &str = "external-remove-account-19";
const ADD: &str = "external-add-person";
const NAME: &str = "external-person";

fn listed(touch: bool) -> (TestAppContext, Shared) {
    let mut net = Net::default();
    let answers = Ownership::Listed(vec![Party::Account(ADA), Party::Account(PAGER)]);
    net.answers.push((PAGER, answers));
    let (mut cx, shared) = opened(net, touch);
    identity_takes(&cx);
    presses(&mut cx, &["agent-19"]);
    (cx, shared)
}

fn picked(cx: &TestAppContext, id: &str) -> bool {
    cx.interactivity(id).aria.toggled == Some(view::Toggled::True)
}

#[test]
fn picking_anyone_warns_at_once_and_a_refusal_restores_the_list() {
    for touch in [false, true] {
        let (mut cx, _) = listed(touch);
        cx.host().never::<Submit<Identity>>();
        presses(&mut cx, &[ANYONE]);
        assert!(picked(&cx, ANYONE));
        assert!(cx.has_text(WARNING));
        assert!(cx.find(NAME).is_none());
        cx.host().refuse::<Submit<Identity>>(
            program::code::UNAUTHORIZED,
            "account 7 no longer manages account 19",
        );
        cx.host().answer_held::<Submit<Identity>>();
        cx.run_until_parked();
        assert!(picked(&cx, "external-answers-1"));
        assert!(!cx.has_text(WARNING));
        assert!(cx.find(REMOVE_ADA).is_some());
    }
}

#[test]
fn a_choice_that_landed_stays_picked_while_the_account_is_read_again() {
    for touch in [false, true] {
        let (mut cx, _) = listed(touch);
        cx.host().never::<Query<Identity>>();
        presses(&mut cx, &[ANYONE]);
        let anyone = Change::Answers(Answering::Whole(Ownership::Anyone));
        assert_eq!(
            cx.host().requests::<Submit<Identity>>(),
            [set(PAGER, vec![anyone])]
        );
        assert!(picked(&cx, ANYONE));
        assert!(cx.has_text(WARNING));
    }
}

#[test]
fn a_removal_names_its_target_and_leaves_the_next_name_to_be_added() {
    for touch in [false, true] {
        let (mut cx, shared) = listed(touch);
        let label = "account 19, this agent";
        assert!(cx.has_text(label), "{:?}", cx.texts());
        assert_eq!(
            cx.interactivity(REMOVE_SELF).aria.label.as_deref(),
            Some("Remove account 19, this agent")
        );
        cx.simulate_input(NAME, "Scout");
        cx.run_until_parked();
        cx.host().never::<Submit<Identity>>();
        presses(&mut cx, &[REMOVE_ADA]);
        assert!(cx.interactivity(REMOVE_ADA).aria.busy);
        for id in [REMOVE_SELF, ADD] {
            let button = cx.interactivity(id);
            assert!(!button.aria.busy);
            assert_eq!(button.aria.disabled, Some(true));
            assert!(button.on_click.is_none());
        }
        let without_ada = Ownership::Listed(vec![Party::Account(PAGER)]);
        shared.borrow_mut().answers = vec![(PAGER, without_ada)];
        identity_takes(&cx);
        cx.host().answer_held::<Submit<Identity>>();
        cx.run_until_parked();
        assert!(cx.find(REMOVE_ADA).is_none());
        assert_eq!(cx.field_text(NAME).as_deref(), Some("Scout"));
        cx.host().never::<Submit<Identity>>();
        cx.simulate_submit(NAME);
        cx.run_until_parked();
        assert!(cx.interactivity(ADD).aria.busy);
        assert!(!cx.interactivity(REMOVE_SELF).aria.busy);
        let change = |number, answered| {
            let party = Party::Account(number);
            set(
                PAGER,
                vec![Change::Answers(Answering::One { party, answered })],
            )
        };
        assert_eq!(
            cx.host().requests::<Submit<Identity>>(),
            [change(ADA, false), change(SCOUT, true)]
        );
    }
}

#[test]
fn clearing_a_name_drops_its_problem_or_pending_lookup() {
    for touch in [false, true] {
        let (mut cx, _) = listed(touch);
        let missing = "No account or program has that name or number.";
        cx.simulate_input(NAME, "Nobody here");
        cx.run_until_parked();
        assert!(cx.has_text(missing));
        cx.simulate_input(NAME, "");
        cx.run_until_parked();
        assert!(!cx.has_text(missing));
        cx.host().never::<Query<Identity>>();
        cx.simulate_input(NAME, "Ada");
        cx.run_until_parked();
        assert!(cx.interactivity(ADD).aria.busy);
        cx.simulate_input(NAME, "");
        cx.run_until_parked();
        assert!(!cx.interactivity(ADD).aria.busy);
        cx.simulate_submit(NAME);
        cx.run_until_parked();
        assert!(cx.host().requests::<Submit<Identity>>().is_empty());
    }
}

#[test]
fn a_decline_says_nothing_and_a_refused_rename_can_be_corrected() {
    for touch in [false, true] {
        let (mut cx, _) = listed(touch);
        cx.host()
            .refuse::<Submit<Identity>>(CONSENT_REFUSED, "declined");
        let before = cx.texts();
        presses(&mut cx, &["agent-suspend"]);
        assert_eq!(cx.texts(), before);
        presses(&mut cx, &["agent-rename"]);
        cx.simulate_input("agent-rename-name", "Morning call");
        cx.host().refuse::<Submit<Identity>>(
            program::code::UNAUTHORIZED,
            "account 7 may not write here",
        );
        presses(&mut cx, &["agent-rename-save"]);
        assert_eq!(
            cx.field_text("agent-rename-name").as_deref(),
            Some("Morning call")
        );
        cx.simulate_input("agent-rename-name", "Wake up");
        identity_takes(&cx);
        presses(&mut cx, &["agent-rename-save", "agent-revoke"]);
        assert!(cx.find("agent-rename-name").is_none());
        assert_eq!(
            cx.host().requests::<Submit<Identity>>(),
            [
                Op::Pause {
                    account: PAGER,
                    paused: true
                },
                Op::SetName {
                    account: PAGER,
                    name: "Morning call".into()
                },
                Op::SetName {
                    account: PAGER,
                    name: "Wake up".into()
                },
                Op::RevokeMany {
                    accounts: vec![PAGER]
                },
            ]
        );
    }
}
