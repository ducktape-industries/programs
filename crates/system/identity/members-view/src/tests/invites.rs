//! The device invite: the whole link and its QR code stand on the card until used, withdrawn or out of time.
//! Only the public key and lifetime go to identity. Members lists the invites nobody used.
use super::own::*;
use super::*;
use abi::open::Open;
use std::cell::Cell;
use std::rc::Rc;
use validators_role::QueryPolicy;
use view::methods::{DeviceInvite, InviteDevice, ShareText};
use view::testing::laid::laid;

pub(super) const LINK: &str = "duck://#B7K2Q9";
pub(super) const LONG_LINK: &str = concat!(
    "duck://#EXAMPLE7B5R3JK6QWF9T2CSZ4KXM8H6VJP3M2QZ",
    "8J6L4X7CS5FR3W2P9VK8H7N6T2QD4Z3MG5Y6X8C9SRK2",
    "F3BQ6Y9VH4W7C2J5R8XP3KG9N2M7D4Z5T3VB8R6QJ2CS",
    "P7D2X9FM4V6N8KB3Z5WR7G2SC4H9QT6L8J3PX5END"
);
const OLDER_LINK: &str = "https://ducktape.industries/link/#DUCKTAPE-ACCESS:B7K2Q9";
const KEY: [u8; 32] = [0x6b; 32];
const OLDER: [u8; 32] = [0x5a; 32];
/// The chain's time as each is made, on 31 December 2026 at 1:10 AM.
const NOW: u64 = 1_798_679_400_000;
const MINUTE: u64 = 60_000;
const LONGEST: u32 = 3 * 24 * 60;

pub(super) fn read_by(cx: &TestAppContext, policy: QueryPolicy) {
    let mut network = validators_role::mock::Network::of([]);
    network.settings.queries = policy;
    cx.host()
        .handle::<Query<Validators>>(move |query| network.answer(query));
}

pub(super) fn publisher(cx: &TestAppContext, site: Option<&str>) {
    use profile_trait::{PUBLISHER, Reply, Value};
    let site = site.map(|site| Value::Text(site.to_owned()));
    cx.host()
        .handle::<Query<profile_trait::Asked>>(move |query| match query {
            profile_trait::Query::Entries { names } => {
                assert_eq!(names, [PUBLISHER]);
                Ok(Reply::Entries(vec![site.clone()]))
            }
            profile_trait::Query::Said { .. } => Err(Error::new(
                program::code::UNKNOWN_PROGRAM,
                "this network words nothing itself",
            )),
            other => panic!("Members asked of the network's profile {other:?}"),
        });
}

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

/// The host makes this one whenever it is asked for one.
pub(super) fn makes(cx: &TestAppContext, text: &str) {
    let text = text.to_owned();
    cx.host().handle::<InviteDevice>(move |_| {
        Ok(DeviceInvite {
            key: KEY.to_vec(),
            text: text.clone(),
        })
    });
}

#[test]
fn in_the_apps_frame_the_invite_stands_alone_and_done_leaves_the_frame() {
    use view::methods::{HostNavigate, Navigation};
    for touch in [false, true] {
        let mut is_unused = Rc::default();
        let mut cx = opened("", touch, |cx| is_unused = made_by_maya(cx, LINK));
        cx.simulate_event(view::wire::Event::InCard);
        goes_to(&mut cx, "invites");
        assert!(cx.find("invites/title").is_some());
        assert!(cx.find("invites/card").is_none());
        assert!(cx.find("invites/close").is_none());
        assert!(!is_listed(&cx, 0x5a));
        tap(&mut cx, "invites/device/button");
        assert!(shows(&cx, "code"));
        is_unused.set(false);
        identity_moves(&mut cx);
        tap(&mut cx, "invites/device/done");
        assert_eq!(
            cx.host().requests::<HostNavigate>().pop(),
            Some(Navigation::Done)
        );
    }
}

