use super::*;
use validators_role::Part;

fn server(key: u8, at: &str) -> Coordinator {
    Coordinator {
        key: vec![key; 32],
        at: at.to_owned(),
    }
}

fn owned(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn vote(motion: &Motion) -> Vote {
    let motion = abi::encode(motion);
    Vote {
        id: vote_view::open::id(&motion),
        motion,
        voters: Vec::new(),
        from: None,
        request: None,
        unasked: Vec::new(),
        answered_at: None,
        page: None,
        nodes: None,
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
    let adds = Op::ChangeCoordinators {
        add: servers.clone(),
        remove: Vec::new(),
    };
    let names = Op::Coordinators {
        list: servers.clone(),
    };
    let together = Motion::Together(vec![Part::Role {
        role: abi::role::HALO.to_owned(),
        op: abi::encode(&adds),
        with: Vec::new(),
    }]);
    let at_halo = [&adds, &names].map(crate::hosting::motion);
    for motion in at_halo.into_iter().chain([together]) {
        let named = named_by(&vote(&motion));
        assert_eq!(named, Some(servers.clone()), "{motion:?}");
    }
    let takes_off = Op::ChangeCoordinators {
        add: Vec::new(),
        remove: vec![vec![1; 32]],
    };
    let elsewhere = Motion::Role {
        role: abi::role::PROGRAMS.to_owned(),
        op: abi::encode(&adds),
    };
    for motion in [crate::hosting::motion(&takes_off), elsewhere] {
        assert_eq!(named_by(&vote(&motion)), None, "{motion:?}");
    }
}

#[test]
fn what_a_vote_would_name_stands_once_and_before_what_nobody_asked_for() {
    let offer = |key: u8, network: &str| Offer {
        servers: vec![server(key, "met.example.org:1")],
        used_by: owned(&[network]),
    };
    let offers = [offer(1, "workshop"), offer(2, "barn")];
    let asked = Offer {
        servers: vec![server(3, "met.example.org:1")],
        used_by: Vec::new(),
    };
    let votes = [vote(&offers[1].motion()), vote(&asked.motion())];
    let choices = choices(&offers, &votes);
    let stands = choices.iter().map(|it| (&it.offer, it.vote.is_some()));
    let expected = [(&offers[1], true), (&asked, true), (&offers[0], false)];
    assert_eq!(stands.collect::<Vec<_>>(), expected);
}

#[test]
fn an_offer_and_its_note_name_who_uses_the_servers() {
    let offer = |servers: usize, used_by: &[&str]| Offer {
        servers: vec![server(1, "one.example.org:1"); servers],
        used_by: owned(used_by),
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
        let offer = offer(1, used_by);
        assert_eq!(offer.names(), heads);
        let note = offer.note("garage");
        assert!(note.contains(told), "{note}");
    }
    let several = offer(2, &["attic"]);
    assert_eq!(several.names(), "Use the servers attic uses");
}

#[test]
fn a_networks_own_link_is_its_name_and_nothing_a_reader_cannot_type() {
    assert_eq!(own_link("garage#0a1b2c3d"), "duck://garage-0a1b2c3d");
    assert_eq!(own_link(""), "");
}
