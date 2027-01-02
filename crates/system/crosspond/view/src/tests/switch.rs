//! The switch for the channel people of both networks share, as the link to it shows it.
use ::program::preview::LinkOp;
use crosspond_contract::offered::{TRY_AGAIN, TURN_OFF, TURN_ON};
use validators_role::Op as Ballot;
use vote_view::ui::NEEDS_AN_ACCOUNT;

use super::*;

/// The button of the first thing crosspond offers, and of the second.
const PRESS: &str = "switch-press-0";
const SECOND: &str = "switch-press-1";
const WHY: &str = "the node at https://harbor.example refused the proof: HTTP 502";

fn takes() -> Decision {
    Decision::Take {
        role: MESSAGES.into(),
        welcome: None,
    }
}

fn stops_taking() -> Decision {
    Decision::StopTaking {
        role: MESSAGES.into(),
    }
}

fn decides(label: &str, decision: Decision) -> LinkAction {
    let ask = Ballot::Propose {
        motion: voted(crosspond_contract::PROGRAM, decided(decision)),
        note: "People in both workspaces share a channel.".into(),
        from: None,
    };
    LinkAction {
        label: label.into(),
        sends: vec![LinkOp {
            program: abi::role::VALIDATORS.into(),
            op: abi::encode(&ask),
        }],
    }
}

fn tries_again() -> LinkAction {
    let call = crosspond(Op::Seek { network: HARBOR });
    LinkAction {
        label: TRY_AGAIN.into(),
        sends: vec![LinkOp {
            program: call.target,
            op: call.body,
        }],
    }
}

fn reaching(why: Option<&str>) -> Option<Reaching> {
    Some(Reaching {
        origin: "https://harbor.example".into(),
        attempt: 1,
        why: why.map(str::to_owned),
    })
}

fn opens(world: World, votes: Votes, network: NetworkId) -> TestAppContext {
    let (mut cx, _, _) = opened_as(DESKTOP, world, votes);
    follows(&mut cx, network);
    cx
}

/// Follows the link to the switch.
fn follows(cx: &mut TestAppContext, network: NetworkId) {
    let route = format!("channel/{}/https/harbor.example:8443", abi::hex(&network));
    goes_to(cx, &route);
}

#[test]
fn each_way_it_stands_says_what_it_does_and_offers_what_crosspond_offers() {
    let on = decides(TURN_ON, takes());
    let off = decides(TURN_OFF, stops_taking());
    for (networks, chat, words) in [
        (
            Vec::new(),
            Chatting {
                offers: vec![on.clone()],
                ..Chatting::default()
            },
            "Off. Turn this on to share one channel. Everyone in both workspaces can read and post messages there.",
        ),
        (
            Vec::new(),
            Chatting {
                decided: true,
                reaching: reaching(None),
                offers: vec![off.clone()],
                ..Chatting::default()
            },
            "Connecting to harbor…",
        ),
        (
            vec![apart(HARBOR, "harbor")],
            Chatting {
                decided: true,
                is_half_open: true,
                offers: vec![off.clone()],
                ..Chatting::default()
            },
            "Connecting to harbor…",
        ),
        (
            vec![apart(HARBOR, "harbor")],
            Chatting {
                decided: true,
                offers: vec![on],
                ..Chatting::default()
            },
            "Stopped, because the connection to harbor has ended. Turn this on to share one channel.",
        ),
        (
            vec![harbor(&[MESSAGES], &[])],
            Chatting {
                decided: true,
                offers: vec![off],
                ..Chatting::default()
            },
            "On. Everyone in both workspaces can read and post messages in the channel.",
        ),
    ] {
        let label = chat.offers[0].label.clone();
        let world = World {
            chat,
            ..world(networks)
        };
        let cx = opens(world, Votes::of_five(), HARBOR);
        reads(&cx, &["Chat with harbor", &label]);
        assert!(has(&cx, words), "{words}: {:?}", cx.texts());
        has_none(&cx, &[SECOND, "switch-opens", "crosspond-disconnect"]);
    }
}

#[test]
fn a_try_that_failed_says_why_and_is_made_again_or_given_up() {
    let chat = Chatting {
        decided: true,
        reaching: reaching(Some(WHY)),
        offers: vec![tries_again(), decides(TURN_OFF, stops_taking())],
        ..Chatting::default()
    };
    let world = World {
        chat,
        ..world(Vec::new())
    };
    let mut cx = opens(world, Votes::of_five(), HARBOR);
    let why = format!("Could not connect to harbor: {WHY}");
    assert!(has(&cx, &why), "{:?}", cx.texts());
    reads(&cx, &[TRY_AGAIN, TURN_OFF]);
    press(&mut cx, PRESS);
    assert_eq!(sent(&cx), [crosspond(Op::Seek { network: HARBOR })]);
}

