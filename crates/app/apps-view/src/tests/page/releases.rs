//! The page where the network runs release: what the networks it follows sent, put on by the reader's
//! own press, and the row that says whose updates come here and whether they install by themselves.
use super::*;

const NOTE: &str = "Drafts are kept for each thread.";
const ROW: &str = "app-updates-from";
const SWITCH: &str = "automatic-3-stable";
const UNFOLLOW: &str = "unfollow-3-stable";
const AT: u64 = HEIGHT + 2 * NOTICE;

impl Default for Releases {
    fn default() -> Self {
        Self {
            follows: vec![by_hand()],
            linked: Some(vec![SEALPOND]),
            may_update: Some(false),
            has_asked: false,
            arrivals: Vec::new(),
            ring: 21,
            is_held: false,
        }
    }
}

fn by_hand() -> release::Follow {
    release::Follow {
        link: SEALPOND,
        channel: release::STABLE.into(),
        auto: false,
        ring: Some(21),
        state: release::Following::Following,
    }
}

fn automatic() -> release::Follow {
    release::Follow {
        auto: true,
        ..by_hand()
    }
}

fn on_release(releases: Releases) -> Network {
    Network {
        runs: vec![
            ("identity", 5),
            (CROSSPOND, 6),
            ("files", 7),
            (release::PROGRAM, 8),
        ],
        accounts_offered: NEEDS_NEWER,
        crosspond_offered: NEEDS_NEWER,
        releases: Some(releases),
        ..Network::default()
    }
}

fn follows_by(releases: Releases) -> TestAppContext {
    let mut cx = network(on_release(releases));
    press(&mut cx, ROW);
    cx
}

fn code_sent(byte: u8) -> release::Code {
    release::Code {
        blob: blob(byte),
        len: 3,
    }
}

fn new_code(app: &str, byte: u8) -> release::What {
    release::What::Program {
        name: app.into(),
        code: code_sent(byte),
        params: release::Params::Kept,
    }
}

fn arrival(n: u64, what: release::What, state: release::State) -> release::Arrival {
    release::Arrival {
        n,
        link: SEALPOND,
        released: release::Released {
            channel: release::STABLE.into(),
            n: 40 + n,
            what,
            note: NOTE.into(),
            source: None,
            tag: None,
        },
        height: 9,
        fetches: Vec::new(),
        state,
        revision: 1,
    }
}

fn two_came() -> Releases {
    let was_held = release::State::Review {
        why: "! op::Carry: a field moved".into(),
        over: blob(LIVE),
    };
    let accounts = new_code("identity", IDENTITY);
    let crosspond = new_code(CROSSPOND, NEW_CROSSPOND);
    Releases {
        arrivals: vec![
            arrival(1, accounts, release::State::ReadyToSet),
            arrival(2, crosspond, was_held),
        ],
        ..Releases::default()
    }
}

fn settles(arrivals: &[u64]) -> Vec<release::Op> {
    let arrivals = arrivals.iter().copied();
    arrivals
        .map(|arrival| release::Op::Settle { arrival })
        .collect()
}

fn told(cx: &TestAppContext) -> Vec<release::Op> {
    cx.host().requests::<Submit<Release>>()
}

fn votes(cx: &TestAppContext) -> Vec<valset::Op> {
    cx.host().requests::<Submit<Valset>>()
}

fn is_disabled(cx: &TestAppContext, id: &str) -> bool {
    let interactivity = cx.interactivity(id);
    interactivity.aria.disabled == Some(true) && interactivity.on_click.is_none()
}

#[test]
fn update_all_puts_on_what_a_followed_network_sent_and_has_release_read_it_anew() {
    for touch in [false, true] {
        let mut cx = network(Network {
            touch,
            ..on_release(two_came())
        });
        reads(
            &cx,
            &[
                "3 running · 2 to add · 2 updates · you hold a validator vote",
                "Update all · 2",
            ],
        );
        press(&mut cx, "apps-update-all");
        let mut sent = vec![
            voted(&over("identity", IDENTITY, 5, AT)),
            voted(&over(CROSSPOND, NEW_CROSSPOND, 6, AT)),
        ];
        assert_eq!(votes(&cx), sent);
        assert_eq!(
            cx.host().requests::<Submit<::updates::Updates>>(),
            vec![whole(AT)]
        );
        assert_eq!(told(&cx), settles(&[1, 2]));
        assert!(cx.host().requests::<OpCatalogPut>().is_empty());
        reads(&cx, &["Updates around 3:42 PM"]);

        press(&mut cx, "apps-take-back");
        sent.extend([CROSSPOND, "identity"].map(|program| {
            voted(&Op::Cancel {
                height: AT,
                program: program.into(),
            })
        }));
        assert_eq!(votes(&cx), sent);
        assert_eq!(told(&cx), settles(&[1, 2, 1, 2]));
    }
}

