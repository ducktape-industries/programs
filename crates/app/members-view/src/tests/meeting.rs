//! Invites on a network that names no server to lead a device in: whom an invite brings in there, one
//! that brings nobody, the way to where a server is named, and the usual page once one is.
use super::own::*;
use super::*;

use abi::reason::INVALID_INPUT;
use ducklink::{Brings, Computer, Lets, NetworkLink};
use halo_role::{Contract as Halo, Coordinator, Coordinators};
use view::methods::{ClipboardWrite, DeviceInvite, InviteDevice, LinkVisit};

pub(super) const RELAY: &str = "relay.example.org:9100";
const ELSEWHERE: &str = "From anywhere else";
const USUAL: &str = "Invite a person or a device";
const NEARBY: &str = "For someone new, or another phone or computer of yours. It has to be on the same Wi-Fi as garage's computer, or on a private network with it, such as Tailscale.";
const STRAY: &str = "The invite doesn't say where garage's computer is. Update Ducktape here and on that computer, then make another one.";
const CODE: &str = "invites/device/code";
const NAME: &str = "meeting/name";
const MAKE: &str = "invites/device/button";

pub(super) fn server(at: &str) -> Coordinator {
    Coordinator {
        key: vec![0x74; 32],
        at: at.to_owned(),
    }
}

pub(super) fn names(cx: &TestAppContext, list: Vec<Coordinator>) {
    cx.host().handle::<Query<Halo>>(move |asked| match asked {
        halo_role::Query::Coordinators => Ok(halo_role::Reply::Coordinators(Coordinators {
            sequence: 1,
            list: list.clone(),
        })),
        asked => panic!("unexpected query: {asked:?}"),
    });
}

fn invites(asked: &identity::Query) -> Option<Result<identity::Reply, Error>> {
    use identity::{Query as Ask, Reply};
    Some(Ok(match asked {
        Ask::UnusedInvite { .. } => Reply::UnusedInvite(Some(invites::unused([0x6b; 32]))),
        Ask::UnusedInvites { .. } => {
            Reply::UnusedInvites(page(vec![invites::unused([0x5a; 32])]).into())
        }
        _ => return None,
    }))
}

/// An invite of a network that no server finds, which names a computer of it.
fn says_where() -> String {
    let link = NetworkLink {
        network: "garage-0a1b2c3d".parse().unwrap(),
        brings: Some(Brings {
            lets: Lets::Invited([3; 32]),
            genesis: [0; 32],
            set: [0; 16],
            introducers: Vec::new(),
            computers: vec![Computer {
                key: vec![8; 32],
                at: vec!["192.168.0.7:9100".into()],
            }],
        }),
    };
    link.to_string()
}

fn makes_invites(cx: &TestAppContext, text: String) {
    cx.host().handle::<InviteDevice>(move |_| {
        Ok(DeviceInvite {
            key: vec![0x6b; 32],
            text: text.clone(),
        })
    });
}

/// Invites where no server is named, once `prepares` had the host too.
fn invites_where(touch: bool, prepares: impl FnOnce(&TestAppContext)) -> TestAppContext {
    opened("invites", touch, |cx| {
        names(cx, Vec::new());
        cx.host().handle::<Query<Identity>>(in_town(invites));
        makes_invites(cx, says_where());
        cx.host().handle::<LinkVisit>(|_| Ok(()));
        prepares(cx);
    })
}

