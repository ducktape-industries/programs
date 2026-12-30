use super::*;
use approvals_trait::Op as Asks;
use identity::Op;
use view::host::Error;
use view::methods::{GuardHere, HostShow, NewGuard, PersonCheck, Place, WatchGuard, refusal};

const MAYA: u64 = 7;
const GUARD: &str = "settings/approvals/guard";
const APPROVALS: &str = "ducktape-industries/approvals";
const FACE: &[u8] = &[0xfa, 0xce];
const WORDS: &[u8] = &[0x0d];
const PASSKEY: &[u8] = &[0x9a];

fn key(scheme: abi::Scheme, key: &[u8], label: &str) -> identity::Key {
    identity::Key {
        scheme,
        key: key.to_vec(),
        label: Some(label.into()),
        added_at: 1,
    }
}

fn everyday() -> identity::Key {
    key(abi::Scheme::MlDsa65, &[0xab, 0xcd], "Phone")
}

fn words() -> identity::Key {
    key(abi::Scheme::MlDsa65, WORDS, identity::RECOVERY_KEY_LABEL)
}

fn published_words(key: &identity::Key) -> identity::RecoveryKey {
    identity::RecoveryKey {
        key: key.key.clone(),
        scheme: "hpke-x-wing-06".into(),
        sealing_key: vec![1],
        published_at: 1,
    }
}

fn passkey() -> identity::Key {
    key(abi::Scheme::Secp256r1, PASSKEY, "Passkey")
}

fn face() -> identity::Key {
    key(abi::Scheme::MlDsa65, FACE, "Phone (Face ID)")
}

fn joins(beside: &[&[u8]]) -> Op {
    Op::AddGuard {
        scheme: abi::Scheme::MlDsa65,
        label: Some("Phone (Face ID)".into()),
        consent: identity::Consent {
            key: FACE.to_vec(),
            account: MAYA,
            expires_at: u64::MAX,
            proof: vec![1],
        },
        beside: beside.iter().map(|key| key.to_vec()).collect(),
    }
}

fn sets(keys: &[&[u8]], guards: bool) -> Op {
    let keys = keys.iter().map(|key| key.to_vec()).collect();
    Op::SetGuards { keys, guards }
}

fn checks_by(check: PersonCheck, key: Option<&[u8]>) -> GuardHere {
    GuardHere {
        check: Some(check),
        key: key.map(<[u8]>::to_vec),
    }
}

/// What identity answers of Maya, her account holding `keys`, of which `guards` ask for her and [`WORDS`]
/// published itself as the words'.
fn holding(
    keys: &[identity::Key],
    guards: &[identity::Key],
) -> impl Fn(identity::Query) -> Result<identity::Reply, Error> + 'static {
    let keys = keys.to_vec();
    let guards = guards.to_vec();
    move |asked| {
        Ok(match asked {
            identity::Query::Get { number } => {
                let keys = keys.clone();
                let control = identity::Control::User { keys };
                identity::Reply::Account(Some(account(number, "Maya", control)))
            }
            identity::Query::Managed { .. } => identity::Reply::Accounts(identity::PageResponse {
                height: 42,
                items: Vec::new(),
                next: None,
            }),
            identity::Query::RemovalAgreements { .. } => {
                identity::Reply::RemovalAgreements(Vec::new())
            }
            identity::Query::Guards { account, .. } => {
                assert_eq!(account, MAYA);
                identity::Reply::Guards(identity::PageResponse {
                    height: 42,
                    items: guards.clone(),
                    next: None,
                })
            }
            identity::Query::RecoveryKeys { .. } => {
                let published = keys.iter().filter(|key| key.key == WORDS);
                identity::Reply::RecoveryKeys(identity::PageResponse {
                    height: 42,
                    items: published.map(published_words).collect(),
                    next: None,
                })
            }
            asked => knows(&[person(MAYA, "Maya")], &[], asked),
        })
    }
}

/// Maya's Approvals on a device that checks her as `here` says, or in an app from before it could.
fn opened(
    here: Option<GuardHere>,
    keys: &[identity::Key],
    guards: &[identity::Key],
    touch: bool,
) -> TestAppContext {
    opened_over(here, holding(keys, guards), touch)
}

