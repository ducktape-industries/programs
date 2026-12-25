//! What a form of one account sends once the same account was changed on another device.
use super::*;

#[test]
fn a_rename_left_as_it_opened_sends_nothing_over_the_name_another_gave_meanwhile() {
    let (mut cx, sent) = seated(vec![held("claude-18-1", None, State::Ready)]);
    tap(&mut cx, &format!("account-rename-{ROW}"));
    let elsewhere = held("claude-18-1", Some("Eddy's Max"), State::Ready);
    holding(&cx, vec![elsewhere]);
    cx.host().stand::<model::Model>().moved();
    cx.run_until_parked();
    tap(&mut cx, "account-rename-save");
    assert!(sent.borrow().is_empty(), "{:?}", sent.borrow());
    assert!(cx.find("account-rename-name").is_none(), "{:?}", cx.texts());
}

#[test]
fn removing_an_account_another_device_removed_ends_as_done() {
    let (mut cx, _) = seated(vec![held("claude-18-1", None, State::Ready)]);
    cx.host().handle::<Submit<model::Model>>(|_| {
        Ok(Submitted::Refused {
            frame: [1; 32],
            until: 9,
            refusal: Error::new("not_found", "no anthropic account claude-18-1"),
        })
    });
    cx.simulate_touch(true);
    cx.run_until_parked();
    tap(&mut cx, &format!("account-more-{ROW}"));
    tap(&mut cx, "account-sheet-remove");
    tap(&mut cx, "account-remove-confirm");
    assert!(
        cx.find("account-remove-confirm").is_none(),
        "{:?}",
        cx.texts()
    );
    let refused = |text: &String| text.contains("no anthropic account");
    assert!(!cx.texts().iter().any(refused), "{:?}", cx.texts());
}