fn reads(cx: &TestAppContext, lines: &[&str]) {
    for line in lines {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
}

fn is_the_usual_page(cx: &TestAppContext) {
    reads(cx, &[USUAL]);
    for gone in [ELSEWHERE, NEARBY] {
        assert!(!cx.has_text(gone), "{gone}: {:?}", cx.texts());
    }
}

fn a_server_is_named(cx: &mut TestAppContext) {
    names(cx, vec![server(RELAY)]);
    cx.host().landed();
    cx.run_until_parked();
}

#[test]
fn whom_an_invite_brings_in_and_what_brings_in_the_others_is_said_before_it_is_made() {
    for touch in [false, true] {
        let mut cx = invites_where(touch, |_| {});
        reads(
            &cx,
            &[
                USUAL,
                NEARBY,
                ELSEWHERE,
                "A small server has to introduce a new device to one of garage's computers. garage names no such server yet.",
                "Name a server",
            ],
        );
        tap(&mut cx, NAME);
        let visits = cx.host().requests::<LinkVisit>();
        let link = &visits.last().expect("a link was opened").link;
        assert_eq!(link, "duck://garage-0a1b2c3d/halo/meet");
        a_server_is_named(&mut cx);
        is_the_usual_page(&cx);
    }
}

#[test]
fn naming_a_server_before_the_first_press_replaces_the_unsent_link_only() {
    for touch in [false, true] {
        for before in [says_where(), "duck://#OLD".into()] {
            let mut cx = invites_where(touch, |cx| makes_invites(cx, before));
            let host = cx.host();
            host.handle::<ClipboardWrite>(|_| Ok(()));
            host.never::<InviteDevice>();
            a_server_is_named(&mut cx);
            assert_eq!(cx.interactivity(MAKE).aria.disabled, Some(true));
            invites::makes(&cx, invites::LINK);
            host.answer_held::<InviteDevice>();
            cx.run_until_parked();
            assert!(host.requests::<Submit<Identity>>().is_empty());
            a_server_is_named(&mut cx);
            assert_eq!(host.requests::<InviteDevice>().len(), 2);
            tap(&mut cx, MAKE);
            tap(&mut cx, "invites/device/copy");
            assert_eq!(host.requests::<ClipboardWrite>(), [invites::LINK]);
            assert_eq!(host.requests::<Submit<Identity>>().len(), 1);
        }
    }
}

#[test]
fn an_invite_that_says_where_a_computer_is_stands_before_and_after_a_server_is_named() {
    let mut cx = invites_where(false, |_| {});
    tap(&mut cx, MAKE);
    for _ in 0..2 {
        assert!(cx.find(CODE).is_some(), "{:?}", cx.texts());
        assert!(!cx.has_text(STRAY), "{:?}", cx.texts());
        a_server_is_named(&mut cx);
        is_the_usual_page(&cx);
    }
}

#[test]
fn an_invite_that_says_nowhere_is_not_kept_and_the_page_says_what_to_do() {
    let mut cx = invites_where(false, |cx| makes_invites(cx, "duck://#B7K2Q9".into()));
    tap(&mut cx, MAKE);
    reads(&cx, &[STRAY]);
    assert!(cx.find(CODE).is_none());
    let kept = cx.host().requests::<Submit<Identity>>();
    assert!(kept.is_empty(), "{kept:?}");
    a_server_is_named(&mut cx);
    is_the_usual_page(&cx);
    tap(&mut cx, MAKE);
    assert!(cx.find(CODE).is_some(), "{:?}", cx.texts());
    assert!(!cx.has_text(STRAY));
}

#[test]
fn a_halo_from_before_the_question_shows_the_usual_page() {
    let cx = invites_where(false, |cx| {
        cx.host()
            .refuse::<Query<Halo>>(INVALID_INPUT, "halo: Query did not decode");
    });
    is_the_usual_page(&cx);
}

#[test]
fn an_unread_answer_is_said_over_the_usual_row_and_read_again() {
    let mut cx = invites_where(false, |cx| {
        cx.host()
            .refuse::<Query<Halo>>("unavailable", "Halo did not answer.");
    });
    reads(&cx, &["Halo did not answer.", USUAL]);
    names(&cx, Vec::new());
    tap(&mut cx, "meeting-retry");
    reads(&cx, &[ELSEWHERE]);
    assert!(!cx.has_text("Halo did not answer."), "{:?}", cx.texts());
}
