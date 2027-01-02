//! The votes that are open: what each would change, who asked for it and who agreed, and what its
//! reader can do about it, whatever became of it meanwhile.
use abi::open::Open;
use programs_role::{Change, Entry, Step};
use valset::protocol::{Activation, Upgrade};
use valset::{Asked, Begin, Later, Motion, Op, Part, Setting as Voted, Waiting, WebUpdate};
use view::methods::LinkPlace;
use view::testing::TestAppContext;
use vote_view::ui::{WAITS_FOR_AN_EPOCH, WAITS_FOR_ITS_COMPUTER, stops_with};

use super::host::*;

const YOURS: &str = "This waits for your approval.";
const OVER: &str = "This request is over";
const NONE: &str = "Nothing is waiting for approval";
const KEVIN: u64 = 2;
const MINA: u64 = 3;
const ORTHORY: u64 = 4;

fn two_seconds() -> Motion {
    Motion::Setting(Voted::BlockTime { millis: 2000 })
}

fn sets(program: &str, expected: Option<u8>) -> Step {
    Step {
        change: Change::Set(Entry {
            program: program.into(),
            code: blob(program.len() as u8),
            params: Vec::new(),
        }),
        expected: expected.map(blob),
        after: Vec::new(),
    }
}

fn schedules(changes: Vec<Step>) -> Part {
    let together = programs_role::Op::Schedule {
        blocks: 60,
        changes,
    };
    part(abi::role::PROGRAMS, abi::encode(&together))
}

fn named(act: &str, motion: &Motion) -> String {
    format!("network-{act}-{}", id(motion))
}

/// Kevin asked for `motion` and agreed to it, and the others he asked have not answered.
fn asked_by_kevin(motion: &Motion, note: &str) -> Net {
    Net {
        waiting: vec![waits(motion, vec![node_key(1)])],
        asked: vec![Asked {
            note: note.into(),
            ..request(motion, KEVIN, &[READER, MINA, ORTHORY, 5])
        }],
        ..Net::default()
    }
}

#[test]
fn an_open_vote_says_what_changes_who_asked_and_where_the_reader_answers() {
    let motion = two_seconds();
    let mut cx = open(asked_by_kevin(
        &motion,
        "Two seconds is easier on the disks.",
    ));
    reads(
        &cx,
        &[
            "Operations",
            "Asked by Kevin",
            "1 of 4 approved",
            "Save interval: 2 seconds",
            "Now: 1 second",
            "Nothing changes until the request is approved for 4 of the 5 servers. Leaving it alone keeps the workspace as it is.",
            YOURS,
            "Kevin says",
            "Two seconds is easier on the disks.",
        ],
    );
    has_none(&cx, &[&named("ask", &motion), &named("take-back", &motion)]);
    press(&mut cx, &format!("vote-approve-{}", id(&motion)));
    let request = format!("acme/approvals/{REQUEST}");
    assert!(visited(&cx).ends_with(&request), "{}", visited(&cx));
    assert!(sent(&cx).is_empty(), "a vote is answered in Approvals");
}

#[test]
fn each_validator_stands_with_its_answer() {
    let motion = two_seconds();
    let cx = open(Net {
        asked: vec![Asked {
            declined: vec![MINA],
            ..request(&motion, KEVIN, &[READER, ORTHORY])
        }],
        ..asked_by_kevin(&motion, "")
    });
    let answers = [
        ["Kevin", "node-2", "Agreed"],
        ["Mina", "node-3", "Declined"],
        ["Orthory", "node-4", "Asked"],
        ["Sam", "node-5", "Not asked"],
        ["tech (you)", "node-1", "Asked"],
    ];
    let listed = [vec!["5"], answers.concat()].concat();
    assert_eq!(under(&cx, "Approvals by server"), listed);
    assert!(!cx.has_text("Kevin says"), "{:?}", cx.texts());
}

#[test]
fn a_vote_says_whose_answer_nobody_is_asked_for_and_leads_to_that_computer() {
    let motion = two_seconds();
    let mut cx = open(Net {
        validators: 6,
        ..asked_by_kevin(&motion, "")
    });
    let key = abi::hex(&node_key(5));
    let short = view::design::short_hex(&key);
    let said = format!(
        "Nobody is asked to approve for {short}: that computer is on no account. Whoever runs it can take that on in Computers."
    );
    reads(&cx, &[&said]);
    let answers = under(&cx, "Approvals by server");
    assert!(answers.contains(&"Nobody to ask".to_owned()), "{answers:?}");
    press(&mut cx, &format!("vote-unasked-{}", id(&motion)));
    assert!(visited(&cx).ends_with(&format!("/halo/node/{key}")));
}

