//! A network that is connected: each app on either side, what it may copy and what is copied from it, and
//! the ways to end it.
use super::*;

fn shared(repos: &[&str], wish: Option<&str>) -> Sharing {
    Sharing {
        repos: Shared::These(repos.iter().map(|repo| (*repo).to_owned()).collect()),
        wish: wish.map(|repo| Wish {
            asked: 4,
            repo: repo.into(),
            since: 0,
            approval: None,
        }),
        declined: false,
    }
}

fn anvil(state: Syncing, synced: Option<u64>) -> Mirror {
    Mirror {
        local: "harbor-anvil".into(),
        link: OVER,
        repo: "anvil".into(),
        state,
        synced,
    }
}

#[test]
fn each_app_shows_what_both_networks_say_of_it() {
    let on_here = [MESSAGES, RELEASE, NOTICES];
    let (cx, _) = opened(world(vec![harbor(&on_here, &[MESSAGES, REPOSITORIES])]));
    let stands = [
        (MESSAGES, true),
        (REPOSITORIES, false),
        (RELEASE, true),
        (NOTICES, true),
    ];
    for (role, on) in stands {
        assert_eq!(is_on(&cx, &app(role)), on, "{role}");
    }
    reads(&cx, &["Works once harbor turns it on too."]);
    reads(&cx, &["Messages and phone notifications"]);
    has_none(&cx, &[&app(LOGO)]);
}

#[test]
fn an_app_is_turned_off_and_on_with_a_press() {
    let (mut cx, _) = opened(world(vec![harbor(&[MESSAGES], &[MESSAGES])]));
    press(&mut cx, &app(MESSAGES));
    press(&mut cx, &app(RELEASE));
    let role = RELEASE.to_owned();
    let presses = [
        decided(Decision::StopTaking {
            role: MESSAGES.into(),
        }),
        decided(Decision::Take {
            role,
            welcome: None,
        }),
    ];
    assert_eq!(sent(&cx), presses);
}

#[test]
fn turning_repositories_on_shares_nothing_and_asks_which() {
    let (mut cx, _) = opened(world(vec![harbor(&[], &[REPOSITORIES])]));
    press(&mut cx, &app(REPOSITORIES));
    assert_eq!(sent(&cx).len(), 1);
    reads(&cx, &["What may harbor copy?", "Share"]);
    press(&mut cx, "crosspond-cancel");
    assert_eq!(sent(&cx).len(), 1);
    has_none(&cx, &["crosspond-share-yes"]);
}

#[test]
fn its_people_write_to_anyone_only_once_that_is_turned_on() {
    let (mut cx, net) = opened(world(vec![harbor(&[MESSAGES], &[MESSAGES])]));
    assert!(!is_on(&cx, "crosspond-direct"));
    press(&mut cx, "crosspond-direct");
    let lets = chat_contract::Op::LetDirect {
        network: HARBOR,
        may: true,
    };
    let lets = Call {
        target: chat_contract::PROGRAM.into(),
        body: abi::encode(&lets),
    };
    assert_eq!(sent(&cx), [lets]);
    has_none(&cx, &["crosspond-room"]);
    lands(&mut cx, &net, |world| {
        world.writes_directly = true;
        world.room = true;
    });
    assert!(is_on(&cx, "crosspond-direct"));
    assert!(cx.find("crosspond-room").is_some());
}

#[test]
fn what_it_asks_for_beside_what_it_has_is_answered_over_its_page() {
    let more = Connection {
        asks: asks(9, &[RELEASE], None),
        ..harbor(&[MESSAGES], &[MESSAGES, RELEASE])
    };
    let (mut cx, _) = opened(world(vec![more]));
    reads(
        &cx,
        &[
            "App updates asked",
            "harbor turned on app updates with wasabi",
        ],
    );
    press(&mut cx, "crosspond-accept");
    press(&mut cx, "crosspond-decline");
    let yes = Op::Accept {
        network: HARBOR,
        roles: vec![RELEASE.into()],
        asked: Some(9),
    };
    let no = Op::Decline {
        network: HARBOR,
        asked: 9,
    };
    assert_eq!(sent(&cx), [crosspond(yes), crosspond(no)]);
}

#[test]
fn what_it_asks_for_and_waits_in_approvals_is_answered_there() {
    let mut more = Connection {
        asks: asks(9, &[RELEASE], None),
        ..harbor(&[REPOSITORIES], &[REPOSITORIES, RELEASE])
    };
    if let Some(asked) = &mut more.asks {
        asked.approval = Some(12);
    }
    let mut sharing = shared(&[], Some("core"));
    if let Some(wish) = &mut sharing.wish {
        wish.approval = Some(13);
    }
    let by_vote = World {
        holder: Holder::Vote,
        sharing,
        ..world(vec![more])
    };
    let (mut cx, _, _) = opened_as(DESKTOP, by_vote, Votes::of_five());
    let answers = [
        "crosspond-accept",
        "crosspond-decline",
        "crosspond-wish-yes",
        "crosspond-wish-no",
    ];
    has_none(&cx, &answers);
    press(&mut cx, "crosspond-asks-for-more-request");
    press(&mut cx, "crosspond-wish-request");
    assert_eq!(visited(&cx), ["acme/approvals/12", "acme/approvals/13"]);
}

