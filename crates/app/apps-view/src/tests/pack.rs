use std::collections::BTreeSet;

use abi::open::Open;
use programs::{Change, NOTICE, Op, Scheduled};
use schedule_view::{Reader, Way, Whose};
use valset::protocol::{Activation, Upgrade};
use valset::{CoreUpdate, Motion};
use view::methods::catalog::{CoreBinary, CorePlatform, Offered};

use crate::by_vote::{ByVote, Goes};
use crate::core_row;
use crate::pack::{Asked, Cancelling, Checked, Gathering, Landing, Next, Pack, Runs, Stands};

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
        protocol: abi::began::FIRST,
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
        at: Some(at),
        beside: Vec::new(),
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
        at: Some(at),
        beside: Vec::new(),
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
    let Next::Send {
        steps,
        at: Some(at),
        ..
    } = pack.next(&checked())
    else {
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
    let cancels = pack.take_back(&Reader::default(), "identity");
    assert_eq!(pack.whole(&cancels), updates::Op::Whole { changes });
}

fn all_three(at: u64) -> Next {
    let steps = [("valset", 4), ("identity", 5), ("x/chat", 6)];
    Next::Send {
        steps: steps
            .map(|(id, params)| (set(id, params, at), Way::Vote))
            .into(),
        at: Some(at),
        beside: Vec::new(),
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
            at: Some(at),
            beside: Vec::new(),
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
fn a_change_the_reader_scheduled_is_taken_back_before_those_the_vote_did_and_the_app_pressed_last()
{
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
    let (held, voted) = (
        [(cancel("identity"), Way::Held)],
        [(cancel("valset"), Way::Vote)],
    );
    assert_eq!(pack.take_back(&reader, "valset"), held);
    assert_eq!(pack.take_back(&reader, "identity"), voted);
    pack.landing.pop();
    assert_eq!(pack.take_back(&reader, "valset"), voted);
    pack.voices.clear();
    assert!(pack.take_back(&reader, "valset").is_empty());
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
    let taken = pack.take_back(&reader, "valset");
    assert_eq!(taken, cancels(&["identity", "x/chat"]));
    pack.cancelling.push(cancelling("identity", ME));
    pack.cancelling.push(cancelling("x/chat", ME));
    assert_eq!(pack.take_back(&reader, "valset"), cancels(&["valset"]));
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
    let back = |pack: &Pack| pack.take_back(&reader, "identity");
    assert_eq!(back(&pack), [(cancel("valset"), Way::Vote)]);
    assert_eq!(pack.votes_to_take_back("valset"), None);
    pack.cancelling.push(cancelling("valset"));
    assert_eq!(back(&pack), [(cancel("identity"), Way::Vote)]);
    assert_eq!(pack.votes_to_take_back("valset"), Some(1));
    pack.cancelling.push(cancelling("identity"));
    assert!(back(&pack).is_empty());
    pack.voices = vec![vec![2; 32]];
    assert_eq!(back(&pack), [(cancel("valset"), Way::Vote)]);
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

fn by_vote(id: &str, goes: Goes) -> ByVote {
    ByVote::new(id, Some(goes))
}

fn platform() -> CorePlatform {
    let binary = |byte: u8| CoreBinary {
        blob: code(byte),
        len: 3,
    };
    CorePlatform {
        name: "linux-x86_64".into(),
        node: binary(4),
        halo: binary(5),
    }
}

fn beside(next: &Next) -> Vec<Motion> {
    let Next::Send { beside, .. } = next else {
        panic!("{next:?}");
    };
    let votes = beside.iter().map(|(_, vote)| match vote {
        valset::Op::Vote(motion) => motion.clone(),
        other => panic!("{other:?}"),
    });
    votes.collect()
}

#[test]
fn what_goes_by_its_own_vote_is_voted_beside_the_apps_and_waits_for_no_block() {
    let archive = abi::BlobId::Sha256([8; 32]);
    let web = vec![Motion::Web { archive }];
    let mut pack = pack(3, true);
    pack.offered.push(Offered {
        view: true,
        code: code(8),
        ..offered("web", &[])
    });
    pack.runs.insert("web".into(), Runs::default());
    pack.by_vote.push(by_vote("web", Goes::Web(code(8))));
    let mut checked = checked();
    checked.apps.push(("web".into(), Whose::By(Way::Vote)));
    let at = HEIGHT + 500;
    pack.gathering = gathering_all(at, &[[2; 32]]);
    let next = pack.next(&checked);
    assert_eq!((next.sends().len(), beside(&next)), (4, web.clone()));

    pack.gathering = gathering_all(at, &[[2; 32], ME]);
    let waiting = valset::Waiting {
        motion: Open::of(&web[0]),
        voters: vec![vec![2; 32]],
    };
    assert!(pack.by_vote[0].takes(&waiting));
    let next = pack.next(&checked);
    assert_eq!((next.sends(), beside(&next)), (vec!["web"], web));
    let counted = Stands::Gathering {
        votes: 1,
        needed: 3,
    };
    assert_eq!(pack.stands("web"), counted);

    pack.by_vote[0].ballots[0].voters.push(ME.to_vec());
    assert_eq!(pack.next(&checked), Next::Votes(at));
    checked.apps.drain(..3);
    assert_eq!(pack.next(&checked), Next::Voted(vec!["web".into()]));
}

fn asked_alone(id: &str) -> Checked {
    Checked {
        asked: Asked::App(id.to_owned()),
        apps: vec![(id.to_owned(), Whose::By(Way::Vote))],
        ..Checked::default()
    }
}

#[test]
fn a_core_goes_by_its_own_vote_and_a_later_voter_joins_the_one_open_for_it() {
    let mut pack = pack(3, true);
    pack.offered.push(offered("core", &[]));
    let goes = Goes::Core {
        previous: 7,
        platforms: vec![platform()],
    };
    pack.by_vote.push(by_vote("core", goes));
    let made_on = |previous, platform: CorePlatform| {
        Motion::CoreUpdate(Open::of(&CoreUpdate {
            previous,
            platforms: core_row::platforms(&[platform]).unwrap(),
        }))
    };
    let core = |platform| made_on(7, platform);
    let alone = asked_alone("core");
    assert_eq!(beside(&pack.next(&alone)), [core(platform())]);

    let mut another = platform();
    another.node.blob = code(6);
    for (motion, is_for_it) in [
        (core(another), false),
        (made_on(6, platform()), false),
        (core(platform()), true),
    ] {
        let waiting = valset::Waiting {
            motion: Open::of(&motion),
            voters: vec![vec![2; 32]],
        };
        assert_eq!(pack.by_vote[0].takes(&waiting), is_for_it);
    }
    assert_eq!(beside(&pack.next(&alone)), [core(platform())]);
    pack.by_vote[0].ballots[0].voters.push(ME.to_vec());
    assert_eq!(pack.next(&alone), Next::Voted(vec!["core".into()]));
}

#[test]
fn a_first_jump_leaves_every_vote_it_takes_time_to_be_cast() {
    let mut pack = pack(3, false);
    pack.offered = vec![offered("core", &[])];
    pack.by_vote = vec![by_vote(
        "core",
        Goes::Version {
            runs: 3,
            since: 129,
            next: 5,
            epoch_length: 64,
        },
    )];
    let votes_are_in = HEIGHT + 4 * NOTICE;
    let next = pack.next(&asked_alone("core"));
    let activation = |version, from| Activation { version, from };
    let upgrade = Upgrade {
        previous: activation(3, 129),
        next: activation(5, (votes_are_in / 64 + 1) * 64 + 1),
    };
    assert_eq!(beside(&next), [Motion::Upgrade(upgrade)]);
}

#[test]
fn a_first_jump_is_told_before_it_goes_unless_its_own_pane_told_it() {
    let mut pack = pack(1, true);
    pack.offered.push(offered("core", &[]));
    let first_jump = Goes::Version {
        runs: 3,
        since: 129,
        next: 5,
        epoch_length: 64,
    };
    pack.by_vote = vec![by_vote("core", first_jump)];
    let in_its_pane = asked_alone("core");
    let with_all = Checked {
        asked: Asked::All(vec!["core".into()]),
        ..in_its_pane.clone()
    };
    assert_eq!(pack.next(&with_all).sends(), ["core"]);
    assert!(pack.is_all_that_was_asked(&in_its_pane));
    assert!(!pack.is_all_that_was_asked(&with_all));
    let any_later_core = Goes::Core {
        previous: 7,
        platforms: vec![platform()],
    };
    pack.by_vote = vec![by_vote("core", any_later_core)];
    assert!(pack.is_all_that_was_asked(&with_all));
}

fn taken_back(pack: &Pack, id: &str) -> Vec<String> {
    let steps = pack.take_back(&Reader::default(), id).into_iter();
    steps
        .map(|(op, _)| match op {
            Op::Cancel { program, .. } => program,
            op => panic!("not a cancel: {op:?}"),
        })
        .collect()
}

#[test]
fn an_app_goes_back_with_what_was_judged_beside_it_and_leaves_what_lands_before_it() {
    let mut pack = pack(1, true);
    pack.landing = vec![
        landing("valset", HEIGHT + 100, None),
        landing("identity", HEIGHT + 500, None),
        landing("x/chat", HEIGHT + 500, None),
    ];
    assert_eq!(taken_back(&pack, "identity"), ["x/chat", "identity"]);
    assert_eq!(
        taken_back(&pack, "valset"),
        ["identity", "x/chat", "valset"]
    );
}

#[test]
fn an_app_goes_back_with_what_needs_it_and_with_what_was_added_for_it_alone() {
    let mut pack = pack(1, true);
    let needs_sessions = |id: &str| Offered {
        needs: vec!["sessions".into()],
        ..offered(id, &[])
    };
    pack.offered.extend([
        offered("sessions", &["sessions"]),
        needs_sessions("x/town"),
        needs_sessions("x/arena"),
    ]);
    let sessions = landing("sessions", HEIGHT + 1, None);
    let town = landing("x/town", HEIGHT + 60, None);
    let arena = landing("x/arena", HEIGHT + 90, None);
    pack.landing = vec![sessions.clone(), town.clone()];
    assert_eq!(taken_back(&pack, "x/town"), ["sessions", "x/town"]);
    assert_eq!(taken_back(&pack, "sessions"), ["x/town", "sessions"]);
    pack.landing = vec![sessions, town, arena];
    assert_eq!(taken_back(&pack, "x/arena"), ["x/arena"]);
}

#[test]
fn the_old_pages_removal_goes_back_alone() {
    let mut pack = pack(1, true);
    let old_page = "ducktape-industries/apps";
    pack.offered.push(Offered {
        view: true,
        code: String::new(),
        ..offered(old_page, &[])
    });
    let at = HEIGHT + 500;
    let removal = Landing {
        code: String::new(),
        ..landing(old_page, at, None)
    };
    pack.landing = vec![landing("identity", at, None), removal];
    assert_eq!(taken_back(&pack, "identity"), ["identity"]);
    assert_eq!(taken_back(&pack, old_page), [old_page]);
}

#[test]
fn an_added_app_goes_back_without_what_lands_after_it_and_does_not_need_it() {
    let mut pack = pack(1, true);
    pack.offered
        .extend([offered("x/ranking", &[]), offered("x/voice", &[])]);
    pack.landing = vec![
        landing("x/ranking", HEIGHT + 60, None),
        landing("x/voice", HEIGHT + 70, None),
        landing("x/chat", HEIGHT + 120, None),
    ];
    assert_eq!(taken_back(&pack, "x/ranking"), ["x/ranking"]);
    assert_eq!(taken_back(&pack, "x/voice"), ["x/voice"]);
    pack.landing[0].at = HEIGHT + 500;
    assert_eq!(taken_back(&pack, "x/chat"), ["x/chat"]);
}

#[test]
fn a_set_judged_together_goes_back_whole_from_the_pane_of_any_app_in_it() {
    let mut pack = pack(1, true);
    pack.offered.push(offered("sessions", &["sessions"]));
    let chat = pack.offered.iter_mut().find(|app| app.id == "x/chat");
    chat.unwrap().needs = vec!["sessions".into()];
    let at = HEIGHT + 120;
    pack.landing = vec![
        landing("valset", HEIGHT + 60, None),
        landing("identity", at, None),
        landing("x/chat", at, None),
        landing("sessions", at, None),
    ];
    for pressed in ["identity", "x/chat", "sessions"] {
        let mut goes_back = taken_back(&pack, pressed);
        assert_eq!(goes_back.last().map(String::as_str), Some(pressed));
        goes_back.sort();
        assert_eq!(goes_back, ["identity", "sessions", "x/chat"], "{pressed}");
    }
}

#[test]
fn an_update_no_followed_network_sent_is_not_taken_back_where_the_node_cannot_say_it_is_newer() {
    let mut pack = pack(1, true);
    pack.offered.push(offered("sessions", &["sessions"]));
    let needs_sessions = pack.offered.iter_mut().find(|app| app.id == "x/chat");
    needs_sessions.unwrap().needs = vec!["sessions".into()];
    pack.landing = vec![
        landing("sessions", HEIGHT + 60, None),
        landing("x/chat", HEIGHT + 120, Some(7)),
    ];
    pack.brought = Some(BTreeSet::new());
    assert!(taken_back(&pack, "x/chat").is_empty());
    assert_eq!(taken_back(&pack, "sessions"), ["sessions"]);
    for brought in [None, Some(["x/chat".to_owned()].into())] {
        pack.brought = brought;
        assert_eq!(taken_back(&pack, "sessions"), ["x/chat", "sessions"]);
    }
}

const OLD_PAGE: &str = "ducktape-industries/apps";

fn lists_the_old_page(pack: &mut Pack) {
    pack.offered.push(Offered {
        view: true,
        code: String::new(),
        ..offered(OLD_PAGE, &[])
    });
    let listed = Runs {
        code: code(1),
        params: Vec::new(),
    };
    pack.runs.insert(OLD_PAGE.into(), listed);
}

fn removes_the_old_page(at: u64) -> Op {
    Op::ScheduleOver {
        scheduled: Scheduled {
            height: at,
            change: Change::RemoveView(OLD_PAGE.into()),
        },
        expected: Some(abi::BlobId::Sha256([1; 32])),
    }
}

fn removal_voted_by_me(at: u64) -> Gathering {
    Gathering {
        app: OLD_PAGE.into(),
        code: String::new(),
        at,
        op: abi::encode(&removes_the_old_page(at)),
        voters: vec![ME.to_vec()],
    }
}

#[test]
fn without_bulks_the_old_page_leaves_the_app_to_go_alone_and_takes_the_next_press() {
    let mut pack = pack(1, false);
    lists_the_old_page(&mut pack);
    let by_the_vote = |id: &str| (id.to_owned(), Whose::By(Way::Vote));
    let checked = Checked {
        apps: vec![by_the_vote("identity"), by_the_vote(OLD_PAGE)],
        ..Checked::default()
    };
    assert_eq!(pack.next(&checked).sends(), ["identity"]);
    pack.landing = vec![landing("identity", HEIGHT + 2 * NOTICE, None)];
    assert_eq!(pack.next(&checked).sends(), [OLD_PAGE]);

    pack.landing.clear();
    pack.needed = 3;
    let at = HEIGHT + 500;
    pack.gathering = vec![gathering("identity", 5, at, &[ME])];
    assert_eq!(pack.next(&checked).sends(), [OLD_PAGE]);
    pack.gathering.push(removal_voted_by_me(at));
    assert_eq!(pack.next(&checked), Next::Votes(at));
}

#[test]
fn the_old_page_joins_the_votes_others_began_and_each_is_voted_once() {
    let mut pack = pack(3, true);
    lists_the_old_page(&mut pack);
    let mut checked = checked();
    let old_page = (OLD_PAGE.to_owned(), Whose::By(Way::Vote));
    checked.apps.push(old_page);
    let asks = hosting_view::Row {
        kept: None,
        optional: Vec::new(),
        lacks: Vec::new(),
    };
    checked.allows = [("identity".to_owned(), asks)].into();
    let at = HEIGHT + 500;
    let removal = removes_the_old_page(at);
    let sends = |steps: Vec<(Op, Way)>| Next::Send {
        steps,
        at: Some(at),
        beside: Vec::new(),
    };
    let Next::Send { steps: updates, .. } = all_three(at) else {
        unreachable!("all three are sent");
    };
    let mut all_four = updates.clone();
    all_four.push((removal.clone(), Way::Vote));
    pack.gathering = gathering_all(at, &[[2; 32]]);
    assert_eq!(pack.next(&checked), sends(all_four));
    assert_eq!(pack.asks_with(&checked), Some(&checked.allows));
    pack.gathering = gathering_all(at, &[[2; 32], ME]);
    let only_the_removal = vec![(removal, Way::Vote)];
    assert_eq!(pack.next(&checked), sends(only_the_removal));
    assert_eq!(pack.asks_with(&checked), None);
    pack.gathering.push(removal_voted_by_me(at));
    assert_eq!(pack.next(&checked), Next::Votes(at));
    pack.gathering = gathering_all(at, &[[2; 32]]);
    pack.gathering.push(removal_voted_by_me(at));
    assert_eq!(pack.next(&checked), sends(updates));
}

#[test]
fn the_old_pages_removal_puts_off_no_update() {
    let mut pack = pack(1, true);
    let first = pack.next(&checked());
    pack.landing = vec![Landing {
        code: String::new(),
        ..landing(OLD_PAGE, HEIGHT + 9 * NOTICE, None)
    }];
    lists_the_old_page(&mut pack);
    assert_eq!(pack.next(&checked()), first);
}
