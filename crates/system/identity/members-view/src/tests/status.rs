use super::*;
use std::cell::RefCell;
use std::rc::Rc;
use view::methods::Submit;

/// What an op makes the status of `account`, and nothing else of it.
pub(super) fn set_status(op: identity::Op, account: u64) -> Option<String> {
    let identity::Op::SetAccount {
        account: set,
        mut changes,
    } = op
    else {
        panic!("a status is written: {op:?}")
    };
    assert_eq!((set, changes.len()), (account, 1));
    match changes.remove(0) {
        identity::Change::Status(text) => text,
        other => panic!("a status is written: {other:?}"),
    }
}

#[test]
fn custom_status_sets_clears_and_names_the_setter_in_both_profile_trees() {
    for touch in [false, true] {
        let (mut cx, _) = ready();
        cx.host().handle::<ProgramDescribe>(|_| Ok(None));
        if touch {
            super::phone::on_a_phone(&mut cx);
        }
        let shown = Rc::new(RefCell::new(Some(identity::Status {
            text: "Investigating 🔎".into(),
            set_by: vec![identity::Party::Account(9)],
        })));
        let read = shown.clone();
        let scouts = with_status(move |account| {
            let status = read.borrow().clone();
            status.filter(|_| account == 9)
        });
        cx.host().handle::<Query<Identity>>(scouts);
        let write = shown.clone();
        cx.host().handle::<Submit<Identity>>(move |op| {
            let text = set_status(op, 9);
            *write.borrow_mut() = text.map(|text| identity::Status {
                text,
                set_by: vec![identity::Party::Account(7)],
            });
            Ok(view::testing::applied(Vec::new()))
        });
        cx.host().stream::<HostRoute>().send("9".into());
        cx.run_until_parked();
        assert!(cx.has_text("Investigating 🔎"));
        assert!(cx.has_text("Set by scout"));
        cx.simulate_click("members-status-edit");
        cx.simulate_input("members-status-input", "Manager update");
        cx.simulate_submit("members-status-input");
        cx.run_until_parked();
        assert!(cx.has_text("Manager update"));
        assert!(cx.has_text("Set by eddy"));
        cx.simulate_click("members-status-edit");
        cx.simulate_click("members-status-clear");
        cx.run_until_parked();
        assert!(shown.borrow().is_none());
        assert!(cx.has_text("No status set"));
    }
}

#[test]
fn a_refused_status_write_keeps_the_draft_and_cancel_restores_the_profile() {
    let (mut cx, _) = ready();
    cx.host().stream::<HostRoute>().send("9".into());
    cx.run_until_parked();
    cx.host()
        .refuse::<Submit<Identity>>("unauthorized", "Profile edit refused");
    cx.simulate_click("members-status-edit");
    cx.simulate_input("members-status-input", "Keep this draft");
    cx.simulate_click("members-status-save");
    cx.run_until_parked();
    assert!(cx.has_text("Keep this draft"));
    assert!(
        cx.texts()
            .iter()
            .any(|text| text.contains("Profile edit refused")),
        "{:?}",
        cx.texts()
    );
    cx.simulate_click("members-status-cancel");
    cx.run_until_parked();
    assert!(cx.has_text("No status set"));
    assert!(!cx.has_text("Keep this draft"));
}

#[test]
fn a_status_read_from_an_old_selection_cannot_replace_the_new_profiles_status() {
    let (mut cx, _) = ready();
    cx.host().never::<Query<Identity>>();
    cx.host().stream::<HostRoute>().send("9".into());
    cx.run_until_parked();
    let each = with_status(|account| {
        Some(identity::Status {
            text: format!("Account {account}'s status"),
            set_by: vec![identity::Party::Account(account)],
        })
    });
    cx.host().handle::<Query<Identity>>(each);
    cx.host().stream::<HostRoute>().send("7".into());
    cx.run_until_parked();
    cx.host().answer_held::<Query<Identity>>();
    cx.run_until_parked();
    assert!(cx.has_text("Account 7's status"));
    assert!(!cx.has_text("Account 9's status"));
}

#[test]
fn a_status_is_offered_for_an_edit_only_to_the_account_and_its_manager() {
    for touch in [false, true] {
        let (mut cx, _) = ready();
        cx.host().handle::<ProgramDescribe>(|_| Ok(None));
        if touch {
            super::phone::on_a_phone(&mut cx);
        }
        for (account, is_offered) in [("7", true), ("9", true), ("11", false)] {
            cx.host().stream::<HostRoute>().send(account.into());
            cx.run_until_parked();
            assert!(cx.has_text("No status set"), "{account}: {:?}", cx.texts());
            let offered = cx.find("members-status-edit").is_some();
            assert_eq!(offered, is_offered, "account {account}, touch {touch}");
        }
    }
}