#[test]
fn only_the_press_sends_the_key_already_made_and_the_lifetime_chosen_then() {
    for touch in [false, true] {
        let mut cx = opened("invites", touch, |cx| {
            drop(made_by_maya(cx, LINK));
            cx.host().never::<InviteDevice>();
        });
        let button = "invites/device/button";
        assert_eq!(cx.interactivity(button).aria.disabled, Some(true));
        makes(&cx, LINK);
        cx.host().answer_held::<InviteDevice>();
        cx.run_until_parked();
        assert!(cx.host().requests::<Submit<Identity>>().is_empty());
        cx.host().never::<InviteDevice>();
        tap(&mut cx, "invites/device/lasts-0");
        tap(&mut cx, button);
        let kept = identity::Op::InviteFor {
            key: KEY.to_vec(),
            minutes: 60,
        };
        assert_eq!(cx.host().requests::<Submit<Identity>>(), [kept]);
        assert!(shows(&cx, "code"));
        assert!(cx.find(button).is_none());
        tap(&mut cx, "invites/device/another");
        assert_eq!(cx.host().requests::<Submit<Identity>>().len(), 1);
        assert_eq!(cx.interactivity(button).aria.disabled, Some(true));
    }
}

#[test]
fn making_an_invite_moves_no_choice_of_how_long_it_works() {
    for (touch, width) in [(false, 700.), (true, 390.)] {
        let mut cx = opened("invites", touch, |cx| drop(made_by_maya(cx, LINK)));
        let choices = |cx: &TestAppContext| {
            let maker = cx.find("invites/device/make").expect("the maker");
            let laid = laid(maker, cx.styles(), width);
            laid.place("invites/device/lasts/choice")
                .expect("the choices")
        };
        let before = choices(&cx);
        cx.host().never::<Submit<Identity>>();
        tap(&mut cx, "invites/device/button");
        assert!(!shows(&cx, "code"));
        assert_eq!(choices(&cx), before);
        let hour = |cx: &TestAppContext| cx.interactivity("invites/device/lasts-0").aria.toggled;
        let unpicked = hour(&cx);
        tap(&mut cx, "invites/device/lasts-0");
        assert_eq!(hour(&cx), unpicked);
    }
}

#[test]
fn the_invite_being_made_is_not_listed_before_its_card_stands() {
    let mut cx = opened("invites", false, |cx| drop(made_by_maya(cx, LINK)));
    cx.host().never::<Submit<Identity>>();
    tap(&mut cx, "invites/device/button");
    assert!(!shows(&cx, "code"));
    assert!(!is_listed(&cx, 0x6b));
    assert!(is_listed(&cx, 0x5a));
}

#[test]
fn under_a_finger_the_copy_stands_in_the_middle_as_wide_as_its_words() {
    let mut cx = opened("invites", true, |cx| {
        cx.host().is_older_than::<ShareText>();
        drop(made_by_maya(cx, LINK));
    });
    tap(&mut cx, "invites/device/button");
    let made = cx.find("invites/device/made").expect("the invite made");
    let card = laid(made, cx.styles(), 390.);
    let reading = card
        .place("invites/device/reading")
        .expect("what they read");
    let download = card
        .place("invites/device/download")
        .expect("where to get the app");
    let code = card.place("invites/device/code").expect("its code");
    let copy = card.place("invites/device/copy").expect("its copy");
    assert!(reading.bottom <= download.top);
    assert!(download.bottom <= code.top);
    assert!(copy.left > 80. && copy.right < 310., "{copy:?}");
    assert!(!shows(&cx, "share"));
}

#[test]
fn trying_the_address_again_does_not_send_an_invite() {
    let mut cx = opened("invites", false, |cx| {
        cx.host()
            .refuse::<InviteDevice>("unavailable", "The address is not available.");
    });
    assert!(cx.find("invites/device/prepare-refused").is_some());
    makes(&cx, LINK);
    tap(&mut cx, "invites/device/prepare-retry");
    assert!(cx.find("invites/device/prepare-refused").is_none());
    assert!(cx.host().requests::<Submit<Identity>>().is_empty());
    assert_ne!(
        cx.interactivity("invites/device/button").aria.disabled,
        Some(true)
    );
}

