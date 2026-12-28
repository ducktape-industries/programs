//! The device invite: a link stands as a code and is copied as it is, whatever it opens; an older host's text stands as
//! itself, and the code goes once identity keeps the invite no more, never for a withdraw of its own.
use super::*;
use std::cell::Cell;
use std::rc::Rc;
use view::methods::{DeviceInvite, InviteDevice};

pub(super) const LINK: &str = "duck://#B7K2Q9";
const OLDER_LINK: &str = "https://ducktape.industries/link/#DUCKTAPE-ACCESS:B7K2Q9";
const KEY: [u8; 32] = [0x6b; 32];
const OLDER: [u8; 32] = [0x5a; 32];

pub(super) fn made_by_seven(cx: &TestAppContext, text: &'static str) -> Rc<Cell<Option<u64>>> {
    let maker = Rc::new(Cell::new(Some(7)));
    let kept = maker.clone();
    cx.host().handle::<Query<Identity>>(move |q| {
        Ok(match q {
            identity::Query::Invite { key } => {
                assert_eq!(key, KEY);
                identity::Reply::Number(kept.get())
            }
            identity::Query::Invites { maker: 7, .. } => {
                identity::Reply::Invites(identity::PageResponse {
                    height: 43,
                    items: (kept.get().map(|_| KEY.to_vec()).into_iter())
                        .chain([OLDER.to_vec()])
                        .collect(),
                    next: None,
                })
            }
            identity::Query::Get { number } => {
                identity::Reply::Account(Some(maya(number, "Laptop key")))
            }
            identity::Query::Managed { .. } => identity::Reply::Accounts(identity::PageResponse {
                height: 43,
                items: vec![scout()],
                next: None,
            }),
            q => known(&[(12, identity::Ownership::Owner)], q),
        })
    });
    cx.host().handle::<InviteDevice>(move |_| {
        Ok(DeviceInvite {
            key: KEY.to_vec(),
            text: text.into(),
        })
    });
    cx.host()
        .handle::<Submit<Identity>>(|_| Ok(view::testing::applied(Vec::new())));
    maker
}

fn made(text: &'static str) -> (TestAppContext, Rc<Cell<Option<u64>>>) {
    let mut cx = fixture("ready", false);
    let maker = made_by_seven(&cx, text);
    cx.simulate_click("settings/nav/invites");
    cx.simulate_click("settings/device-invite/button");
    cx.run_until_parked();
    (cx, maker)
}

fn shows(cx: &TestAppContext, id: &str) -> bool {
    cx.find(&format!("settings/device-invite/{id}")).is_some()
}

#[test]
fn an_invite_link_stands_as_a_code_and_is_copied_as_the_link() {
    for link in [LINK, OLDER_LINK] {
        let (mut cx, _) = made(link);
        assert!(shows(&cx, "code"), "{:?}", cx.texts());
        assert!(!shows(&cx, "text"));
        assert!(cx.has_text("Scan with a phone"), "{:?}", cx.texts());
        cx.host().handle::<ClipboardWrite>(move |text| {
            assert_eq!(text, link);
            Ok(())
        });
        cx.simulate_click("settings/device-invite/copy");
        cx.run_until_parked();
        assert_eq!(cx.answers(), [(1, "Copied")]);
    }
}

#[test]
fn a_device_that_makes_no_invites_says_so_and_offers_no_button() {
    for touch in [false, true] {
        let mut cx = fixture("ready", false);
        cx.simulate_touch(touch);
        let unsupported = view::methods::refusal::INVITE_UNSUPPORTED;
        cx.host()
            .refuse::<InviteDevice>(unsupported, "A browser can't make an invite.");
        cx.simulate_click(match touch {
            true => "settings/strip/invites",
            false => "settings/nav/invites",
        });
        cx.run_until_parked();
        assert!(!shows(&cx, "button"), "{:?}", cx.texts());
        let says = "This device can’t make invites. Make one in the Ducktape app on another phone or computer of yours.";
        assert!(cx.has_text(says), "{:?}", cx.texts());
        assert!(cx.has_text("Unused invites"), "{:?}", cx.texts());
    }
}

