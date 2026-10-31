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
            q => panic!("unexpected query: {q:?}"),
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

#[test]
fn a_senior_key_asks_this_device_to_agree_and_sends_its_removal() {
    let mut cx = holding(three_keys(), Vec::new());
    assert!(
        cx.has_text("0 of 2 of your devices agreed to remove it"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("Agree to remove"), "{:?}", cx.texts());
    assert!(cx.find("settings/key/02/remove").is_some());
    assert!(cx.find("settings/key/abcd/remove").is_some());
    cx.simulate_click("settings/key/01/remove");
    cx.run_until_parked();
    assert_eq!(
        sent(&cx),
        [identity::Op::RemoveKey {
            account: 7,
            key: OLD.to_vec(),
        }]
    );
}

#[test]
fn the_second_agreement_reads_as_a_plain_remove() {
    let cx = holding(three_keys(), vec![agreed_by(PHONE)]);
    let agreeing = |cx: &TestAppContext| {
        cx.texts()
            .iter()
            .filter(|text| text.as_str() == "Agree to remove")
            .count()
    };
    assert_eq!(agreeing(&cx), 1, "only the phone's row: {:?}", cx.texts());
    assert!(!cx.has_text("1 of 2 of your devices agreed to remove it"));
    assert!(cx.find("settings/key/01/remove").is_some());

    let cx = holding(three_keys(), vec![agreed_by(LAPTOP)]);
    assert!(cx.find("settings/key/01/remove").is_none());
    assert!(
        cx.has_text("This device agreed to remove it · 1 of 2"),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn two_keys_remove_the_other_at_once_and_the_last_key_has_no_remove() {
    let cx = holding(
        vec![key(OLD, "Old laptop", 1), key(LAPTOP, "Laptop", 3)],
        Vec::new(),
    );
    assert!(cx.find("settings/key/01/remove").is_some());
    assert!(!cx.has_text("Agree to remove"), "{:?}", cx.texts());

    let cx = holding(vec![key(LAPTOP, "Laptop", 3)], Vec::new());
    assert!(cx.find("settings/key/abcd/remove").is_none());
}

#[test]
fn this_devices_own_key_is_marked_and_its_remove_says_it_signs_out() {
    for touch in [false, true] {
        let mut cx = holding(three_keys(), Vec::new());
        if touch {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
            cx.run_until_parked();
        }
        let marked = cx
            .texts()
            .iter()
            .filter(|text| text.as_str() == "This device")
            .count();
        assert_eq!(marked, 1, "only the laptop's row: {:?}", cx.texts());
        assert!(cx.has_text("Remove and sign out"), "{:?}", cx.texts());
        assert!(
            cx.has_text(
                "This device signs with this key. Removing it signs this device out of your account."
            ),
            "{:?}",
            cx.texts()
        );
        assert!(cx.find("settings/key/2/this").is_some(), "touch {touch}");
        assert!(cx.find("settings/key/0/this").is_none(), "touch {touch}");
    }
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
fn a_host_before_add_device_keeps_the_account_menu_sentence() {
    let cx = fixture("before-add-device", false);
    assert!(cx.find("settings/keys/add-device").is_none());
    assert!(
        cx.has_text("Add a device from the account menu."),
        "{:?}",
        cx.texts()
    );
}