#[test]
fn a_change_that_would_be_voted_on_is_told_of_before_any_press() {
    let by_vote = World {
        holder: Holder::Vote,
        ..world(vec![harbor(&[MESSAGES], &[MESSAGES])])
    };
    let (mut cx, _, _) = opened_as(DESKTOP, by_vote, Votes::of_five());
    let each = "Each change here is put up for approval first";
    let news = "Nothing changes";
    assert!(has(&cx, each) & !has(&cx, news), "{:?}", cx.texts());
    press(&mut cx, "crosspond-disconnect");
    assert!(has(&cx, news), "{:?}", cx.texts());
    press(&mut cx, "crosspond-cancel");
    press(&mut cx, "crosspond-door");
    assert!(has(&cx, each) & !has(&cx, news), "{:?}", cx.texts());
    press(&mut cx, "crosspond-position-0");
    assert!(has(&cx, news), "{:?}", cx.texts());
}

#[test]
fn what_is_on_here_is_told_before_it_has_said_what_is_on_there() {
    let silent = Connection {
        theirs: None,
        ..harbor(&[MESSAGES], &[])
    };
    let (mut cx, net) = opened(world(vec![silent]));
    assert!(!cx.has_text("Nothing is on for it"), "{:?}", cx.texts());
    lands(&mut cx, &net, |world| {
        world.networks = vec![harbor(&[MESSAGES], &[])];
    });
    reads(&cx, &["Nothing is on for it"]);
}

#[test]
fn either_side_has_a_column_only_where_the_page_is_wide_enough() {
    let theirs = format!("crosspond-theirs-{MESSAGES}");
    let shown = |width: f32| {
        let networks = vec![harbor(&[MESSAGES], &[MESSAGES])];
        let (mut cx, _, _) = opened_as((width, 900.), world(networks), Votes::of_five());
        goes_to(&mut cx, &format!("network/{}", abi::hex(&HARBOR)));
        cx.find(&theirs).is_some()
    };
    let widths = [368., 460., 660., 1440.];
    assert_eq!(widths.map(shown), [false, true, false, true]);
}

#[test]
fn a_repository_it_asks_for_is_shared_beside_the_others_or_refused() {
    let world = World {
        sharing: shared(&["programs"], Some("core")),
        ..world(vec![harbor(&[REPOSITORIES], &[REPOSITORIES])])
    };
    let (mut cx, _) = opened(world);
    reads(&cx, &["harbor asks to copy core", "Shared: programs"]);
    press(&mut cx, "crosspond-wish-yes");
    press(&mut cx, "crosspond-wish-no");
    let yes = forge_sync_contract::Op::Share {
        network: HARBOR,
        repos: Shared::These(vec!["programs".into(), "core".into()]),
        asked: Some(4),
    };
    let no = forge_sync_contract::Op::Decline {
        network: HARBOR,
        asked: 4,
    };
    assert_eq!(sent(&cx), [copying(yes), copying(no)]);
}

#[test]
fn a_shared_repository_no_computer_here_sends_leads_to_where_one_is_chosen() {
    let (mut cx, net) = opened(World {
        sends: false,
        ..world(vec![harbor(&[REPOSITORIES], &[REPOSITORIES])])
    });
    has_none(&cx, &["crosspond-row-sends"]);
    lands(&mut cx, &net, |world| {
        world.sharing = shared(&["core"], None)
    });
    reads(
        &cx,
        &[
            "No computer of wasabi sends them yet",
            "harbor can copy them once you choose one.",
        ],
    );
    press(&mut cx, "crosspond-sends");
    let page = format!("{SOFTWARE}/{}", forge_sync_contract::PROGRAM);
    assert_eq!(visited(&cx), [page]);
    lands(&mut cx, &net, |world| world.sends = true);
    has_none(&cx, &["crosspond-row-sends"]);
}

#[test]
fn every_repository_is_shared_only_once_that_is_picked() {
    let (mut cx, net) = opened(World {
        sharing: shared(&["core"], None),
        ..world(vec![harbor(&[REPOSITORIES], &[REPOSITORIES])])
    });
    press(&mut cx, "crosspond-share");
    assert!(is_shut(&cx, "crosspond-share-yes"), "nothing changed yet");
    press(&mut cx, "crosspond-share-1");
    has_none(&cx, &["crosspond-repo-core"]);
    press(&mut cx, "crosspond-share-yes");
    let shares = |repos| {
        copying(forge_sync_contract::Op::Share {
            network: HARBOR,
            repos,
            asked: None,
        })
    };
    assert_eq!(sent(&cx), [shares(Shared::All)]);

    lands(&mut cx, &net, |world| world.sharing.repos = Shared::All);
    reads(&cx, &["Shared: every repository"]);
    press(&mut cx, "crosspond-share");
    press(&mut cx, "crosspond-share-0");
    reads(&cx, &["Share nothing"]);
    press(&mut cx, "crosspond-share-yes");
    assert_eq!(sent(&cx)[1..], [shares(Shared::These(Vec::new()))]);
}

