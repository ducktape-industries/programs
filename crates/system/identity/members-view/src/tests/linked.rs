//! Someone of a linked network, opened by the link their name is anywhere: who they are and where,
//! and the one conversation with them, on the desk and on a phone.
use super::*;
use abi::open::Open;
use identity::{FOREIGN, Nature, Standing};
use view::methods::LinkPlace;

type Logos = Query<profile_trait::Asked>;

const AFAR: u64 = FOREIGN | 5;
const LINK: identity::LinkId = 2;

#[derive(Clone, Copy)]
struct Afar {
    nature: Nature,
    home: Option<&'static str>,
}

fn read_by_who_runs_this_network(touch: bool, nature: Nature) -> TestAppContext {
    let home = Some("meadow");
    read_of(touch, Afar { nature, home })
}

fn read_of(touch: bool, afar: Afar) -> TestAppContext {
    let mut cx = TestAppContext::new();
    respond(&mut cx);
    runs_rooms_and_what_is_said(&cx);
    let there = identity::Control::Foreign {
        link: LINK,
        account: 20,
    };
    let known = knows([everyone(), vec![account(AFAR, "robin", there)]].concat());
    let known = told(known, move |known| {
        if known.number == AFAR {
            known.nature = Some(Open::of(&afar.nature));
            known.home = afar.home.map(str::to_owned);
        }
    });
    cx.host().handle::<Query<Identity>>(known);
    owned::owned_by(&mut cx, true);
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

#[test]
fn someone_of_a_linked_network_is_shown_by_the_name_they_go_by_and_what_is_held_here() {
    for touch in [false, true] {
        let mut cx = read_by_who_runs_this_network(touch, Nature::Person);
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
        for button in ["members-report", "members-block"] {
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
    let room = rooms_trait::direct::across(7, 20, LINK);
    let room = ducklink::mint("testnet#0a1b2c3d", ROOMS, &[&room]).unwrap();
    for touch in [false, true] {
        let mut cx = read_by_who_runs_this_network(touch, Nature::Person);
        cx.simulate_click("members-open-dm");
        let opened = cx.host().visited(LinkPlace::Here);
        assert_eq!(opened, std::slice::from_ref(&room), "touch {touch}");
        if !touch {
            cx.simulate_command_keys(true);
            cx.simulate_click_with(
                "members-open-dm",
                view::Modifiers {
                    platform: true,
                    ..Default::default()
                },
            );
            assert_eq!(cx.opened_by_the_host(), std::slice::from_ref(&room));
            assert_eq!(cx.host().visited(LinkPlace::Here), opened);
        }
    }
}

#[test]
fn an_agent_of_a_linked_network_is_told_as_one() {
    let agent = Nature::Agent {
        standing: Standing::Active,
    };
    for touch in [false, true] {
        let cx = read_by_who_runs_this_network(touch, agent);
        let line = match touch {
            true => "members-account-line",
            false => "members-caption",
        };
        let said = owned::words(cx.node(line));
        assert!(said.contains("Agent"), "touch {touch}: {said}");
        assert!(!said.contains("device"));
        assert!(cx.find("members-manager").is_none());
        assert!(cx.find("members-standing").is_none());
    }
}

#[test]
fn neither_a_bare_name_nor_a_number_here_stands_for_someone_whose_network_is_called_nothing() {
    for touch in [false, true] {
        let afar = Afar {
            nature: Nature::Person,
            home: None,
        };
        let cx = read_of(touch, afar);
        for text in ["robin".to_owned(), format!("account {AFAR}")] {
            assert!(
                !cx.has_text(&text),
                "touch {touch}, {text}: {:?}",
                cx.texts()
            );
        }
        assert!(cx.has_text("link 2/robin"), "touch {touch}");
    }
}