#[test]
fn an_update_programs_refuses_is_named_though_release_reads_the_set_anew_in_the_same_frame() {
    let mut cx = network(Network {
        programs_rule: |_, change| match change.program() {
            CROSSPOND => Err(Error::new("wrong_state", "its name is on hold")),
            _ => Ok(()),
        },
        ..on_release(two_came())
    });
    press(&mut cx, "apps-update-all");
    reads(
        &cx,
        &["Crosspond: Vote passed, change refused: wrong_state: its name is on hold"],
    );
}

#[test]
fn update_all_has_release_fetch_what_is_not_here_yet_and_puts_on_the_rest() {
    let failed = release::State::Failed {
        why: "the link was away".into(),
    };
    let accounts = new_code("identity", IDENTITY);
    let crosspond = new_code(CROSSPOND, NEW_CROSSPOND);
    let mut cx = network(on_release(Releases {
        arrivals: vec![
            arrival(1, accounts, failed),
            arrival(2, crosspond, release::State::ReadyToSet),
        ],
        ..Releases::default()
    }));
    press(&mut cx, "app-identity");
    reads(
        &cx,
        &[
            "Update all · 2",
            "Update failed",
            "Bringing it here failed: the link was away",
            "Try again",
        ],
    );
    press(&mut cx, "apps-update-all");
    let fetched = vec![release::Op::Go { arrival: 1 }];
    assert_eq!(told(&cx), [fetched, settles(&[2])].concat());
    assert_eq!(
        cx.host().requests::<Submit<Programs>>(),
        vec![over(CROSSPOND, NEW_CROSSPOND, 6, AT)]
    );
    reads(&cx, &["Fetching", "Updating"]);
}

fn newer_core() -> release::What {
    let platform = |platform: Platform| release::Platform {
        name: platform.name,
        node: code_sent(NEW_CORE),
        halo: code_sent(NEW_CORE + 1),
    };
    release::What::Core {
        protocol: RUNNING,
        platforms: platforms(NEW_CORE).into_iter().map(platform).collect(),
    }
}

fn a_core_and_a_web_app_came(state: &release::State) -> Network {
    let web = release::What::Web {
        code: code_sent(WEB),
    };
    let arrivals = vec![
        arrival(1, newer_core(), state.clone()),
        arrival(2, web, state.clone()),
    ];
    Network {
        protocol: RUNNING,
        serves: Serves::NoneVoted,
        core: Some(Cores::default()),
        ..on_release(Releases {
            arrivals,
            ..Releases::default()
        })
    }
}

#[test]
fn a_core_and_a_web_app_that_came_are_each_put_up_by_a_validators_press() {
    let mut cx = network(a_core_and_a_web_app_came(&release::State::ReadyToSet));
    press(&mut cx, "app-core");
    reads(
        &cx,
        &[
            "4 running · 2 to add · 2 updates · you hold a validator vote",
            "All 6",
            "Running 4",
            "Update all · 2",
            NOTE,
            PAUSES,
        ],
    );
    press(&mut cx, "apps-update");
    press(&mut cx, "app-web");
    press(&mut cx, "apps-update");
    assert_eq!(votes(&cx), vec![core_vote(), voted_web()]);
    assert_eq!(told(&cx), settles(&[1, 2]));
    assert!(cx.host().requests::<OpCorePut>().is_empty());
    assert!(cx.host().requests::<OpCatalogPut>().is_empty());
    press(&mut cx, "app-core");
    reads(&cx, &["Updating", "0 of 1 computer"]);
}

