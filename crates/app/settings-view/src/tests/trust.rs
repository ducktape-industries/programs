use super::*;
use view::methods::LinkPlace;

fn governed(owners: Vec<u64>, blocked: Vec<(u64, &'static str)>, touch: bool) -> TestAppContext {
    let mut cx = fixture("ready", false);
    cx.host().fills(messaging_trait::NAME, Some("acme/talks"));
    owned_by(&cx, owners);
    let ended = account(13, "Relay", agent_of(7, identity::Life::Revoked));
    let named: Vec<_> = blocked.iter().map(|(n, name)| person(*n, name)).collect();
    let blocks: Vec<_> = named
        .iter()
        .map(|named| Open::of(&Known::of(named)))
        .collect();
    let mut accounts = vec![maya(7, "Laptop key"), scout(), ended];
    accounts.extend(named);
    cx.host()
        .handle::<Query<Identity>>(move |asked| match asked {
            identity::Query::Find {
                which: Which::BlockedBy(by),
                ..
            } => {
                assert_eq!(by, 7);
                Ok(identity::Reply::Listed(identity::KnownPage {
                    accounts: page(blocks.clone()),
                    all: None,
                }))
            }
            asked => Ok(stands(&accounts, asked)),
        });
    cx.host()
        .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
    if touch {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
    }
    cx.host().landed();
    cx.run_until_parked();
    cx
}

#[test]
fn who_runs_the_network_opens_its_reports_from_account() {
    for touch in [false, true] {
        let mut cx = governed(vec![7, 9, 12], Vec::new(), touch);
        assert!(
            cx.has_text("You and 2 others run this workspace."),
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
    let runs = identity::Control::Program {
        script: None,
        manager: 7,
        category: identity::Category::Computer,
        life: unkeyed(),
    };
    let validator = account(35, "validator", runs);
    let paused = agent_of(7, identity::Life::Suspended { keys: Vec::new() });
    let resource = identity::Control::Program {
        script: None,
        manager: 7,
        category: identity::Category::Resource,
        life: unkeyed(),
    };
    standing(
        &cx,
        vec![
            maya(7, "Laptop key"),
            scout(),
            account(15, "Pager", paused),
            account(20, "Project", resource),
            validator,
        ],
    );
    cx.host()
        .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host().stand::<Identity>().moved();
    cx.run_until_parked();
    cx.simulate_click("settings/delete/begin");
    cx.run_until_parked();
    let takes = "The account of the computer you manage ends too, and with it any say it gives you in this workspace’s changes.";
    assert!(cx.has_text(takes), "{:?}", cx.texts());
    cx.simulate_input("settings/delete/name", "Maya");
    cx.simulate_click("settings/delete/confirm");
    cx.run_until_parked();
    let sent = cx.host().requests::<Submit<Identity>>();
    let [identity::Op::RevokeMany { accounts }] = sent.as_slice() else {
        panic!("one op ends them all: {sent:?}");
    };
    assert_eq!(accounts, &[scout().number, 15, 20, 35, 7]);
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
