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

fn agreed_by(agreeing: &[u8]) -> identity::RemovalAgreement {
    identity::RemovalAgreement {
        removed: OLD.to_vec(),
        agreeing: agreeing.to_vec(),
    }
}

fn holding(
    keys: Vec<identity::Key>,
    agreements: Vec<identity::RemovalAgreement>,
) -> TestAppContext {
    let (mut cx, props) = seated("ready", false);
    cx.host().handle::<Query<Identity>>(move |q| {
        Ok(match q {
            identity::Query::Get { number } => {
                let keys = keys.clone();
                identity::Reply::Account(Some(account(
                    number,
                    "Maya",
                    identity::Control::User { keys },
                )))
            }
            identity::Query::Managed { by: 7, .. } => {
                identity::Reply::Accounts(identity::PageResponse {
                    height: 42,
                    items: Vec::new(),
                    next: None,
                })
            }
            identity::Query::RemovalAgreements { account: 7 } => {
                identity::Reply::RemovalAgreements(agreements.clone())
            }
            q => known(&[], q),
        })
    });
    cx.host()
        .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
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
        let mut cx = holding(keys.clone(), Vec::new());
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
        let mut cx = holding(three_keys(), Vec::new());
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
        let mut cx = holding(three_keys(), Vec::new());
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

#[test]
fn a_senior_key_asks_this_device_to_agree_in_its_sheet_and_sends_its_removal() {
    let mut cx = holding(three_keys(), Vec::new());
    assert!(cx.find("settings/key/01/remove").is_none());
    assert!(!cx.has_text("Agree to remove"), "{:?}", cx.texts());
    cx.simulate_click("settings/key/01/more");
    cx.run_until_parked();
    assert!(
        cx.has_text("0 of 2 of your devices agreed to remove it"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("Agree to remove"), "{:?}", cx.texts());
    cx.simulate_click("settings/key/01/remove");
    cx.run_until_parked();
    assert_eq!(
        sent(&cx),
        [identity::Op::RemoveKey {
            account: 7,
            key: OLD.to_vec(),
        }]
    );
    assert!(cx.find("settings/key-sheet").is_none());
}

#[test]
fn a_landed_removal_closes_only_the_sheet_of_the_key_it_removed() {
    let mut cx = holding(three_keys(), Vec::new());
    cx.simulate_click("settings/key/01/more");
    cx.run_until_parked();
    let remove = press(&cx, "settings/key/01/remove");
    let cancel = press(&cx, "settings/key-sheet/cancel");
    let another = press(&cx, "settings/key/02/more");
    cx.tick(vec![remove, cancel, another]);
    cx.run_until_parked();
    assert_eq!(
        sent(&cx),
        [identity::Op::RemoveKey {
            account: 7,
            key: OLD.to_vec(),
        }]
    );
    assert!(
        matches!(cx.node("settings/key-sheet"), wire::Node::Sheet { label, .. }
            if label.as_deref() == Some("Phone")),
        "the old laptop's landing took the phone's sheet away: {:?}",
        cx.texts()
    );
}

#[test]
fn the_second_agreement_reads_as_a_plain_remove() {
    let mut cx = holding(three_keys(), vec![agreed_by(PHONE)]);
    cx.simulate_click("settings/key/01/more");
    cx.run_until_parked();
    assert!(cx.find("settings/key/01/remove").is_some());
    assert!(!cx.has_text("Agree to remove"), "{:?}", cx.texts());
    assert!(!cx.has_text("1 of 2 of your devices agreed to remove it"));

    let mut cx = holding(three_keys(), vec![agreed_by(LAPTOP)]);
    assert!(
        cx.has_text("Removal pending · 1 of 2"),
        "the row says a removal is under way: {:?}",
        cx.texts()
    );
    cx.simulate_click("settings/key/01/more");
    cx.run_until_parked();
    assert!(cx.find("settings/key/01/remove").is_none());
    assert!(
        cx.has_text("This device agreed to remove it · 1 of 2"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn two_keys_remove_the_other_at_once_and_the_last_key_has_no_remove() {
    let mut cx = holding(
        vec![key(OLD, "Old laptop", 1), key(LAPTOP, "Laptop", 3)],
        Vec::new(),
    );
    cx.simulate_click("settings/key/01/more");
    cx.run_until_parked();
    assert!(cx.find("settings/key/01/remove").is_some());
    assert!(!cx.has_text("Agree to remove"), "{:?}", cx.texts());

    let mut cx = holding(vec![key(LAPTOP, "Laptop", 3)], Vec::new());
    cx.simulate_click("settings/key/abcd/more");
    cx.run_until_parked();
    assert!(cx.find("settings/key-sheet").is_some());
    assert!(cx.find("settings/key/abcd/remove").is_none());
}

#[test]
fn this_devices_own_key_is_marked_and_its_sheet_says_removing_it_signs_out() {
    for touch in [false, true] {
        let mut cx = holding(three_keys(), Vec::new());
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
    let mut cx = holding(three_keys(), Vec::new());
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
