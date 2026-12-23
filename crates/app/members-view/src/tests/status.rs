use super::*;
use std::cell::RefCell;
use std::rc::Rc;
use view::methods::Submit;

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
        cx.host()
            .handle::<Query<Identity>>(move |query| match query {
                identity::Query::Status { account } => {
                    assert_eq!(account, 9);
                    Ok(identity::Reply::Status(read.borrow().clone()))
                }
                identity::Query::List { .. } => Ok(listed()),
                other => Ok(unmoderated(&other).expect("a query of the profile's")),
            });
        let write = shown.clone();
        cx.host().handle::<Submit<Identity>>(move |op| {
            let identity::Op::SetStatus { account, text } = op else {
                panic!("status write")
            };
            assert_eq!(account, 9);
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
    cx.host().handle::<Query<Identity>>(|query| {
        let identity::Query::Status { account } = query else {
            return Ok(unmoderated(&query).expect("a query of the profile's"));
        };
        Ok(identity::Reply::Status(Some(identity::Status {
            text: format!("Account {account}'s status"),
            set_by: vec![identity::Party::Account(account)],
        })))
    });
    cx.host().stream::<HostRoute>().send("7".into());
    cx.run_until_parked();
    cx.host().answer_held::<Query<Identity>>();
    cx.run_until_parked();
    assert!(cx.has_text("Account 7's status"));
    assert!(!cx.has_text("Account 9's status"));
}
