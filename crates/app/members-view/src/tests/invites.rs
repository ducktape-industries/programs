//! The device invite: a link stands as a code and is copied as it is, whatever it opens; an older host's text stands as
//! itself, and the code goes once identity keeps the invite no more, never for a withdraw of its own, or once its time
//! is over. Those made before are listed under it, each with its end and withdrawn by its key.
use super::own::*;
use super::*;
use abi::open::Open;
use std::cell::Cell;
use std::rc::Rc;
use view::methods::{ChainHeads, DeviceInvite, Head, InviteDevice};

pub(super) const LINK: &str = "duck://#B7K2Q9";
const OLDER_LINK: &str = "https://ducktape.industries/link/#DUCKTAPE-ACCESS:B7K2Q9";
const KEY: [u8; 32] = [0x6b; 32];
const OLDER: [u8; 32] = [0x5a; 32];
/// The chain's time as each is made, on 31 December 2026 at 1:10 AM.
const NOW: u64 = 1_798_679_400_000;
const MINUTE: u64 = 60_000;
const LONGEST: u32 = 3 * 24 * 60;

fn ends(minutes: u32) -> u64 {
    NOW + u64::from(minutes) * MINUTE
}

/// What identity answers an op of the page: when an invite that it keeps ends.
pub(super) fn kept(op: &identity::Op) -> Vec<u8> {
    match op {
        identity::Op::InviteFor { minutes, .. } => abi::encode(&ends(*minutes)),
        _ => Vec::new(),
    }
}

/// An invite made for as long as one works.
pub(super) fn unused(key: [u8; 32]) -> Open<identity::UnusedInvite> {
    Open::of(&identity::UnusedInvite {
        key: key.to_vec(),
        until: ends(LONGEST),
    })
}

fn time_is(cx: &mut TestAppContext, time: u64) {
    cx.host().stream::<ChainHeads>().send(Head {
        time,
        ..Head::default()
    });
    cx.run_until_parked();
}

/// The host makes this one whenever it is asked for one.
pub(super) fn makes(cx: &TestAppContext, text: &'static str) {
    cx.host().handle::<InviteDevice>(move |_| {
        Ok(DeviceInvite {
            key: KEY.to_vec(),
            text: text.into(),
        })
    });
}

/// Maya made an older invite, and the one this makes, which is unused for as long as the cell says.
pub(super) fn made_by_maya(cx: &TestAppContext, text: &'static str) -> Rc<Cell<bool>> {
    let is_unused = Rc::new(Cell::new(true));
    let made = is_unused.clone();
    let answers = in_town(move |asked| match asked {
        identity::Query::UnusedInvite { key } => {
            assert_eq!(*key, KEY);
            let made = made.get().then(|| unused(KEY));
            Some(Ok(identity::Reply::UnusedInvite(made)))
        }
        identity::Query::UnusedInvites { maker, .. } => {
            assert_eq!(*maker, MAYA);
            let made = made.get().then(|| unused(KEY));
            let listed = made.into_iter().chain([unused(OLDER)]).collect();
            Some(Ok(identity::Reply::UnusedInvites(page(listed).into())))
        }
        _ => None,
    });
    cx.host().handle::<Query<Identity>>(answers);
    makes(cx, text);
    is_unused
}

fn made(text: &'static str) -> (TestAppContext, Rc<Cell<bool>>) {
    let mut is_unused = Rc::default();
    let mut cx = opened("invites", false, |cx| is_unused = made_by_maya(cx, text));
    tap(&mut cx, "invites/device/button");
    (cx, is_unused)
}

fn is_listed(cx: &TestAppContext, first: u8) -> bool {
    let shown = format!("{first:02x}").repeat(6);
    cx.find(&format!("invites/unused/{shown}")).is_some()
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
    let (mut cx, is_unused) = made(LINK);
    is_unused.set(false);
    identity_moves(&mut cx);
    assert!(!shows(&cx, "code") && !shows(&cx, "copy"));
    assert!(cx.has_text("This invite is used up"), "{:?}", cx.texts());
    is_unused.set(true);
    cx.simulate_click("invites/device/button");
    cx.run_until_parked();
    assert!(shows(&cx, "code") && !shows(&cx, "used"));
}

#[test]
fn an_invite_used_in_time_never_says_that_it_ran_out() {
    let (mut cx, is_unused) = made(LINK);
    is_unused.set(false);
    identity_moves(&mut cx);
    time_is(&mut cx, ends(LONGEST));
    assert!(shows(&cx, "used") && !shows(&cx, "ran-out"));
}