#[test]
fn what_is_sent_is_crossponds_own_and_whom_it_asks_stands_before_the_press() {
    let on = decides(TURN_ON, takes());
    let chat = Chatting {
        offers: vec![on.clone()],
        ..Chatting::default()
    };
    let world = World {
        chat,
        ..world(Vec::new())
    };
    let mut cx = opens(world, Votes::of_five(), HARBOR);
    let once_approved = "It changes once it is approved.";
    assert!(has(&cx, once_approved), "{:?}", cx.texts());
    press(&mut cx, PRESS);
    let calls = cx.host().requests::<NamedSubmit>();
    let sent: Vec<_> = calls.into_iter().map(|call| call.body).collect();
    assert_eq!(sent, [on.sends[0].op.clone()]);
}

#[test]
fn a_switch_that_is_on_leads_to_the_channel_once_chat_opened_it() {
    let chat = Chatting {
        decided: true,
        offers: vec![decides(TURN_OFF, stops_taking())],
        ..Chatting::default()
    };
    let world = World {
        chat,
        room: true,
        ..world(vec![harbor(&[MESSAGES], &[])])
    };
    let mut cx = opens(world, Votes::of_five(), HARBOR);
    press(&mut cx, "switch-opens");
    let channel = chat_contract::pond_channel_id(OVER);
    let visited = cx.host().requests::<LinkVisit>();
    let link = ducklink::Link::parse(&visited[0].link).expect("a link");
    assert_eq!(link.program, chat_contract::PROGRAM);
    assert_eq!(link.tail, [channel]);
}

/// A network gives its programs what names it likes.
#[test]
fn a_switch_that_is_on_leads_to_the_channel_also_where_chat_runs_under_another_name() {
    const CHAT: &str = "here/talk";
    let chat = Chatting {
        decided: true,
        offers: vec![decides(TURN_OFF, stops_taking())],
        ..Chatting::default()
    };
    let world = World {
        chat,
        room: true,
        ..world(vec![harbor(&[MESSAGES], &[])])
    };
    let (mut cx, _, _) = opened_as(DESKTOP, world, Votes::of_five());
    cx.host().fills(MESSAGES, Some(CHAT));
    cx.host().handle::<Query<programs_role::Contract>>(|asked| {
        let programs_role::Query::Program(program) = asked else {
            panic!("{asked:?}");
        };
        let runs_as = match program.as_str() {
            chat_contract::PROGRAM => CHAT.to_owned(),
            _ => program,
        };
        let entry = programs_role::Entry {
            program: runs_as,
            code: abi::BlobId::Sha256([1; 32]),
            params: Vec::new(),
        };
        Ok(programs_role::Reply::Program {
            height: TIP,
            entry: Some(entry),
        })
    });
    follows(&mut cx, HARBOR);
    assert!(cx.find("switch-opens").is_some(), "{:?}", cx.texts());
}

#[test]
fn while_a_vote_that_turns_it_is_open_it_says_whom_that_waits_for_and_offers_no_press() {
    let motion = voted(crosspond_contract::PROGRAM, decided(takes()));
    let chat = Chatting {
        offers: vec![decides(TURN_ON, takes())],
        ..Chatting::default()
    };
    let world = World {
        chat,
        ..world(Vec::new())
    };
    let cx = opens(world, Votes::waits_for(motion), HARBOR);
    reads(&cx, &["Off. Turning it on waits for your approval."]);
    has_none(&cx, &[PRESS]);
}

/// Anybody can write such a link, and no name of its own comes with it.
#[test]
fn a_network_nothing_here_knows_has_no_switch() {
    let cx = opens(world(Vec::new()), Votes::of_five(), COVE);
    reads(
        &cx,
        &["This switch is for a workspace that this one does not know."],
    );
    has_none(&cx, &[PRESS]);
}

#[test]
fn a_reader_without_an_account_reads_how_it_stands_and_what_they_lack() {
    let votes = Votes {
        account: None,
        ..Votes::of_five()
    };
    let cx = opens(world(Vec::new()), votes, HARBOR);
    reads(&cx, &["Chat with harbor"]);
    assert!(has(&cx, NEEDS_AN_ACCOUNT.said()), "{:?}", cx.texts());
    has_none(&cx, &[PRESS]);
}

#[test]
fn leaving_the_switch_shows_the_networks_as_before() {
    let mut cx = opens(world(vec![harbor(&[], &[])]), Votes::of_five(), HARBOR);
    goes_to(&mut cx, "");
    has_none(&cx, &[PRESS]);
    assert!(!cx.has_text("Chat with harbor"), "{:?}", cx.texts());
    assert!(has(&cx, "harbor"), "{:?}", cx.texts());
}
