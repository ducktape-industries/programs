//! Someone of a linked network, opened by the link their name is anywhere: who they are and where,
//! and the one conversation with them, on the desk and on a phone.
use super::*;
use identity::{Being, FOREIGN, Reply, Standing};
use view::methods::LinkPlace;

type Crosspond = Query<crosspond_contract::Contract>;
type Logos = Query<profile_contract::Contract>;

const AFAR: u64 = FOREIGN | 5;
const LINK: identity::LinkId = 2;

fn named(name: &str) -> crosspond_contract::Reply {
    crosspond_contract::Reply::Link(Some(crosspond_contract::Link {
        network: [1; 32],
        peer: Some(1),
        name: name.into(),
        epoch_length: 4,
        trusted: 0,
        header: None,
        next_in: 1,
        next_out: 1,
        refused: None,
        closed: false,
        validators: Vec::new(),
    }))
}

fn as_its_card_says(reply: Reply, being: Being) -> Reply {
    let Reply::Faces(faces) = reply else {
        return reply;
    };
    let told = |face: identity::Face| match face.number {
        AFAR => identity::Face {
            being: Some(being),
            ..face
        },
        _ => face,
    };
    let faces = faces.into_iter().map(|face| face?.read().map(told));
    Reply::Faces(faces.map(|face| face.map(Into::into)).collect())
}

fn read_by_who_runs_this_network(touch: bool, being: Being) -> TestAppContext {
    let mut cx = TestAppContext::new();
    respond(&mut cx);
    cx.host()
        .runs(&[chat::PROGRAM, conversations_contract::PROGRAM]);
    let there = identity::Control::Foreign {
        link: LINK,
        account: 20,
    };
    let known = knows([everyone(), vec![account(AFAR, "robin", there)]].concat());
    cx.host()
        .handle::<Query<Identity>>(move |query| match query {
            identity::Query::Operates { .. } => Ok(Reply::Operates(true)),
            query => known(query).map(|reply| as_its_card_says(reply, being)),
        });
    cx.host().never::<Crosspond>();
    cx.host().never::<Logos>();
    cx.open::<Members>();
    if touch {
        phone::on_a_phone(&mut cx);
    }
    cx.host().stream::<HostSession>().send(Session {
        account: Some(7),
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    });
    cx.host().stream::<HostRoute>().send(AFAR.to_string());
    cx.run_until_parked();
    cx
}

fn network_is_named(cx: &mut TestAppContext) {
    cx.host().handle::<Crosspond>(|_| Ok(named("meadow")));
    cx.host().answer_held::<Crosspond>();
    cx.run_until_parked();
}

#[test]
fn someone_of_a_linked_network_is_shown_by_the_name_they_go_by_and_what_is_held_here() {
    for touch in [false, true] {
        let mut cx = read_by_who_runs_this_network(touch, Being::Person);
        network_is_named(&mut cx);
        for text in [
            "meadow/robin",
            "account 20 on meadow",
            "User",
            "robin's bio",
        ] {
            assert!(cx.has_text(text), "touch {touch}, {text}: {:?}", cx.texts());
        }
        for text in ["No devices", "No status set", "Owns no policies."] {
            assert!(
                !cx.has_text(text),
                "touch {touch}, {text}: {:?}",
                cx.texts()
            );
        }
        for button in ["members-report", "members-block", "members-explorer"] {
            assert!(cx.find(button).is_some(), "touch {touch}, {button}");
        }
        assert!(
            cx.find("members-suspend").is_none(),
            "touch {touch}: their own network suspends them"
        );
        cx.simulate_click("members-block");
        cx.run_until_parked();
        assert!(cx.has_text("Block meadow/robin?"), "touch {touch}");
    }
}

#[test]
fn open_dm_opens_the_room_shared_with_the_linked_network() {
    let room = chat::foreign_dm_channel_id(7, 20, LINK);
    let room = ducklink::mint("testnet#0a1b2c3d", chat::PROGRAM, &[&room]).unwrap();
    for touch in [false, true] {
        let mut cx = read_by_who_runs_this_network(touch, Being::Person);
        network_is_named(&mut cx);
        cx.simulate_click("members-open-dm");
        let opened = cx.host().visited(LinkPlace::Here);
        assert_eq!(opened, std::slice::from_ref(&room), "touch {touch}");
    }
}

#[test]
fn an_agent_of_a_linked_network_is_told_as_one() {
    let agent = Being::Agent {
        standing: Standing::Active,
    };
    for touch in [false, true] {
        let mut cx = read_by_who_runs_this_network(touch, agent);
        network_is_named(&mut cx);
        let line = match touch {
            true => "members-account-line",
            false => "members-caption",
        };
        let said = owned::words(cx.node(line));
        assert!(said.contains("Agent"), "touch {touch}: {said}");
    }
}

#[test]
fn neither_a_bare_name_nor_a_number_here_stands_for_someone_whose_network_is_still_read() {
    for touch in [false, true] {
        let mut cx = read_by_who_runs_this_network(touch, Being::Person);
        for text in ["robin".to_owned(), format!("account {AFAR}")] {
            assert!(
                !cx.has_text(&text),
                "touch {touch}, {text}: {:?}",
                cx.texts()
            );
        }
        network_is_named(&mut cx);
        assert!(cx.has_text("meadow/robin"), "touch {touch}");
    }
}
