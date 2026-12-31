//! Approving only once its person was checked: what each device offers for it, by how it checks them and which keys
//! of the account ask already, and what each press sends.
use super::own::{BENCH, LAPTOP, MAYA, OTTO, in_town, opened, tap};
use super::*;
use approvals_trait::{Op as Asks, Target};
use identity::{Op, RECOVERY_KEY_LABEL};
use view::methods::{GuardHere, HostShow, NewGuard, PersonCheck, Place, WatchGuard, refusal};
use view::testing::laid::laid;

const GUARD: &str = "approvals/guard";
const APPROVALS: &str = "ducktape-industries/approvals";
const FACE: &[u8] = &[0xfa, 0xce];
const WORDS: &[u8] = &[0x0d];
const PASSKEY: &[u8] = &[0x9a];

fn everyday() -> identity::Key {
    key(LAPTOP, "Phone")
}

fn words() -> identity::Key {
    key(WORDS, RECOVERY_KEY_LABEL)
}

fn passkey() -> identity::Key {
    identity::Key {
        scheme: Scheme::Secp256r1,
        ..key(PASSKEY, "Passkey")
    }
}

fn face() -> identity::Key {
    key(FACE, "Phone (Face ID)")
}

fn joins(beside: &[&[u8]]) -> Op {
    Op::AddGuard {
        scheme: Scheme::MlDsa65,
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
/// published itself as the words'; none where the network's identity has no guards.
fn holding(
    keys: &[identity::Key],
    guards: Option<&[identity::Key]>,
) -> impl Fn(&identity::Query) -> Option<Result<identity::Reply, Error>> + 'static {
    use identity::{Query, RecoveryKey, Reply};
    let maya = person(MAYA, "Maya", keys.to_vec());
    let guards = guards.map(<[identity::Key]>::to_vec);
    move |asked| match (asked, &guards) {
        (Query::Guards { account, .. }, Some(guards)) => {
            assert_eq!(*account, MAYA);
            Some(Ok(Reply::Guards(page(guards.clone()))))
        }
        (Query::Guards { .. }, None) => Some(Err(Error::new("unsupported", "no such query"))),
        (Query::RecoveryKeys { .. }, _) => {
            let published = maya.keys().iter().filter(|key| key.key == WORDS);
            let published = published.map(|key| RecoveryKey {
                key: key.key.clone(),
                scheme: "hpke-x-wing-06".into(),
                sealing_key: vec![1],
                published_at: 1,
            });
            Some(Ok(Reply::RecoveryKeys(page(published.collect()))))
        }
        (asked, _) => by_the_role(std::slice::from_ref(&maya), asked).map(Ok),
    }
}

/// Maya's Approvals on a device that checks her as `here` says, or in an app from before it could.
fn checked(
    here: Option<GuardHere>,
    keys: &[identity::Key],
    guards: &[identity::Key],
    touch: bool,
) -> TestAppContext {
    checked_over(here, holding(keys, Some(guards)), touch)
}

/// An app that knows none of what came with the check, and refuses it.
fn from_before_the_check(host: &FakeHost) {
    use view::methods::{self, Method as _};
    let since = [
        methods::WatchGuard::KIND,
        methods::NewGuard::KIND,
        methods::OpSubmitEach::KIND,
    ];
    let kinds = methods::ALL.iter().filter(|kind| !since.contains(kind));
    let before = methods::Hosted {
        level: methods::WatchGuard::SINCE - 1,
        kinds: kinds.map(|kind| (*kind).to_owned()).collect(),
    };
    host.refuse_unlisted(&before);
    host.handle::<methods::HostMethods>(move |()| Ok(before.clone()));
}

fn checked_over(
    here: Option<GuardHere>,
    answers: impl Fn(&identity::Query) -> Option<Result<identity::Reply, Error>> + 'static,
    touch: bool,
) -> TestAppContext {
    let is_told = here.is_some();
    let mut cx = opened("approvals", touch, move |cx| {
        let host = cx.host();
        if !is_told {
            from_before_the_check(&host);
        }
        host.handle::<Query<Identity>>(in_town(answers));
        host.handle::<NewGuard>(|beside| {
            let beside: Vec<&[u8]> = beside.iter().map(Vec::as_slice).collect();
            Ok(abi::encode(&joins(&beside)))
        });
        host.fills(approvals_trait::NAME, Some(APPROVALS));
        host.handle::<Submit<approvals_trait::Asked>>(|_| Ok(view::testing::applied(Vec::new())));
    });
    if let Some(here) = here {
        cx.host().stream::<WatchGuard>().hold(here);
    }
    cx.run_until_parked();
    cx
}

fn sent(cx: &TestAppContext) -> Vec<Op> {
    cx.host().requests::<Submit<Identity>>()
}

#[test]
fn without_a_way_back_the_switch_waits_and_the_words_are_one_press_away() {
    let here = Some(checks_by(PersonCheck::Face, None));
    for touch in [false, true] {
        let mut cx = checked(here.clone(), &[everyday()], &[], touch);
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
    let never_shown = key(&[0x0e], RECOVERY_KEY_LABEL);
    let mut cx = checked(here.clone(), &[everyday(), never_shown.clone()], &[], false);
    assert_eq!(cx.interactivity(GUARD).aria.disabled, Some(true));
    assert!(cx.find(&format!("{GUARD}/words/make")).is_some());
    let mut named_otherwise = words();
    named_otherwise.label = Some("In the safe".into());
    cx = checked(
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
        let mut cx = checked(here.clone(), &[everyday(), words(), passkey()], &[], touch);
        tap(&mut cx, GUARD);
        assert_eq!(sent(&cx), [joins(&[WORDS, PASSKEY])], "touch {touch}");
    }
}

#[test]
fn whose_computers_approve_for_them_reads_that_this_ends_before_turning_it_on() {
    use validators_role::{Query as Asked, Reply, Voter};
    let ends = "Your computers can approve changes to this network for you now. With this on they can't: each change waits for your Face ID, or for whoever you let approve it as you.";
    let keys = [everyday(), words(), face()];
    let (on, off) = (vec![face(), words()], Vec::new());
    let cases = [
        (Some(MAYA), &off, true),
        (Some(MAYA), &on, false),
        (Some(OTTO), &off, false),
        (None, &off, false),
    ];
    for (votes, guards, is_told) in cases {
        let here = Some(checks_by(PersonCheck::Face, Some(FACE)));
        let mut cx = checked(here, &keys, guards, false);
        cx.host().handle::<Query<Validators>>(move |asked| {
            assert_eq!(asked, Asked::Voters);
            let voter = Voter {
                key: vec![0x75],
                computer: Some(BENCH),
                votes,
            };
            Ok(Reply::Voters(vec![abi::open::Open::of(&voter)]))
        });
        cx.host().stand::<Validators>().moved();
        cx.run_until_parked();
        assert_eq!(cx.has_text(ends), is_told, "{votes:?}: {:?}", cx.texts());
    }
}

#[test]
fn a_device_whose_key_the_account_has_already_makes_no_second_one() {
    let here = Some(checks_by(PersonCheck::Finger, Some(FACE)));
    let mut cx = checked(here, &[everyday(), face(), words()], &[], false);
    assert!(cx.has_text("Approve with Touch ID"), "{:?}", cx.texts());
    tap(&mut cx, GUARD);
    assert_eq!(sent(&cx), [sets(&[FACE, WORDS], true)]);
    assert!(cx.host().requests::<NewGuard>().is_empty());
}

#[test]
fn a_check_that_ended_without_the_person_is_told_and_turns_nothing_on() {
    let here = Some(checks_by(PersonCheck::Face, None));
    let mut cx = checked(here, &[everyday(), words()], &[], false);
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
        let mut cx = checked(here.clone(), &keys, &guards, touch);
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
fn another_device_asks_to_approve_too_and_waits_for_one_that_does() {
    let here = Some(checks_by(PersonCheck::Finger, None));
    for touch in [false, true] {
        let keys = [everyday(), face(), words()];
        let mut cx = checked(here.clone(), &keys, &[face(), words()], touch);
        tap(&mut cx, &format!("{GUARD}/here"));
        assert!(sent(&cx).is_empty(), "identity would refuse it from here");
        let asked = cx.host().requests::<Submit<approvals_trait::Asked>>();
        let [Asks::AskToSign(asked)] = asked.as_slice() else {
            panic!("one request: {asked:?}");
        };
        let op = Target::Op {
            program: identity::PROGRAM.into(),
            op: abi::encode(&joins(&[])),
        };
        assert_eq!(asked.target, op);
        assert_eq!(asked.signers, [MAYA]);
        assert!(
            asked
                .why
                .starts_with("Let Phone (Face ID) approve as you\n")
        );
        let from = "duck://garage-0a1b2c3d/identity/approvals";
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
        let mut cx = checked(here.clone(), &keys, &[face(), words()], touch);
        tap(&mut cx, &types);
        let page = Place::Page("approve-here".into());
        assert_eq!(cx.host().requests::<HostShow>(), [page]);
        assert!(sent(&cx).is_empty());
        let cx = checked(here.clone(), &keys, &[face()], touch);
        assert!(
            cx.find(&types).is_none(),
            "words made later approve nothing"
        );
    }
}

#[test]
fn on_a_phone_a_button_stands_under_the_words_it_leaves_no_room() {
    let face_here = Some(checks_by(PersonCheck::Face, None));
    let keys = [everyday(), face(), words()];
    let beside = checked(face_here.clone(), &keys, &[face(), words()], true);
    let off = checked(face_here, &[everyday()], &[], true);
    let offers = [
        (&beside, "row", "here"),
        (&beside, "words", "words/type"),
        (&off, "words", "words/make"),
    ];
    for (cx, row, button) in offers {
        let row = cx.find(&format!("{GUARD}/{row}")).expect("the offer");
        let laid = laid(row, cx.styles(), 390.);
        let button = laid
            .place(&format!("{GUARD}/{button}"))
            .expect("its button");
        let said = laid.said();
        let words: Vec<_> = said
            .iter()
            .filter(|said| said.drawn.top < button.top)
            .collect();
        assert_eq!(
            words.len(),
            2,
            "a title and what it is about: {said:?}, {button:?}"
        );
        for words in words {
            assert!(
                words.drawn.bottom <= button.top,
                "{words:?} beside {button:?}"
            );
            assert!(words.drawn.right <= words.within.right, "{words:?} is cut");
        }
    }
}

#[test]
fn words_with_no_name_of_their_own_are_called_recovery_words() {
    let of_a_founder = identity::Key {
        label: None,
        ..words()
    };
    let keys = [everyday(), face(), of_a_founder.clone()];
    let here = Some(checks_by(PersonCheck::Face, Some(FACE)));
    let cx = checked(here, &keys, &[face(), of_a_founder], false);
    assert!(cx.has_text("Recovery words"), "{:?}", cx.texts());
    assert!(!cx.has_text("Device 2"), "{:?}", cx.texts());
}

#[test]
fn where_nothing_checks_a_person_it_says_which_keys_approve_and_offers_no_press() {
    for here in [None, Some(GuardHere::default())] {
        let cx = checked(here, &[everyday(), face()], &[face()], false);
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
    let mut cx = checked(here.clone(), &[everyday(), passkey(), words()], &[], false);
    tap(&mut cx, GUARD);
    assert_eq!(sent(&cx), [sets(&[PASSKEY, WORDS], true)]);
    let cx = checked(here, &[everyday(), words()], &[], false);
    assert!(cx.find(GUARD).is_none(), "no passkey, nothing to check by");
}

#[test]
fn nothing_is_offered_where_the_app_or_the_network_knows_no_guards() {
    let cx = checked(None, &[everyday(), words()], &[], false);
    assert!(cx.find(GUARD).is_none());
    assert!(cx.find("older-host").is_none(), "{:?}", cx.texts());
    assert!(cx.has_text("Auto approvals"), "{:?}", cx.texts());

    let answers = holding(&[everyday(), words()], None);
    let here = checks_by(PersonCheck::Face, None);
    let cx = checked_over(Some(here), answers, false);
    assert!(cx.find(GUARD).is_none(), "{:?}", cx.texts());
    assert!(cx.has_text("Auto approvals"), "{:?}", cx.texts());
}

/// The card that asks for the switch's signature speaks in identity's own words (`identity-warning`), and lists what
/// takes the check as this page does: an act named by one of them alone is one its person never agreed to.
#[test]
fn the_page_and_the_card_it_leads_to_name_the_same_acts() {
    let packs = [
        (
            include_str!("../../pack/en.json"),
            include_str!("../../../../system/identity/warning/pack/en.json"),
        ),
        (
            include_str!("../../pack/ko.json"),
            include_str!("../../../../system/identity/warning/pack/ko.json"),
        ),
    ];
    for (page, card) in packs {
        let card = sentence(card, "only_keys_like_this_do_from_now_on");
        for key in [
            "approving_takes_your_check",
            "approving_would_take_your_check",
        ] {
            let said = sentence(page, key);
            let (_, acts) = said.split_once(": ").expect("what takes the check");
            let (acts, _) = acts.split_once('.').expect("the end of what takes it");
            assert!(card.contains(&format!(": {acts}.")), "{acts}\n{card}");
        }
    }
}

/// What a pack says under `key`, in one of its parts or outside them: the sentence itself, or in a translation the one
/// beside its English.
fn sentence(pack: &str, key: &str) -> String {
    let pack: serde_json::Value = serde_json::from_str(pack).expect("a pack");
    let parts = pack.as_object().expect("a pack's parts");
    let mut parts = std::iter::once(&pack).chain(parts.values());
    let said = parts.find_map(|part| part.get(key)).expect(key);
    let said = said.as_array().and_then(|both| both.last()).unwrap_or(said);
    said.as_str().expect("a sentence").to_owned()
}
