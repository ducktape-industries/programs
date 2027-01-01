//! Connecting with a network by its link, and how far that has come.
use crosspond_contract::connect::answers;

use super::*;

fn types(cx: &mut TestAppContext, field: &str, text: &str) {
    cx.simulate_input(field, text);
    cx.run_until_parked();
}

#[test]
fn a_pasted_link_asks_its_network_and_leads_to_its_page() {
    let address = link_to("harbor", HARBOR, Lets::OwnDevice, 1);
    let (mut cx, net) = opened(world(Vec::new()));
    reads(&cx, &["No workspace is connected"]);
    press(&mut cx, "crosspond-connect");
    assert!(is_shut(&cx, "crosspond-connect-ask"));
    types(&mut cx, "crosspond-connect-link", &format!(" {address}\n"));
    reads(&cx, &["What harbor may use here"]);
    press(&mut cx, &format!("crosspond-connect-{REPOSITORIES}"));
    types(&mut cx, "crosspond-connect-why", "To build on your core.");
    press(&mut cx, "crosspond-connect-ask");
    let connects = Op::ConnectWith {
        address,
        roles: vec![MESSAGES.into(), REPOSITORIES.into()],
        why: "To build on your core.".into(),
    };
    assert_eq!(sent(&cx), [crosspond(connects)]);
    has_none(&cx, &["crosspond-connect-ask"]);
    lands(&mut cx, &net, |world| {
        world.networks = vec![trying(Stage::Finding), apart(COVE, "cove")];
    });
    reads(&cx, &["Looking for harbor"]);
}

#[test]
fn a_network_put_up_for_approval_has_its_page_and_its_line_until_it_is_asked() {
    let by_vote = World {
        holder: Holder::Vote,
        ..world(Vec::new())
    };
    let (mut cx, net, held) = opened_as(DESKTOP, by_vote, Votes::of_five());
    press(&mut cx, "crosspond-connect");
    let address = link_to("harbor", HARBOR, Lets::OwnDevice, 1);
    types(&mut cx, "crosspond-connect-link", &address);
    press(&mut cx, "crosspond-connect-ask");
    let page = [
        "harbor",
        "Waits for approval here",
        "Ask harbor to connect, and let it use messages here",
        &["5b5b"; 8].join(" "),
    ];
    reads(&cx, &page);
    assert!(is_on(&cx, &row(HARBOR)), "its line is the one shown");
    press(&mut cx, "crosspond-door");
    press(&mut cx, &row(HARBOR));
    reads(&cx, &page);

    held.borrow_mut().open.clear();
    lands(&mut cx, &net, |world| {
        world.networks = vec![trying(Stage::Finding)];
    });
    reads(&cx, &["Looking for harbor", "Looking for it"]);
    assert!(!has(&cx, "Waits for approval"), "{:?}", cx.texts());
}

#[test]
fn one_that_ended_the_connection_is_let_in_again_or_removed() {
    let ended = Connection {
        theirs: Some(allows(&[MESSAGES])),
        ours: allows(&[MESSAGES, REPOSITORIES]),
        ..apart(HARBOR, "harbor")
    };
    let (mut cx, net) = opened(world(vec![ended]));
    reads(&cx, &["harbor disconnected", "It disconnected"]);
    has_none(&cx, &[&format!("crosspond-theirs-{MESSAGES}")]);
    assert!(is_on(&cx, &app(MESSAGES)));
    press(&mut cx, "crosspond-connect-it");
    reads(&cx, &["Connect with a workspace"]);
    let address = link_to("harbor", HARBOR, Lets::OwnDevice, 1);
    types(&mut cx, "crosspond-connect-link", &address);
    for (role, stands) in [(MESSAGES, true), (REPOSITORIES, true), (RELEASE, false)] {
        assert_eq!(is_on(&cx, &format!("crosspond-connect-{role}")), stands);
    }
    press(&mut cx, "crosspond-cancel");
    lands(&mut cx, &net, |world| {
        world.networks = vec![apart(HARBOR, "harbor")];
    });
    reads(&cx, &["Let in, not connected yet"]);
}