#[test]
fn declining_makes_no_invite_and_the_next_press_uses_a_fresh_key() {
    let mut cx = opened("invites", false, |_| {});
    let host = cx.host();
    host.refuse::<Submit<Identity>>(view::methods::refusal::CONSENT_REFUSED, "Declined");
    host.handle::<InviteDevice>(|_| {
        Ok(DeviceInvite {
            key: OLDER.to_vec(),
            text: OLDER_LINK.into(),
        })
    });
    tap(&mut cx, "invites/device/button");
    assert!(!shows(&cx, "code"));
    assert!(!cx.texts().iter().any(|text| text.contains("Declined")));
    host.never::<Submit<Identity>>();
    tap(&mut cx, "invites/device/button");
    let keys = [KEY, OLDER].map(|key| identity::Op::InviteFor {
        key: key.to_vec(),
        minutes: LONGEST,
    });
    assert_eq!(host.requests::<Submit<Identity>>(), keys);
}

#[test]
fn an_invite_that_another_device_approves_shows_here_once_identity_keeps_it() {
    let waits = "It waits for you in Approvals on your other device.";
    let says_so = |cx: &TestAppContext| cx.texts().iter().any(|text| text.starts_with(waits));
    for touch in [false, true] {
        let mut is_kept = Rc::default();
        let mut cx = opened("invites", touch, |cx| {
            is_kept = made_by_maya(cx, LINK);
            is_kept.set(false);
        });
        let host = cx.host();
        host.refuse::<Submit<Identity>>(view::methods::refusal::ASKED_ELSEWHERE, waits);
        tap(&mut cx, "invites/device/button");
        assert!(says_so(&cx), "{:?}", cx.texts());
        assert!(!cx.has_text(LINK));
        assert!(!shows(&cx, "code"));
        tap(&mut cx, "invites/device/new");
        assert!(!says_so(&cx), "declined there, another is asked for");
        tap(&mut cx, "invites/device/button");
        assert_eq!(host.requests::<Submit<Identity>>().len(), 2);

        is_kept.set(true);
        identity_moves(&mut cx);
        assert!(!says_so(&cx), "{:?}", cx.texts());
        assert!(cx.has_text(LINK));
        assert!(shows(&cx, "code"));
        assert!(!is_listed(&cx, 0x6b));
        host.handle::<ClipboardWrite>(|_| Ok(()));
        tap(&mut cx, "invites/device/copy");
        assert_eq!(host.requests::<ClipboardWrite>(), [LINK]);
    }
}

