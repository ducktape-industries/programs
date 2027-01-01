//! The network page on a phone and a computer: who can take which way in, and where a press leads.
use view::methods::{HostPages, HostShow, HostTitle, LinkPlace, Place, WatchHostPages};
use view::wire;

use super::host::*;

#[test]
fn the_link_an_invite_and_another_device_each_do_something_different() {
    for touch in [false, true] {
        let mut cx = settings(Net {
            touch,
            ..Net::default()
        });
        if touch {
            let heading = cx.interactivity("network-page-heading");
            let motion = heading
                .motion
                .as_ref()
                .expect("the title comes in with the scroll");
            let follows = motion.follows.as_ref().expect("follows the page");
            let scroll = follows.scroll.as_ref().expect("the network page scrolls");
            assert!(scroll.from_pose);
        }
        press(&mut cx, "network-invite");
        assert_eq!(
            cx.host().visited(LinkPlace::Card),
            ["duck://wasabi-725bcad1/identity/invites"]
        );
        for (button, link) in [
            ("network-to-members", "duck://wasabi-725bcad1/identity"),
            ("network-nodes", "duck://wasabi-725bcad1/halo"),
        ] {
            press(&mut cx, button);
            assert_eq!(visited(&cx), link);
        }
        reads(
            &cx,
            &[if touch {
                "On this phone"
            } else {
                "On this computer"
            }],
        );
        press(&mut cx, "network-add-device");
        press(&mut cx, "network-here");
        assert_eq!(
            cx.host().requests::<HostShow>(),
            [Place::AddDevice, Place::Page("networks".into())]
        );
        cx.host()
            .stream::<WatchHostPages>()
            .send(HostPages::default());
        cx.run_until_parked();
        has_none(&cx, &["network-here"]);
        assert!(sent(&cx).is_empty());
    }
}

#[test]
fn the_network_page_s_window_is_named_after_the_network_and_the_votes_is_not() {
    let mut cx = settings(Net::default());
    let named = |said: Vec<String>| said.last().cloned().unwrap_or_default();
    assert_eq!(named(cx.host().requests::<HostTitle>()), "wasabi");
    press(&mut cx, "network-to-votes");
    assert_eq!(named(cx.host().requests::<HostTitle>()), "");
    press(&mut cx, "network-to-settings");
    assert_eq!(named(cx.host().requests::<HostTitle>()), "wasabi");
}

#[test]
fn the_two_ways_in_take_an_account_and_a_device_needs_an_app_that_can_add_it() {
    let cx = settings(Net {
        account: None,
        ..Net::default()
    });
    has_none(&cx, &["network-add-device", "network-invite", "logo"]);
    reads(&cx, &["Members", "Computers"]);
    assert!(!cx.has_text(say!(yours_and_invited_still_get_in)));
    let mut cx = settings(Net {
        before_add_device: true,
        ..Net::default()
    });
    has_none(&cx, &["network-add-device"]);
    press(&mut cx, "network-invite");
    assert_eq!(
        cx.host().visited(LinkPlace::Here),
        ["duck://wasabi-725bcad1/identity/invites"]
    );
    assert!(cx.host().visited(LinkPlace::Card).is_empty());
}

#[test]
fn the_profile_opens_for_everyone_and_only_its_screen_knows_who_can_edit() {
    let cx = settings(Net::default());
    reads(&cx, &[say!(no_intro)]);
    has_none(&cx, &["logo"]);
    let mut cx = settings(Net {
        keepers: KEEPERS,
        account: None,
        ..Net::default()
    });
    reads(&cx, &["A club for cooks", "Logo and introduction"]);
    cx.host().fills(profile_trait::NAME, None);
    cx.run_until_parked();
    reads(&cx, &[say!(no_intro)]);
    has_none(&cx, &["logo"]);
    assert!(!cx.has_text("A club for cooks"));
    let cx = open(Net {
        route: Some("settings/logo".into()),
        keepers: KEEPERS,
        account: None,
        ..Net::default()
    });
    let Some(wire::Node::Embed { link, .. }) = cx.find("network-logo") else {
        panic!("an old link still opens the profile: {:?}", cx.texts());
    };
    assert!(link.ends_with("/@acme/profile"));
    let cx = open(Net {
        route: Some("settings/logo".into()),
        ..Net::default()
    });
    reads(&cx, &[say!(no_program_for_this)]);
    has_none(&cx, &["network-logo"]);
}

#[test]
fn a_missing_total_is_not_zero_and_a_refused_introduction_is_not_an_empty_one() {
    let cx = settings(Net {
        keepers: KEEPERS,
        people: None,
        profile_readable: false,
        ..Net::default()
    });
    assert_eq!(
        cx.interactivity("network-to-members").aria.label.as_deref(),
        Some("Members. Not known")
    );
    reads(&cx, &[say!(intro_unread), "Logo and introduction"]);
    assert!(!cx.has_text(say!(no_intro)));
}