/// More networks than one page lists, harbor behind all of them.
fn many() -> Vec<Connection> {
    let before = (1..=crosspond_contract::MAX_PAGE as u8).map(|n| Connection {
        link: Some(u64::from(n) + 10),
        theirs: Some(allows(&[MESSAGES])),
        ..apart([n; 32], &format!("inlet{n}"))
    });
    let known = harbor(&[MESSAGES, REPOSITORIES, RELEASE], &[MESSAGES]);
    before.chain([known]).collect()
}

fn ticks(cx: &TestAppContext) -> [bool; 4] {
    let of = |role| is_on(cx, &format!("crosspond-connect-{role}"));
    [MESSAGES, REPOSITORIES, RELEASE, NOTICES].map(of)
}

#[test]
fn a_network_in_no_row_that_is_loaded_keeps_what_it_uses_as_it_is_connected_again() {
    let (mut cx, _) = opened(world(many()));
    has_none(&cx, &[&row(HARBOR)]);
    press(&mut cx, "crosspond-connect");
    press(&mut cx, &format!("crosspond-connect-{NOTICES}"));
    assert_eq!(ticks(&cx), [true, false, false, true]);
    let address = link_to("harbor", HARBOR, Lets::OwnDevice, 1);
    types(&mut cx, "crosspond-connect-link", &address);
    assert_eq!(ticks(&cx), [true, true, true, false]);
    assert!(!has(&cx, "harbor’s owner gets a request"));
    press(&mut cx, "crosspond-connect-ask");
    let connects = Op::ConnectWith {
        address,
        roles: vec![MESSAGES.into(), REPOSITORIES.into(), RELEASE.into()],
        why: String::new(),
    };
    assert_eq!(sent(&cx), [crosspond(connects)]);
}

#[test]
fn what_was_ticked_before_the_link_came_stays_for_a_network_nothing_is_known_of() {
    let (mut cx, _) = opened(world(many()));
    press(&mut cx, "crosspond-connect");
    press(&mut cx, &format!("crosspond-connect-{NOTICES}"));
    let address = link_to("cove", COVE, Lets::OwnDevice, 1);
    types(&mut cx, "crosspond-connect-link", &address);
    assert_eq!(ticks(&cx), [true, false, false, true]);
    assert!(has(&cx, "cove’s owner gets a request"));
}

#[test]
fn nobody_is_asked_while_what_the_network_uses_is_not_read() {
    let mut unread = world(vec![harbor(&[RELEASE], &[MESSAGES])]);
    unread.refuses_a_network = true;
    let (mut cx, net) = opened(unread);
    press(&mut cx, "crosspond-connect");
    let address = link_to("harbor", HARBOR, Lets::OwnDevice, 1);
    types(&mut cx, "crosspond-connect-link", &address);
    has_none(&cx, &[&format!("crosspond-connect-{MESSAGES}")]);
    assert!(is_shut(&cx, "crosspond-connect-ask"));
    net.borrow_mut().refuses_a_network = false;
    press(&mut cx, "crosspond-pasted-retry");
    assert_eq!(ticks(&cx), [false, false, true, false]);
    assert!(!is_shut(&cx, "crosspond-connect-ask"));
}

#[test]
fn the_page_of_a_network_that_is_gone_goes_with_it() {
    let (mut cx, net) = opened(world(vec![
        harbor(&[MESSAGES], &[MESSAGES]),
        apart(COVE, "cove"),
    ]));
    press(&mut cx, &row(COVE));
    reads(&cx, &["cove’s whole id"]);
    lands(&mut cx, &net, |world| {
        world.networks.retain(|network| network.network != COVE);
    });
    assert!(!has(&cx, "Nothing here"), "{:?}", cx.texts());
    assert!(
        cx.find("crosspond-disconnect").is_some(),
        "the first one is shown"
    );
    goes_to(&mut cx, &format!("network/{}", abi::hex(&COVE)));
    reads(&cx, &["Nothing here with this workspace"]);
}