/// Maya made an older invite, and the one this makes, which is unused for as long as the cell says.
pub(super) fn made_by_maya(cx: &TestAppContext, text: &str) -> Rc<Cell<bool>> {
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

fn made(text: &str) -> (TestAppContext, Rc<Cell<bool>>) {
    made_on(text, false)
}

fn made_on(text: &str, touch: bool) -> (TestAppContext, Rc<Cell<bool>>) {
    let mut is_unused = Rc::default();
    let mut cx = opened("invites", touch, |cx| is_unused = made_by_maya(cx, text));
    tap(&mut cx, "invites/device/button");
    (cx, is_unused)
}

fn is_listed(cx: &TestAppContext, first: u8) -> bool {
    let shown = format!("{first:02x}").repeat(32);
    cx.find(&format!("invites/unused/{shown}")).is_some()
}

fn named(cx: &TestAppContext, id: &str) -> String {
    let label = cx.interactivity(id).aria.label.clone();
    label.map(|label| label.to_string()).unwrap_or_default()
}

fn place_of(cx: &TestAppContext, words: &str) -> Option<usize> {
    cx.texts().iter().position(|text| text == words)
}

fn shows(cx: &TestAppContext, id: &str) -> bool {
    cx.find(&format!("invites/device/{id}")).is_some()
}

#[test]
fn the_phone_gets_the_whole_invite_only_on_share_and_says_nothing_about_delivery() {
    let share = "invites/device/share";
    for text in [
        LINK,
        OLDER_LINK,
        "https://private.example/path?ticket=sample#part",
        "duck-device-invite:example",
    ] {
        let mut cx = opened("", true, |cx| drop(made_by_maya(cx, text)));
        cx.simulate_event(view::wire::Event::InCard);
        goes_to(&mut cx, "invites");
        tap(&mut cx, "invites/device/button");
        assert_eq!(named(&cx, share), "Share invite");
        assert!(cx.has_text(text));
        let made = cx.find("invites/device/made").expect("the invite made");
        let card = laid(made, cx.styles(), 390.);
        let copy = card.place("invites/device/copy").unwrap();
        let offer = card.place(share).unwrap();
        assert!(
            copy.right <= offer.left && offer.right < 390.,
            "{copy:?} {offer:?}"
        );
        assert!(cx.host().requests::<ShareText>().is_empty());
        cx.host().handle::<ShareText>(|_| Ok(()));
        tap(&mut cx, share);
        assert!(cx.answers().is_empty());
        assert!(cx.host().requests::<ClipboardWrite>().is_empty());
        cx.host().handle::<ClipboardWrite>(|_| Ok(()));
        tap(&mut cx, "invites/device/copy");
        assert_eq!(cx.host().requests::<ShareText>(), [text]);
        assert_eq!(cx.host().requests::<ClipboardWrite>(), [text]);
        assert_eq!(cx.answers(), [(1, "Copied")]);
        cx.host()
            .refuse::<ShareText>("needs_gesture", "Press again.");
        tap(&mut cx, share);
        assert!(cx.has_text("Couldn’t open sharing."));
    }
}

#[test]
fn an_invite_link_stands_whole_with_its_code_and_is_copied_as_it_is() {
    for link in [
        LINK,
        OLDER_LINK,
        "https://private.example/path?ticket=sample#part",
        "other://example.org/invite#part",
    ] {
        let (mut cx, _) = made(link);
        assert!(!shows(&cx, "share"));
        assert!(shows(&cx, "code"), "{:?}", cx.texts());
        assert!(!shows(&cx, "text"));
        assert!(cx.has_text(link));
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
fn the_link_wraps_above_copy_and_scrolls_inside_its_box_even_without_a_qr_code() {
    let too_long = format!("https://example.org/{}", "a".repeat(5000));
    for (touch, width) in [(false, 520.), (true, 390.)] {
        for (link, fits) in [(LONG_LINK, true), (too_long.as_str(), false)] {
            let (mut cx, _) = made_on(link, touch);
            assert_eq!(shows(&cx, "code"), fits);
            let card = laid(cx.find("invites").unwrap(), cx.styles(), width);
            let panel = card.place("invites/device/link").unwrap();
            let copy = card.place("invites/device/copy").unwrap();
            let words = card.said().into_iter().find(|s| s.says == link).unwrap();
            assert!(panel.left > 0. && panel.right < width);
            assert!(words.drawn.left >= panel.left && words.drawn.right <= panel.right);
            assert!(words.drawn.height() > view::testing::laid::LETTER);
            assert_eq!(words.drawn.bottom <= panel.bottom, fits);
            assert!(panel.bottom <= copy.top);
            assert_eq!(
                cx.style("invites/device/link").overflow.y,
                Some(view::wire::gpui::Overflow::Scroll)
            );
            assert_eq!(named(&cx, "invites/device/copy"), "Copy invite link");
            cx.host().handle::<ClipboardWrite>(|_| Ok(()));
            tap(&mut cx, "invites/device/copy");
            assert_eq!(cx.host().requests::<ClipboardWrite>(), [link]);
            assert_eq!(cx.answers(), [(1, "Copied")]);
        }
    }
}

#[test]
fn the_invite_just_made_says_until_when_then_whom_it_lets_in_then_how_to_send_it() {
    for touch in [false, true] {
        let mut cx = opened("invites", touch, |cx| {
            drop(made_by_maya(cx, LINK));
            publisher(cx, Some("https://apps.example.org/team"));
        });
        let make = "invites/device/button";
        assert_eq!(named(&cx, make), "Make invite");
        assert!(cx.has_text(say!(new_members_can_read)));
        tap(&mut cx, make);
        assert!(cx.has_text(say!(invite_someone_else)));
        assert_eq!(named(&cx, "invites/device/copy"), "Copy invite link");
        assert_eq!(named(&cx, "invites/device/withdraw"), "Withdraw invite");
        let in_order = [
            "Works until 3 Jan 2027 1:10 AM · one device, once",
            say!(whoever_uses_it_first_comes_in),
            say!(new_members_can_read),
            "Get the app: https://apps.example.org/team/download",
            say!(copy_invite_link),
        ];
        let places = in_order.map(|words| place_of(&cx, words));
        assert!(places.iter().all(Option::is_some), "{:?}", cx.texts());
        assert!(places.is_sorted(), "{places:?}: {:?}", cx.texts());
    }
}

#[test]
fn the_card_follows_who_can_already_read_and_where_people_get_the_app() {
    let (mut cx, _) = made(LINK);
    assert!(cx.has_text("Get the app: https://ducktape.industries/download"));
    for policy in [QueryPolicy::Signed, QueryPolicy::Closed, QueryPolicy::Open] {
        read_by(&cx, policy);
        cx.host().stand::<Validators>().moved();
        cx.run_until_parked();
        assert_eq!(shows(&cx, "reading"), policy == QueryPolicy::Closed);
        assert!(shows(&cx, "download"));
    }
    publisher(&cx, Some("https://apps.example.org"));
    cx.host().stand::<profile_trait::Asked>().moved();
    cx.run_until_parked();
    assert!(cx.has_text("Get the app: https://apps.example.org/download"));
    cx.host()
        .refuse::<Query<Validators>>("unavailable", "no settings");
    cx.host().stand::<Validators>().moved();
    cx.run_until_parked();
    assert!(shows(&cx, "reading"));
}

#[test]
fn an_end_says_its_year_only_where_that_is_another() {
    let mut cx = opened("7", false, |cx| drop(made_by_maya(cx, LINK)));
    for (now, says) in [
        (NOW, "Until 3 Jan 2027"),
        (NOW + 24 * 60 * MINUTE, "Until 3 Jan"),
    ] {
        time_is(&mut cx, now);
        goes_to(&mut cx, "");
        assert!(cx.has_text(says), "{says}: {:?}", cx.texts());
        goes_to(&mut cx, "7");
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
        let says = "Make invites in the Ducktape app on a phone or a computer.";
        assert!(cx.has_text(says), "{:?}", cx.texts());
        assert!(cx.find("invites/unused/label").is_none());
    }
}

#[test]
fn an_older_hosts_text_stands_as_itself() {
    let (cx, _) = made("duck-device-invite:example");
    assert!(shows(&cx, "text") && !shows(&cx, "code"));
    assert!(cx.has_text("duck-device-invite:example"));
    assert!(shows(&cx, "reading") && shows(&cx, "download"));
    assert_eq!(named(&cx, "invites/device/copy"), "Copy invite");
}

#[test]
fn the_phone_no_longer_offers_to_share_an_invite_that_has_ended_or_is_being_withdrawn() {
    let (mut cx, is_unused) = made_on(LINK, true);
    assert!(shows(&cx, "share"));
    is_unused.set(false);
    identity_moves(&mut cx);
    assert!(!shows(&cx, "share"));

    let (mut cx, _) = made_on(LINK, true);
    time_is(&mut cx, ends(LONGEST));
    assert!(!shows(&cx, "share"));

    let (mut cx, _) = made_on(LINK, true);
    cx.host().never::<Submit<Identity>>();
    tap(&mut cx, "invites/device/withdraw");
    for id in ["invites/device/copy", "invites/device/share"] {
        assert_eq!(cx.interactivity(id).aria.disabled, Some(true));
    }
}

#[test]
fn an_invite_used_up_takes_its_code_away_and_the_next_one_shows_its_own() {
    let (mut cx, is_unused) = made(LINK);
    is_unused.set(false);
    identity_moves(&mut cx);
    assert!(!shows(&cx, "code") && !shows(&cx, "copy"));
    assert!(!cx.has_text(LINK));
    assert!(cx.has_text("This invite is used up"), "{:?}", cx.texts());
    assert!(cx.has_text(say!(invited_by_you)), "{:?}", cx.texts());
    tap(&mut cx, "invites/device/another");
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
    let chosen = [
        (None, LONGEST, "3 Jan 2027 1:10 AM"),
        (Some("invites/device/lasts-0"), 60, "today 2:10 AM"),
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
        let says = format!("Works until {until} · one device, once");
        assert!(cx.has_text(&says), "{says}: {:?}", cx.texts());
        tap(&mut cx, "invites/device/another");
        assert!(!shows(&cx, "code"));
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
    for says in ["Until 3 Jan", "Until today"] {
        assert_eq!(cx.has_text(says), says == "Until today", "{:?}", cx.texts());
    }
    assert!(cx.has_text("1:10 AM"), "{:?}", cx.texts());
    time_is(&mut cx, ends(LONGEST));
    for _ in 0..2 {
        assert!(!shows(&cx, "code") && !shows(&cx, "copy") && !shows(&cx, "used"));
        assert!(cx.has_text("This invite ran out"), "{:?}", cx.texts());
        assert!(!is_listed(&cx, 0x5a));
        identity_moves(&mut cx);
    }
    assert!(
        cx.find("invites/unused/label").is_none(),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_withdraw_of_ones_own_never_says_the_invite_was_used() {
    let (mut cx, is_unused) = made(LINK);
    cx.host().never::<Submit<Identity>>();
    cx.simulate_click("invites/device/withdraw");
    is_unused.set(false);
    identity_moves(&mut cx);
    assert!(shows(&cx, "code") && !shows(&cx, "used"));
    let copy = &cx.interactivity("invites/device/copy").aria;
    assert_eq!(copy.disabled, Some(true), "nobody sends one that ends");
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
    tap(&mut cx, "invites/device/done");
    cx.host().never::<Submit<Identity>>();
    let withdraw = &format!("invites/unused/{}/withdraw", "5a".repeat(32));
    cx.simulate_click(withdraw);
    cx.run_until_parked();
    assert!(cx.interactivity(withdraw).aria.busy);
    assert!(!shows(&cx, "used") && !shows(&cx, "code"));
}

#[test]
fn the_invite_shown_as_a_code_is_no_row_and_a_withdraw_turns_only_where_it_was_pressed() {
    let (mut cx, _) = made(LINK);
    assert!(!is_listed(&cx, 0x6b));
    tap(&mut cx, "invites/close");
    assert!(is_listed(&cx, 0x6b));
    let withdraw = &format!("invites/unused/{}/withdraw", "5a".repeat(32));
    cx.host().never::<Submit<Identity>>();
    cx.simulate_click(withdraw);
    cx.run_until_parked();
    assert!(cx.interactivity(withdraw).aria.busy);
    let other = &format!("invites/unused/{}/withdraw", "6b".repeat(32));
    let aria = &cx.interactivity(other).aria;
    assert!(!aria.busy & (aria.disabled == Some(true)), "{other}");
}

#[test]
fn a_refused_withdraw_is_said_where_it_was_pressed() {
    let (mut cx, _) = made(LINK);
    cx.host()
        .refuse::<Submit<Identity>>("unauthorized", "Only its maker withdraws it.");
    let said = |cx: &TestAppContext| {
        ["device", "unused"].map(|part| cx.find(&format!("invites/{part}/refused")).is_some())
    };
    tap(&mut cx, "invites/device/withdraw");
    assert_eq!(said(&cx), [true, false]);
    tap(&mut cx, "invites/close");
    tap(
        &mut cx,
        &format!("invites/unused/{}/withdraw", "5a".repeat(32)),
    );
    assert_eq!(said(&cx), [false, true]);
}

fn invites_are(first: u8, next: Option<Vec<u8>>) -> Option<Result<identity::Reply, Error>> {
    let items = vec![unused([first; 32])];
    let rows = store::PageRows { items, next };
    Some(Ok(identity::Reply::UnusedInvites(rows)))
}

#[test]
fn the_card_closes_without_an_invite_and_reopens_with_no_old_code() {
    for touch in [false, true] {
        let mut cx = opened("invites", touch, |cx| drop(made_by_maya(cx, LINK)));
        assert!(cx.find("invites/computer/add").is_none());
        cx.assert_fitted_sheet("invites/card");
        cx.simulate_dismiss("invites/card");
        cx.run_until_parked();
        assert!(cx.find("invites").is_none());
        assert!(cx.host().requests::<Submit<Identity>>().is_empty());
        goes_to(&mut cx, "invites");
        tap(&mut cx, "invites/device/button");
        assert!(shows(&cx, "code"));
        tap(&mut cx, "invites/close");
        assert!(is_listed(&cx, 0x6b));
        goes_to(&mut cx, "invites");
        assert!(shows(&cx, "button") && !shows(&cx, "code"));
    }
}

#[test]
fn changing_the_reader_drops_both_the_code_and_the_previous_readers_list() {
    for touch in [false, true] {
        let mut cx = opened("invites", touch, |cx| drop(made_by_maya(cx, LINK)));
        tap(&mut cx, "invites/device/button");
        assert!(shows(&cx, "code") && is_listed(&cx, 0x5a));
        cx.host().handle::<Query<Identity>>(in_town(|_| None));
        cx.host().stream::<HostSession>().send(Session {
            signer: "ef".into(),
            account: Some(OTTO),
            chain_id: "garage#0a1b2c3d".into(),
            endpoint: "http://127.0.0.1:19001".into(),
            ..Session::default()
        });
        cx.run_until_parked();
        assert!(shows(&cx, "button") && !shows(&cx, "code"));
        assert!(!is_listed(&cx, 0x5a) && !is_listed(&cx, 0x6b));
        assert!(
            cx.host()
                .requests::<Query<Identity>>()
                .iter()
                .any(|ask| { matches!(ask, identity::Query::UnusedInvites { maker: OTTO, .. }) })
        );
    }
}

#[test]
fn a_late_answer_can_neither_fill_a_new_card_nor_hide_the_unused_invite() {
    for touch in [false, true] {
        let mut cx = opened("invites", touch, |cx| drop(made_by_maya(cx, LINK)));
        cx.host().never::<Submit<Identity>>();
        tap(&mut cx, "invites/device/button");
        tap(&mut cx, "invites/close");
        goes_to(&mut cx, "invites");
        cx.host()
            .handle::<Submit<Identity>>(|op| Ok(view::testing::applied(kept(&op))));
        cx.host().answer_held::<Submit<Identity>>();
        cx.run_until_parked();
        assert!(shows(&cx, "button") && !shows(&cx, "code"));
        assert!(is_listed(&cx, 0x6b));
    }
}

#[test]
fn a_copy_error_from_a_closed_card_does_not_follow_the_next_invite() {
    let (mut cx, _) = made(LINK);
    cx.host().never::<ClipboardWrite>();
    tap(&mut cx, "invites/device/copy");
    tap(&mut cx, "invites/close");
    goes_to(&mut cx, "invites");
    tap(&mut cx, "invites/device/button");
    cx.host()
        .refuse::<ClipboardWrite>("unavailable", "Clipboard unavailable.");
    cx.host().answer_held::<ClipboardWrite>();
    cx.run_until_parked();
    assert!(shows(&cx, "code") && !shows(&cx, "hand-refused"));
}

#[test]
fn two_invites_with_the_same_first_bytes_can_each_be_withdrawn() {
    let mut other = OLDER;
    other[31] = 0xff;
    for touch in [false, true] {
        let mut cx = opened("", touch, |cx| {
            let answers = in_town(move |asked| match asked {
                identity::Query::UnusedInvites { maker: MAYA, .. } => {
                    let rows = page(vec![unused(OLDER), unused(other)]);
                    Some(Ok(identity::Reply::UnusedInvites(rows.into())))
                }
                _ => None,
            });
            cx.host().handle::<Query<Identity>>(answers);
        });
        let id = format!("invites/unused/{}ff/withdraw", "5a".repeat(31));
        tap(&mut cx, &id);
        assert!(is_listed(&cx, 0x5a) && cx.find(&id).is_none());
        tap(
            &mut cx,
            &format!("invites/unused/{}/withdraw", "5a".repeat(32)),
        );
        let sent = cx.host().requests::<Submit<Identity>>();
        assert_eq!(
            sent,
            [other, OLDER].map(|key| identity::Op::WithdrawInvite { key: key.to_vec() })
        );
        assert!(cx.find("invites/unused/label").is_none());
    }
}

#[test]
fn only_the_unfiltered_roster_shows_invites_and_it_prepares_no_link() {
    for touch in [false, true] {
        let mut cx = opened("", touch, |cx| drop(made_by_maya(cx, LINK)));
        assert!(is_listed(&cx, 0x5a));
        tap(&mut cx, "members-chip-1");
        assert!(!is_listed(&cx, 0x5a));
        tap(&mut cx, "members-chip-0");
        assert!(is_listed(&cx, 0x5a));
        assert!(cx.host().requests::<InviteDevice>().is_empty());
    }
}

#[test]
fn an_invite_made_before_is_withdrawn_by_its_key() {
    let mut cx = opened("", false, |cx| {
        made_by_maya(cx, LINK).set(false);
    });
    assert!(cx.has_text(say!(invited_by_you)), "{:?}", cx.texts());
    assert!(cx.has_text("Until 3 Jan 2027"), "{:?}", cx.texts());
    let withdraw = &format!("invites/unused/{}/withdraw", "5a".repeat(32));
    tap(&mut cx, withdraw);
    let key = OLDER.to_vec();
    let sent = cx.host().requests::<Submit<Identity>>();
    assert_eq!(sent, [identity::Op::WithdrawInvite { key }]);
    assert!(
        cx.find("invites/unused/label").is_none(),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn an_invite_can_be_withdrawn_even_if_the_accounts_were_refused() {
    for touch in [false, true] {
        let mut cx = opened("", touch, |cx| {
            let answers = in_town(|query| match query {
                identity::Query::UnusedInvites { .. } => invites_are(0x5a, None),
                identity::Query::Find {
                    which: Which::Of(_),
                    ..
                } => Some(Err(Error::new("unavailable", "No roster."))),
                _ => None,
            });
            cx.host().handle::<Query<Identity>>(answers);
        });
        assert!(cx.find("members-retry").is_some());
        tap(
            &mut cx,
            &format!("invites/unused/{}/withdraw", abi::hex(&OLDER)),
        );
        let sent = cx.host().requests::<Submit<Identity>>();
        assert_eq!(
            sent,
            [identity::Op::WithdrawInvite {
                key: OLDER.to_vec()
            }]
        );
        assert!(!is_listed(&cx, 0x5a));
        assert!(cx.find("members-retry").is_some());
    }
}

#[test]
fn either_part_of_the_roster_can_be_read_and_tried_again_without_the_other() {
    for touch in [false, true] {
        for missing in ["members", "invites/unused"] {
            let mut cx = opened("", touch, |cx| {
                let answers = in_town(move |query| {
                    let part = match query {
                        identity::Query::UnusedInvites { .. } => "invites/unused",
                        identity::Query::Find {
                            which: Which::Of(_),
                            ..
                        } => "members",
                        _ => return None,
                    };
                    match part {
                        part if part == missing => {
                            Some(Err(Error::new("unavailable", "Not available.")))
                        }
                        "invites/unused" => invites_are(0x5a, None),
                        _ => None,
                    }
                });
                cx.host().handle::<Query<Identity>>(answers);
            });
            assert_eq!(is_listed(&cx, 0x5a), missing == "members");
            assert_eq!(
                cx.find("members-row-7").is_some(),
                missing == "invites/unused"
            );
            made_by_maya(&cx, LINK).set(false);
            let retry = format!("{missing}-retry");
            tap(&mut cx, &retry);
            assert!(is_listed(&cx, 0x5a));
            assert!(cx.find("members-row-7").is_some());
            assert!(cx.find(&retry).is_none());
        }
    }
}

#[test]
fn invites_made_elsewhere_are_listed_in_members_and_more_adds_to_them() {
    let standing = Rc::new(Cell::new(0x5a));
    let first = standing.clone();
    let mut cx = opened("", false, |cx| {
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
