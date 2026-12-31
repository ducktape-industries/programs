//! Change name: the reader's own name, opened, typed anew and saved in both designs, and what is not
//! saved left as it was.
use super::heard::holds_the_keys;
use super::phone::on_phone;
use super::*;

const CHANGE: &str = "settings/name/change";
const FIELD: &str = "settings/name/field";

fn written(cx: &TestAppContext) -> Option<String> {
    match cx.find(FIELD) {
        Some(wire::Node::Field { value, .. }) => Some(value.clone()),
        _ => None,
    }
}

#[test]
fn a_person_changes_the_name_they_go_by_on_a_computer_and_a_phone() {
    for phone in [false, true] {
        let mut cx = fixture("ready", false);
        if phone {
            on_phone(&mut cx);
        }
        cx.simulate_click(CHANGE);
        assert_eq!(written(&cx).as_deref(), Some("Maya"), "phone: {phone}");
        assert!(holds_the_keys(&cx, FIELD), "{:?}", cx.focused());
        cx.host()
            .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
        cx.simulate_input(FIELD, " Maya Lind ");
        cx.simulate_click("settings/name/save");
        cx.run_until_parked();
        let named = identity::Op::SetName {
            account: 7,
            name: "Maya Lind".into(),
        };
        assert_eq!(sent(&cx), [named], "phone: {phone}");
        assert!(cx.find("settings/name").is_none(), "the sheet closes");
        assert_eq!(cx.heard(), ["Renamed Maya Lind"], "phone: {phone}");
    }
}

#[test]
fn a_name_not_changed_is_not_sent_and_an_empty_one_says_so() {
    let mut cx = fixture("ready", false);
    cx.simulate_click(CHANGE);
    cx.simulate_click("settings/name/save");
    assert!(cx.find("settings/name").is_none());
    cx.simulate_click(CHANGE);
    cx.simulate_input(FIELD, "");
    cx.simulate_click("settings/name/save");
    assert!(cx.has_text("Enter an account name."), "{:?}", cx.texts());
    cx.assert_fitted_sheet("settings/name");
    cx.simulate_click("settings/name/cancel");
    assert!(holds_the_keys(&cx, CHANGE), "{:?}", cx.focused());
    cx.simulate_click(CHANGE);
    assert_eq!(written(&cx).as_deref(), Some("Maya"));
    assert!(sent(&cx).is_empty());
}

#[test]
fn a_refused_name_stays_as_typed_with_the_reason() {
    let mut cx = fixture("ready", false);
    cx.host()
        .refuse::<Submit<Identity>>("invalid_input", "a name is one line");
    cx.simulate_click(CHANGE);
    cx.simulate_input(FIELD, "Maya Lind");
    cx.simulate_submit(FIELD);
    cx.run_until_parked();
    assert_eq!(written(&cx).as_deref(), Some("Maya Lind"));
    let said = cx
        .texts()
        .iter()
        .any(|text| text.contains("name is one line"));
    assert!(said, "{:?}", cx.texts());
}

#[test]
fn another_section_is_not_covered_and_the_name_waits_as_typed() {
    let mut cx = fixture("ready", false);
    let routes = cx.host().stream::<view::methods::HostRoute>();
    cx.simulate_click(CHANGE);
    cx.simulate_input(FIELD, "Maya Lind");
    routes.send("notifications".into());
    cx.run_until_parked();
    assert!(cx.find("settings/name").is_none(), "{:?}", cx.texts());
    routes.send("account".into());
    cx.run_until_parked();
    assert_eq!(written(&cx).as_deref(), Some("Maya Lind"));
}

#[test]
fn back_on_a_phone_closes_the_sheet_and_keeps_the_name() {
    let mut cx = fixture("ready", false);
    on_phone(&mut cx);
    cx.simulate_click(CHANGE);
    cx.simulate_input(FIELD, "Half typed");
    cx.simulate_back();
    assert!(cx.find("settings/name").is_none(), "{:?}", cx.texts());
    cx.simulate_click(CHANGE);
    assert_eq!(written(&cx).as_deref(), Some("Maya"));
    assert!(sent(&cx).is_empty());
}