#[test]
fn a_core_that_is_not_here_yet_is_fetched_first_and_not_put_to_the_vote() {
    let mut cx = network(a_core_and_a_web_app_came(&release::State::Announced));
    press(&mut cx, "app-core");
    reads(
        &cx,
        &["Updating brings it here first. It is put on by the press after that."],
    );
    press(&mut cx, "apps-update");
    assert_eq!(told(&cx), vec![release::Op::Go { arrival: 1 }]);
    assert!(votes(&cx).is_empty());
    reads(&cx, &["Its new code is being brought here."]);
    assert!(cx.find("apps-update").is_none(), "{:?}", cx.texts());
}

fn a_core_waits_for_valset(valset_stands: release::State) -> Network {
    let valset = new_code("valset", NEW_VALSET);
    Network {
        protocol: RUNNING,
        runs: vec![("valset", 4), ("files", 7), (release::PROGRAM, 8)],
        core: Some(Cores {
            heard: false,
            ..Cores::default()
        }),
        offers: vec![offered("valset", "Validators", LIVE)],
        ..on_release(Releases {
            arrivals: vec![
                arrival(1, newer_core(), release::State::ReadyToSet),
                arrival(2, valset, valset_stands),
            ],
            ..Releases::default()
        })
    }
}

#[test]
fn a_core_goes_after_the_valset_that_came_with_it_which_goes_by_the_same_press_once_it_is_here() {
    for state in [release::State::Requesting, release::State::ReadyToSet] {
        let is_here = state == release::State::ReadyToSet;
        let mut cx = network(a_core_waits_for_valset(state));
        press(&mut cx, "app-core");
        press(&mut cx, "apps-update");
        reads(
            &cx,
            &[
                "Network software goes after Validators: the Validators this network runs now does not know the vote for it yet. Update Network software once Validators has landed.",
            ],
        );
        assert!(votes(&cx).is_empty());
        assert_eq!(cx.find("apps-update-checked").is_some(), is_here);
        if is_here {
            press(&mut cx, "apps-update-checked");
            assert_eq!(votes(&cx), vec![voted(&over("valset", NEW_VALSET, 4, AT))]);
            assert_eq!(told(&cx), settles(&[2]));
        }
    }
}

#[test]
fn an_update_says_who_sent_it_what_it_changes_and_why_it_was_not_installed_by_itself() {
    let mut cx = network(on_release(two_came()));
    press(&mut cx, "app-ducktape-industries/crosspond");
    reads(
        &cx,
        &[
            NOTE,
            "sealpond · release 42",
            "It was not installed by itself, because the new code may not fit what runs here.",
        ],
    );
    assert!(cx.find("apps-update").is_some(), "{:?}", cx.texts());
    press(&mut cx, "apps-code");
    reads(
        &cx,
        &[
            &code(LIVE),
            &code(NEW_CROSSPOND),
            "! op::Carry: a field moved",
        ],
    );
}

#[test]
fn a_release_that_changes_an_apps_own_settings_is_not_put_on_from_here() {
    let changed = release::What::Program {
        name: "identity".into(),
        code: code_sent(IDENTITY),
        params: release::Params::Changed,
    };
    let mut cx = network(on_release(Releases {
        arrivals: vec![arrival(1, changed, release::State::ReadyToSet)],
        ..Releases::default()
    }));
    press(&mut cx, "app-identity");
    reads(
        &cx,
        &[
            "It also changes the app's own settings, which this page does not do. Whoever holds the app's name puts it on.",
        ],
    );
    for id in ["apps-update", "apps-update-all"] {
        assert!(cx.find(id).is_none(), "{id}: {:?}", cx.texts());
    }
}

#[test]
fn a_reader_release_does_not_tell_has_nothing_fetched() {
    let failed = release::State::Failed {
        why: "the link was away".into(),
    };
    let mut cx = network(Network {
        voice: false,
        ..on_release(Releases {
            arrivals: vec![arrival(1, new_code("identity", IDENTITY), failed)],
            ring: 15,
            ..Releases::default()
        })
    });
    press(&mut cx, "app-identity");
    reads(
        &cx,
        &[
            "Whoever this network tells of its updates has it brought here, or the validators' vote does.",
        ],
    );
    for id in ["apps-update", "apps-update-all"] {
        assert!(cx.find(id).is_none(), "{id}: {:?}", cx.texts());
    }
}

