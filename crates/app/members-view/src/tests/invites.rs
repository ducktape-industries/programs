//! The device invite: a link stands as a code and is copied as it is, whatever it opens; an older host's text stands as
//! itself, and the code goes once identity keeps the invite no more, never for a withdraw of its own. Those made before
//! are listed under it, each withdrawn by its key.
use super::own::*;
use super::*;
use std::cell::Cell;
use std::rc::Rc;
use view::methods::{DeviceInvite, InviteDevice};

pub(super) const LINK: &str = "duck://#B7K2Q9";
const OLDER_LINK: &str = "https://ducktape.industries/link/#DUCKTAPE-ACCESS:B7K2Q9";
const KEY: [u8; 32] = [0x6b; 32];
const OLDER: [u8; 32] = [0x5a; 32];

/// The host makes this one whenever it is asked for one.
pub(super) fn makes(cx: &TestAppContext, text: &'static str) {
    cx.host().handle::<InviteDevice>(move |_| {
        Ok(DeviceInvite {
            key: KEY.to_vec(),
            text: text.into(),
        })
    });
}

/// Maya made an older invite, and the one this makes, which stands as long as it has a maker.
pub(super) fn made_by_maya(cx: &TestAppContext, text: &'static str) -> Rc<Cell<Option<u64>>> {
    let maker = Rc::new(Cell::new(Some(MAYA)));
    let kept = maker.clone();
    let answers = in_town(move |asked| match asked {
        identity::Query::Invite { key } => {
            assert_eq!(*key, KEY);
            Some(Ok(identity::Reply::Number(kept.get())))
        }
        identity::Query::Invites { maker, .. } => {
            assert_eq!(*maker, MAYA);
            let made = kept.get().map(|_| KEY.to_vec());
            let listed = made.into_iter().chain([OLDER.to_vec()]).collect();
            Some(Ok(identity::Reply::Invites(page(listed))))
        }
        _ => None,
    });
    cx.host().handle::<Query<Identity>>(answers);
    makes(cx, text);
    maker
}

fn made(text: &'static str) -> (TestAppContext, Rc<Cell<Option<u64>>>) {
    let mut maker = Rc::default();
    let mut cx = opened("invites", false, |cx| maker = made_by_maya(cx, text));
    tap(&mut cx, "invites/device/button");
    (cx, maker)
}

fn shows(cx: &TestAppContext, id: &str) -> bool {
    cx.find(&format!("invites/device/{id}")).is_some()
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
        cx.simulate_click("invites/device/copy");
        cx.run_until_parked();
        assert_eq!(cx.answers(), [(1, "Copied")]);
    }
}