#[test]
fn an_invite_works_for_three_days_unless_its_maker_chose_less() {
    let mut cx = opened("7", false, |cx| drop(made_by_maya(cx, LINK)));
    time_is(&mut cx, NOW);
    goes_to(&mut cx, "invites");
    let first = "Whoever uses it first comes in, so show it only to the person you invite.";
    let chosen = [
        (None, LONGEST, "3 Jan 2027 1:10 AM"),
        (Some("invites/device/lasts-0"), 60, "2:10 AM"),
        (
            Some("invites/device/lasts-1"),
            24 * 60,
            "1 Jan 2027 1:10 AM",
        ),
    ];
    for (press, minutes, until) in chosen {
        if let Some(choice) = press {
            tap(&mut cx, choice);
        }
        tap(&mut cx, "invites/device/button");
        let sent = cx.host().requests::<Submit<Identity>>();
        let key = KEY.to_vec();
        let kept = identity::Op::InviteFor { key, minutes };
        assert_eq!(sent.last(), Some(&kept));
        let says = format!("Works until {until}, once, for one device. {first}");
        assert!(cx.has_text(&says), "{says}: {:?}", cx.texts());
    }
}

#[test]
fn an_invite_nobody_used_in_time_takes_its_code_away_and_says_that_it_ran_out() {
    let (mut cx, _) = made(LINK);
    time_is(&mut cx, ends(LONGEST) - 1);
    assert!(
        shows(&cx, "code") && is_listed(&cx, 0x5a),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("Until 1:10 AM"), "{:?}", cx.texts());
    time_is(&mut cx, ends(LONGEST));
    for _ in 0..2 {
        assert!(!shows(&cx, "code") && !shows(&cx, "copy") && !shows(&cx, "used"));
        assert!(cx.has_text("This invite ran out"), "{:?}", cx.texts());
        assert!(!is_listed(&cx, 0x5a));
        identity_moves(&mut cx);
    }
    let none = "No other invite of yours stands unused.";
    assert!(cx.has_text(none), "{:?}", cx.texts());
}

#[test]
fn a_withdraw_of_ones_own_never_says_the_invite_was_used() {
    let (mut cx, is_unused) = made(LINK);
    cx.host().never::<Submit<Identity>>();
    cx.simulate_click("invites/device/withdraw");
    is_unused.set(false);
    identity_moves(&mut cx);
    assert!(shows(&cx, "code") && !shows(&cx, "used"));
}

#[test]
fn an_invite_withdrawn_is_listed_nowhere_from_its_answer_on() {
    let (mut cx, _) = made(LINK);
    cx.simulate_click("invites/device/withdraw");
    cx.run_until_parked();
    assert!(!shows(&cx, "code"), "{:?}", cx.texts());
    assert!(!is_listed(&cx, 0x6b) & is_listed(&cx, 0x5a));
}

#[test]
fn withdrawing_another_invite_brings_no_used_code_back() {
    let (mut cx, is_unused) = made(LINK);
    is_unused.set(false);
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
    assert!(!is_listed(&cx, 0x6b));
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
    let items = vec![unused([first; 32])];
    let rows = store::PageRows { items, next };
    Some(Ok(identity::Reply::UnusedInvites(rows)))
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
        made_by_maya(cx, LINK).set(false);
    });
    assert!(cx.has_text("Unused invites"), "{:?}", cx.texts());
    assert!(cx.has_text("Until 3 Jan 2027 1:10 AM"), "{:?}", cx.texts());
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
            identity::Query::UnusedInvites { page, .. } if page.after.is_none() => {
                invites_are(first.get(), Some(vec![1]))
            }
            identity::Query::UnusedInvites { .. } => invites_are(0x7b, None),
            _ => None,
        });
        cx.host().handle::<Query<Identity>>(answers);
    });
    assert!(is_listed(&cx, 0x5a) && !is_listed(&cx, 0x7b));
    tap(&mut cx, "invites/unused/more");
    assert!(is_listed(&cx, 0x5a) && is_listed(&cx, 0x7b));
    assert!(cx.find("invites/unused/more").is_none());
    standing.set(0x6c);
    identity_moves(&mut cx);
    assert!(is_listed(&cx, 0x6c) && is_listed(&cx, 0x7b));
    let why = "The node could not be reached.";
    cx.host().refuse::<Query<Identity>>("unavailable", why);
    identity_moves(&mut cx);
    assert!(is_listed(&cx, 0x6c) && cx.has_text(why));
    cx.host().never::<Query<Identity>>();
    cx.simulate_click("invites/unused/kept-retry");
    assert!(is_listed(&cx, 0x6c) && !cx.has_text(why));
}