#[test]
fn a_network_that_follows_none_is_offered_nothing_new_by_its_nodes_pack() {
    let mut cx = network(on_release(Releases {
        follows: Vec::new(),
        ..Releases::default()
    }));
    reads(
        &cx,
        &[
            "3 running · 2 to add · you hold a validator vote",
            "All 5",
            "Running 3",
            "To add 2",
            "This network takes its updates from networks it follows. It follows none yet, so none come.",
            "Updates from",
            "no network yet",
        ],
    );
    press(&mut cx, "app-identity");
    for id in ["apps-update", "apps-update-all"] {
        assert!(cx.find(id).is_none(), "{id}: {:?}", cx.texts());
    }
}

#[test]
fn what_a_network_sent_is_offered_no_more_once_it_is_unfollowed() {
    let mut cx = follows_by(two_came());
    assert!(cx.find("apps-update-all").is_some(), "{:?}", cx.texts());
    press(&mut cx, UNFOLLOW);
    assert!(cx.find("apps-update-all").is_none(), "{:?}", cx.texts());
    reads(&cx, &["3 running · 2 to add · you hold a validator vote"]);
}

#[test]
fn update_all_removes_the_old_page_with_what_came() {
    let (mut cx, chain) = on_chain(Network {
        lists_the_old_page: true,
        ..on_release(two_came())
    });
    reads(&cx, &["Update all · 3"]);
    press(&mut cx, "apps-update-all");
    let removed = voted(&removes_the_old_page(AT));
    assert_eq!(votes(&cx).last(), Some(&removed));
    assert_eq!(told(&cx), settles(&[1, 2]));
    chain.borrow_mut().lands();
    assert!(chain.borrow().views.is_empty());
}

fn release_vote(op: &release::Op) -> valset::Op {
    valset::Op::Vote(Motion::Role {
        role: release::ROLE.into(),
        op: abi::encode(op),
    })
}

fn settings(auto: bool, ring: u64) -> release::Op {
    release::Op::Settings {
        link: SEALPOND,
        channel: release::STABLE.into(),
        auto,
        ring: Some(ring),
    }
}

fn unfollows() -> release::Op {
    release::Op::Unfollow {
        link: SEALPOND,
        channel: release::STABLE.into(),
    }
}

fn lets_release_update() -> Op {
    Op::LetUpdate {
        account: RELEASE,
        may: true,
    }
}

#[test]
fn a_network_is_followed_by_one_press_and_installs_nothing_by_itself() {
    let mut cx = follows_by(Releases {
        follows: Vec::new(),
        linked: Some(vec![SEALPOND, SEALGARDEN]),
        ..Releases::default()
    });
    reads(&cx, &["sealgarden", "sealpond", "no network yet"]);
    assert!(cx.find("follow-4").is_some(), "{:?}", cx.texts());
    press(&mut cx, "follow-3");
    let follow = release::Op::Follow {
        link: SEALPOND,
        channel: release::STABLE.into(),
        auto: false,
        ring: Some(21),
    };
    assert_eq!(votes(&cx), vec![release_vote(&follow)]);
    assert!(!cx.has_text("no network yet"), "{:?}", cx.texts());
    assert!(!cx.has_text("sealpond, automatic"), "{:?}", cx.texts());
    for id in [SWITCH, UNFOLLOW, "follow-4"] {
        assert!(cx.find(id).is_some(), "{id}: {:?}", cx.texts());
    }
}

#[test]
fn turning_it_on_lets_release_install_and_turning_it_off_is_one_vote() {
    for (protocol, tells) in [(Version::Bulk as u64, Some(15)), (2, None)] {
        let mut cx = network(Network {
            protocol,
            ..on_release(Releases {
                follows: vec![release::Follow {
                    ring: tells,
                    ..by_hand()
                }],
                ..Releases::default()
            })
        });
        press(&mut cx, ROW);
        press(&mut cx, SWITCH);
        let ring = tells.unwrap_or(21);
        let mut sent = vec![
            release_vote(&settings(true, ring)),
            voted(&lets_release_update()),
        ];
        assert_eq!(votes(&cx), sent);
        reads(&cx, &["sealpond, automatic"]);
        press(&mut cx, SWITCH);
        sent.push(release_vote(&settings(false, ring)));
        assert_eq!(votes(&cx), sent);
        assert!(!cx.has_text("sealpond, automatic"), "{:?}", cx.texts());
    }
}

