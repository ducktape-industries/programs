//! A network that asks to connect: what it says of itself, and each answer to it.
use super::*;

const WANTS: [&str; 3] = [RELEASE, REPOSITORIES, MESSAGES];

fn accepts(roles: &[&str]) -> Op {
    Op::Accept {
        network: HARBOR,
        roles: roles.iter().map(|role| (*role).to_owned()).collect(),
        asked: Some(7),
    }
}

#[test]
fn it_is_shown_with_its_reason_its_whole_id_and_each_app_it_would_use() {
    let (cx, _) = opened(world(vec![stranger(&WANTS)]));
    reads(
        &cx,
        &[
            "Asking to connect",
            "Wants to connect with wasabi",
            "We build the harbor app on yours.",
            "What harbor may use here",
            "Messages, repositories and app updates",
            &["5b5b"; 8].join(" "),
        ],
    );
    for role in WANTS {
        assert!(is_on(&cx, &format!("crosspond-tick-{role}")), "{role}");
    }
    has_none(&cx, &["crosspond-tick-push", "crosspond-disconnect"]);
}

#[test]
fn it_is_let_in_with_the_apps_that_stay_ticked() {
    let (mut cx, _) = opened(world(vec![stranger(&WANTS)]));
    press(&mut cx, &format!("crosspond-tick-{REPOSITORIES}"));
    press(&mut cx, "crosspond-accept");
    assert_eq!(sent(&cx), [crosspond(accepts(&[MESSAGES, RELEASE]))]);
    hears(
        &cx,
        "Done: Let harbor connect and use messages and app updates",
    );
    has_none(&cx, &["crosspond-share-yes"]);
}

#[test]
fn letting_it_copy_repositories_asks_which_ones_next() {
    let (mut cx, net) = opened(world(vec![stranger(&WANTS)]));
    press(&mut cx, "crosspond-accept");
    reads(&cx, &["What may harbor copy?"]);
    assert!(is_shut(&cx, "crosspond-share-yes"), "nothing is picked");
    lands(&mut cx, &net, |world| {
        world.networks = vec![harbor(&WANTS, &WANTS)];
    });
    reads(&cx, &["What may harbor copy?"]);
    press(&mut cx, "crosspond-repo-programs");
    press(&mut cx, "crosspond-share-yes");
    let shares = copying(forge_sync_contract::Op::Share {
        network: HARBOR,
        repos: Shared::These(vec!["programs".into()]),
        asked: None,
    });
    assert_eq!(sent(&cx)[1..], [shares]);
    has_none(&cx, &["crosspond-share-yes"]);
}

#[test]
fn a_no_answers_that_very_request() {
    let (mut cx, net) = opened(world(vec![stranger(&WANTS)]));
    press(&mut cx, "crosspond-decline");
    let no = Op::Decline {
        network: HARBOR,
        asked: 7,
    };
    assert_eq!(sent(&cx), [crosspond(no)]);
    hears(&cx, "Done: Keep harbor out");
    lands(&mut cx, &net, |world| world.networks.clear());
    reads(&cx, &["No workspace is connected"]);
}

#[test]
fn accepting_takes_at_least_one_app() {
    let (mut cx, _) = opened(world(vec![stranger(&[MESSAGES])]));
    press(&mut cx, &format!("crosspond-tick-{MESSAGES}"));
    reads(&cx, &["Tick at least one to accept."]);
    assert!(is_shut(&cx, "crosspond-accept"));
    assert!(!is_shut(&cx, "crosspond-decline"));
}

#[test]
fn one_that_asks_only_for_apps_this_network_lacks_can_be_told_no() {
    let (cx, _) = opened(world(vec![stranger(&["board/shared"])]));
    reads(&cx, &["It asks for apps this workspace doesn’t have."]);
    assert!(is_shut(&cx, "crosspond-accept"));
    assert!(!is_shut(&cx, "crosspond-decline"));
}

#[test]
fn where_nobody_holds_the_links_the_answer_is_put_to_the_vote() {
    let world = World {
        holder: Holder::Vote,
        ..world(vec![stranger(&[MESSAGES])])
    };
    let (mut cx, _, _) = opened_as(DESKTOP, world, Votes::of_five());
    press(&mut cx, "crosspond-accept");
    assert_eq!(
        asked(&cx),
        [voted("crosspond", crosspond(accepts(&[MESSAGES])))]
    );
    assert_eq!(sent(&cx), []);
    reads(&cx, &["Let harbor connect and use messages"]);
}

#[test]
fn a_request_that_waits_in_approvals_is_answered_there_and_here_only_with_less() {
    let waits = |approval| {
        let mut asks = stranger(&[MESSAGES, RELEASE]);
        if let Some(asked) = &mut asks.asks {
            asked.approval = approval;
        }
        asks
    };
    let by_vote = |networks| World {
        holder: Holder::Vote,
        ..world(networks)
    };
    let (mut cx, _, _) = opened_as(DESKTOP, by_vote(vec![waits(Some(12))]), Votes::of_five());
    has_none(&cx, &["crosspond-accept", "crosspond-decline"]);
    assert!(has(&cx, "Its request waits in Approvals."));
    press(&mut cx, "crosspond-request");
    assert_eq!(visited(&cx), ["acme/approvals/12"]);
    press(&mut cx, &format!("crosspond-tick-{RELEASE}"));
    press(&mut cx, "crosspond-accept");
    let less = crosspond(accepts(&[MESSAGES]));
    assert_eq!(asked(&cx), [voted("crosspond", less)]);

    let (cx, _) = opened(world(vec![waits(Some(12))]));
    has_none(&cx, &["crosspond-request"]);
    assert!(
        !is_shut(&cx, "crosspond-accept"),
        "whoever holds the links answers here too"
    );
}

#[test]
fn whoever_holds_no_links_here_sees_who_does_and_presses_nothing() {
    let world = World {
        holder: Holder::Account(KEEPER),
        ..world(vec![stranger(&[MESSAGES])])
    };
    let (cx, _) = opened(world);
    reads(&cx, &["Only person-40 can change this."]);
    let shut = [
        "crosspond-accept",
        "crosspond-decline",
        "crosspond-connect",
        "crosspond-tick-crosspond/messaging",
    ];
    for id in shut {
        assert!(is_shut(&cx, id), "{id}");
    }
}

#[test]
fn a_request_that_is_over_leaves_the_page_of_a_vote_about_it_empty_of_it() {
    let motion = voted("crosspond", crosspond(accepts(&[MESSAGES])));
    let stands = World {
        holder: Holder::Vote,
        ..world(vec![stranger(&[MESSAGES])])
    };
    let (mut cx, net, _) = opened_as(DESKTOP, stands, Votes::waits_for(motion));
    let says = "Let harbor connect and use messages";
    reads(&cx, &[says]);
    lands(&mut cx, &net, |world| {
        world.networks[0].asks = asks(8, &[MESSAGES], Some("Once more."));
    });
    reads(&cx, &["Once more."]);
    assert!(!cx.has_text(says), "{:?}", cx.texts());
}
