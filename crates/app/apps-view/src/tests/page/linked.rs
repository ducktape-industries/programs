//! An app that takes on a role linked networks' packets come by: the same press opens that role to
//! every network that reaches the app already.
use super::*;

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

fn told_to_crosspond(cx: &TestAppContext) -> Vec<crosspond::Op> {
    let votes = cx.host().requests::<Submit<Valset>>().into_iter();
    let ops = votes.filter_map(|vote| match vote {
        valset::Op::Vote(Motion::Role { role, op }) if role == abi::role::CROSSPOND => Some(op),
        _ => None,
    });
    ops.map(|op| abi::decode(&op).unwrap()).collect()
}

fn updates_chat(cx: &mut TestAppContext) {
    press(cx, "app-ducktape-industries/chat");
    reads(
        cx,
        &[
            "Chat takes on the crosspond/messaging role too. No app here fills it yet. Every linked network that reaches it now will reach it there too.",
        ],
    );
    press(cx, "apps-update");
    if cx.find("apps-update-checked").is_some() {
        press(cx, "apps-update-checked");
    }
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
    assert_eq!(told_to_crosspond(&cx), opened);
}

#[test]
fn a_role_already_open_to_every_network_that_reaches_the_app_is_not_voted_on() {
    let mut cx = network(with_chat(|cx| {
        answers(cx, |_, _| (vec![2, 5], None), &["push"]);
    }));
    updates_chat(&mut cx);
    assert!(told_to_crosspond(&cx).is_empty());
    let votes = cx.host().requests::<Submit<Valset>>();
    assert!(!votes.is_empty(), "{:?}", cx.texts());
}

#[test]
fn an_app_stays_where_crosspond_is_too_old_to_say_which_networks_reach_it() {
    let mut cx = network(with_chat(|cx| {
        cx.host()
            .handle::<Asked<Crosspond>>(|_| Err(is_older_than_that(crosspond::PROGRAM)));
    }));
    updates_chat(&mut cx);
    reads(&cx, &["Crosspond has to be updated first."]);
    let votes = cx.host().requests::<Submit<Valset>>();
    assert!(votes.is_empty(), "{votes:?}");
}