#[test]
fn a_second_network_turned_on_needs_no_other_right() {
    let another = release::Follow {
        link: SEALGARDEN,
        ..automatic()
    };
    let mut cx = follows_by(Releases {
        follows: vec![by_hand(), another],
        linked: Some(vec![SEALPOND, SEALGARDEN]),
        may_update: Some(true),
        has_asked: true,
        ..Releases::default()
    });
    reads(&cx, &["sealgarden, automatic · sealpond"]);
    press(&mut cx, SWITCH);
    assert_eq!(votes(&cx), vec![release_vote(&settings(true, 21))]);
    reads(&cx, &["sealgarden, automatic · sealpond, automatic"]);
}

#[test]
fn a_channel_that_is_automatic_without_the_right_reads_as_by_hand_until_it_is_turned_on() {
    for has_asked in [true, false] {
        let mut cx = follows_by(Releases {
            follows: vec![automatic()],
            has_asked,
            ..Releases::default()
        });
        assert!(!cx.has_text("sealpond, automatic"), "{:?}", cx.texts());
        press(&mut cx, SWITCH);
        let asks = (!has_asked).then(|| release_vote(&settings(true, 21)));
        let lets_it = [voted(&lets_release_update())];
        let sent: Vec<valset::Op> = asks.into_iter().chain(lets_it).collect();
        assert_eq!(votes(&cx), sent);
        reads(&cx, &["sealpond, automatic"]);
    }
}

#[test]
fn another_validator_only_lets_it_once_whoever_holds_releases_name_turned_it_on() {
    let mut cx = network(Network {
        needed: 3,
        motions: vec![open(voted(&lets_release_update()), 8)],
        ..on_release(Releases {
            follows: vec![automatic()],
            has_asked: true,
            ..Releases::default()
        })
    });
    press(&mut cx, ROW);
    reads(&cx, &["Waiting for more votes (1 of 3)"]);
    press(&mut cx, SWITCH);
    assert_eq!(votes(&cx), vec![voted(&lets_release_update())]);
}

#[test]
fn a_network_is_unfollowed_by_one_press_however_it_stands() {
    let refused = release::Following::Refused {
        why: "it follows nobody".into(),
    };
    let stands = [
        (by_hand(), None),
        (automatic(), None),
        (
            release::Follow {
                state: release::Following::LinkClosed,
                ..by_hand()
            },
            Some("No longer linked, so nothing comes from here"),
        ),
        (
            release::Follow {
                state: refused,
                ..by_hand()
            },
            Some("It does not send its updates here: it follows nobody"),
        ),
    ];
    for (follow, says) in stands {
        let is_linked = follow.state != release::Following::LinkClosed;
        let mut cx = follows_by(Releases {
            may_update: Some(follow.auto),
            has_asked: follow.auto,
            follows: vec![follow],
            linked: Some(is_linked.then_some(SEALPOND).into_iter().collect()),
            ..Releases::default()
        });
        reads(&cx, says.as_slice());
        assert_eq!(cx.find(SWITCH).is_some(), is_linked, "{:?}", cx.texts());
        press(&mut cx, UNFOLLOW);
        assert_eq!(votes(&cx), vec![release_vote(&unfollows())]);
        assert_eq!(cx.find(ROW).is_some(), is_linked, "{:?}", cx.texts());
    }
}

fn open(vote: valset::Op, voter: u8) -> valset::Waiting {
    let valset::Op::Vote(motion) = vote else {
        panic!("{vote:?}");
    };
    valset::Waiting {
        motion: Open::of(&motion),
        voters: vec![vec![voter; 32]],
    }
}

fn turned_on_by(voter: u8) -> Network {
    let open = [
        release_vote(&settings(true, 15)),
        voted(&lets_release_update()),
    ]
    .map(|vote| open(vote, voter));
    Network {
        needed: 3,
        motions: open.into(),
        ..on_release(Releases::default())
    }
}