#[test]
fn a_link_that_connects_nothing_says_so_and_is_never_sent() {
    let (mut cx, _) = opened(world(Vec::new()));
    press(&mut cx, "crosspond-connect");
    let invite = link_to("harbor", HARBOR, Lets::Invited([9; 32]), 1);
    let refused = [
        (invite, "This is an invite for one person"),
        (
            link_to("harbor", HARBOR, Lets::OwnDevice, 0),
            "This link names a workspace and nothing that finds it.",
        ),
        (
            "duck://harbor-5b5b5b5b".into(),
            "This link names a workspace and nothing that finds it.",
        ),
        (
            link_to("wasabi", HOME, Lets::OwnDevice, 1),
            "This is this workspace’s own link.",
        ),
        (
            "https://harbor.example".into(),
            "This isn’t a workspace’s link.",
        ),
    ];
    for (link, says) in refused {
        types(&mut cx, "crosspond-connect-link", &link);
        assert!(has(&cx, says), "{link}: {:?}", cx.texts());
        assert!(is_shut(&cx, "crosspond-connect-ask"), "{link}");
    }
    assert_eq!(sent(&cx), []);
    assert_eq!(asked(&cx), []);
}

#[test]
fn how_far_it_has_come_stands_on_its_page_and_in_the_list() {
    let stages = [
        (Stage::Finding, "Looking for harbor", "Looking for it"),
        (
            Stage::Asking { link: 4 },
            "Asked harbor",
            "Waiting for its answer",
        ),
        (Stage::Declined, "harbor said no", "It said no"),
        (
            Stage::Unreached {
                why: "No computer in its link answered.".into(),
            },
            "Couldn’t reach harbor",
            "Couldn’t be reached",
        ),
    ];
    for (stage, page, list) in stages {
        let (cx, _) = opened(world(vec![trying(stage)]));
        reads(&cx, &["Not connected", page, list]);
    }
}

#[test]
fn a_network_that_was_not_asked_is_not_said_to_have_the_request() {
    let stuck = [
        (
            answers::IS_SHUT,
            "harbor takes no requests",
            "It takes no requests",
        ),
        (
            "no computer of it answers",
            "Couldn’t ask harbor yet",
            "Not asked yet",
        ),
    ];
    for (why, page, list) in stuck {
        let asking = Connection {
            stuck: Some(why.into()),
            ..trying(Stage::Asking { link: 4 })
        };
        let (cx, _) = opened(world(vec![asking]));
        reads(&cx, &[page, list]);
        assert!(!has(&cx, "Asked harbor"));
    }
}

#[test]
fn a_request_is_taken_back_from_the_page_it_stands_on() {
    let (mut cx, net) = opened(world(vec![trying(Stage::Asking { link: 4 })]));
    press(&mut cx, "crosspond-take-back");
    assert_eq!(sent(&cx), [decided(Decision::Part)]);
    lands(&mut cx, &net, |world| world.networks.clear());
    reads(&cx, &["No workspace is connected"]);
}

#[test]
fn one_that_was_not_reached_is_tried_again_by_anybody_and_removed_by_whoever_decides() {
    let why = "No computer in its link answered.".to_owned();
    let unreached = || World {
        holder: Holder::Account(KEEPER),
        ..world(vec![trying(Stage::Unreached { why: why.clone() })])
    };
    let (mut cx, net) = opened(unreached());
    reads(&cx, &[&why]);
    assert!(is_shut(&cx, "crosspond-remove"));
    press(&mut cx, "crosspond-try-again");
    let again = crosspond(Op::LookAgain { network: HARBOR });
    assert_eq!(sent(&cx), [again]);
    lands(&mut cx, &net, |world| {
        world.holder = Holder::Account(READER);
    });
    press(&mut cx, "crosspond-remove");
    assert_eq!(sent(&cx)[1..], [decided(Decision::Part)]);
}

#[test]
fn what_carries_nothing_yet_has_no_link_to_give_and_calls_nobody() {
    let carries_nothing = |networks| World {
        address: None,
        ..world(networks)
    };
    let why = "No computer of wasabi carries its connections yet";
    let (cx, _) = opened(carries_nothing(Vec::new()));
    assert!(has(&cx, why));
    has_none(&cx, &["crosspond-address"]);
    let (cx, _) = opened(carries_nothing(vec![trying(Stage::Finding)]));
    assert!(has(&cx, why));
    assert!(!has(&cx, "One of wasabi’s computers is calling"));
}

#[test]
fn this_networks_link_is_copied_whole_and_shown_by_its_name_alone() {
    let (mut cx, net) = opened(world(Vec::new()));
    reads(&cx, &["wasabi’s link", "duck://wasabi-72727272"]);
    press(&mut cx, "crosspond-address");
    let address = net.borrow().address.clone();
    assert_eq!(cx.host().requests::<ClipboardWrite>(), [address.unwrap()]);
}