#[test]
fn one_of_many_repositories_is_found_by_its_name() {
    let repos = (0..12).map(|n| format!("repo-{n:02}"));
    let (mut cx, _) = opened(World {
        repos: repos.chain(["anvil".to_owned()]).collect(),
        sharing: shared(&["core"], None),
        ..world(vec![harbor(&[REPOSITORIES], &[REPOSITORIES])])
    });
    press(&mut cx, "crosspond-share");
    assert!(
        is_on(&cx, "crosspond-repo-core"),
        "one that is shared and gone from here can be unticked"
    );
    cx.simulate_input("crosspond-find", "ANV");
    cx.run_until_parked();
    assert!(cx.find("crosspond-repo-anvil").is_some());
    has_none(&cx, &["crosspond-repo-repo-01", "crosspond-repo-core"]);
    cx.simulate_input("crosspond-find", "nothing so called");
    cx.run_until_parked();
    reads(&cx, &["No repository has that in its name."]);
}

#[test]
fn one_of_its_repositories_is_copied_here_by_a_vote_under_a_name_nobody_has() {
    let (mut cx, _) = opened(world(vec![harbor(&[REPOSITORIES], &[REPOSITORIES])]));
    press(&mut cx, "crosspond-copy");
    cx.simulate_input("crosspond-copy-there", "core");
    cx.run_until_parked();
    reads(&cx, &["There is a repository of that name here already."]);
    assert!(is_shut(&cx, "crosspond-copy-yes"));
    cx.simulate_input("crosspond-copy-here", "harbor-core");
    cx.run_until_parked();
    press(&mut cx, "crosspond-copy-yes");
    let mirror = forge_sync_contract::Op::Mirror {
        local: "harbor-core".into(),
        link: OVER,
        repo: "core".into(),
    };
    assert_eq!(asked(&cx), [voted(REPOSITORIES, copying(mirror))]);
    assert_eq!(sent(&cx), [], "even whoever holds the links asks");
    reads(&cx, &["Copy core of harbor here as harbor-core"]);
}

#[test]
fn anybody_here_gets_what_is_new_in_a_copy() {
    let why = "harbor does not share it".to_owned();
    let (mut cx, net) = opened(World {
        holder: Holder::Account(KEEPER),
        mirrors: vec![anvil(Syncing::Failed { why }, None)],
        ..world(vec![harbor(&[REPOSITORIES], &[REPOSITORIES])])
    });
    assert!(has(&cx, "it didn’t come: harbor does not share it"));
    press(&mut cx, "crosspond-fetch-harbor-anvil");
    let sync = forge_sync_contract::Op::Sync {
        local: "harbor-anvil".into(),
    };
    assert_eq!(sent(&cx), [copying(sync)]);
    lands(&mut cx, &net, |world| {
        world.mirrors = vec![anvil(Syncing::Idle, Some(TIP))];
    });
    assert!(has(&cx, "as it was last fetched"));
}

#[test]
fn it_is_let_go_or_kept_out_after_one_question() {
    let (mut cx, net) = opened(world(vec![harbor(&[MESSAGES], &[MESSAGES])]));
    press(&mut cx, "crosspond-disconnect");
    reads(&cx, &["Disconnect harbor?", "It may ask to connect again."]);
    assert_eq!(sent(&cx), []);
    press(&mut cx, "crosspond-disconnect-yes");
    press(&mut cx, "crosspond-keep-out");
    reads(&cx, &["Keep harbor out?"]);
    press(&mut cx, "crosspond-keep-out-yes");
    let refuse = crosspond(Op::Refuse { network: HARBOR });
    assert_eq!(sent(&cx), [decided(Decision::Part), refuse]);
    lands(&mut cx, &net, |world| {
        world.position = Position::Open {
            roles: vec![MESSAGES.into()],
            greeting: None,
        };
    });
    press(&mut cx, "crosspond-disconnect");
    assert!(has(&cx, "so it can come right back"));
}

#[test]
fn a_network_whose_apps_answer_nothing_of_this_still_shows_its_apps() {
    let (cx, _) = opened(World {
        has_apps: false,
        ..world(vec![harbor(&[MESSAGES, REPOSITORIES], &[MESSAGES])])
    });
    assert!(is_on(&cx, &app(MESSAGES)));
    has_none(
        &cx,
        &["crosspond-direct", "crosspond-share", "crosspond-copy"],
    );
}

#[test]
fn a_network_that_is_not_reached_says_why_on_its_page() {
    let stuck = Connection {
        stuck: Some("no computer of it answers".into()),
        ..harbor(&[MESSAGES], &[MESSAGES])
    };
    let (cx, _) = opened(world(vec![stuck]));
    reads(
        &cx,
        &["Not everything gets through right now: no computer of it answers"],
    );
}