#[test]
fn a_reader_not_told_whose_a_computer_is_is_not_told_that_nobody_is_asked() {
    let motion = two_seconds();
    let cx = open(Net {
        tells_whose: false,
        ..asked_by_kevin(&motion, "")
    });
    let answers = under(&cx, "Approvals by server");
    assert!(answers.contains(&"Agreed".to_owned()), "{answers:?}");
    assert!(
        !answers.contains(&"Nobody to ask".to_owned()),
        "{answers:?}"
    );
    has_none(&cx, &[&format!("vote-unasked-{}", id(&motion))]);
}

#[test]
fn a_vote_for_many_things_names_each_and_its_title_leaves_none_unsaid() {
    let web = Part::Web(WebUpdate {
        previous: None,
        archive: blob(8),
    });
    let lets_it = halo_role::Op::Permit {
        program: "ducktape-industries/egress".into(),
        add: halo_role::Grants::default(),
        optional: vec![halo_role::Capability::Http],
    };
    let motion = Motion::Together(vec![
        new_core(),
        web,
        schedules(vec![
            sets("ducktape-industries/chat", Some(1)),
            sets("ducktape-industries/files", Some(1)),
            sets("ducktape-industries/pages", Some(1)),
            sets("ducktape-industries/sketch", None),
        ]),
        part(abi::role::HALO, abi::encode(&lets_it)),
    ]);
    let cx = open(asked_by_kevin(&motion, ""));
    let title =
        "Update Core and Halo, the web app and 3 programs and add sketch, with 1 other change";
    reads(
        &cx,
        &[
            title,
            "What it changes",
            "New version of Core and Halo",
            "New version of the web app",
            "New version of chat",
            "New version of files",
            "New version of pages",
            "sketch is added",
        ],
    );
    let allows = "Let ducktape-industries/egress, on a computer whose owner also allows it, ";
    let texts = cx.texts();
    for starts in [
        "Built from duck://sealpond-1f0c9e2a/@ducktape-industries/forge/core at ",
        allows,
    ] {
        let is_said = texts.iter().any(|text| text.starts_with(starts));
        assert!(is_said, "{starts}: {texts:?}");
    }
}

#[test]
fn a_vote_for_a_program_or_two_names_them() {
    for (steps, title) in [
        (
            vec![sets("ducktape-industries/chat", Some(1))],
            "Update chat",
        ),
        (
            vec![
                sets("ducktape-industries/chat", Some(1)),
                sets("ducktape-industries/files", Some(1)),
            ],
            "Update chat and files",
        ),
        (vec![sets("ducktape-industries/sketch", None)], "Add sketch"),
    ] {
        let cx = open(asked_by_kevin(&schedules(steps).motion(), ""));
        reads(&cx, &[title]);
    }
}

#[test]
fn a_vote_never_calls_a_removal_a_rename_or_a_role_an_update() {
    let step = |change| Step {
        change,
        expected: Some(blob(1)),
        after: Vec::new(),
    };
    let renamed = Change::Rename {
        from: "ducktape-industries/chat".into(),
        to: "ducktape-industries/talk".into(),
    };
    let seated = Change::Publish {
        entry: Entry {
            program: "ducktape-industries/files".into(),
            code: blob(9),
            params: Vec::new(),
        },
        roles: vec!["storage".into()],
    };
    let changes = vec![
        step(Change::Remove("ducktape-industries/sketch".into())),
        step(renamed),
        step(seated),
    ];
    let cx = open(asked_by_kevin(&schedules(changes).motion(), ""));
    reads(
        &cx,
        &[
            "Update files, with 3 other changes",
            "sketch is removed",
            "chat is renamed to talk",
            "New version of files",
            "files fills the role storage",
        ],
    );
}

#[test]
fn a_vote_about_a_computer_names_it_and_whose_it_is() {
    let promotes = Motion::Promote { key: node_key(4) };
    let cx = open(Net {
        validators: 4,
        needed: 3,
        ..asked_by_kevin(&promotes, "")
    });
    reads(
        &cx,
        &[
            "node-5 (Sam) becomes a server",
            "It then counts toward approvals along with the other servers.",
        ],
    );
}

