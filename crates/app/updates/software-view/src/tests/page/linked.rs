//! An app that takes on a role linked networks' packets come by: the same vote opens that role to
//! every network that reaches the app already.
use super::*;

const TAKES_ON: &str = "Chat takes on the crosspond/messaging role too. No app here fills it yet. Every linked workspace that reaches it now will reach it there too.";

fn with_chat(otherwise: fn(&TestAppContext)) -> Network {
    Network {
        runs: vec![("identity", 5), (CROSSPOND, 6), (CHAT, 8)],
        fills: vec![(abi::role::CROSSPOND, CROSSPOND)],
        otherwise,
        ..Network::default()
    }
}

fn chat() -> Step {
    let step = to(CHAT, NEW_CHAT, 8);
    let Change::Set(entry) = step.change else {
        unreachable!("a change of its code");
    };
    Step {
        change: Change::Publish {
            entry,
            roles: vec!["chat".into(), MESSAGING.into()],
        },
        ..step
    }
}

fn updates_chat(cx: &mut TestAppContext) {
    press(cx, "app-ducktape-industries/chat");
    reads(cx, &[TAKES_ON]);
    press(cx, "apps-update");
}

#[test]
fn a_role_an_app_takes_on_opens_to_every_network_that_reaches_it() {
    let mut cx = network(with_chat(|_| {}));
    updates_chat(&mut cx);
    assert_eq!(notes(&cx), [TAKES_ON]);
    let opened = crosspond_role::Op::OpenLike {
        role: MESSAGING.into(),
        like: vec!["chat".into()],
    };
    let all = Update {
        doors: [(CHAT.to_owned(), vec![opened])].into(),
        ..update(vec![chat()])
    };
    assert_eq!(asked(&cx), [all.motion().unwrap()]);
}

#[test]
fn a_network_whose_links_reach_a_new_app_by_themselves_is_asked_for_the_new_code_alone() {
    let mut cx = network(with_chat(takes_no_such_op));
    updates_chat(&mut cx);
    assert_eq!(asked(&cx), [vote(vec![chat()])]);
}

#[test]
fn an_update_that_takes_a_role_from_every_linked_network_says_so_before_the_press() {
    const EVERY_LINK: &str = "Every linked workspace will reach Crosspond by the crosspond/messaging role, and so will each one linked later.";
    let offered = || Network {
        runs: vec![("identity", 5), (CROSSPOND, 6)],
        crosspond_offered: TAKES_EVERY_LINK,
        fills: vec![(MESSAGING, CROSSPOND)],
        ..Network::default()
    };
    let mut cx = network(offered());
    press(&mut cx, "app-ducktape-industries/crosspond");
    reads(&cx, &[EVERY_LINK]);
    press(&mut cx, "apps-update");
    assert_eq!(notes(&cx), [EVERY_LINK]);

    let mut cx = network(Network {
        otherwise: undo::brings_the_code_by_the_press,
        ..offered()
    });
    press(&mut cx, "app-ducktape-industries/crosspond");
    assert!(!cx.has_text(EVERY_LINK));
    press(&mut cx, "apps-update");
    assert!(started(&cx).is_empty(), "the code came by this press");
    reads(&cx, &[EVERY_LINK]);
    press(&mut cx, "apps-update-checked");
    assert_eq!(notes(&cx), [EVERY_LINK]);

    let mut cx = network(Network {
        fills: vec![(MESSAGING, "files")],
        ..offered()
    });
    press(&mut cx, "app-ducktape-industries/crosspond");
    assert!(
        !cx.has_text(EVERY_LINK),
        "another program stays in the role"
    );
}

#[test]
fn a_role_an_app_takes_from_every_linked_network_is_opened_by_no_vote() {
    let mut cx = network(Network {
        runs: vec![("identity", 5), (CROSSPOND, 6), (RANK, 8)],
        fills: vec![(abi::role::CROSSPOND, CROSSPOND)],
        offers: vec![Offered {
            roles: vec![MESSAGING.into()],
            ..offered(RANK, "Rank", TAKES_EVERY_LINK)
        }],
        ..Network::default()
    });
    press(&mut cx, "app-ducktape-industries/rank");
    reads(
        &cx,
        &[
            "Rank takes on the crosspond/messaging role too. No app here fills it yet.",
            "Every linked workspace will reach Rank by the crosspond/messaging role, and so will each one linked later.",
        ],
    );
    press(&mut cx, "apps-update");
    let step = to(RANK, TAKES_EVERY_LINK, 8);
    let Change::Set(entry) = step.change else {
        unreachable!("a change of its code");
    };
    let published = Step {
        change: Change::Publish {
            entry,
            roles: vec![MESSAGING.into()],
        },
        ..step
    };
    assert_eq!(asked(&cx), [vote(vec![published])]);
}
