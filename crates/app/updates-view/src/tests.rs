use programs::{Change, NOTICE, Op, Scheduled};
use schedule_view::{Reader, Way, Whose};
use view::methods::catalog::Offered;

use crate::pack::{Cancelling, Checked, Gathering, Landing, Next, Pack, Runs, Stands};

mod page;

const ME: [u8; 32] = [9; 32];
const HEIGHT: u64 = 1_000;

fn code(byte: u8) -> String {
    format!("sha256:{}", format!("{byte:02x}").repeat(32))
}

fn offered(id: &str, roles: &[&str]) -> Offered {
    Offered {
        id: id.to_owned(),
        title: id.to_owned(),
        roles: roles.iter().map(|role| (*role).to_owned()).collect(),
        code: code(7),
        code_len: 9,
        params: vec![1],
        ..Offered::default()
    }
}

fn pack(needed: u64, bulks: bool) -> Pack {
    let runs = |params: u8| Runs {
        code: code(1),
        params: vec![params],
    };
    Pack {
        height: HEIGHT,
        offered: vec![
            offered("valset", &[]),
            offered("identity", &[]),
            offered("x/chat", &["chat", "crosspond/messaging"]),
        ],
        runs: [("valset", 4), ("identity", 5), ("x/chat", 6)]
            .map(|(id, params)| (id.to_owned(), runs(params)))
            .into(),
        roles: vec![
            ("chat".into(), "x/chat".into()),
            ("crosspond/messaging".into(), "x/chat".into()),
        ],
        needed,
        voices: vec![ME.to_vec()],
        bulks,
        ..Pack::default()
    }
}

fn checked() -> Checked {
    let by = |id: &str, way| (id.to_owned(), Whose::By(way));
    Checked {
        apps: vec![
            by("valset", Way::Vote),
            by("identity", Way::Vote),
            by("x/chat", Way::Vote),
        ],
        ..Checked::default()
    }
}

fn set(id: &str, params: u8, at: u64) -> Op {
    Op::ScheduleOver {
        scheduled: Scheduled {
            height: at,
            change: Change::Set(programs::Entry {
                program: id.into(),
                code: abi::BlobId::Sha256([7; 32]),
                params: vec![params],
            }),
        },
        expected: Some(abi::BlobId::Sha256([1; 32])),
    }
}

fn landing(app: &str, at: u64, by: Option<u64>) -> Landing {
    Landing {
        app: app.into(),
        code: code(7),
        at,
        by,
    }
}

fn gathering(app: &str, params: u8, at: u64, voters: &[[u8; 32]]) -> Gathering {
    Gathering {
        app: app.into(),
        code: code(7),
        at,
        op: abi::encode(&set(app, params, at)),
        voters: voters.iter().map(|voter| voter.to_vec()).collect(),
    }
}

#[test]
fn a_network_that_runs_bulks_takes_the_whole_set_by_one_vote_frame_with_its_live_params() {
    let at = HEIGHT + 2 * NOTICE;
    let sends = Next::Send {
        steps: vec![
            (set("valset", 4, at), Way::Vote),
            (set("identity", 5, at), Way::Vote),
            (set("x/chat", 6, at), Way::Vote),
        ],
        at,
        web: None,
    };
    assert_eq!(pack(1, true).next(&checked()), sends);
}

#[test]
fn a_vote_replaces_the_live_code_and_a_holder_the_code_already_scheduled() {
    let mut pack = pack(1, false);
    pack.landing.push(Landing {
        code: code(3),
        ..landing("x/chat", HEIGHT + 100, Some(5))
    });
    let runs = pack.runs.iter();
    let live = runs.map(|(id, runs)| (id.clone(), runs.code.clone()));
    let mut scheduled: std::collections::BTreeMap<_, _> = live.collect();
    let live = scheduled.clone();
    scheduled.insert("x/chat".into(), code(3));
    for (way, replaced, over) in [(Way::Vote, 1, live), (Way::Held, 3, scheduled)] {
        let checked = Checked {
            apps: vec![("x/chat".into(), Whose::By(way))],
            over,
            ..Checked::default()
        };
        assert!(pack.still_judged(&checked), "{way:?}");
        let Next::Send { steps, .. } = pack.next(&checked) else {
            panic!("{:?}", pack.next(&checked));
        };
        let [(Op::ScheduleOver { expected, .. }, sent)] = steps.as_slice() else {
            panic!("{steps:?}");
        };
        assert_eq!(*sent, way);
        assert_eq!(*expected, Some(abi::BlobId::Sha256([replaced; 32])));
    }
}