#[test]
fn a_vote_says_once_when_a_network_of_so_few_validators_stops() {
    let out = |n: usize| {
        let op = halo_role::Op::TakeOut { node: node_key(n) };
        part(abi::role::HALO, abi::encode(&op))
    };
    let promotes = Motion::Promote { key: node_key(4) };
    let removes = Motion::Remove { key: node_key(1) };
    for (motion, validators, left) in [
        (promotes.clone(), 2, 3),
        (promotes, 4, 5),
        (removes, 3, 2),
        (out(1).motion(), 3, 2),
        (Motion::Together(vec![out(1), out(2)]), 5, 3),
        (Motion::Together(vec![out(1), out(2)]), 4, 2),
    ] {
        let cx = open(Net {
            validators,
            needed: validators as u64,
            ..asked_by_kevin(&motion, "")
        });
        let warns = |text: &String| text.starts_with("With ");
        let said: Vec<String> = cx.texts().into_iter().filter(warns).collect();
        let few = valset::Few::of(left).unwrap();
        assert_eq!(said, [stops_with(few)], "{motion:?}");
    }
}

#[test]
fn a_promotion_with_its_votes_waits_for_its_computer_and_asks_nobody() {
    let promotes = Motion::Promote { key: node_key(4) };
    let cx = open(Net {
        validators: 1,
        needed: 1,
        waiting: vec![waits(&promotes, vec![node_key(0)])],
        ..Net::default()
    });
    reads(&cx, &["Approved, waiting", WAITS_FOR_ITS_COMPUTER.said()]);
    has_none(&cx, &[&named("ask", &promotes)]);
    assert!(cx.find(&named("take-back", &promotes)).is_some());
}

#[test]
fn a_change_of_validators_too_soon_after_another_waits_for_it_and_asks_nobody() {
    let demotes = Motion::Demote { key: node_key(0) };
    let cx = open(Net {
        validators: 2,
        needed: 2,
        waiting: vec![Open::of(&Waiting {
            motion: Open::of(&demotes),
            voters: vec![node_key(0), node_key(1)],
            from: Later(Some(128)),
        })],
        ..Net::default()
    });
    reads(&cx, &["Approved, waiting", WAITS_FOR_AN_EPOCH.said()]);
    has_none(&cx, &[&named("ask", &demotes)]);
    assert!(cx.find(&named("take-back", &demotes)).is_some());
}

#[test]
fn a_change_only_its_program_can_name_is_told_in_that_programs_words() {
    let fold = part(abi::role::PROGRAMS, abi::encode(&programs::Op::Fold));
    let cx = open(asked_by_kevin(&fold.motion(), ""));
    reads(&cx, &["Files is looked at"]);
    for (role, keeper) in KEEPERS {
        let says = format!("{keeper} is told something");
        let told = || part(role, vec![1]);
        let of = |motion: &Motion| {
            open(Net {
                keepers: KEEPERS,
                ..asked_by_kevin(motion, "")
            })
        };
        reads(&of(&told().motion()), &[&says]);
        let both = Motion::Together(vec![fold.clone(), told()]);
        reads(&of(&both), &[&format!("{says}, with 1 other change")]);
    }
    let unknown = part("weather", vec![1]);
    let cx = open(asked_by_kevin(&unknown.motion(), ""));
    reads(
        &cx,
        &[
            "A change of what weather does",
            "This page cannot say what it is.",
        ],
    );
}

#[test]
fn a_vote_somebody_cast_with_nobody_asked_is_asked_for_by_a_press() {
    let motion = two_seconds();
    let mut cx = open(Net {
        waiting: vec![waits(&motion, vec![node_key(1)])],
        ..Net::default()
    });
    reads(&cx, &["Started by Kevin", "1 of 4 approved"]);
    press(&mut cx, &named("ask", &motion));
    assert_eq!(sent(&cx), [ask(motion.clone())]);
    reads(&cx, &[YOURS, "Asked by tech"]);
    has_none(&cx, &[&named("ask", &motion)]);
}

#[test]
fn everyone_who_was_asked_is_asked_again_once_nobody_is_left_to_answer() {
    let motion = two_seconds();
    let note = "Two seconds is easier on the disks.";
    let declined = |waits_on: &[u64]| Net {
        asked: vec![Asked {
            note: note.into(),
            declined: vec![MINA],
            ..request(&motion, KEVIN, waits_on)
        }],
        ..asked_by_kevin(&motion, note)
    };
    has_none(&open(declined(&[ORTHORY])), &[&named("ask", &motion)]);
    let mut cx = open(declined(&[]));
    reads(&cx, &["Ask them again"]);
    press(&mut cx, &named("ask", &motion));
    let again = Op::Propose {
        motion: motion.clone(),
        note: note.into(),
        from: None,
    };
    assert_eq!(sent(&cx), [again]);
}

