//! One status changed from two places: what is typed here and what was set elsewhere meanwhile.

use super::*;
use view::methods::Submit;

fn status_is(cx: &TestAppContext, text: &'static str) {
    cx.host().handle::<Query<Identity>>(move |query| {
        let identity::Query::Status { .. } = query else {
            return knows(everyone())(query);
        };
        Ok(identity::Reply::Status(Some(identity::Status {
            text: text.into(),
            set_by: vec![identity::Party::Account(9)],
        })))
    });
}

fn editing_while_another_sets_it() -> TestAppContext {
    let (mut cx, _) = ready();
    status_is(&cx, "At lunch");
    cx.host()
        .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host().stream::<HostRoute>().send("9".into());
    cx.run_until_parked();
    cx.simulate_click("members-status-edit");
    cx.run_until_parked();
    status_is(&cx, "In review");
    cx.host().stand::<Identity>().moved();
    cx.run_until_parked();
    assert!(cx.has_text("In review"), "{:?}", cx.texts());
    let typed = cx.field_text("members-status-input");
    assert_eq!(typed.as_deref(), Some("At lunch"));
    cx
}

#[test]
fn a_status_saved_untouched_puts_back_nothing_over_the_one_set_elsewhere() {
    let mut cx = editing_while_another_sets_it();
    cx.simulate_click("members-status-save");
    cx.run_until_parked();
    assert!(cx.host().requests::<Submit<Identity>>().is_empty());
    assert!(cx.find("members-status-input").is_none());
    assert!(cx.has_text("In review"), "{:?}", cx.texts());
}

#[test]
fn a_status_sent_shows_once_as_the_field_it_was_typed_in_closes() {
    for touch in [false, true] {
        let (mut cx, _) = ready();
        cx.host().handle::<ProgramDescribe>(|_| Ok(None));
        if touch {
            super::phone::on_a_phone(&mut cx);
        }
        cx.host().stream::<HostRoute>().send("9".into());
        cx.run_until_parked();
        cx.host().never::<Submit<Identity>>();
        cx.simulate_click("members-status-edit");
        cx.simulate_input("members-status-input", "Back at two");
        cx.simulate_click("members-status-save");
        status_is(&cx, "Back at two");
        cx.host().stand::<Identity>().moved();
        cx.run_until_parked();
        assert!(cx.has_text("No status set"), "touch {touch}");
        assert!(cx.find("members-status-text").is_none(), "touch {touch}");
        cx.host()
            .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
        cx.host().answer_held::<Submit<Identity>>();
        cx.run_until_parked();
        assert!(cx.find("members-status-text").is_some(), "touch {touch}");
        assert!(cx.find("members-status-input").is_none(), "touch {touch}");
    }
}

#[test]
fn a_status_typed_while_another_was_set_is_kept_and_sent() {
    let mut cx = editing_while_another_sets_it();
    cx.simulate_input("members-status-input", "Back at two");
    cx.simulate_click("members-status-save");
    cx.run_until_parked();
    let sent = cx.host().requests::<Submit<Identity>>();
    let typed = identity::Op::SetStatus {
        account: 9,
        text: Some("Back at two".into()),
    };
    assert_eq!(sent, [typed]);
}