#[test]
fn an_older_hosts_text_stands_as_itself() {
    let (cx, _) = made("duck-device-invite:example");
    assert!(shows(&cx, "text") && !shows(&cx, "code"));
    assert!(cx.has_text("duck-device-invite:example"));
    assert!(!cx.has_text("Scan with a phone"));
}

#[test]
fn an_invite_used_up_takes_its_code_away_and_the_next_one_shows_its_own() {
    let (mut cx, maker) = made(LINK);
    maker.set(None);
    identity_moves(&mut cx);
    assert!(!shows(&cx, "code") && !shows(&cx, "copy"));
    assert!(cx.has_text("This invite is used up"), "{:?}", cx.texts());
    maker.set(Some(7));
    cx.simulate_click("settings/device-invite/button");
    cx.run_until_parked();
    assert!(shows(&cx, "code") && !shows(&cx, "used"));
}

#[test]
fn a_withdraw_of_ones_own_never_says_the_invite_was_used() {
    let (mut cx, maker) = made(LINK);
    cx.host().never::<Submit<Identity>>();
    cx.simulate_click("settings/device-invite/withdraw");
    maker.set(None);
    identity_moves(&mut cx);
    assert!(shows(&cx, "code") && !shows(&cx, "used"));
}

#[test]
fn an_invite_withdrawn_is_listed_nowhere_from_its_answer_on() {
    let (mut cx, _) = made(LINK);
    cx.simulate_click("settings/device-invite/withdraw");
    cx.run_until_parked();
    assert!(!shows(&cx, "code"), "{:?}", cx.texts());
    let is_listed = |key: &str| cx.find(&format!("settings/device-invites/{key}")).is_some();
    assert!(!is_listed("6b6b6b6b6b6b") & is_listed("5a5a5a5a5a5a"));
}

#[test]
fn withdrawing_another_invite_brings_no_used_code_back() {
    let (mut cx, maker) = made(LINK);
    maker.set(None);
    identity_moves(&mut cx);
    cx.host().never::<Submit<Identity>>();
    let withdraw = "settings/device-invites/5a5a5a5a5a5a/withdraw";
    cx.simulate_click(withdraw);
    cx.run_until_parked();
    assert!(cx.interactivity(withdraw).aria.busy);
    assert!(shows(&cx, "used") && !shows(&cx, "code"));
}

#[test]
fn the_invite_shown_as_a_code_is_no_row_and_a_withdraw_turns_only_where_it_was_pressed() {
    let (mut cx, _) = made(LINK);
    assert!(cx.find("settings/device-invites/6b6b6b6b6b6b").is_none());
    let withdraw = "settings/device-invites/5a5a5a5a5a5a/withdraw";
    let texts = cx.texts();
    let at = |words: &str| texts.iter().position(|text| text == words);
    assert!(at("Unused invites") > at("Add a computer"), "{texts:?}");
    cx.host().never::<Submit<Identity>>();
    cx.simulate_click(withdraw);
    cx.run_until_parked();
    assert!(cx.interactivity(withdraw).aria.busy);
    for other in [
        "settings/device-invite/button",
        "settings/device-invite/withdraw",
    ] {
        let aria = &cx.interactivity(other).aria;
        assert!(!aria.busy & (aria.disabled == Some(true)), "{other}");
    }
}

#[test]
fn a_refused_withdraw_is_said_where_it_was_pressed() {
    let (mut cx, _) = made(LINK);
    cx.host()
        .refuse::<Submit<Identity>>("unauthorized", "Only its maker withdraws it.");
    let said = |cx: &TestAppContext| {
        ["device-invite", "device-invites"]
            .map(|part| cx.find(&format!("settings/{part}/refused")).is_some())
    };
    cx.simulate_click("settings/device-invites/5a5a5a5a5a5a/withdraw");
    cx.run_until_parked();
    assert_eq!(said(&cx), [false, true]);
    cx.simulate_click("settings/device-invite/withdraw");
    cx.run_until_parked();
    assert_eq!(said(&cx), [true, false]);
}