#[test]
fn a_reader_takes_back_their_own_vote_and_nobody_elses() {
    let motion = two_seconds();
    let mut cx = open(Net {
        waiting: vec![waits(&motion, vec![node_key(0), node_key(1)])],
        asked: vec![request(&motion, KEVIN, &[MINA, ORTHORY, 5])],
        ..Net::default()
    });
    reads(&cx, &["2 of 4 approved"]);
    press(&mut cx, &named("take-back", &motion));
    assert_eq!(sent(&cx), [Op::Unvote(motion.clone())]);
    reads(&cx, &["1 of 4 approved", "Declined"]);
    has_none(&cx, &[&named("take-back", &motion)]);
}

#[test]
fn a_vote_that_speaks_for_the_voters_own_computer_gives_its_command_and_asks_nobody() {
    let motion = Motion::UpgradeVouched(Upgrade {
        previous: Activation {
            version: 2,
            from: 0,
        },
        next: Activation {
            version: RUNNING,
            from: 193,
        },
    });
    let mut cx = open(Net {
        waiting: vec![waits(&motion, vec![node_key(1)])],
        protocol: 2,
        ..Net::default()
    });
    let command = format!(
        "ducktape vote protocol upgrade --previous-version 2 --previous-from 0 --next-version {RUNNING} --next-from 193"
    );
    let rules = format!("The rules of version {RUNNING} begin");
    reads(
        &cx,
        &[&rules, "Around 3:43 PM. This cannot be undone.", &command],
    );
    has_none(&cx, &[&named("ask", &motion)]);
    assert_eq!(copied(&mut cx, &named("command", &motion)), command);
}

#[test]
fn a_vote_of_a_later_kind_is_shown_with_what_to_update_and_nothing_to_press_on_it() {
    let later = Open::<Motion>::carried(vec![200, 1, 2]);
    let mut cx = open(Net {
        waiting: vec![Open::of(&Waiting {
            motion: later.clone(),
            voters: vec![node_key(1)],
            from: Later(None),
        })],
        ..Net::default()
    });
    let too_old = "This page is from before this request, so it cannot say what it does. Update Operations in Software before you approve it.";
    reads(&cx, &["A request this page cannot read", too_old]);
    let ask = format!("network-ask-{}", vote_view::open::id(later.bytes()));
    has_none(&cx, &[&ask]);
    press(&mut cx, "network-to-software");
    assert!(visited(&cx).ends_with("/software"));
}

#[test]
fn a_vote_never_names_somebody_of_a_linked_network_as_the_one_here_of_their_name() {
    let lets_them_update = programs_role::Op::LetUpdate {
        account: AFAR,
        may: true,
    };
    let motion = part(abi::role::PROGRAMS, abi::encode(&lets_them_update)).motion();
    let cx = open(Net {
        waiting: vec![waits(&motion, vec![node_key(1)])],
        asked: vec![request(&motion, AFAR, &[READER, ORTHORY])],
        ..Net::default()
    });
    let title = "sealpond/Orthory may install new versions here by itself";
    reads(&cx, &[title, "Asked by sealpond/Orthory"]);
    let bare = ["Orthory may install", "Asked by Orthory"];
    let is_bare = |text: &String| bare.iter().any(|bare| text.starts_with(bare));
    assert!(!cx.texts().iter().any(is_bare), "{:?}", cx.texts());
}

#[test]
fn a_vote_that_waits_for_new_rules_says_when_its_people_are_asked() {
    let motion = new_core().motion();
    let cx = open(Net {
        asked: vec![request(&motion, KEVIN, &[])],
        ..Net::default()
    });
    reads(
        &cx,
        &[
            "Update Core and Halo",
            "Whoever approves changes here gets a request once the workspace's new rules take effect.",
        ],
    );
    has_none(&cx, &[&named("ask", &motion)]);
}

#[test]
fn a_vote_for_rules_says_whether_its_people_wait_for_their_computers_or_for_the_rules_before() {
    for (before, once) in [
        (
            HEIGHT,
            "Whoever approves changes here gets a request once enough servers run a version that supports these rules.",
        ),
        (
            EPOCH,
            "Whoever approves changes here gets a request once the workspace's new rules take effect.",
        ),
    ] {
        let motion = Motion::Begin(Begin {
            previous: Activation {
                version: RUNNING,
                from: before,
            },
            version: RUNNING + 1,
        });
        let cx = open(Net {
            asked: vec![request(&motion, KEVIN, &[])],
            ..Net::default()
        });
        let rules = format!("The rules of version {} begin", RUNNING + 1);
        reads(&cx, &[&rules, "This cannot be undone.", once]);
        has_none(&cx, &[&named("ask", &motion)]);
    }
}