#[test]
fn votes_others_cast_to_turn_it_on_are_joined_whoever_they_tell() {
    let mut cx = network(turned_on_by(8));
    press(&mut cx, ROW);
    reads(&cx, &["Waiting for more votes (1 of 3)"]);
    press(&mut cx, SWITCH);
    assert_eq!(
        votes(&cx),
        vec![
            release_vote(&settings(true, 15)),
            voted(&lets_release_update())
        ]
    );
}

#[test]
fn who_voted_to_turn_it_on_waits_for_the_others_and_can_still_unfollow() {
    let mut cx = network(turned_on_by(9));
    press(&mut cx, ROW);
    reads(&cx, &["Waiting for more votes (1 of 3)"]);
    assert!(is_disabled(&cx, SWITCH), "{:?}", cx.texts());
    press(&mut cx, UNFOLLOW);
    assert_eq!(votes(&cx), vec![release_vote(&unfollows())]);
}

#[test]
fn a_vote_to_unfollow_that_waits_says_so() {
    let motions = vec![open(release_vote(&unfollows()), 9)];
    let mut cx = network(Network {
        needed: 3,
        motions,
        ..on_release(Releases::default())
    });
    press(&mut cx, ROW);
    reads(&cx, &["Waiting for more votes to unfollow (1 of 3)"]);
    assert!(is_disabled(&cx, UNFOLLOW), "{:?}", cx.texts());
    assert!(!is_disabled(&cx, SWITCH), "{:?}", cx.texts());
}

#[test]
fn a_reader_who_may_not_change_it_reads_how_each_network_stands() {
    let stands = [
        (vec![by_hand()], "By hand"),
        (vec![automatic()], "Automatic"),
        (Vec::new(), "Not followed"),
    ];
    for (follows, says) in stands {
        let is_automatic = follows.iter().any(|follow| follow.auto);
        let mut cx = network(Network {
            voice: false,
            ..on_release(Releases {
                follows,
                may_update: Some(is_automatic),
                has_asked: is_automatic,
                ..Releases::default()
            })
        });
        press(&mut cx, ROW);
        reads(&cx, &[says]);
        for id in [SWITCH, UNFOLLOW, "follow-3"] {
            assert!(cx.find(id).is_none(), "{id}: {:?}", cx.texts());
        }
    }
}

#[test]
fn whoever_holds_releases_name_asks_the_vote_to_turn_it_on_and_turns_it_off_alone() {
    let mut cx = follows_by(Releases {
        is_held: true,
        ..Releases::default()
    });
    press(&mut cx, SWITCH);
    let on = vec![
        release_vote(&settings(true, 21)),
        voted(&lets_release_update()),
    ];
    assert_eq!(votes(&cx), on);
    assert!(told(&cx).is_empty());
    reads(&cx, &["sealpond, automatic"]);
    press(&mut cx, SWITCH);
    assert_eq!(votes(&cx), on);
    assert_eq!(told(&cx), vec![settings(false, 21)]);
}

#[test]
fn a_holder_without_a_vote_turns_no_network_on_and_may_end_each() {
    let another = release::Follow {
        link: SEALGARDEN,
        ..automatic()
    };
    let mut cx = network(Network {
        voice: false,
        ..on_release(Releases {
            follows: vec![by_hand(), another],
            may_update: Some(true),
            has_asked: true,
            is_held: true,
            ..Releases::default()
        })
    });
    press(&mut cx, ROW);
    assert!(cx.find(SWITCH).is_none(), "{:?}", cx.texts());
    reads(&cx, &["By hand"]);
    let turns_off = release::Op::Settings {
        link: SEALGARDEN,
        channel: release::STABLE.into(),
        auto: false,
        ring: Some(21),
    };
    press(&mut cx, "automatic-4-stable");
    press(&mut cx, UNFOLLOW);
    assert_eq!(told(&cx), vec![turns_off, unfollows()]);
    assert!(votes(&cx).is_empty());
}

#[test]
fn while_release_installs_by_itself_its_own_update_takes_the_vote_whoever_holds_its_name() {
    for may in [false, true] {
        let update = arrival(
            1,
            new_code(release::PROGRAM, NEW_CROSSPOND),
            release::State::ReadyToSet,
        );
        let follow = release::Follow {
            auto: may,
            ..by_hand()
        };
        let mut cx = network(on_release(Releases {
            follows: vec![follow],
            may_update: Some(may),
            has_asked: may,
            arrivals: vec![update],
            is_held: true,
            ..Releases::default()
        }));
        press(&mut cx, "apps-update-all");
        let sent = cx.host().requests::<Submit<Programs>>();
        assert_eq!(
            (sent.len(), votes(&cx).len()),
            (usize::from(!may), usize::from(may))
        );
    }
}

