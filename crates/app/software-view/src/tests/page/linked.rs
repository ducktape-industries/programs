//! An app that takes on a role linked networks' packets come by: the same vote opens that role to
//! every network that reaches the app already.
use super::*;

const TAKES_ON: &str = "Chat takes on the crosspond/messaging role too. No app here fills it yet. Every linked network that reaches it now will reach it there too.";

type LinksPage = (Vec<u64>, Option<u64>);

fn answers(
    cx: &TestAppContext,
    reach_it: fn(&str, Option<u64>) -> LinksPage,
    door: &'static [&'static str],
) {
    cx.host().handle::<Asked<Crosspond>>(move |query| {
        Ok(match query {
            crosspond::Query::Takes { role, after, .. } => {
                let (links, next) = reach_it(&role, after);
                crosspond::Reply::Linked { links, next }
            }
            crosspond::Query::Door => crosspond::Reply::Door(Some(crosspond::Door {
                roles: door.iter().map(|role| (*role).to_owned()).collect(),
                welcome: None,
            })),
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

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
fn a_role_an_app_takes_on_opens_to_every_network_that_reaches_it_and_to_those_that_join() {
    let mut cx = network(with_chat(|cx| {
        let reach_it = |role: &str, after: Option<u64>| match (role, after) {
            ("chat", None) => (vec![2], Some(3)),
            ("chat", Some(3)) => (vec![5], None),
            (MESSAGING, None) => (vec![7], None),
            other => panic!("unexpected role: {other:?}"),
        };
        answers(cx, reach_it, &["chat", "push"]);
    }));
    updates_chat(&mut cx);
    assert_eq!(notes(&cx), [TAKES_ON]);
    let roles = ["chat", "push", MESSAGING].map(str::to_owned).to_vec();
    let opened = [
        crosspond::Op::Port {
            role: MESSAGING.into(),
            from: vec![2, 5, 7],
        },
        crosspond::Op::Door {
            door: Some(crosspond::Door {
                roles,
                welcome: None,
            }),
        },
    ];
    let all = Update {
        doors: [(CHAT.to_owned(), opened.to_vec())].into(),
        ..update(vec![chat()])
    };
    assert_eq!(asked(&cx), [all.motion().unwrap()]);
}

#[test]
fn a_role_already_open_to_every_network_that_reaches_the_app_is_not_voted_on() {
    let mut cx = network(with_chat(|cx| {
        answers(cx, |_, _| (vec![2, 5], None), &["push"]);
    }));
    updates_chat(&mut cx);
    assert_eq!(asked(&cx), [vote(vec![chat()])]);
}

#[test]
fn an_app_stays_where_crosspond_is_too_old_to_say_which_networks_reach_it() {
    let mut cx = network(with_chat(|cx| {
        cx.host()
            .handle::<Asked<Crosspond>>(|_| Err(is_older_than_that(crosspond::PROGRAM)));
    }));
    updates_chat(&mut cx);
    reads(&cx, &["Crosspond has to be updated first."]);
    assert!(started(&cx).is_empty());
}

#[test]
fn an_update_that_takes_a_role_from_every_linked_network_says_so_before_the_press() {
    const EVERY_LINK: &str = "Every linked network will reach Crosspond by the crosspond/messaging role, and so will each one linked later.";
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
fn a_role_an_app_takes_from_every_linked_network_is_opened_by_no_port_and_waits_for_no_crosspond() {
    let mut cx = network(Network {
        runs: vec![("identity", 5), (CROSSPOND, 6), (RANK, 8)],
        fills: vec![(abi::role::CROSSPOND, CROSSPOND)],
        offers: vec![Offered {
            roles: vec![MESSAGING.into()],
            ..offered(RANK, "Rank", TAKES_EVERY_LINK)
        }],
        otherwise: |cx| {
            cx.host()
                .handle::<Asked<Crosspond>>(|_| Err(is_older_than_that(crosspond::PROGRAM)));
        },
        ..Network::default()
    });
    press(&mut cx, "app-ducktape-industries/rank");
    reads(
        &cx,
        &[
            "Rank takes on the crosspond/messaging role too. No app here fills it yet.",
            "Every linked network will reach Rank by the crosspond/messaging role, and so will each one linked later.",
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
