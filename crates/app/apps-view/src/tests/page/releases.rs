//! The page where the network runs release: what the networks it follows sent, put on by the reader's
//! own press.
use super::*;

const NOTE: &str = "Drafts are kept for each thread.";
const RELEASED_THERE: u8 = 41;
pub(super) const AT: u64 = HEIGHT + 2 * NOTICE;

impl Default for Releases {
    fn default() -> Self {
        Self {
            program: release::PROGRAM,
            follows: vec![by_hand()],
            may_update: false,
            arrivals: Vec::new(),
            origins: None,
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

pub(super) fn on_release(releases: Releases) -> Network {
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

fn code_sent(byte: u8) -> release::Code {
    release::Code {
        blob: blob(byte),
        len: 3,
    }
}

pub(super) fn new_code(app: &str, byte: u8) -> release::What {
    release::What::Program {
        name: app.into(),
        code: code_sent(byte),
        params: release::Params::Kept,
    }
}

pub(super) fn arrival(n: u64, what: release::What, state: release::State) -> release::Arrival {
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

pub(super) fn two_came() -> Releases {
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

fn over_accounts_that_are(origin: release::Origin) -> Network {
    Network {
        ran: vec![("identity", RELEASED_THERE, LIVE)],
        ..on_release(Releases {
            origins: Some(vec![(blob(RELEASED_THERE), origin)]),
            ..two_came()
        })
    }
}

pub(super) fn released_on(channel: &str, n: u64) -> release::Origin {
    let channel = channel.into();
    release::Origin::Released(vec![release::Issued { channel, n }])
}

#[test]
fn an_update_its_network_cannot_call_newer_says_so_and_update_all_asks_once_more() {
    let another = released_on("beta", 3);
    for origin in [release::Origin::Never, another] {
        let mut cx = network(over_accounts_that_are(origin));
        let may_be_older = "This may be older than what runs here: the network that sent it does not say it ever released that on this channel. An older version may not read what a newer one wrote.";
        press(&mut cx, "app-identity");
        reads(&cx, &[may_be_older]);
        press(&mut cx, "apps-update-all");
        assert!(votes(&cx).is_empty());
        reads(&cx, &[may_be_older]);
        press(&mut cx, "apps-update-checked");
        assert_eq!(votes(&cx).len(), 2);
    }
}

#[test]
fn an_update_that_takes_on_a_role_says_so_and_update_all_asks_before_it_gives_it() {
    let accounts = new_code("identity", TAKES_ON_A_ROLE);
    let mut cx = network(on_release(Releases {
        arrivals: vec![arrival(1, accounts, release::State::ReadyToSet)],
        ..Releases::default()
    }));
    press(&mut cx, "apps-update-all");
    assert!(votes(&cx).is_empty());
    reads(
        &cx,
        &["Accounts takes on the notifications role too. No app here fills it yet."],
    );
    press(&mut cx, "apps-update-checked");
    let sent = scheduled_by_vote(&cx);
    let [Change::Publish { entry, roles }] = sent.as_slice() else {
        panic!("{sent:?}");
    };
    assert_eq!(entry.code, blob(TAKES_ON_A_ROLE));
    assert_eq!(roles, &["identity", NEW_ROLE]);
}

#[test]
fn a_release_older_than_the_code_that_runs_is_no_update() {
    let later = released_on(release::STABLE, 60);
    let cx = network(over_accounts_that_are(later));
    reads(
        &cx,
        &[
            "3 running · 2 to add · 1 update · you hold a validator vote",
            "Update all · 1",
        ],
    );
}

pub(super) fn told(cx: &TestAppContext) -> Vec<release::Op> {
    cx.host().requests::<Submit<Release>>()
}

pub(super) fn votes(cx: &TestAppContext) -> Vec<valset::Op> {
    cx.host().requests::<Submit<Valset>>()
}

#[test]
fn update_all_puts_on_what_a_followed_network_sent_and_tells_release_nothing() {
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
        assert!(put(&cx).is_empty());
        reads(&cx, &["Updates around 3:42 PM"]);

        press(&mut cx, "apps-take-back");
        sent.extend([CROSSPOND, "identity"].map(|program| {
            voted(&Op::Cancel {
                height: AT,
                program: program.into(),
            })
        }));
        assert_eq!(votes(&cx), sent);
        assert!(told(&cx).is_empty());
    }
}

#[test]
fn an_update_programs_refuses_is_named_among_those_of_the_same_frame() {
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
    assert_eq!(told(&cx), vec![release::Op::Go { arrival: 1 }]);
    assert_eq!(
        cx.host().requests::<Submit<Programs>>(),
        vec![over(CROSSPOND, NEW_CROSSPOND, 6, AT)]
    );
    reads(&cx, &["Fetching", "Updating"]);
}

fn a_web_app_and_a_core_came(state: &release::State) -> Network {
    let web = release::What::Web {
        code: code_sent(WEB),
    };
    let core = release::What::Core {
        protocol: RUNNING + 1,
        platforms: Vec::new(),
    };
    Network {
        serves: Serves::NoneVoted,
        ..on_release(Releases {
            arrivals: vec![
                arrival(1, core, state.clone()),
                arrival(2, web, state.clone()),
            ],
            ..Releases::default()
        })
    }
}

#[test]
fn a_web_app_that_came_goes_up_by_a_validators_press_and_a_core_is_no_app() {
    let mut cx = network(a_web_app_and_a_core_came(&release::State::ReadyToSet));
    reads(
        &cx,
        &[
            "4 running · 2 to add · 1 update · you hold a validator vote",
            "Update all · 1",
            NOTE,
        ],
    );
    assert!(cx.find("app-core").is_none(), "{:?}", cx.texts());
    press(&mut cx, "app-web");
    press(&mut cx, "apps-update");
    assert_eq!(votes(&cx), vec![voted_web()]);
    assert!(told(&cx).is_empty());
    assert!(put(&cx).is_empty());
}

#[test]
fn a_web_app_that_is_not_here_yet_is_fetched_first_and_not_put_to_the_vote() {
    let mut cx = network(a_web_app_and_a_core_came(&release::State::Announced));
    press(&mut cx, "app-web");
    reads(
        &cx,
        &["Updating brings it here first. It is put on by the press after that."],
    );
    press(&mut cx, "apps-update");
    assert_eq!(told(&cx), vec![release::Op::Go { arrival: 2 }]);
    assert!(votes(&cx).is_empty());
    reads(&cx, &["Its new code is being brought here."]);
    assert!(cx.find("apps-update").is_none(), "{:?}", cx.texts());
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
    let mut cx = network(Network {
        fills: fills_validators(),
        ..on_release(Releases {
            follows: Vec::new(),
            ..Releases::default()
        })
    });
    reads(
        &cx,
        &[
            "3 running · 2 to add · you hold a validator vote",
            "All 5",
            "Running 3",
            "To add 2",
            "This network takes its updates from networks it follows. It follows none yet, so none come.",
        ],
    );
    opens_network_settings(&mut cx, "apps-follow");
    press(&mut cx, "app-identity");
    for id in ["apps-update", "apps-update-all"] {
        assert!(cx.find(id).is_none(), "{id}: {:?}", cx.texts());
    }
}

#[test]
fn what_a_network_sent_is_offered_no_more_once_it_is_unfollowed() {
    let (mut cx, chain) = on_chain(on_release(two_came()));
    assert!(cx.find("apps-update-all").is_some(), "{:?}", cx.texts());
    chain.borrow_mut().release().follows.clear();
    cx.host().stand::<Release>().moved();
    cx.run_until_parked();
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
    assert!(told(&cx).is_empty());
    chain.borrow_mut().lands();
    assert!(chain.borrow().views.is_empty());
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
            may_update: may,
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
            may_update: follow.auto,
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
    assert!(told(&cx).is_empty());
}

#[test]
fn a_programs_too_old_to_say_what_was_renamed_renamed_nothing() {
    let cx = network(Network {
        renames: None,
        ..on_release(two_came())
    });
    reads(&cx, &["Update all · 2"]);
}