#[test]
fn a_device_that_makes_no_invites_says_so_and_offers_no_button() {
    for touch in [false, true] {
        let cx = opened("invites", touch, |cx| {
            let unsupported = view::methods::refusal::INVITE_UNSUPPORTED;
            cx.host()
                .refuse::<InviteDevice>(unsupported, "A browser can't make an invite.");
        });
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
    cx.simulate_click("invites/device/button");
    cx.run_until_parked();
    assert!(shows(&cx, "code") && !shows(&cx, "used"));
}

#[test]
fn a_withdraw_of_ones_own_never_says_the_invite_was_used() {
    let (mut cx, maker) = made(LINK);
    cx.host().never::<Submit<Identity>>();
    cx.simulate_click("invites/device/withdraw");
    maker.set(None);
    identity_moves(&mut cx);
    assert!(shows(&cx, "code") && !shows(&cx, "used"));
}

#[test]
fn an_invite_withdrawn_is_listed_nowhere_from_its_answer_on() {
    let (mut cx, _) = made(LINK);
    cx.simulate_click("invites/device/withdraw");
    cx.run_until_parked();
    assert!(!shows(&cx, "code"), "{:?}", cx.texts());
    let is_listed = |key: &str| cx.find(&format!("invites/unused/{key}")).is_some();
    assert!(!is_listed("6b6b6b6b6b6b") & is_listed("5a5a5a5a5a5a"));
}

#[test]
fn withdrawing_another_invite_brings_no_used_code_back() {
    let (mut cx, maker) = made(LINK);
    maker.set(None);
    identity_moves(&mut cx);
    cx.host().never::<Submit<Identity>>();
    let withdraw = "invites/unused/5a5a5a5a5a5a/withdraw";
    cx.simulate_click(withdraw);
    cx.run_until_parked();
    assert!(cx.interactivity(withdraw).aria.busy);
    assert!(shows(&cx, "used") && !shows(&cx, "code"));
}

#[test]
fn the_invite_shown_as_a_code_is_no_row_and_a_withdraw_turns_only_where_it_was_pressed() {
    let (mut cx, _) = made(LINK);
    assert!(cx.find("invites/unused/6b6b6b6b6b6b").is_none());
    let withdraw = "invites/unused/5a5a5a5a5a5a/withdraw";
    let texts = cx.texts();
    let at = |words: &str| texts.iter().position(|text| text == words);
    assert!(at("Unused invites") > at("Add a computer"), "{texts:?}");
    cx.host().never::<Submit<Identity>>();
    cx.simulate_click(withdraw);
    cx.run_until_parked();
    assert!(cx.interactivity(withdraw).aria.busy);
    for other in ["invites/device/button", "invites/device/withdraw"] {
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
        ["device", "unused"].map(|part| cx.find(&format!("invites/{part}/refused")).is_some())
    };
    cx.simulate_click("invites/unused/5a5a5a5a5a5a/withdraw");
    cx.run_until_parked();
    assert_eq!(said(&cx), [false, true]);
    cx.simulate_click("invites/device/withdraw");
    cx.run_until_parked();
    assert_eq!(said(&cx), [true, false]);
}

fn invites_are(first: u8, next: Option<Vec<u8>>) -> Option<Result<identity::Reply, Error>> {
    Some(Ok(identity::Reply::Invites(store::PageResponse {
        height: 43,
        items: vec![vec![first; 32]],
        next,
    })))
}

#[test]
fn a_computer_is_added_in_nodes() {
    let mut cx = opened("invites", false, |_| {});
    assert!(cx.has_text("Add a computer"), "{:?}", cx.texts());
    tap(&mut cx, "invites/computer/add");
    let opened = cx.host().requests::<view::methods::LinkVisit>();
    let links: Vec<&str> = opened.iter().map(|visit| visit.link.as_str()).collect();
    assert_eq!(links, ["duck://garage-0a1b2c3d/halo/add"]);
}

#[test]
fn an_invite_made_before_is_withdrawn_by_its_key() {
    let mut cx = opened("invites", false, |cx| {
        made_by_maya(cx, LINK).set(None);
    });
    assert!(cx.has_text("Unused invites"), "{:?}", cx.texts());
    assert!(cx.has_text("5a5a5a5a5a5a…"), "{:?}", cx.texts());
    tap(&mut cx, "invites/unused/5a5a5a5a5a5a/withdraw");
    let key = OLDER.to_vec();
    let sent = cx.host().requests::<Submit<Identity>>();
    assert_eq!(sent, [identity::Op::WithdrawInvite { key }]);
    let none = "No invite of yours stands unused.";
    assert!(cx.has_text(none), "{:?}", cx.texts());
}

#[test]
fn invites_made_elsewhere_are_listed_while_their_page_is_open_and_more_adds_to_them() {
    let standing = Rc::new(Cell::new(0x5a));
    let first = standing.clone();
    let mut cx = opened("invites", false, |cx| {
        let answers = in_town(move |asked| match asked {
            identity::Query::Invites { page, .. } if page.after.is_none() => {
                invites_are(first.get(), Some(vec![1]))
            }
            identity::Query::Invites { .. } => invites_are(0x7b, None),
            _ => None,
        });
        cx.host().handle::<Query<Identity>>(answers);
    });
    assert!(cx.has_text("5a5a5a5a5a5a…") && !cx.has_text("7b7b7b7b7b7b…"));
    tap(&mut cx, "invites/unused/more");
    assert!(cx.has_text("5a5a5a5a5a5a…") && cx.has_text("7b7b7b7b7b7b…"));
    assert!(cx.find("invites/unused/more").is_none());
    standing.set(0x6c);
    identity_moves(&mut cx);
    assert!(cx.has_text("6c6c6c6c6c6c…") && cx.has_text("7b7b7b7b7b7b…"));
    let why = "The node could not be reached.";
    cx.host().refuse::<Query<Identity>>("unavailable", why);
    identity_moves(&mut cx);
    assert!(cx.has_text("6c6c6c6c6c6c…") && cx.has_text(why));
    cx.host().never::<Query<Identity>>();
    cx.simulate_click("invites/unused/kept-retry");
    assert!(cx.has_text("6c6c6c6c6c6c…") && !cx.has_text(why));
}
