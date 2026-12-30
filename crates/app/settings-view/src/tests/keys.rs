use super::*;

const OLD: &[u8] = &[0x01];
const PHONE: &[u8] = &[0x02];
const LAPTOP: &[u8] = &[0xab, 0xcd];

fn key(key: &[u8], label: &str, added_at: u64) -> identity::Key {
    identity::Key {
        scheme: abi::Scheme::Ed25519,
        key: key.to_vec(),
        label: Some(label.into()),
        added_at,
    }
}

fn holding(keys: Vec<identity::Key>) -> TestAppContext {
    let mut cx = fixture("ready", false);
    holds(&cx, keys);
    cx.host()
        .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
    identity_moves(&mut cx);
    cx
}

fn holds(cx: &TestAppContext, keys: Vec<identity::Key>) {
    let maya = account(7, "Maya", identity::Control::User { keys });
    standing(cx, vec![maya]);
}

fn three_keys() -> Vec<identity::Key> {
    vec![
        key(OLD, "Old laptop", 1),
        key(PHONE, "Phone", 2),
        key(LAPTOP, "Laptop", 3),
    ]
}

fn on_phone(cx: &mut TestAppContext) {
    cx.simulate_touch(true);
    cx.simulate_resize(390., 844.);
    cx.run_until_parked();
}

#[test]
fn each_key_says_when_it_was_added_and_how_it_signs_under_its_name() {
    let mut keys = three_keys();
    keys[1].scheme = abi::Scheme::MlDsa65;
    keys[1].added_at = 1_796_941_976_315;
    for touch in [false, true] {
        let mut cx = holding(keys.clone());
        if touch {
            on_phone(&mut cx);
        }
        for details in [
            "Added 1 Jan 1970 · Ed25519 · 01",
            "Added 10 Dec 2026 · ML-DSA-65 · 02",
            "Added 1 Jan 1970 · Ed25519 · abcd",
        ] {
            assert!(cx.has_text(details), "{details}: {:?}", cx.texts());
        }
    }
}

#[test]
fn this_device_leads_the_keys_and_the_rest_keep_identitys_order() {
    for touch in [false, true] {
        let mut cx = holding(three_keys());
        if touch {
            on_phone(&mut cx);
        }
        let texts = cx.texts();
        let at = |name: &str| texts.iter().position(|text| text == name);
        let (laptop, old, phone) = (at("Laptop"), at("Old laptop"), at("Phone"));
        assert!(
            laptop.is_some() && old.is_some() && phone.is_some(),
            "{texts:?}"
        );
        assert!(laptop < old && old < phone, "touch {touch}: {texts:?}");
    }
}

#[test]
fn a_keys_sheet_tells_its_fingerprint_and_copies_it_whole() {
    for touch in [false, true] {
        let mut cx = holding(three_keys());
        if touch {
            on_phone(&mut cx);
        }
        cx.host().handle::<ClipboardWrite>(|_| Ok(()));
        cx.simulate_click("settings/key/01/more");
        cx.run_until_parked();
        cx.assert_steady_sheet("settings/key-sheet");
        assert!(cx.find("settings/key-sheet/fingerprint").is_some());
        cx.simulate_click("settings/key-sheet/copy");
        cx.run_until_parked();
        assert_eq!(cx.host().requests::<ClipboardWrite>(), ["01"]);
        assert_eq!(cx.answers(), [(1, "Copied")]);
    }
}

const MAY_WAIT: &str = "This key is older than this device’s, so another of your devices may have to ask for it to go too.";

fn removes_the_old() -> identity::Op {
    identity::Op::RemoveKey {
        account: 7,
        key: OLD.to_vec(),
    }
}

#[test]
fn an_older_key_says_that_another_device_may_have_to_ask_and_what_came_of_it() {
    let two_left = || {
        let mut left = three_keys();
        left.remove(0);
        left
    };
    for (left, said) in [
        (
            three_keys(),
            "Old laptop goes once another of your devices asks for it too",
        ),
        (two_left(), "Removed Old laptop"),
    ] {
        let mut cx = holding(three_keys());
        assert!(cx.find("settings/key/01/remove").is_none());
        cx.simulate_click("settings/key/01/more");
        cx.run_until_parked();
        assert!(cx.has_text(MAY_WAIT), "{:?}", cx.texts());
        assert!(cx.has_text("Remove"), "{:?}", cx.texts());
        holds(&cx, left);
        cx.simulate_click("settings/key/01/remove");
        cx.run_until_parked();
        assert_eq!(sent(&cx), [removes_the_old()]);
        assert_eq!(cx.heard(), [said]);
        assert!(cx.find("settings/key-sheet").is_none());
    }
}

#[test]
fn a_removal_whose_end_cant_be_read_says_no_more_than_that_it_was_saved() {
    let mut cx = holding(three_keys());
    cx.simulate_click("settings/key/01/more");
    cx.run_until_parked();
    cx.host()
        .refuse::<Query<Identity>>("unavailable", "The node could not be reached.");
    cx.simulate_click("settings/key/01/remove");
    cx.run_until_parked();
    assert_eq!(cx.heard(), ["Saved"]);
}

