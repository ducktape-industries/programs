//! What the page works out of what runs, what is offered, what is to come and what is in a vote, on
//! plain values and no host.
use std::collections::BTreeSet;

use programs_role::{Change, Entry, NOTICE, Op, Step};
use schedule_view::{Offered, Reader};
use updating::Update;
use validators_role::{Motion, Part, WebUpdate};
use view::block_clock::BlockClock;
use vote_view::open::{self, Vote};

use crate::pack::{
    Before, Checked, Coming, Landing, Otherwise, Pack, Runs, Stands, TakeBack, Voted,
};
use crate::web_app::{self, Web};

const HEIGHT: u64 = 17 * NOTICE;
const ME: u64 = 21;
const OLD_PAGE: &str = "ducktape-industries/apps";

fn code(byte: u8) -> String {
    schedule_view::code_id(&blob(byte))
}

fn blob(byte: u8) -> abi::BlobId {
    abi::BlobId::Sha256([byte; 32])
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

/// Three programs that run code 1, each with new code 7 offered for it.
fn pack() -> Pack {
    let runs = |params: u8| Runs {
        code: code(1),
        params: vec![params],
        ..Runs::default()
    };
    Pack {
        clock: BlockClock {
            height: HEIGHT,
            ..BlockClock::default()
        },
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
        needed: 1,
        ..Pack::default()
    }
}

fn checked() -> Checked {
    Checked {
        apps: ["valset", "identity", "x/chat"].map(str::to_owned).into(),
        ..Checked::default()
    }
}

fn step(id: &str, params: u8, code: u8) -> Step {
    Step {
        change: Change::Set(Entry {
            program: id.into(),
            code: blob(code),
            params: vec![params],
        }),
        expected: Some(blob(1)),
        after: Vec::new(),
    }
}

fn landing(app: &str, at: u64, by: Option<u64>) -> Landing {
    Landing {
        app: app.into(),
        code: code(7),
        at,
        by,
        after: Vec::new(),
    }
}

fn vote(motion: &Motion) -> Voted {
    let motion = abi::encode(motion);
    Voted::of(Vote {
        id: open::id(&motion),
        motion,
        voters: Vec::new(),
        from: None,
        request: None,
        unasked: Vec::new(),
        answered_at: None,
        page: None,
        nodes: None,
    })
}

fn updates(steps: impl IntoIterator<Item = Step>) -> Update {
    let steps = steps.into_iter();
    let steps = steps.map(|step| (step.change.program().to_owned(), step));
    Update {
        programs: steps.collect(),
        ..Update::default()
    }
}

fn to_programs(op: &Op) -> Part {
    Part::Role {
        role: abi::role::PROGRAMS.into(),
        op: abi::encode(op),
        with: Vec::new(),
    }
}

#[test]
fn an_app_goes_over_the_code_that_runs_with_its_live_params_and_behind_what_it_lands_after() {
    let mut pack = pack();
    let checked = Checked {
        after: [("x/chat".to_owned(), vec!["identity".to_owned()])].into(),
        ..checked()
    };
    let goes = |pack: &Pack, id: &str| pack.step(&checked, pack.offer(id).unwrap());
    assert_eq!(goes(&pack, "identity"), Some(step("identity", 5, 7)));
    let behind = Step {
        after: vec!["identity".into()],
        ..step("x/chat", 6, 7)
    };
    assert_eq!(goes(&pack, "x/chat"), Some(behind));

    let another = |by| Landing {
        code: code(3),
        ..landing("identity", HEIGHT + 100, by)
    };
    pack.landing = vec![another(Some(5))];
    let over_the_accounts = goes(&pack, "identity").unwrap();
    assert_eq!(
        over_the_accounts.expected,
        Some(blob(1)),
        "a vote overrules it"
    );
    pack.landing = vec![another(None)];
    let over_the_votes = goes(&pack, "identity").unwrap();
    assert_eq!(over_the_votes.expected, Some(blob(3)));
}

#[test]
fn an_app_is_in_a_vote_where_the_vote_brings_the_very_code_offered() {
    let mut pack = pack();
    let changes = |code: u8| updates([step("identity", 5, code), step("x/chat", 6, code)]);
    pack.votes = vec![vote(&changes(9).motion().unwrap())];
    assert_eq!(pack.stands("identity"), Stands::Differs);
    assert_eq!(pack.vote_for("identity"), None);
    let older = Some(pack.votes[0].vote.clone());
    assert_eq!(pack.other_vote("identity"), older.as_ref());

    let both = changes(7).motion().unwrap();
    pack.votes.push(vote(&both));
    for app in ["identity", "x/chat"] {
        assert_eq!(pack.stands(app), Stands::InAVote);
        let vote = pack.vote_for(app).unwrap();
        assert_eq!(vote.read(), Some(both.clone()));
        assert_eq!(
            pack.other_vote(app),
            older.as_ref(),
            "the older one is open still"
        );
        let listed = pack.listed_with(app).into_iter();
        let listed: Vec<&str> = listed.map(|offer| offer.id.as_str()).collect();
        assert_eq!(listed, ["identity", "x/chat"], "one vote brings both");
    }
    let left = pack.left(&checked()).into_iter();
    let left: Vec<&str> = left.map(|offer| offer.id.as_str()).collect();
    assert_eq!(left, ["valset"]);

    let newest = Runs {
        code: code(7),
        ..Runs::default()
    };
    pack.runs.insert("identity".into(), newest);
    assert_eq!(pack.other_vote("identity"), None, "nothing new is offered");
}

#[test]
fn the_web_app_is_in_a_vote_beside_the_apps_of_the_same_vote() {
    let mut pack = pack();
    pack.offered.push(Offered {
        view: true,
        code: code(8),
        ..offered(web_app::ID, &[])
    });
    let served = Runs {
        code: code(6),
        ..Runs::default()
    };
    pack.runs.insert(web_app::ID.into(), served);
    pack.web = Some(Web {
        goes: Some(code(8)),
    });
    let goes = WebUpdate {
        previous: Some(blob(6)),
        archive: blob(8),
    };
    assert_eq!(pack.web_update(), Some(goes));
    assert_eq!(pack.stands(web_app::ID), Stands::Differs);
    let update = Update {
        web: Some(goes),
        ..updates([step("identity", 5, 7)])
    };
    pack.votes = vec![vote(&update.motion().unwrap())];
    assert_eq!(pack.stands(web_app::ID), Stands::InAVote);
    assert_eq!(pack.stands("identity"), Stands::InAVote);
}

fn cancel(id: &str, height: u64) -> Op {
    Op::Cancel {
        height,
        program: id.into(),
    }
}

#[test]
fn the_readers_own_changes_are_theirs_to_take_back_and_the_app_pressed_goes_last() {
    let mut pack = pack();
    let at = HEIGHT + 500;
    pack.landing = vec![
        landing("valset", at, None),
        landing("identity", at, Some(ME)),
    ];
    let reader = Reader {
        account: Some(ME),
        signer: Vec::new(),
    };
    let own = TakeBack::Own(vec![cancel("identity", at)]);
    let others = TakeBack::Asks(vec![cancel("valset", at)]);
    assert_eq!(pack.take_back(&reader, "valset"), Some(own.clone()));
    assert_eq!(pack.take_back(&reader, "identity"), Some(others.clone()));

    let asked = updating::motion_of(vec![to_programs(&cancel("valset", at))]).unwrap();
    pack.votes = vec![vote(&asked)];
    assert_eq!(pack.take_back(&reader, "identity"), Some(own));
    assert!(pack.vote_back("valset").is_some());
    assert_eq!(pack.vote_back("identity"), None);

    let nobody = Reader::default();
    pack.votes.clear();
    let both = vec![cancel("valset", at), cancel("identity", at)];
    assert_eq!(
        pack.take_back(&nobody, "identity"),
        Some(TakeBack::Asks(both))
    );
    pack.landing.clear();
    assert_eq!(pack.take_back(&reader, "identity"), None);
}

#[test]
fn a_change_to_come_that_brings_no_code_is_told_and_taken_back_too() {
    let mut pack = pack();
    let at = HEIGHT + 500;
    pack.otherwise = vec![Otherwise {
        app: "identity".into(),
        at,
        by: Some(5),
        does: "Goes".into(),
        leaves: true,
    }];
    pack.makers = [(5, "Mina".to_owned())].into();
    let coming = Coming {
        app: "identity",
        at,
        by: Some(5),
        does: Some("Goes"),
        leaves: true,
    };
    assert_eq!(pack.coming("identity"), Some(coming));
    assert_eq!(pack.made_by(coming), "Mina");
    assert_eq!(pack.blocks_to_come().min(), Some(at));
    let back = TakeBack::Asks(vec![cancel("identity", at)]);
    assert_eq!(pack.take_back(&Reader::default(), "identity"), Some(back));
}

#[test]
fn a_role_nothing_fills_yet_is_published_with_the_roles_the_app_fills() {
    let mut pack = pack();
    pack.roles.pop();
    let chat = pack.offer("x/chat").unwrap();
    let Some(Change::Publish { entry, roles }) = pack.change(chat) else {
        panic!("{:?}", pack.change(chat));
    };
    assert_eq!(entry.params, [6]);
    assert_eq!(roles, ["chat", "crosspond/messaging"]);
}

fn cancelled(taken: Option<TakeBack>) -> Vec<String> {
    let cancels = match taken {
        Some(TakeBack::Own(cancels) | TakeBack::Asks(cancels)) => cancels,
        None => Vec::new(),
    };
    let programs = cancels.into_iter().map(|op| match op {
        Op::Cancel { program, .. } => program,
        op => panic!("not a cancel: {op:?}"),
    });
    programs.collect()
}

fn taken_back(pack: &Pack, id: &str) -> Vec<String> {
    let mut back = cancelled(pack.take_back(&Reader::default(), id));
    back.sort();
    back
}

#[test]
fn an_app_goes_back_with_what_was_judged_beside_it_and_leaves_what_lands_before_it() {
    let mut pack = pack();
    pack.landing = vec![
        landing("valset", HEIGHT + 100, None),
        landing("identity", HEIGHT + 500, None),
        landing("x/chat", HEIGHT + 500, None),
    ];
    assert_eq!(taken_back(&pack, "identity"), ["identity", "x/chat"]);
    assert_eq!(
        taken_back(&pack, "valset"),
        ["identity", "valset", "x/chat"]
    );
}

#[test]
fn an_app_goes_back_with_what_needs_it_and_with_what_was_added_for_it_alone() {
    let mut pack = pack();
    let needs_sessions = |id: &str| Offered {
        needs: vec!["sessions".into()],
        ..offered(id, &[])
    };
    pack.offered.extend([
        offered("sessions", &["sessions"]),
        needs_sessions("x/chess"),
        needs_sessions("x/racing"),
    ]);
    let sessions = landing("sessions", HEIGHT + 1, None);
    let chess = landing("x/chess", HEIGHT + 60, None);
    let racing = landing("x/racing", HEIGHT + 90, None);
    pack.landing = vec![sessions.clone(), chess.clone()];
    assert_eq!(taken_back(&pack, "x/chess"), ["sessions", "x/chess"]);
    assert_eq!(taken_back(&pack, "sessions"), ["sessions", "x/chess"]);
    pack.landing = vec![sessions, chess, racing];
    assert_eq!(taken_back(&pack, "x/racing"), ["x/racing"]);
}

#[test]
fn the_old_pages_removal_goes_back_alone() {
    let mut pack = pack();
    pack.offered.push(Offered {
        view: true,
        code: String::new(),
        ..offered(OLD_PAGE, &[])
    });
    let at = HEIGHT + 500;
    let removal = Landing {
        code: String::new(),
        ..landing(OLD_PAGE, at, None)
    };
    pack.landing = vec![landing("identity", at, None), removal];
    assert_eq!(taken_back(&pack, "identity"), ["identity"]);
    assert_eq!(taken_back(&pack, OLD_PAGE), [OLD_PAGE]);
}

#[test]
fn an_added_app_goes_back_without_what_lands_after_it_and_does_not_need_it() {
    let mut pack = pack();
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
fn an_update_goes_back_with_the_new_app_it_lands_after() {
    let mut pack = pack();
    pack.offered.push(offered("x/carrier", &[]));
    let at = HEIGHT + 120;
    let chat = Landing {
        after: vec!["x/carrier".into()],
        ..landing("x/chat", at, None)
    };
    pack.landing = vec![landing("x/carrier", at, None), chat];
    for pressed in ["x/carrier", "x/chat"] {
        let goes_back = taken_back(&pack, pressed);
        assert_eq!(goes_back, ["x/carrier", "x/chat"], "{pressed}");
    }
}

#[test]
fn a_set_judged_together_goes_back_whole_from_the_pane_of_any_app_in_it() {
    let mut pack = pack();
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
        let goes_back = taken_back(&pack, pressed);
        assert_eq!(goes_back, ["identity", "sessions", "x/chat"], "{pressed}");
    }
}

#[test]
fn an_update_no_followed_network_sent_goes_back_from_its_own_pane_and_with_no_other_app() {
    let mut pack = pack();
    pack.offered.push(offered("sessions", &["sessions"]));
    let needs_sessions = pack.offered.iter_mut().find(|app| app.id == "x/chat");
    needs_sessions.unwrap().needs = vec!["sessions".into()];
    pack.landing = vec![
        landing("sessions", HEIGHT + 60, None),
        landing("x/chat", HEIGHT + 120, Some(7)),
    ];
    pack.brought = Some(BTreeSet::new());
    assert_eq!(taken_back(&pack, "x/chat"), ["x/chat"]);
    assert_eq!(taken_back(&pack, "sessions"), ["sessions"]);
    for brought in [None, Some(["x/chat".to_owned()].into())] {
        pack.brought = brought;
        assert_eq!(taken_back(&pack, "sessions"), ["sessions", "x/chat"]);
    }
}

#[test]
fn the_version_before_is_an_update_only_where_a_release_brings_it_and_nobody_undid_it() {
    let mut pack = pack();
    let mut ran_before = |undone| {
        let before = Before {
            code: code(7),
            time: 1,
            undone,
        };
        pack.runs.get_mut("identity").unwrap().before = Some(before);
        let from_the_pack = pack.stands("identity");
        pack.brought = Some(BTreeSet::from(["identity".to_owned()]));
        let from_a_release = pack.stands("identity");
        pack.brought = None;
        (from_the_pack, from_a_release)
    };
    assert_eq!(ran_before(false), (Stands::Same, Stands::Differs));
    assert_eq!(ran_before(true), (Stands::Same, Stands::Same));
}
