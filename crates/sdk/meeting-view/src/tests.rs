use super::*;
use crate::ui::{note, title};
use ducklink::{Brings, Computer, Lets};
use valset_contract::Part;

fn server(key: u8, at: &str) -> Coordinator {
    Coordinator {
        key: vec![key; 32],
        at: at.to_owned(),
    }
}

fn owned(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn vote(motion: &Motion) -> open::Vote {
    let motion = abi::encode(motion);
    open::Vote {
        id: open::id(&motion),
        motion,
        voters: Vec::new(),
        from: None,
        request: None,
        unasked: Vec::new(),
        answered_at: None,
    }
}

fn at_halo(op: &Halo) -> Motion {
    Motion::Role {
        role: abi::role::HALO.to_owned(),
        op: abi::encode(op),
    }
}

#[test]
fn networks_that_name_the_same_servers_are_one_offer() {
    let (one, other) = (
        server(1, "one.example.org:1"),
        server(2, "two.example.org:2"),
    );
    let met = vec![
        ("workshop".to_owned(), vec![one.clone()]),
        ("cellar".to_owned(), Vec::new()),
        ("attic".to_owned(), vec![one.clone()]),
        ("attic".to_owned(), vec![one.clone()]),
        ("barn".to_owned(), vec![one.clone(), other.clone()]),
    ];
    let offers = [
        Offer {
            servers: vec![one.clone()],
            used_by: owned(&["workshop", "attic"]),
        },
        Offer {
            servers: vec![one, other],
            used_by: owned(&["barn"]),
        },
    ];
    assert_eq!(gathered(met), offers);
}

#[test]
fn only_a_vote_that_names_a_server_counts_as_one() {
    let servers = vec![server(1, "one.example.org:1")];
    let adds = Halo::ChangeCoordinators {
        add: servers.clone(),
        remove: Vec::new(),
    };
    let names = Halo::Coordinators {
        list: servers.clone(),
    };
    let together = Motion::Together(vec![Part::Role {
        role: abi::role::HALO.to_owned(),
        op: abi::encode(&adds),
        with: Vec::new(),
    }]);
    for motion in [at_halo(&adds), at_halo(&names), together] {
        assert_eq!(
            named_by(&vote(&motion)),
            Some(servers.clone()),
            "{motion:?}"
        );
    }
    let takes_off = Halo::ChangeCoordinators {
        add: Vec::new(),
        remove: vec![vec![1; 32]],
    };
    let elsewhere = Motion::Role {
        role: abi::role::PROGRAMS.to_owned(),
        op: abi::encode(&adds),
    };
    for motion in [at_halo(&takes_off), elsewhere] {
        assert_eq!(named_by(&vote(&motion)), None, "{motion:?}");
    }
}

#[test]
fn an_offer_and_its_note_name_who_uses_the_servers() {
    let choice = |used_by: &[&str]| Choice {
        servers: vec![server(1, "one.example.org:1")],
        used_by: owned(used_by),
        motion: Motion::Queries {
            policy: valset_contract::QueryPolicy::Closed,
        },
        vote: None,
    };
    for (used_by, heads, told) in [
        (
            &[][..],
            "Use this server",
            "through one.example.org:1. Such",
        ),
        (
            &["attic"][..],
            "Use the server attic uses",
            "through one.example.org:1, which attic uses too. Such",
        ),
        (
            &["attic", "barn"][..],
            "Use the server attic and barn use",
            "through one.example.org:1, which attic and barn use too. Such",
        ),
    ] {
        let choice = choice(used_by);
        assert_eq!(title(1, &choice.used_by), heads);
        let note = note(&choice, "garage");
        assert!(note.contains(told), "{note}");
    }
    assert_eq!(title(2, &owned(&["attic"])), "Use the servers attic uses");
}

#[test]
fn only_an_invite_that_names_a_computer_says_where_one_is() {
    let invite = |computers: Vec<Computer>| {
        let link = NetworkLink {
            network: "garage-0a1b2c3d".parse().unwrap(),
            brings: Some(Brings {
                lets: Lets::Invited([3; 32]),
                genesis: [0; 32],
                set: [0; 16],
                introducers: Vec::new(),
                computers,
            }),
        };
        link.to_string()
    };
    let named = invite(vec![Computer {
        key: vec![8; 32],
        at: vec!["192.168.0.7:9100".to_owned()],
    }]);
    assert!(says_where(&named), "{named}");
    let unnamed = invite(Vec::new());
    for text in [unnamed.as_str(), "duck://garage-0a1b2c3d", "duck://#B7K2Q9"] {
        assert!(!says_where(text), "{text}");
    }
}