#[test]
fn a_network_without_bulks_updates_an_app_alone_and_never_a_set_in_parts() {
    let pack = pack(1, false);
    let mut checked = checked();
    assert_eq!(pack.next(&checked), Next::NeedsBulk(3));
    checked.apps.truncate(1);
    let at = HEIGHT + 2 * NOTICE;
    let alone = Next::Send {
        steps: vec![(set("valset", 4, at), Way::Vote)],
        at,
        web: None,
    };
    assert_eq!(pack.next(&checked), alone);
}

#[test]
fn a_frame_ends_by_naming_each_change_it_schedules_or_cancels() {
    let mut pack = pack(1, true);
    let named = |program: &str, height| updates::Named {
        height,
        program: program.into(),
        code: abi::BlobId::Sha256([7; 32]),
    };
    let Next::Send { steps, at, .. } = pack.next(&checked()) else {
        panic!("{:?}", pack.next(&checked()));
    };
    let changes = vec![
        named("valset", at),
        named("identity", at),
        named("x/chat", at),
    ];
    assert_eq!(pack.whole(&steps), updates::Op::Whole { changes });
    pack.landing = vec![landing("valset", at, None), landing("identity", at, None)];
    let changes = vec![named("valset", at), named("identity", at)];
    let cancels = pack.take_back(&Reader::default());
    assert_eq!(pack.whole(&cancels), updates::Op::Whole { changes });
}

fn all_three(at: u64) -> Next {
    let steps = [("valset", 4), ("identity", 5), ("x/chat", 6)];
    Next::Send {
        steps: steps
            .map(|(id, params)| (set(id, params, at), Way::Vote))
            .into(),
        at,
        web: None,
    }
}

fn gathering_all(at: u64, voters: &[[u8; 32]]) -> Vec<Gathering> {
    [("valset", 4), ("identity", 5), ("x/chat", 6)]
        .map(|(id, params)| gathering(id, params, at, voters))
        .into()
}

#[test]
fn a_vote_for_one_app_alone_leaves_the_set_to_a_block_where_every_vote_starts_level() {
    let mut pack = pack(3, true);
    let fresh = HEIGHT + 4 * NOTICE;
    pack.gathering = vec![gathering("valset", 4, HEIGHT + 500, &[[2; 32]])];
    assert_eq!(pack.next(&checked()), all_three(fresh));
    pack.gathering
        .push(gathering("valset", 4, fresh, &[[2; 32]]));
    assert_eq!(pack.next(&checked()), all_three(fresh + 1));
    pack.gathering.extend(gathering_all(fresh + 9, &[[3; 32]]));
    assert_eq!(pack.next(&checked()), all_three(fresh + 9));
}

#[test]
fn a_vote_for_another_change_of_the_same_app_is_not_a_vote_for_this_one() {
    let mut pack = pack(3, true);
    let at = HEIGHT + 500;
    pack.gathering = gathering_all(at, &[[2; 32]]);
    assert_eq!(pack.next(&checked()), all_three(at));
    pack.gathering[1] = gathering("identity", 99, at, &[[2; 32]]);
    assert_eq!(pack.next(&checked()), all_three(HEIGHT + 4 * NOTICE));
}

#[test]
fn what_is_left_lands_with_or_after_what_is_scheduled_and_never_waits_for_it() {
    let mut pack = pack(1, true);
    let mut rest = checked();
    rest.apps.remove(0);
    for (scheduled, at) in [(1, 2 * NOTICE), (500, 500)] {
        pack.landing = vec![landing("valset", HEIGHT + scheduled, None)];
        let at = HEIGHT + at;
        let sends = Next::Send {
            steps: vec![
                (set("identity", 5, at), Way::Vote),
                (set("x/chat", 6, at), Way::Vote),
            ],
            at,
            web: None,
        };
        assert_eq!(pack.next(&rest), sends);
    }
}

#[test]
fn a_validator_joins_votes_that_stand_level_and_then_waits() {
    let mut pack = pack(3, true);
    let at = HEIGHT + 500;
    pack.gathering = gathering_all(at, &[[2; 32]]);
    assert_eq!(pack.next(&checked()), all_three(at));
    pack.gathering = gathering_all(at, &[[2; 32], ME]);
    assert_eq!(pack.next(&checked()), Next::Votes(at));
    assert_eq!(
        pack.stands("identity"),
        Stands::Gathering {
            votes: 2,
            needed: 3
        }
    );
}

#[test]
fn a_change_the_reader_scheduled_is_taken_back_before_those_the_vote_did() {
    let mut pack = pack(2, true);
    let at = HEIGHT + 500;
    pack.landing = vec![
        landing("valset", at, None),
        landing("identity", at, Some(21)),
    ];
    let cancel = |id: &str| Op::Cancel {
        height: at,
        program: id.into(),
    };
    let reader = Reader {
        account: Some(21),
        signer: Vec::new(),
    };
    assert_eq!(pack.take_back(&reader), [(cancel("identity"), Way::Held)]);
    pack.landing.pop();
    assert_eq!(pack.take_back(&reader), [(cancel("valset"), Way::Vote)]);
    pack.voices.clear();
    assert!(pack.take_back(&reader).is_empty());
}

