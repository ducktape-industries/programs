//! A person's own two pages in a town of a few accounts: what is done without asking her, and her invites. Each
//! test says what identity answers of its own, and the town answers the rest.
use super::*;
use view::methods::{HostBefore, LinkPlace};

pub(super) const MAYA: u64 = 7;
pub(super) const OTTO: u64 = 8;
pub(super) const SCOUT: u64 = 12;
pub(super) const PAGER: u64 = 31;
pub(super) const BENCH: u64 = 40;
pub(super) const LAPTOP: &[u8] = &[0xab, 0xcd];

type Answer = Result<identity::Reply, Error>;

fn town() -> Vec<identity::Account> {
    let active = || identity::Life::Active { keys: Vec::new() };
    let mut bench = agent(BENCH, "Bench", MAYA, active());
    if let identity::Control::Program { category, .. } = &mut bench.control {
        *category = identity::Category::Computer;
    }
    vec![
        person(MAYA, "Maya", vec![key(LAPTOP, "Laptop key")]),
        person(OTTO, "Otto", vec![key(b"\x0c", "Desk")]),
        agent(SCOUT, "Scout", MAYA, active()),
        agent(PAGER, "Pager", MAYA, active()),
        bench,
    ]
}

/// What identity answers in Maya's town where `own` doesn't: nobody acts in her name, and no invite of
/// hers stands.
pub(super) fn in_town(
    own: impl Fn(&identity::Query) -> Option<Answer>,
) -> impl Fn(identity::Query) -> Answer {
    use identity::{Query, Reply};
    let of_everyone = knows(town());
    move |asked| match (own(&asked), asked) {
        (Some(answer), _) => answer,
        (None, Query::Entrusted { .. }) => Ok(Reply::Entrusted(page(Vec::new()))),
        (None, Query::DoneFor { .. }) => Ok(Reply::DoneFor(page(Vec::new()))),
        (None, Query::RecoveryKeys { .. }) => Ok(Reply::RecoveryKeys(page(Vec::new()))),
        (None, Query::AgreedAhead { .. }) => Ok(Reply::AgreedAhead(None)),
        (None, Query::UnusedInvites { .. }) => Ok(Reply::UnusedInvites(page(Vec::new()).into())),
        (None, Query::ActsAs { .. }) => Ok(Reply::MayActFor(Vec::new())),
        (None, asked) => of_everyone(asked),
    }
}

/// Members on `route` as `account` reads it, once `prepares` had the host.
pub(super) fn shown_to(
    account: Option<u64>,
    (route, touch): (&str, bool),
    prepares: impl FnOnce(&TestAppContext),
) -> TestAppContext {
    let mut cx = TestAppContext::new();
    respond(&mut cx);
    let host = cx.host();
    host.handle::<Query<Identity>>(in_town(|_| None));
    host.handle::<Submit<Identity>>(|op| Ok(view::testing::applied(invites::kept(&op))));
    invites::makes(&cx, invites::LINK);
    invites::read_by(&cx, validators_role::QueryPolicy::Closed);
    invites::publisher(&cx, None);
    meeting::names(&cx, vec![meeting::server(meeting::RELAY)]);
    prepares(&cx);
    cx.open::<Members>();
    if touch {
        phone::on_a_phone(&mut cx);
    }
    cx.host().stream::<HostSession>().send(Session {
        signer: "abcd".into(),
        account,
        chain_id: "garage#0a1b2c3d".into(),
        endpoint: "http://127.0.0.1:19001".into(),
        ..Session::default()
    });
    cx.run_until_parked();
    goes_to(&mut cx, route);
    cx
}

pub(super) fn opened(
    route: &str,
    touch: bool,
    prepares: impl FnOnce(&TestAppContext),
) -> TestAppContext {
    shown_to(Some(MAYA), (route, touch), prepares)
}

pub(super) fn goes_to(cx: &mut TestAppContext, route: &str) {
    let routes = cx.host().stream::<view::methods::HostRoute>();
    routes.send(route.into());
    cx.run_until_parked();
}

pub(super) fn tap(cx: &mut TestAppContext, key: &str) {
    cx.simulate_click(key);
    cx.run_until_parked();
}

pub(super) fn identity_moves(cx: &mut TestAppContext) {
    cx.host().stand::<Identity>().moved();
    cx.run_until_parked();
}

#[test]
fn ones_own_page_leads_to_both_and_nobody_elses_does() {
    let ways = ["members-approvals", "members-invites"];
    for touch in [false, true] {
        let mut cx = opened("7", touch, |_| {});
        for (way, route) in ways.into_iter().zip(["approvals", "invites"]) {
            tap(&mut cx, way);
            let page = format!("duck://garage-0a1b2c3d/identity/{route}");
            let visited = cx.host().visited(LinkPlace::Here);
            assert_eq!(visited.last(), Some(&page), "touch {touch}");
            goes_to(&mut cx, route);
            assert!(cx.find(route).is_some(), "touch {touch}: {:?}", cx.texts());
            goes_to(&mut cx, "7");
        }
        goes_to(&mut cx, "8");
        for way in ways {
            assert!(cx.find(way).is_none(), "touch {touch}: {way}");
        }
    }
}

