use super::*;
use messaging_trait::{Asked as Talks, Reported};
use view::methods::LinkPlace;

fn page<T>(items: Vec<T>) -> identity::PageResponse<T> {
    identity::PageResponse {
        height: 42,
        items,
        next: None,
    }
}

fn governed(operators: Vec<u64>, blocked: Vec<(u64, &'static str)>, touch: bool) -> TestAppContext {
    let (mut cx, props) = seated("ready", false);
    cx.host().handle::<Query<Identity>>(move |q| {
        Ok(match q {
            identity::Query::Get { number } => {
                identity::Reply::Account(Some(maya(number, "Laptop key")))
            }
            identity::Query::Managed { .. } => {
                let control = identity::Control::Program {
                    script: None,
                    manager: 7,
                    category: identity::Category::Agent,
                    life: identity::Life::Revoked,
                };
                let ended = account(13, "Relay", control);
                identity::Reply::Accounts(page(vec![scout(), ended]))
            }
            identity::Query::Operators { .. } => {
                identity::Reply::Operators(page(operators.clone()))
            }
            identity::Query::Blocked { by, .. } => {
                assert_eq!(by, 7);
                let card = |name: &str| identity::Card {
                    name: name.into(),
                    avatar: None,
                    bio: None,
                    updated_at: 1,
                };
                identity::Reply::Blocked(page(
                    blocked.iter().map(|(n, name)| (*n, card(name))).collect(),
                ))
            }
            identity::Query::Being { .. } => identity::Reply::Being(Some(identity::Being::Person)),
            q => {
                let named = blocked.iter().map(|(n, name)| person(*n, name));
                knows(&named.collect::<Vec<_>>(), &[], q)
            }
        })
    });
    cx.host().handle::<Query<Talks>>(|q| match q {
        messaging_trait::Query::Reported => {
            let reported = Reported {
                waiting: 2,
                path: vec!["reports".into()],
            };
            Ok(messaging_trait::Reply::Reported(reported))
        }
        q => panic!("only how many reports are new: {q:?}"),
    });
    cx.host()
        .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
    if touch {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
    }
    props.send(Session {
        signer: "abcd".into(),
        account: Some(7),
        chain_id: "garage#0a1b2c3d".into(),
        endpoint: "http://127.0.0.1:19001".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    cx
}

#[test]
fn who_runs_the_network_opens_its_reports_from_account() {
    for touch in [false, true] {
        let mut cx = governed(vec![7, 9, 12], Vec::new(), touch);
        assert!(
            cx.has_text("You and 2 others run this network. 2 reports are new."),
            "touch {touch}: {:?}",
            cx.texts()
        );
        cx.simulate_click("settings/running/open");
        let opened = cx.host().visited(LinkPlace::Here);
        assert_eq!(opened, ["duck://garage-0a1b2c3d/@acme/talks/reports"]);
    }
}

#[test]
fn who_does_not_run_the_network_is_shown_nothing_of_its_reports() {
    let cx = governed(vec![9], Vec::new(), false);
    assert!(cx.find("settings/running").is_none());
    assert!(cx.find("settings/blocked").is_none(), "nobody is blocked");
    let asked = cx.host().requests::<Query<Talks>>();
    assert!(asked.is_empty(), "{asked:?}");
}

#[test]
fn a_blocked_account_is_unblocked_from_its_row() {
    for touch in [false, true] {
        let mut cx = governed(vec![9], vec![(8, "Mallory")], touch);
        assert!(cx.has_text("Mallory"), "touch {touch}: {:?}", cx.texts());
        cx.simulate_click("settings/blocked/8/unblock");
        cx.run_until_parked();
        let sent = cx.host().requests::<Submit<Identity>>();
        assert!(
            matches!(
                sent.as_slice(),
                [identity::Op::Block {
                    account: 8,
                    blocked: false
                }]
            ),
            "{sent:?}"
        );
    }
}

#[test]
fn unblock_is_offered_no_second_time_before_the_row_is_read_again() {
    let is_off = |cx: &TestAppContext| {
        let unblock = cx.interactivity("settings/blocked/8/unblock");
        unblock.aria.disabled == Some(true)
    };
    let mut cx = governed(vec![9], vec![(8, "Mallory")], false);
    assert!(!is_off(&cx));
    cx.host().never::<Query<Identity>>();
    cx.simulate_click("settings/blocked/8/unblock");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Submit<Identity>>().len(), 1);
    assert!(is_off(&cx), "{:?}", cx.texts());
}

#[test]
fn an_account_is_deleted_with_its_agents_once_its_name_is_typed() {
    for touch in [false, true] {
        let mut cx = governed(vec![9], Vec::new(), touch);
        cx.simulate_click("settings/delete/begin");
        cx.run_until_parked();
        assert!(
            cx.has_text("Delete Maya?"),
            "touch {touch}: {:?}",
            cx.texts()
        );
        cx.simulate_input("settings/delete/name", "May");
        let verb = cx.interactivity("settings/delete/confirm");
        assert_eq!(verb.aria.disabled, Some(true), "not on part of the name");
        cx.simulate_input("settings/delete/name", "Maya");
        cx.simulate_click("settings/delete/confirm");
        cx.run_until_parked();
        let sent = cx.host().requests::<Submit<Identity>>();
        let [identity::Op::RevokeMany { accounts }] = sent.as_slice() else {
            panic!("one op ends them all: {sent:?}");
        };
        assert_eq!(
            accounts,
            &[scout().number, 7],
            "an ended agent is not named"
        );
        assert!(cx.find("settings/delete/dialog").is_none());
    }
}

#[test]
fn a_computer_someone_manages_is_no_agent_of_theirs_and_ends_with_their_account() {
    let mut cx = fixture("ready", false);
    let validator = account(
        35,
        "validator",
        identity::Control::Program {
            script: None,
            manager: 7,
            category: identity::Category::Computer,
            life: identity::Life::Active { keys: Vec::new() },
        },
    );
    cx.host().handle::<Query<Identity>>(move |q| {
        Ok(match q {
            identity::Query::Get { number } => {
                identity::Reply::Account(Some(maya(number, "Laptop key")))
            }
            identity::Query::Managed { .. } => {
                identity::Reply::Accounts(page(vec![scout(), validator.clone()]))
            }
            q => known(&[(12, identity::Ownership::Owner)], q),
        })
    });
    cx.host()
        .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host().stand::<Identity>().moved();
    cx.run_until_parked();
    cx.simulate_click("settings/delete/begin");
    cx.run_until_parked();
    let takes = "The account of the computer you manage ends too, and with it any say it gives you in this network’s changes.";
    assert!(cx.has_text(takes), "{:?}", cx.texts());
    cx.simulate_input("settings/delete/name", "Maya");
    cx.simulate_click("settings/delete/confirm");
    cx.run_until_parked();
    let sent = cx.host().requests::<Submit<Identity>>();
    let [identity::Op::RevokeMany { accounts }] = sent.as_slice() else {
        panic!("one op ends them all: {sent:?}");
    };
    assert_eq!(accounts, &[scout().number, 35, 7]);
    cx.simulate_click("settings/nav/agents");
    cx.run_until_parked();
    assert!(cx.has_text("Scout"), "{:?}", cx.texts());
    assert!(!cx.has_text("validator"), "{:?}", cx.texts());
}

#[test]
fn a_refused_deletion_says_why_and_can_be_let_go() {
    let mut cx = governed(vec![9], Vec::new(), true);
    cx.host()
        .refuse::<Submit<Identity>>("unauthorized", "This key may not end it.");
    cx.simulate_click("settings/delete/begin");
    cx.simulate_input("settings/delete/name", "Maya");
    cx.simulate_click("settings/delete/confirm");
    cx.run_until_parked();
    assert!(
        cx.find("settings/delete/refused").is_some(),
        "{:?}",
        cx.texts()
    );
    cx.simulate_back();
    assert!(cx.find("settings/delete/dialog").is_none());
    assert!(cx.has_text("Maya"), "Back lets go of the dialog alone");
}

#[test]
fn an_agents_account_offers_no_deletion() {
    let cx = fixture("scout", false);
    assert!(cx.find("settings/delete").is_none());
}