#[test]
fn an_update_not_here_yet_goes_on_by_itself_only_where_its_network_is_automatic() {
    let cases = [
        (
            by_hand(),
            "Updating brings it here first. It is put on by the press after that.",
        ),
        (
            automatic(),
            "Updating brings it here, and it is then put on by itself.",
        ),
    ];
    for (follow, says) in cases {
        let withdrawn = new_code("identity", IDENTITY);
        let mut cx = network(on_release(Releases {
            may_update: Some(follow.auto),
            has_asked: follow.auto,
            follows: vec![follow],
            arrivals: vec![arrival(1, withdrawn, release::State::Withdrawn)],
            ..Releases::default()
        }));
        press(&mut cx, "app-identity");
        reads(&cx, &[says]);
    }
}

#[test]
fn what_came_for_an_app_by_the_name_it_had_before_its_rename_updates_that_app() {
    const RUNS_AS: &str = "mallard/crosspond";
    let mut cx = network(Network {
        runs: vec![
            ("identity", 5),
            (RUNS_AS, 6),
            ("files", 7),
            (release::PROGRAM, 8),
        ],
        renames: Some(vec![(CROSSPOND, RUNS_AS)]),
        ..on_release(two_came())
    });
    reads(&cx, &["Update all · 2", "Crosspond"]);
    let as_a_new_one = cx.find(&format!("app-{CROSSPOND}"));
    assert!(as_a_new_one.is_none(), "{:?}", cx.texts());
    press(&mut cx, "app-mallard/crosspond");
    reads(&cx, &["sealpond · release 42"]);
    press(&mut cx, "apps-update");
    let sent = votes(&cx);
    assert_eq!(sent, vec![voted(&over(RUNS_AS, NEW_CROSSPOND, 6, AT))]);
    assert_eq!(told(&cx), settles(&[2]));
}

#[test]
fn a_programs_too_old_to_say_what_was_renamed_renamed_nothing() {
    let cx = network(Network {
        renames: None,
        ..on_release(two_came())
    });
    reads(&cx, &["Update all · 2"]);
}

#[test]
fn an_older_programs_or_release_turns_it_on_once_its_own_update_is_on() {
    let is_older = [
        (Some(vec![SEALPOND]), None, "programs"),
        (None, Some(false), release::PROGRAM),
    ];
    for (linked, may_update, first) in is_older {
        for has_come in [false, true] {
            let update = arrival(1, new_code(first, NEW_PROGRAMS), release::State::ReadyToSet);
            let mut cx = network(Network {
                runs: vec![("programs", 4), ("files", 7), (release::PROGRAM, 8)],
                ..on_release(Releases {
                    linked: linked.clone(),
                    may_update,
                    arrivals: has_come.then_some(update).into_iter().collect(),
                    ..Releases::default()
                })
            });
            press(&mut cx, ROW);
            assert!(is_disabled(&cx, SWITCH), "{:?}", cx.texts());
            assert!(!is_disabled(&cx, UNFOLLOW), "{:?}", cx.texts());
            assert_eq!(cx.has_text("Available after Update all"), has_come);
        }
    }
}

#[test]
fn the_row_is_found_by_the_name_of_a_network_and_is_no_app_to_add() {
    let mut cx = network(on_release(Releases::default()));
    cx.simulate_input("apps-search", "SEALPOND");
    cx.run_until_parked();
    assert!(cx.find(ROW).is_some(), "{:?}", cx.texts());
    assert!(cx.find("app-identity").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_network_that_can_follow_no_other_has_no_such_row() {
    let cx = network(on_release(Releases {
        follows: Vec::new(),
        linked: Some(Vec::new()),
        ..Releases::default()
    }));
    assert!(cx.find(ROW).is_none(), "{:?}", cx.texts());
    let cx = network(Network::default());
    assert!(cx.find(ROW).is_none(), "{:?}", cx.texts());
}