fn says(cx: &TestAppContext, words: &str) -> bool {
    cx.texts().iter().any(|text| text.contains(words))
}

#[test]
fn a_status_refused_after_another_account_is_shown_stands_beside_its_draft_on_its_own_page() {
    let (mut cx, _) = ready();
    cx.host().stream::<HostRoute>().send("9".into());
    cx.run_until_parked();
    cx.host().never::<Submit<Identity>>();
    cx.simulate_click("members-status-edit");
    cx.simulate_input("members-status-input", "Scouting ahead");
    cx.simulate_click("members-status-save");
    cx.host().stream::<HostRoute>().send("7".into());
    cx.run_until_parked();
    cx.host()
        .refuse::<Submit<Identity>>("unauthorized", "Profile edit refused");
    cx.host().answer_held::<Submit<Identity>>();
    cx.run_until_parked();
    assert!(cx.find("members-status-input").is_none());
    assert!(!says(&cx, "Profile edit refused"), "{:?}", cx.texts());
    cx.host().stream::<HostRoute>().send("9".into());
    cx.run_until_parked();
    assert!(cx.has_text("Scouting ahead"), "{:?}", cx.texts());
    assert!(says(&cx, "Profile edit refused"), "{:?}", cx.texts());
}

#[test]
fn a_draft_of_one_reader_is_gone_before_the_next_one_reads_the_page() {
    let (mut cx, _) = ready();
    cx.host().stream::<HostRoute>().send("9".into());
    cx.run_until_parked();
    cx.simulate_click("members-status-edit");
    cx.simulate_input("members-status-input", "Scouting ahead");
    cx.host().stream::<HostSession>().send(Session {
        account: Some(11),
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    assert!(cx.find("members-status-input").is_none());
    assert!(!cx.has_text("Scouting ahead"), "{:?}", cx.texts());
}

#[test]
fn a_draft_waits_for_its_account_to_be_told_again() {
    let (mut cx, _) = ready();
    cx.host().stream::<HostRoute>().send("9".into());
    cx.run_until_parked();
    cx.simulate_click("members-status-edit");
    cx.simulate_input("members-status-input", "Scouting ahead");
    for account in [None, Some(7)] {
        cx.host().stream::<HostSession>().send(Session {
            account,
            chain_id: "testnet#0a1b2c3d".into(),
            ..Session::default()
        });
        cx.run_until_parked();
    }
    let typed = cx.field_text("members-status-input");
    assert_eq!(typed.as_deref(), Some("Scouting ahead"));
}

#[test]
fn a_draft_stands_until_the_status_it_wrote_is_read() {
    let (mut cx, _) = ready();
    cx.host().stream::<HostRoute>().send("9".into());
    cx.run_until_parked();
    cx.host()
        .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host().never::<Query<Identity>>();
    cx.simulate_click("members-status-edit");
    cx.simulate_input("members-status-input", "Manager update");
    cx.simulate_click("members-status-save");
    cx.run_until_parked();
    assert!(cx.find("members-status-input").is_some());
    let written = with_status(|_| {
        Some(identity::Status {
            text: "Manager update".into(),
            set_by: vec![identity::Party::Account(7)],
        })
    });
    cx.host().handle::<Query<Identity>>(written);
    cx.host().answer_held::<Query<Identity>>();
    cx.run_until_parked();
    assert!(cx.find("members-status-input").is_none());
    assert!(!cx.has_text("No status set"), "{:?}", cx.texts());
    assert!(cx.has_text("Set by eddy"), "{:?}", cx.texts());
}

#[test]
fn only_the_pressed_button_of_a_status_is_busy() {
    for (pressed, other) in [
        ("members-status-clear", "members-status-save"),
        ("members-status-save", "members-status-clear"),
    ] {
        let (mut cx, _) = ready();
        cx.host().stream::<HostRoute>().send("9".into());
        cx.run_until_parked();
        cx.host().never::<Submit<Identity>>();
        cx.simulate_click("members-status-edit");
        cx.simulate_input("members-status-input", "Scouting ahead");
        cx.simulate_click(pressed);
        cx.run_until_parked();
        assert!(cx.interactivity(pressed).aria.busy, "{pressed}");
        assert!(!cx.interactivity(other).aria.busy, "{other}");
    }
}