#[test]
fn cancels_only_some_of_which_would_pass_go_in_two_frames_the_lagging_votes_first() {
    let mut pack = pack(2, true);
    let at = HEIGHT + 500;
    pack.landing = ["valset", "identity", "x/chat"]
        .map(|app| landing(app, at, None))
        .into();
    let cancelling = |app: &str, voter: [u8; 32]| Cancelling {
        app: app.into(),
        at,
        voters: vec![voter.to_vec()],
    };
    let cancels = |ids: &[&str]| -> Vec<(Op, Way)> {
        let cancel = |id: &&str| Op::Cancel {
            height: at,
            program: (*id).into(),
        };
        ids.iter().map(|id| (cancel(id), Way::Vote)).collect()
    };
    let reader = Reader::default();
    pack.cancelling = vec![cancelling("valset", [2; 32])];
    assert_eq!(pack.take_back(&reader), cancels(&["identity", "x/chat"]));
    pack.cancelling.push(cancelling("identity", ME));
    pack.cancelling.push(cancelling("x/chat", ME));
    assert_eq!(pack.take_back(&reader), cancels(&["valset"]));
}

#[test]
fn a_cancel_that_needs_more_votes_is_counted_and_the_next_one_offered() {
    let mut pack = pack(3, false);
    let at = HEIGHT + 500;
    pack.landing = vec![landing("valset", at, None), landing("identity", at, None)];
    let cancelling = |app: &str| Cancelling {
        app: app.into(),
        at,
        voters: vec![ME.to_vec()],
    };
    let cancel = |id: &str| Op::Cancel {
        height: at,
        program: id.into(),
    };
    let reader = Reader::default();
    assert_eq!(pack.take_back(&reader), [(cancel("valset"), Way::Vote)]);
    assert_eq!(pack.votes_to_take_back("valset"), None);
    pack.cancelling.push(cancelling("valset"));
    assert_eq!(pack.take_back(&reader), [(cancel("identity"), Way::Vote)]);
    assert_eq!(pack.votes_to_take_back("valset"), Some(1));
    pack.cancelling.push(cancelling("identity"));
    assert!(pack.take_back(&reader).is_empty());
    pack.voices = vec![vec![2; 32]];
    assert_eq!(pack.take_back(&reader), [(cancel("valset"), Way::Vote)]);
}

#[test]
fn a_role_nothing_fills_yet_is_published_with_the_roles_the_app_fills() {
    let mut pack = pack(1, true);
    pack.roles.pop();
    let chat = pack.offer("x/chat").unwrap();
    let Some(Change::Publish { entry, roles }) = pack.change(chat) else {
        panic!("{:?}", pack.change(chat));
    };
    assert_eq!(entry.params, [6]);
    assert_eq!(roles, ["chat", "crosspond/messaging"]);
}

#[test]
fn someone_elses_app_holds_the_whole_set() {
    let mut checked = checked();
    checked.apps[2].1 = Whose::NotYours;
    assert_eq!(
        pack(1, true).next(&checked),
        Next::NotYours(vec!["x/chat".into()])
    );
}

#[test]
fn the_web_app_is_voted_beside_the_apps_and_waits_for_no_block() {
    let archive = abi::BlobId::Sha256([8; 32]);
    let mut pack = pack(3, true);
    pack.offered.push(Offered {
        view: true,
        code: code(8),
        ..offered("web", &[])
    });
    pack.runs.insert(
        "web".into(),
        Runs {
            code: String::new(),
            params: Vec::new(),
        },
    );
    let mut checked = checked();
    checked.apps.push(("web".into(), Whose::By(Way::Vote)));
    let at = HEIGHT + 500;
    pack.gathering = gathering_all(at, &[[2; 32]]);
    let Next::Send { steps, web, .. } = pack.next(&checked) else {
        panic!("{:?}", pack.next(&checked));
    };
    assert_eq!((steps.len(), web), (3, Some(archive)));

    pack.gathering = gathering_all(at, &[[2; 32], ME]);
    pack.web_voters = vec![vec![2; 32]];
    assert_eq!(pack.next(&checked), Next::VoteWebApp(archive));
    let counted = Stands::Gathering {
        votes: 1,
        needed: 3,
    };
    assert_eq!(pack.stands("web"), counted);

    pack.web_voters.push(ME.to_vec());
    assert_eq!(pack.next(&checked), Next::Votes(at));
    checked.apps.drain(..3);
    assert_eq!(pack.next(&checked), Next::WebAppVoted);
}