fn opened_over(
    here: Option<GuardHere>,
    answers: impl Fn(identity::Query) -> Result<identity::Reply, Error> + 'static,
    touch: bool,
) -> TestAppContext {
    let app = match here {
        Some(_) => "ready",
        None => "before-guards",
    };
    let (mut cx, props) = seated(app, false);
    cx.host().handle::<Query<Identity>>(answers);
    cx.host()
        .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host().handle::<NewGuard>(|beside| {
        let beside: Vec<&[u8]> = beside.iter().map(Vec::as_slice).collect();
        Ok(abi::encode(&joins(&beside)))
    });
    cx.host().fills(approvals_trait::NAME, Some(APPROVALS));
    cx.host()
        .handle::<Submit<approvals_trait::Asked>>(|_| Ok(view::testing::applied(Vec::new())));
    if touch {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
    }
    if let Some(here) = here {
        cx.host().stream::<WatchGuard>().hold(here);
    }
    props.send(Session {
        signer: "abcd".into(),
        account: Some(MAYA),
        chain_id: "garage#0a1b2c3d".into(),
        endpoint: "http://127.0.0.1:19001".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    let routes = cx.host().stream::<view::methods::HostRoute>();
    routes.send("approvals".into());
    cx.run_until_parked();
    cx
}

fn tap(cx: &mut TestAppContext, key: &str) {
    cx.simulate_click(key);
    cx.run_until_parked();
}

#[test]
fn without_a_way_back_the_switch_waits_and_the_words_are_one_press_away() {
    let here = Some(checks_by(PersonCheck::Face, None));
    for touch in [false, true] {
        let mut cx = opened(here.clone(), &[everyday()], &[], touch);
        assert!(cx.has_text("Approve with Face ID"), "{:?}", cx.texts());
        let first = "Write these down first. If you lose this device without them, nobody can approve as you again, not even you.";
        assert!(cx.has_text(first), "{:?}", cx.texts());
        assert_eq!(cx.interactivity(GUARD).aria.disabled, Some(true));
        tap(&mut cx, &format!("{GUARD}/words/make"));
        let page = Place::Page("recovery-words".into());
        assert_eq!(cx.host().requests::<HostShow>(), [page]);
        assert!(sent(&cx).is_empty());
    }
}

#[test]
fn a_key_that_only_calls_itself_recovery_words_is_no_way_back() {
    let here = Some(checks_by(PersonCheck::Face, None));
    let never_shown = key(abi::Scheme::MlDsa65, &[0x0e], identity::RECOVERY_KEY_LABEL);
    let mut cx = opened(here.clone(), &[everyday(), never_shown.clone()], &[], false);
    assert_eq!(cx.interactivity(GUARD).aria.disabled, Some(true));
    assert!(cx.find(&format!("{GUARD}/words/make")).is_some());
    let mut named_otherwise = words();
    named_otherwise.label = Some("In the safe".into());
    cx = opened(
        here,
        &[everyday(), never_shown, named_otherwise],
        &[],
        false,
    );
    tap(&mut cx, GUARD);
    assert_eq!(sent(&cx), [joins(&[WORDS])]);
}

#[test]
fn one_press_makes_this_device_and_each_way_back_ask_for_their_person_in_one_op() {
    let here = Some(checks_by(PersonCheck::Face, None));
    for touch in [false, true] {
        let mut cx = opened(here.clone(), &[everyday(), words(), passkey()], &[], touch);
        tap(&mut cx, GUARD);
        assert_eq!(sent(&cx), [joins(&[WORDS, PASSKEY])], "touch {touch}");
    }
}

#[test]
fn a_device_whose_key_the_account_has_already_makes_no_second_one() {
    let here = Some(checks_by(PersonCheck::Finger, Some(FACE)));
    let mut cx = opened(here, &[everyday(), face(), words()], &[], false);
    assert!(cx.has_text("Approve with Touch ID"), "{:?}", cx.texts());
    tap(&mut cx, GUARD);
    assert_eq!(sent(&cx), [sets(&[FACE, WORDS], true)]);
    assert!(cx.host().requests::<NewGuard>().is_empty());
}

#[test]
fn a_check_that_ended_without_the_person_is_told_and_turns_nothing_on() {
    let here = Some(checks_by(PersonCheck::Face, None));
    let mut cx = opened(here, &[everyday(), words()], &[], false);
    cx.host()
        .refuse::<NewGuard>(refusal::NO_CHECK, "You weren’t checked.");
    tap(&mut cx, GUARD);
    assert!(sent(&cx).is_empty());
    assert!(cx.find(&format!("{GUARD}/refused")).is_some());
    let told = cx.texts();
    let is_told = told.iter().any(|said| said.contains("You weren’t checked"));
    assert!(is_told, "{told:?}");
    assert_eq!(cx.interactivity(GUARD).aria.disabled, None);
}

#[test]
fn turned_off_every_guard_is_one_no_more_in_one_op() {
    let here = Some(checks_by(PersonCheck::Face, Some(FACE)));
    for touch in [false, true] {
        let guards = [face(), passkey(), words()];
        let keys = [everyday(), face(), passkey(), words()];
        let mut cx = opened(here.clone(), &keys, &guards, touch);
        for said in ["These approve as you", "Phone (Face ID)", "Recovery key"] {
            assert!(cx.has_text(said), "{said}: {:?}", cx.texts());
        }
        assert!(cx.find(&format!("{GUARD}/face/this")).is_some());
        assert!(cx.find(&format!("{GUARD}/0d/this")).is_none());
        tap(&mut cx, GUARD);
        let none = sets(&[FACE, PASSKEY, WORDS], false);
        assert_eq!(sent(&cx), [none], "touch {touch}");
    }
}

#[test]
fn an_older_key_that_approves_nothing_goes_by_this_device_alone() {
    let here = Some(checks_by(PersonCheck::Face, Some(FACE)));
    let mut old = key(abi::Scheme::MlDsa65, &[0x01], "Old laptop");
    old.added_at = 0;
    let keys = [old, everyday(), face()];
    for (guards, agrees) in [(vec![face()], false), (Vec::new(), true)] {
        let mut cx = opened(here.clone(), &keys, &guards, false);
        let routes = cx.host().stream::<view::methods::HostRoute>();
        routes.send("account".into());
        cx.run_until_parked();
        tap(&mut cx, "settings/key/01/more");
        assert!(cx.find("settings/key/01/remove").is_some());
        assert_eq!(cx.has_text("Agree to remove"), agrees, "{:?}", cx.texts());
    }
}

#[test]
fn another_device_asks_to_approve_too_and_waits_for_one_that_does() {
    let here = Some(checks_by(PersonCheck::Finger, None));
    for touch in [false, true] {
        let keys = [everyday(), face(), words()];
        let mut cx = opened(here.clone(), &keys, &[face(), words()], touch);
        tap(&mut cx, &format!("{GUARD}/here"));
        assert!(sent(&cx).is_empty(), "identity would refuse it from here");
        let asked = cx.host().requests::<Submit<approvals_trait::Asked>>();
        let [Asks::AskToSign(asked)] = asked.as_slice() else {
            panic!("one request: {asked:?}");
        };
        assert_eq!(asked.program.to_string(), identity::PROGRAM);
        assert_eq!(asked.op, abi::encode(&joins(&[])));
        assert_eq!(asked.signers, [MAYA]);
        assert!(
            asked
                .why
                .starts_with("Let Phone (Face ID) approve as you\n")
        );
        let from = "duck://garage-0a1b2c3d/programs/approvals";
        assert_eq!(asked.from, from);
        let waits = "Approve it with one of these. After that you can approve on this device too.";
        assert!(cx.has_text(waits), "{:?}", cx.texts());
        assert!(cx.find(&format!("{GUARD}/here")).is_none());
    }
}

#[test]
fn with_no_other_device_at_hand_the_words_that_approve_are_typed_on_the_apps_own_page() {
    let here = Some(checks_by(PersonCheck::Face, None));
    let types = format!("{GUARD}/words/type");
    for touch in [false, true] {
        let keys = [everyday(), face(), words()];
        let mut cx = opened(here.clone(), &keys, &[face(), words()], touch);
        tap(&mut cx, &types);
        let page = Place::Page("approve-here".into());
        assert_eq!(cx.host().requests::<HostShow>(), [page]);
        assert!(sent(&cx).is_empty());
        let cx = opened(here.clone(), &keys, &[face()], touch);
        assert!(
            cx.find(&types).is_none(),
            "words made later approve nothing"
        );
    }
}

#[test]
fn where_nothing_checks_a_person_it_says_which_keys_approve_and_offers_no_press() {
    for here in [None, Some(GuardHere::default())] {
        let cx = opened(here, &[everyday(), face()], &[face()], false);
        let elsewhere = "Nothing here can check that it's you, so you can't approve on this device. Do it with one of these.";
        assert!(cx.has_text(elsewhere), "{:?}", cx.texts());
        assert!(cx.has_text("Phone (Face ID)"), "{:?}", cx.texts());
        assert!(cx.find(GUARD).is_none());
        assert!(cx.find(&format!("{GUARD}/here")).is_none());
    }
}

#[test]
fn a_browser_turns_it_on_by_the_passkey_it_has_beside_the_words() {
    let here = Some(checks_by(PersonCheck::Passkey, None));
    let mut cx = opened(here.clone(), &[everyday(), passkey(), words()], &[], false);
    tap(&mut cx, GUARD);
    assert_eq!(sent(&cx), [sets(&[PASSKEY, WORDS], true)]);
    let cx = opened(here, &[everyday(), words()], &[], false);
    assert!(cx.find(GUARD).is_none(), "no passkey, nothing to check by");
}

#[test]
fn nothing_is_offered_where_the_app_or_the_network_knows_no_guards() {
    let cx = opened(None, &[everyday(), words()], &[], false);
    assert!(cx.find(GUARD).is_none());
    assert!(cx.find("older-host").is_none(), "{:?}", cx.texts());
    assert!(cx.has_text("Auto approvals"), "{:?}", cx.texts());

    let knows_no_guards = holding(&[everyday(), words()], &[]);
    let answers = move |asked| match asked {
        identity::Query::Guards { .. } => Err(Error::new("unsupported", "no such query")),
        asked => knows_no_guards(asked),
    };
    let here = checks_by(PersonCheck::Face, None);
    let cx = opened_over(Some(here), answers, false);
    assert!(cx.find(GUARD).is_none(), "{:?}", cx.texts());
    assert!(cx.has_text("Auto approvals"), "{:?}", cx.texts());
}