#[test]
fn what_waits_for_the_reader_comes_first() {
    let (theirs, others) = (two_seconds(), Motion::Door { open: true });
    let cx = open(Net {
        waiting: vec![
            waits(&others, vec![node_key(1), node_key(2), node_key(3)]),
            waits(&theirs, vec![node_key(1)]),
        ],
        asked: vec![
            request(&others, KEVIN, &[5]),
            request(&theirs, KEVIN, &[READER]),
        ],
        ..Net::default()
    });
    let rows = cx.texts().into_iter();
    let rows = rows.filter(|text| text.ends_with("anyone") | text.ends_with("2 seconds"));
    let rows: Vec<String> = rows.take(2).collect();
    assert_eq!(
        rows,
        ["Save interval: 2 seconds", "New computers: Open to anyone"]
    );
    reads(&cx, &[YOURS]);
}

#[test]
fn a_vote_that_passes_goes_from_an_open_page() {
    let motion = two_seconds();
    let (mut cx, held) = on_chain(asked_by_kevin(&motion, ""));
    approve(&mut cx, &held, &motion, &[0, 2]);
    reads(&cx, &["3 of 4 approved"]);
    assert!(!cx.has_text(YOURS), "{:?}", cx.texts());
    approve(&mut cx, &held, &motion, &[3]);
    reads(&cx, &[NONE]);
    press(&mut cx, "network-to-software");
    assert!(visited(&cx).ends_with("/software"));
}

#[test]
fn a_notice_opens_its_vote_which_says_so_once_it_is_over() {
    let (first, other) = (two_seconds(), Motion::Door { open: true });
    for touch in [false, true] {
        let (mut cx, held) = on_chain(Net {
            waiting: vec![
                waits(&first, vec![node_key(1), node_key(2)]),
                waits(&other, vec![node_key(1)]),
            ],
            touch,
            route: Some(format!("vote/{}", id(&other))),
            ..Net::default()
        });
        reads(&cx, &["New computers: Open to anyone", "Now: By invite"]);
        approve(&mut cx, &held, &other, &[0, 2, 3]);
        let when = "It was approved on 1 Jan 1970 at 3:40 PM.";
        reads(&cx, &["New computers: Open to anyone", "Approved", when]);
    }
}

#[test]
fn a_vote_on_a_page_of_its_own_says_what_it_does_once_and_whole() {
    let motion = Motion::Door { open: true };
    let cx = open(Net {
        waiting: vec![waits(&motion, vec![node_key(1)])],
        touch: true,
        route: Some(format!("vote/{}", id(&motion))),
        ..Net::default()
    });
    let texts = cx.texts();
    let said = texts
        .iter()
        .filter(|text| *text == "New computers: Open to anyone");
    assert_eq!(said.count(), 1, "{texts:?}");
    reads(&cx, &["Request"]);
}

#[test]
fn a_notice_of_a_vote_long_over_says_so_with_no_other_open() {
    for touch in [false, true] {
        let cx = open(Net {
            touch,
            route: Some(format!("vote/{}", id(&two_seconds()))),
            ..Net::default()
        });
        reads(&cx, &[OVER, "It was approved, or it was taken back."]);
    }
}

#[test]
fn each_screen_leads_to_the_other() {
    let mut cx = open(Net::default());
    reads(&cx, &["Operations", NONE]);
    press(&mut cx, "network-to-settings");
    reads(&cx, &["wasabi-725bcad1", "Save interval"]);
    press(&mut cx, "network-to-votes");
    reads(&cx, &["Operations", NONE]);
}

#[test]
fn the_route_of_an_older_app_to_its_own_computer_offers_nodes() {
    has_none(&open(Net::default()), &["network-to-nodes"]);
    let mut cx = open(Net {
        route: Some("here".into()),
        ..Net::default()
    });
    reads(&cx, &["wasabi-725bcad1"]);
    let opened = |cx: &TestAppContext| cx.host().visited(LinkPlace::Here);
    assert!(
        opened(&cx).is_empty(),
        "the app opens a link by a press only"
    );
    press(&mut cx, "network-to-nodes");
    assert_eq!(opened(&cx), ["duck://wasabi-725bcad1/halo/here"]);
    has_none(&cx, &["network-to-nodes"]);
}

#[test]
fn a_link_that_names_nothing_here_says_so_until_another_screen_is_opened() {
    for touch in [false, true] {
        let mut cx = open(Net {
            touch,
            ..Net::default()
        });
        for route in ["nowhere", "vote/", "settings/nowhere"] {
            cx.simulate_link_to_nothing(route);
        }
        press(&mut cx, "network-to-settings");
        has_none(&cx, &[view::design::OPENS_NOTHING]);
    }
}