#[test]
fn a_newer_key_goes_at_once() {
    let mut keys = three_keys();
    keys[0].added_at = 9;
    let mut cx = holding(keys);
    cx.simulate_click("settings/key/01/more");
    cx.run_until_parked();
    assert!(cx.has_text("Remove"), "{:?}", cx.texts());
    assert!(!cx.has_text(MAY_WAIT), "{:?}", cx.texts());
}

#[test]
fn a_landed_removal_closes_only_the_sheet_of_the_key_it_removed() {
    let mut cx = holding(three_keys());
    cx.simulate_click("settings/key/01/more");
    cx.run_until_parked();
    let remove = press(&cx, "settings/key/01/remove");
    let cancel = press(&cx, "settings/key-sheet/cancel");
    let another = press(&cx, "settings/key/02/more");
    cx.tick(vec![remove, cancel, another]);
    cx.run_until_parked();
    assert_eq!(sent(&cx), [removes_the_old()]);
    assert!(
        matches!(cx.node("settings/key-sheet"), wire::Node::Sheet { label, .. }
            if label.as_deref() == Some("Phone")),
        "the old laptop's landing took the phone's sheet away: {:?}",
        cx.texts()
    );
}

#[test]
fn two_keys_remove_the_other_at_once_and_the_last_key_has_no_remove() {
    let mut cx = holding(vec![key(OLD, "Old laptop", 1), key(LAPTOP, "Laptop", 3)]);
    cx.simulate_click("settings/key/01/more");
    cx.run_until_parked();
    assert!(cx.find("settings/key/01/remove").is_some());
    assert!(!cx.has_text(MAY_WAIT), "{:?}", cx.texts());

    let mut cx = holding(vec![key(LAPTOP, "Laptop", 3)]);
    cx.simulate_click("settings/key/abcd/more");
    cx.run_until_parked();
    assert!(cx.find("settings/key-sheet").is_some());
    assert!(cx.find("settings/key/abcd/remove").is_none());
}

#[test]
fn this_devices_own_key_is_marked_and_its_sheet_says_removing_it_signs_out() {
    for touch in [false, true] {
        let mut cx = holding(three_keys());
        if touch {
            on_phone(&mut cx);
        }
        let marked = cx
            .texts()
            .iter()
            .filter(|text| text.as_str() == "This device")
            .count();
        assert_eq!(marked, 1, "only the laptop's row: {:?}", cx.texts());
        assert!(cx.find("settings/key/abcd/this").is_some(), "touch {touch}");
        assert!(cx.find("settings/key/01/this").is_none(), "touch {touch}");
        assert!(!cx.has_text("Remove and sign out"), "{:?}", cx.texts());
        cx.simulate_click("settings/key/abcd/more");
        cx.run_until_parked();
        assert!(cx.has_text("Remove and sign out"), "{:?}", cx.texts());
        assert!(
            cx.has_text(
                "This device signs with this key. Removing it signs this device out of your account."
            ),
            "{:?}",
            cx.texts()
        );
        assert!(
            cx.texts()
                .iter()
                .any(|text| text.starts_with("Fingerprint ")),
            "{:?}",
            cx.texts()
        );
    }
}

#[test]
fn cancel_back_and_a_dismiss_each_close_a_keys_sheet() {
    let mut cx = holding(three_keys());
    cx.simulate_click("settings/key/01/more");
    cx.run_until_parked();
    assert!(cx.find("settings/key-sheet").is_some());
    cx.simulate_click("settings/key-sheet/cancel");
    cx.run_until_parked();
    assert!(cx.find("settings/key-sheet").is_none());

    on_phone(&mut cx);
    cx.simulate_click("settings/key/01/more");
    cx.run_until_parked();
    assert!(cx.back_handler().is_some());
    cx.simulate_back();
    cx.run_until_parked();
    assert!(cx.find("settings/key-sheet").is_none());
    assert_eq!(cx.back_handler(), None);

    cx.simulate_click("settings/key/01/more");
    cx.run_until_parked();
    cx.simulate_dismiss("settings/key-sheet");
    cx.run_until_parked();
    assert!(cx.find("settings/key-sheet").is_none());
}

#[test]
fn add_a_device_on_the_account_pane_asks_the_host_for_its_add_a_device() {
    let mut cx = fixture("ready", false);
    assert!(cx.has_text("Add a device…"), "{:?}", cx.texts());
    assert!(!cx.has_text("Add a device from the account menu."));
    cx.simulate_click("settings/keys/add-device");
    assert_eq!(
        cx.host().requests::<view::methods::HostShow>(),
        [view::methods::Place::AddDevice]
    );
}

#[test]
fn neither_way_to_add_a_device_is_said_before_the_host_has_answered() {
    let cx = fixture("before-host-answers", false);
    assert!(cx.has_text("Laptop key"), "{:?}", cx.texts());
    assert!(cx.find("settings/keys/add-device").is_none());
    assert!(cx.find("settings/keys/help").is_none());
}

#[test]
fn a_host_before_add_device_keeps_the_account_menu_sentence() {
    let cx = fixture("before-add-device", false);
    assert!(cx.find("settings/keys/add-device").is_none());
    assert!(
        cx.has_text("Add a device from the account menu."),
        "{:?}",
        cx.texts()
    );
}
