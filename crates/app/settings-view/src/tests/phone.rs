//! The Account screen at phone widths.
use super::*;

fn phone(state: &str) -> TestAppContext {
    let mut cx = fixture(state, false);
    on_phone(&mut cx);
    cx
}

pub(super) fn on_phone(cx: &mut TestAppContext) {
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
}

fn has_all(cx: &TestAppContext, texts: &[&str]) {
    for text in texts {
        assert!(cx.has_text(text), "{text}: {:?}", cx.texts());
    }
}

#[test]
fn sweep() {
    let mut cx = fixture("ready", false);
    view::testing::sweep(&mut cx, |cx| {
        cx.simulate_click("settings/strip/account");
        assert_eq!(cx.back_handler(), None);
        cx.simulate_click("settings/key/abcd/more");
        cx.simulate_back();
        cx.simulate_click("settings/strip/notifications");
        cx.run_until_parked();
        assert!(cx.find("settings/notifications").is_some());
        assert!(cx.find("settings/strip/agents").is_none());
        assert!(cx.find("settings/strip/invites").is_none());
    });
}

#[test]
fn the_pointer_picks_the_design_not_the_width() {
    let mut cx = fixture("ready", false);
    cx.simulate_touch(true);
    cx.simulate_resize(820., 800.);
    assert!(cx.find("settings/strip/account").is_some());
    assert!(cx.find("settings/nav").is_none());
    cx.simulate_touch(false);
    cx.simulate_resize(360., 800.);
    assert!(cx.find("settings/strip/account").is_none());
    assert!(cx.find("settings/nav").is_some());
}

#[test]
fn a_person_reads_who_they_are_and_each_key() {
    let cx = phone("ready");
    has_all(
        &cx,
        &[
            "Maya",
            "account 7",
            "Keys",
            "Laptop key",
            "Added 1 Jan 1970 · Ed25519 · abcd",
            "Validator",
        ],
    );
    for pane in ["account", "notifications", "approvals", "policies"] {
        assert!(
            cx.find(&format!("settings/strip/{pane}")).is_some(),
            "{pane}"
        );
    }
    assert!(!cx.has_text("account 7 · User"));
}

#[test]
fn an_agent_has_no_approvals() {
    let cx = phone("scout");
    assert!(cx.find("settings/strip/agents").is_none());
    let approvals = cx.find("settings/strip/approvals");
    assert!(approvals.is_none(), "nobody asks an agent for a yes");
}

#[test]
fn the_account_says_it_is_being_read() {
    assert!(phone("loading").is_reading("Reading your account"));
}

#[test]
fn a_refused_read_says_why_and_reads_again() {
    let mut cx = phone("refused");
    assert!(cx.has_text("Account query refused."));
    respond(&cx);
    cx.simulate_click("settings/account-retry");
    cx.run_until_parked();
    assert!(cx.has_text("Maya"), "{:?}", cx.texts());
}

#[test]
fn a_phone_with_no_key_has_no_account() {
    let cx = phone("empty");
    has_all(
        &cx,
        &[
            "No account",
            "You can read here without an account. Writing takes one.",
        ],
    );
}

#[test]
fn an_account_identity_does_not_hold_says_so() {
    let mut cx = phone("refused");
    standing(&cx, Vec::new());
    cx.simulate_click("settings/account-retry");
    cx.run_until_parked();
    assert!(cx.has_text("There is no account 7."), "{:?}", cx.texts());
}

#[test]
fn an_unregistered_key_creates_its_account() {
    let mut cx = phone("unregistered");
    has_all(
        &cx,
        &[
            "Unregistered key",
            "no account yet",
            "Phone",
            "abcd · fingerprint 123D 4C7E",
            "Create an account",
        ],
    );
    assert!(
        cx.find("settings/strip/agents").is_none(),
        "a bare key manages nothing"
    );
    cx.simulate_click("settings/account/create/submit");
    cx.run_until_parked();
    assert!(cx.has_text("Enter an account name."));
    assert!(sent(&cx).is_empty());

    cx.host()
        .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.simulate_input("settings/account/create/name", "Maya");
    cx.simulate_click("settings/account/create/submit");
    cx.run_until_parked();
    assert!(matches!(
        sent(&cx)[..],
        [identity::Op::Create { ref name, scheme: abi::Scheme::Ed25519 }] if name == "Maya"
    ));
    let create = cx.interactivity("settings/account/create/submit");
    assert_eq!(create.aria.label.as_deref(), Some("Creating"));
}

#[test]
fn a_refused_account_keeps_its_name_and_says_why() {
    let mut cx = phone("unregistered");
    cx.host()
        .refuse::<Submit<Identity>>("invalid", "a name is not empty");
    cx.simulate_input("settings/account/create/name", "Maya");
    cx.simulate_click("settings/account/create/submit");
    cx.run_until_parked();
    assert!(cx.has_text("That didn’t go through: a name is not empty"));
    let Some(wire::Node::Field { value, .. }) = cx.find("settings/account/create/name") else {
        panic!("the name field: {:?}", cx.texts())
    };
    assert_eq!(value, "Maya");
}

#[test]
fn a_stopped_field_tells_assistive_tech_why() {
    let mut cx = phone("unregistered");
    cx.simulate_click("settings/account/create/submit");
    let Some(wire::Node::Field { options, .. }) = cx.find("settings/account/create/name") else {
        panic!("the name field: {:?}", cx.texts())
    };
    assert!(options.invalid.is_some(), "{options:?}");
    assert_eq!(
        options.description.as_deref(),
        Some("Enter an account name.")
    );
}

#[test]
fn a_stopped_agents_key_says_why_it_does_not_act() {
    let cx = phone("suspended");
    has_all(
        &cx,
        &[
            "Scout",
            "a key of an agent",
            "Phone",
            "This key belongs to Scout, suspended by its manager.",
        ],
    );
    assert!(cx.find("settings/account/create").is_none());
}

#[test]
fn return_sends_only_the_create_fields() {
    let submits = |cx: &TestAppContext, key: &str| {
        let Some(wire::Node::Field { on_submit, .. }) = cx.find(key) else {
            panic!("no field {key}");
        };
        on_submit.is_some()
    };
    assert!(submits(
        &phone("unregistered"),
        "settings/account/create/name"
    ));
}

#[test]
fn the_phones_fields_carry_their_keyboard_hints() {
    let hints = |cx: &TestAppContext, key: &str| {
        let Some(wire::Node::Field { options, .. }) = cx.find(key) else {
            panic!("no field {key}");
        };
        options.text_input
    };
    let account = phone("unregistered");
    let name = hints(&account, "settings/account/create/name");
    assert_eq!(name.autocapitalize, wire::Autocapitalize::Sentences);
}