#[test]
fn an_agents_key_has_no_approvals_and_is_told_so() {
    for touch in [false, true] {
        let cx = shown_to(Some(SCOUT), ("approvals", touch), |_| {});
        assert!(cx.find("approvals/not-asked").is_some(), "{:?}", cx.texts());
        assert!(cx.find("approvals/auto").is_none());
    }
}

#[test]
fn a_key_on_no_account_invites_nobody_and_is_told_so() {
    for touch in [false, true] {
        let cx = shown_to(None, ("invites", touch), |_| {});
        assert!(cx.find("invites/no-account").is_some(), "{:?}", cx.texts());
        assert!(cx.find("invites/device/button").is_none());
    }
}

const PASSKEY: &[u8] = b"\x0f";
const WORDS: &[u8] = b"\x0d";

const PHONE: &[u8] = b"\x0e";

/// Maya with a phone, a passkey and recovery words beside her laptop, `agreed` named as agreeing that the
/// phone goes, and `guards` signing only once she was checked.
fn with_several_keys(
    agreed: Vec<&'static [u8]>,
    guards: &'static [&'static [u8]],
) -> impl Fn(&identity::Query) -> Option<Answer> {
    use identity::{Query, RecoveryKey, RemovalAgreement, Reply};
    let passkey = identity::Key {
        scheme: Scheme::Secp256r1,
        ..key(PASSKEY, "Passkey")
    };
    let phone = key(PHONE, "Phone");
    let words = key(WORDS, "Recovery words");
    let keys = vec![key(LAPTOP, "Laptop key"), phone, passkey, words];
    let maya = person(MAYA, "Maya", keys);
    move |asked| match asked {
        Query::Guards { account, .. } => {
            assert_eq!(*account, MAYA);
            let keys = maya.keys().iter();
            let guards = keys.filter(|held| guards.contains(&held.key.as_slice()));
            Some(Ok(Reply::Guards(page(guards.cloned().collect()))))
        }
        Query::RecoveryKeys { account, .. } => {
            assert_eq!(*account, MAYA);
            let words = RecoveryKey {
                key: WORDS.to_vec(),
                scheme: "hpke".into(),
                sealing_key: vec![1; 32],
                published_at: 0,
            };
            Some(Ok(Reply::RecoveryKeys(page(vec![words]))))
        }
        Query::RemovalAgreements { account } => {
            assert_eq!(*account, MAYA);
            let agreed = agreed.iter().map(|by| RemovalAgreement {
                removed: PHONE.to_vec(),
                agreeing: by.to_vec(),
            });
            Some(Ok(Reply::RemovalAgreements(agreed.collect())))
        }
        asked => by_the_role(std::slice::from_ref(&maya), asked).map(Ok),
    }
}

#[test]
fn a_device_somebody_asked_to_remove_says_how_many_agreed() {
    let on_the_laptop: &[&[u8]] = &[LAPTOP, PHONE, WORDS];
    let on_no_laptop: &[&[u8]] = &[PHONE, PASSKEY, WORDS];
    for (guards, agreed, is_said) in [
        (&[][..], vec![], false),
        (&[], vec![LAPTOP], true),
        (&[], vec![PASSKEY], false),
        (&[], vec![WORDS], false),
        (&[], vec![WORDS, LAPTOP], true),
        (on_the_laptop, vec![LAPTOP], true),
        (on_no_laptop, vec![LAPTOP], false),
    ] {
        let cx = opened("7", false, |cx| {
            let answers = in_town(with_several_keys(agreed, guards));
            cx.host().handle::<Query<Identity>>(answers);
        });
        let pending = cx.has_text("Removal pending · 1 of 2");
        assert_eq!(pending, is_said, "{:?}", cx.texts());
    }
}

/// Both pages, pressed through at every size and look, on a pointer and under a finger.
#[test]
fn sweep() {
    let mut cx = opened("approvals", true, |cx| {
        invites::made_by_maya(cx, invites::LINK);
    });
    cx.host().stream::<HostBefore>().send(false);
    cx.run_until_parked();
    view::testing::sweep(&mut cx, |cx| {
        goes_to(cx, "approvals");
        assert!(cx.find("approvals/auto").is_some(), "{:?}", cx.texts());
        goes_to(cx, "invites");
        for words in ["Invite a person or a device", "Add a computer for agents"] {
            assert!(cx.has_text(words), "{:?}", cx.texts());
        }
        tap(cx, "invites/device/button");
        assert!(cx.find("invites/device/code").is_some());
        assert!(cx.find("invites/device/withdraw").is_some());
    });
}

#[test]
fn the_press_that_makes_an_invite_shows_where_the_keys_stand() {
    let cx = opened("invites", false, |_| {});
    let make = cx.interactivity("invites/device/button");
    let ring = &cx.styles()[make.focus_visible.expect("a focus ring")];
    assert_eq!(ring.border_color, Some(Theme::light().primary_foreground));
}
