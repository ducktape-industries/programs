//! forge-chat on a MockChain beside chat, ownership and a forge that answers `Change`: a
//! change from a branch a rule matches tells each event in its room and nothing else does, only
//! forge tells it events, and the rules are their first writer's.
use ::program::{Error, ExecCtx, MockChain, MockHost, Origin, Principal, Program, QueryCtx, code};
use conversations::message::Status;
use forge::{Change, ChangeState, ReviewCounts, Revision, Verdict, Watched};
use store::{Item, PageRequest, PageResponse};

use crate::*;

mod own;

const ADA: &[u8] = b"ada-key";
const ADA_ACCOUNT: u64 = 11;
const BO: &[u8] = b"bo-key";
const BO_ACCOUNT: u64 = 13;
const MIRROR_ACCOUNT: u64 = 905;
const DELIVER: Item<Vec<u8>> = Item::new("deliver");

struct Forge;

impl Program for Forge {
    const NAME: &'static str = forge::PROGRAM;
    type Op = forge::Op;
    type Query = forge::Query;
    type Reply = forge::Reply;

    fn execute(ctx: &ExecCtx, op: forge::Op) -> Result<(), Error> {
        let forge::Op::Watch { deliver } = op else {
            return Err(Error::new(code::UNSUPPORTED, "this forge takes Watch only"));
        };
        ctx.env().sent_by(PROGRAM)?;
        DELIVER.put(ctx, &deliver);
        Ok(())
    }

    fn query(_: &QueryCtx, query: forge::Query) -> Result<forge::Reply, Error> {
        match query {
            forge::Query::Change { repo, n, .. } => Ok(forge::Reply::Change {
                height: 1,
                change: change(&repo, n),
                source_head: None,
                target_head: None,
                reviews: PageResponse {
                    height: 1,
                    items: Vec::new(),
                    next: None,
                },
            }),
            forge::Query::Repo { repo } => Ok(forge::Reply::Repo {
                height: 1,
                repo: forge::RepoInfo {
                    name: repo,
                    repo: forge::Repo {
                        hash: ::program::HashKind::Sha1,
                        owner: Principal::Account(BO_ACCOUNT),
                        settings: forge::Settings::default(),
                        refs_count: 0,
                        last_activity: 0,
                    },
                },
                bounds: forge::Bounds {
                    max_objects: 0,
                    max_delta_depth: 0,
                    max_object_size: 0,
                    push_walk: 0,
                    fetch_walk: 0,
                    merge_cost: 0,
                    page_size: 0,
                    log_walk: 0,
                    tree_walk: 0,
                    diff_bytes: 0,
                    blob_bytes: 0,
                    record_bytes: 0,
                },
            }),
            forge::Query::Review { id, .. } => Ok(forge::Reply::Review {
                height: 1,
                review: forge::Review {
                    id,
                    author: Principal::Account(BO_ACCOUNT),
                    height: 1,
                    time: 0,
                    draft: forge::ReviewDraft {
                        commit_oid: "1".repeat(40),
                        base_oid: None,
                        verdict: Verdict::RequestChanges,
                        body: "fix it".into(),
                        comments: Vec::new(),
                    },
                },
            }),
            _ => Err(Error::new(
                code::UNSUPPORTED,
                "this forge answers Change, Repo and Review only",
            )),
        }
    }
}

fn change(_repo: &str, n: u64) -> Change {
    Change {
        n,
        from: branch("j-7/teach"),
        into: b"refs/heads/dev".to_vec(),
        title: format!("Teach {n}"),
        body: String::new(),
        author: Principal::Account(ADA_ACCOUNT),
        state: ChangeState::Open,
        reviewers: match n {
            5 => vec![Principal::Account(BO_ACCOUNT)],
            _ => Vec::new(),
        },
        created_height: 1,
        updated_height: 1,
        created_time: 0,
        updated_time: 0,
        review_count: 0,
        comment_count: 0,
        verdicts: ReviewCounts::default(),
        merge_oid: None,
        closed_by: None,
        merged_by: None,
        merged_heads: None,
    }
}

fn branch(name: &str) -> Revision {
    Revision::Ref(format!("refs/heads/{name}").into_bytes())
}

fn rule(branch: &str, room: &str) -> Rule {
    Rule {
        branch: branch.into(),
        room: room.into(),
    }
}

fn world() -> MockChain {
    let mut chain = MockChain::default();
    chain.seat::<ForgeChat>(PROGRAM);
    chain.seat::<Forge>(forge::PROGRAM);
    chain.seat::<chat::Chat>(chat::PROGRAM);
    chain.seat::<conversations::Conversations>(conversations::PROGRAM);
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat::<access::Access>(access::PROGRAM);
    chain.hold(ADA, ADA_ACCOUNT);
    chain.hold(BO, BO_ACCOUNT);
    chain.register(PROGRAM, MIRROR_ACCOUNT);
    chain.register(forge::PROGRAM, 900);
    chain.register(chat::PROGRAM, 910);
    chain.register(conversations::PROGRAM, 911);
    chain.register(access::PROGRAM, 912);
    identity_contract::mock::answer_identity(&chain);
    chain.init(PROGRAM, &()).unwrap();
    chain
        .submit(
            Origin::Signed(ADA.to_vec()),
            chat::PROGRAM,
            &chat::Op::Discuss,
        )
        .unwrap();
    let rooms = [
        ("j-7", chat::PostPolicy::Open),
        ("j-8", chat::PostPolicy::MembersOnly),
        ("j-9", chat::PostPolicy::Open),
    ];
    for (room, post_policy) in rooms {
        let create = chat::Op::CreateChannel {
            channel_id: room.into(),
            name: room.into(),
            post_policy,
        };
        chain
            .submit(Origin::Signed(ADA.to_vec()), chat::PROGRAM, &create)
            .unwrap();
    }
    archive(&chain, "j-9");
    keep_to_herself(&chain);
    set(&chain, ADA, vec![rule("j-{}/", "j-{}")]).unwrap();
    chain
}

fn keep_to_herself(chain: &MockChain) {
    let policy = ownership::Op::Create {
        name: "mine".into(),
        write: ownership::Writers::Owner,
    };
    let made = chain
        .submit(Origin::Signed(ADA.to_vec()), ownership::PROGRAM, &policy)
        .unwrap();
    let policy: ownership::PolicyId = abi::decode(&made).unwrap();
    let default = ownership::Op::SetDefault {
        scope: ownership::Scope::Kind("forge-review-chat.rules".into()),
        policy: Some(policy),
    };
    chain
        .submit(Origin::Signed(ADA.to_vec()), ownership::PROGRAM, &default)
        .unwrap();
}

fn set(chain: &MockChain, key: &[u8], rules: Vec<Rule>) -> Result<Vec<u8>, Error> {
    chain.submit(
        Origin::Signed(key.to_vec()),
        PROGRAM,
        &Op::SetRules { rules },
    )
}

fn archive(chain: &MockChain, room: &str) {
    let archive = chat::Op::SetChannelArchived {
        channel_id: room.into(),
        archived: true,
    };
    chain
        .submit(Origin::Signed(ADA.to_vec()), chat::PROGRAM, &archive)
        .unwrap();
}

fn tell(chain: &MockChain, event: Watched) -> Result<Vec<u8>, Error> {
    chain.submit(
        Origin::Program(forge::PROGRAM.into()),
        PROGRAM,
        &Op::Watched(event),
    )
}

fn opened(n: u64, from: Revision) -> Watched {
    Watched::Opened {
        repo: "project".into(),
        n,
        from,
        into: b"refs/heads/dev".to_vec(),
        head: "1".repeat(40),
        by: Principal::Account(ADA_ACCOUNT),
    }
}

fn reviewed(n: u64) -> Watched {
    Watched::Reviewed {
        repo: "project".into(),
        n,
        id: 1,
        verdict: Verdict::RequestChanges,
        by: Principal::Account(BO_ACCOUNT),
    }
}

fn notices(chain: &MockChain, room: &str) -> Vec<conversations::Notice> {
    let query = conversations::Query::Roots {
        at: conversations::Address::of(chat::room(room)),
        page: PageRequest::default(),
        viewer: Vec::new(),
    };
    let conversations::Reply::Roots(page) = chain.query(conversations::PROGRAM, &query).unwrap()
    else {
        panic!("Roots answers rows");
    };
    page.items
        .iter()
        .rev()
        .filter(|row| row.author == Principal::Account(MIRROR_ACCOUNT))
        .filter_map(|row| row.notice().cloned())
        .collect()
}

fn room(chain: &MockChain, n: u64) -> Option<String> {
    let asked = Query::Room {
        repo: "project".into(),
        n,
    };
    let Reply::Room(room) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Room answers a room");
    };
    room
}

#[test]
fn a_change_from_a_branch_a_rule_matches_tells_each_event_in_its_room() {
    let chain = world();
    tell(&chain, opened(1, branch("j-7/teach"))).unwrap();
    tell(&chain, reviewed(1)).unwrap();
    assert_eq!(room(&chain, 1).as_deref(), Some("j-7"));
    let merged = Watched::Merged {
        repo: "project".into(),
        n: 1,
        oid: "2".repeat(40),
        by: Principal::Account(ADA_ACCOUNT),
    };
    tell(&chain, merged).unwrap();
    let told = notices(&chain, "j-7");
    let lines: Vec<(&str, &str)> = told
        .iter()
        .map(|notice| (notice.group.as_str(), notice.detail.as_str()))
        .collect();
    assert_eq!(
        lines,
        [
            (
                "opened project 1",
                "opened by account 11 from j-7/teach; its conversation is in ducktape-industries-forge-chat:project:1"
            ),
            (
                "review 1 project 1",
                "review 1: changes requested by account 13"
            ),
            ("merged project 1", "merged into dev by account 11"),
        ]
    );
    let statuses: Vec<Status> = told.iter().map(|notice| notice.status).collect();
    assert_eq!(statuses, [Status::Running, Status::Failed, Status::Passed]);
    assert!(
        told.iter()
            .all(|notice| notice.subject == "project #1: Teach 1"
                && notice.kind == crate::NOTICE
                && notice.link.as_deref() == Some("forge/project/1")
                && notice.concerns.is_empty()),
        "{told:#?}"
    );
    assert_eq!(room(&chain, 1), None, "a merged change is mirrored no more");
}

#[test]
fn a_change_no_rule_mirrors_or_whose_room_is_closed_to_it_tells_nothing() {
    let chain = world();
    let sources = [
        branch("feature/teach"),
        branch("j-8/teach"),
        branch("j-9/teach"),
        branch("j-10/teach"),
        branch("jx-7/teach"),
        branch("j-7"),
        Revision::Oid("3".repeat(40)),
    ];
    for (n, from) in (1..).zip(sources) {
        tell(&chain, opened(n, from)).unwrap();
        tell(&chain, reviewed(n)).unwrap();
        assert_eq!(room(&chain, n), None, "change {n}");
    }
    for room in ["j-7", "j-8", "j-9"] {
        assert!(notices(&chain, room).is_empty(), "{room}");
    }
}

#[test]
fn a_room_archived_after_the_change_opened_refuses_its_notice_and_the_event_still_applies() {
    let chain = world();
    tell(&chain, opened(1, branch("j-7/teach"))).unwrap();
    archive(&chain, "j-7");
    let closed = Watched::Closed {
        repo: "project".into(),
        n: 1,
        by: Principal::Account(ADA_ACCOUNT),
    };
    tell(&chain, closed).unwrap();
    assert_eq!(notices(&chain, "j-7").len(), 1, "only the opening landed");
    assert_eq!(room(&chain, 1), None);
}

#[test]
fn only_forge_tells_it_an_event() {
    let chain = world();
    let event = Op::Watched(opened(1, branch("j-7/teach")));
    let forged = chain
        .submit(Origin::Signed(ADA.to_vec()), PROGRAM, &event)
        .unwrap_err();
    assert_eq!(forged.code, code::UNAUTHORIZED);
    assert!(notices(&chain, "j-7").is_empty());
}

#[test]
fn it_watches_forge_from_init_under_the_tag_forge_delivers_with() {
    let chain = world();
    let forge = chain.host(forge::PROGRAM);
    let deliver = DELIVER
        .get(&forge.query(MockHost::env(forge::PROGRAM)))
        .unwrap();
    assert_eq!(deliver, Some(watching()));
    let event = Op::Watched(opened(1, branch("j-7/teach")));
    assert_eq!(abi::encode(&event)[..1], watching());
}

#[test]
fn the_rules_are_their_first_writers_and_refuse_a_room_they_cannot_fill() {
    let chain = world();
    let taken = set(&chain, BO, vec![rule("{}/", "{}")]).unwrap_err();
    assert_eq!(taken.code, code::UNAUTHORIZED);
    let unfillable = [
        rule("", "j-{}"),
        rule("j-{}/", ""),
        rule("{}-{}/", "j-{}"),
        rule("release/", "release-{}"),
    ];
    for bad in unfillable {
        let refused = set(&chain, ADA, vec![bad.clone()]).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{bad:?}");
    }
    let rules = vec![rule("release/", "releases"), rule("j-{}/", "j-{}")];
    set(&chain, ADA, rules.clone()).unwrap();
    let held: Reply = chain.query(PROGRAM, &Query::Rules).unwrap();
    assert_eq!(held, Reply::Rules(rules));
}

fn create(chain: &MockChain, room: &str) {
    let create = chat::Op::CreateChannel {
        channel_id: room.into(),
        name: room.into(),
        post_policy: chat::PostPolicy::Open,
    };
    chain
        .submit(Origin::Signed(ADA.to_vec()), chat::PROGRAM, &create)
        .unwrap();
}

#[test]
fn a_rule_fills_its_room_from_one_branch_segment_and_the_first_match_wins() {
    let chain = world();
    for room in ["releases", "team-j-", "team-j-7", "team-feature", "j-171"] {
        create(&chain, room);
    }
    let rules = vec![
        rule("release/", "releases"),
        rule("j-{}/", "j-{}"),
        rule("{}", "team-{}"),
    ];
    set(&chain, ADA, rules).unwrap();
    let cases = [
        ("j-171/forge-chat", "j-171"),
        ("release/1.2", "releases"),
        ("release/j-7/a", "releases"),
        ("j-/x", "team-j-"),
        ("j-7", "team-j-7"),
        ("feature/x", "team-feature"),
    ];
    for (n, (name, expected)) in (1..).zip(cases) {
        tell(&chain, opened(n, branch(name))).unwrap();
        assert_eq!(room(&chain, n).as_deref(), Some(expected), "{name}");
    }
}

fn mirrored(chain: &MockChain) -> Vec<Mirror> {
    let asked = Query::Mirrored {
        page: PageRequest::default(),
    };
    let Reply::Mirrored(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Mirrored answers a page of mirrored changes");
    };
    assert_eq!(page.next, None, "a page with no limit holds every one");
    page.items
}

#[test]
fn every_open_mirrored_change_is_listed_with_its_room_until_it_ends() {
    let chain = world();
    create(&chain, "j-11");
    tell(&chain, opened(1, branch("j-7/teach"))).unwrap();
    tell(&chain, opened(2, branch("feature/teach"))).unwrap();
    tell(&chain, opened(3, branch("j-11/learn"))).unwrap();
    tell(&chain, opened(4, branch("j-7/again"))).unwrap();
    let mirror = |n: u64, room: &str| Mirror {
        repo: "project".into(),
        n,
        room: room.into(),
    };
    assert_eq!(
        mirrored(&chain),
        [mirror(1, "j-7"), mirror(3, "j-11"), mirror(4, "j-7")]
    );
    let merged = Watched::Merged {
        repo: "project".into(),
        n: 1,
        oid: "2".repeat(40),
        by: Principal::Account(ADA_ACCOUNT),
    };
    tell(&chain, merged).unwrap();
    let closed = Watched::Closed {
        repo: "project".into(),
        n: 3,
        by: Principal::Account(ADA_ACCOUNT),
    };
    tell(&chain, closed).unwrap();
    assert_eq!(mirrored(&chain), [mirror(4, "j-7")]);
}

#[test]
fn a_dispatch_tells_no_room_and_leaves_the_change_it_mirrors_where_it_was() {
    let chain = world();
    tell(&chain, opened(1, branch("j-7/teach"))).unwrap();
    let dispatched = Watched::Dispatched {
        repo: "project".into(),
        event_type: "nightly".into(),
        payload: b"{}".to_vec(),
        commit: "1".repeat(40),
        by: Principal::Account(ADA_ACCOUNT),
    };
    tell(&chain, dispatched).unwrap();
    assert_eq!(notices(&chain, "j-7").len(), 1, "only the opening");
    assert_eq!(room(&chain, 1).as_deref(), Some("j-7"));
}

#[test]
fn a_check_that_ends_on_a_mirrored_changes_commit_is_told_in_its_room_to_its_author() {
    let chain = world();
    tell(&chain, opened(1, branch("j-7/teach"))).unwrap();
    let pushed = Watched::Moved {
        repo: "project".into(),
        reference: b"refs/heads/j-7/teach".to_vec(),
        old: Some("1".repeat(40)),
        new: Some("3".repeat(40)),
        by: Some(Principal::Account(ADA_ACCOUNT)),
    };
    tell(&chain, pushed).unwrap();
    let reporters = Op::SetReporters {
        reporters: vec![Principal::Account(BO_ACCOUNT)],
    };
    chain
        .submit(Origin::Signed(ADA.to_vec()), PROGRAM, &reporters)
        .unwrap();
    let forged = Watched::Status {
        repo: "project".into(),
        commit: "3".repeat(40),
        status: forge::CommitStatus {
            reporter: Principal::Account(ADA_ACCOUNT),
            context: "gates/live".into(),
            state: forge::CheckState::Passed,
            url: Some("https://example.com/forged".into()),
            height: 1,
        },
    };
    tell(&chain, forged).unwrap();
    let status = |commit: char, state| Watched::Status {
        repo: "project".into(),
        commit: commit.to_string().repeat(40),
        status: forge::CommitStatus {
            reporter: Principal::Account(BO_ACCOUNT),
            context: "gates/live".into(),
            state,
            url: None,
            height: 1,
        },
    };
    tell(&chain, status('3', forge::CheckState::Pending)).unwrap();
    tell(&chain, status('3', forge::CheckState::Failed)).unwrap();
    tell(&chain, status('1', forge::CheckState::Passed)).unwrap();
    tell(&chain, status('4', forge::CheckState::Passed)).unwrap();
    let merged = Watched::Merged {
        repo: "project".into(),
        n: 1,
        oid: "2".repeat(40),
        by: Principal::Account(ADA_ACCOUNT),
    };
    tell(&chain, merged).unwrap();
    tell(&chain, status('2', forge::CheckState::Errored)).unwrap();
    let checks: Vec<(Status, String, Vec<u64>)> = notices(&chain, "j-7")
        .into_iter()
        .filter(|notice| notice.group.starts_with("check "))
        .map(|notice| (notice.status, notice.detail, notice.concerns))
        .collect();
    let told = |state: Status, word: &str, commit: char| {
        let at = commit.to_string().repeat(12);
        let detail = format!("gates/live {word} at {at}, reported by account {BO_ACCOUNT}");
        (state, detail, vec![ADA_ACCOUNT])
    };
    assert_eq!(
        checks,
        [
            told(Status::Failed, "failed", '3'),
            told(Status::Passed, "passed", '1'),
            told(Status::Failed, "errored", '2'),
        ]
    );
}

#[test]
fn no_status_is_told_until_the_reporters_name_its_reporter() {
    let chain = world();
    tell(&chain, opened(1, branch("j-7/teach"))).unwrap();
    let passed = Watched::Status {
        repo: "project".into(),
        commit: "1".repeat(40),
        status: forge::CommitStatus {
            reporter: Principal::Account(BO_ACCOUNT),
            context: "gates/live".into(),
            state: forge::CheckState::Passed,
            url: None,
            height: 1,
        },
    };
    tell(&chain, passed).unwrap();
    let told = notices(&chain, "j-7")
        .into_iter()
        .any(|notice| notice.group.starts_with("check "));
    assert!(!told, "no reporter is named by default");
    let Reply::Reporters(named) = chain.query(PROGRAM, &Query::Reporters).unwrap() else {
        panic!("Reporters answers its list");
    };
    assert!(named.is_empty());
}

#[test]
fn only_whom_the_rules_policy_admits_names_the_reporters() {
    let chain = world();
    let squat = Op::SetReporters {
        reporters: vec![Principal::Account(BO_ACCOUNT)],
    };
    let refused = chain
        .submit(Origin::Signed(BO.to_vec()), PROGRAM, &squat)
        .unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED, "{}", refused.message);
    let Reply::Reporters(named) = chain.query(PROGRAM, &Query::Reporters).unwrap() else {
        panic!("Reporters answers its list");
    };
    assert!(named.is_empty(), "{named:?}");
    let Reply::Rules(rules) = chain.query(PROGRAM, &Query::Rules).unwrap() else {
        panic!("Rules answers the rules");
    };
    assert_eq!(rules, [rule("j-{}/", "j-{}")]);
    chain
        .submit(Origin::Signed(ADA.to_vec()), PROGRAM, &squat)
        .unwrap();
    let Reply::Reporters(named) = chain.query(PROGRAM, &Query::Reporters).unwrap() else {
        panic!("Reporters answers its list");
    };
    assert_eq!(named, [Principal::Account(BO_ACCOUNT)]);
}

fn room_changes(chain: &MockChain, rooms: &[&str], limit: Option<u64>) -> Vec<Mirror> {
    let mut kept = Vec::new();
    let mut after = None;
    loop {
        let asked = Query::RoomChanges {
            rooms: rooms.iter().map(|room| room.to_string()).collect(),
            page: PageRequest { after, limit },
        };
        let Reply::RoomChanges(page) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!("RoomChanges answers a page of mirrored changes");
        };
        kept.extend(page.items);
        match page.next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    kept.sort_by_key(|mirror| (mirror.room.clone(), mirror.n));
    kept
}

fn mirror(n: u64, room: &str) -> Mirror {
    Mirror {
        repo: "project".into(),
        n,
        room: room.into(),
    }
}

fn merged(n: u64, oid: char) -> Watched {
    Watched::Merged {
        repo: "project".into(),
        n,
        oid: oid.to_string().repeat(40),
        by: Principal::Account(ADA_ACCOUNT),
    }
}

#[test]
fn a_room_keeps_every_change_mirrored_into_it_after_it_merges_or_closes() {
    let chain = world();
    create(&chain, "j-11");
    tell(&chain, opened(1, branch("j-7/teach"))).unwrap();
    tell(&chain, opened(2, branch("feature/teach"))).unwrap();
    tell(&chain, opened(3, branch("j-11/learn"))).unwrap();
    tell(&chain, opened(4, branch("j-7/again"))).unwrap();
    tell(&chain, merged(1, '2')).unwrap();
    let closed = Watched::Closed {
        repo: "project".into(),
        n: 3,
        by: Principal::Account(ADA_ACCOUNT),
    };
    tell(&chain, closed).unwrap();
    let every = [mirror(3, "j-11"), mirror(1, "j-7"), mirror(4, "j-7")];
    assert_eq!(room_changes(&chain, &["j-7", "j-11", "j-7"], None), every);
    assert_eq!(room_changes(&chain, &["j-7", "j-11"], Some(1)), every);
    assert_eq!(
        room_changes(&chain, &["j-7"], None),
        [mirror(1, "j-7"), mirror(4, "j-7")]
    );
    assert!(room_changes(&chain, &["j-1"], None).is_empty());
}

#[test]
fn indexing_rooms_fills_in_changes_mirrored_before_they_were_kept_a_page_a_block() {
    let mut chain = world();
    chain.seat::<::scheduler::Scheduler>(::scheduler::PROGRAM);
    chain.register(::scheduler::PROGRAM, 950);
    create(&chain, "j-11");
    tell(&chain, opened(1, branch("j-7/teach"))).unwrap();
    tell(&chain, opened(2, branch("j-11/learn"))).unwrap();
    tell(&chain, merged(1, '2')).unwrap();
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    for kept in crate::state::ROOM_CHANGES.all(&ctx).unwrap() {
        crate::state::ROOM_CHANGES.remove(&ctx, &kept);
    }
    assert!(room_changes(&chain, &["j-7", "j-11"], None).is_empty());
    let index = Op::IndexRooms { limit: 1 };
    chain
        .submit(Origin::Signed(BO.to_vec()), PROGRAM, &index)
        .unwrap();
    assert_eq!(room_changes(&chain, &["j-7", "j-11"], None).len(), 1);
    chain.at(5, 0);
    assert_eq!(
        room_changes(&chain, &["j-7", "j-11"], None),
        [mirror(2, "j-11"), mirror(1, "j-7")]
    );
    let zero = Op::IndexRooms { limit: 0 };
    let refused = chain
        .submit(Origin::Signed(BO.to_vec()), PROGRAM, &zero)
        .unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
}

#[test]
fn a_branch_is_answered_the_open_room_its_rule_names() {
    let chain = world();
    let room_of = |branch: &str| {
        let asked = Query::BranchRoom {
            branch: branch.into(),
        };
        let Reply::BranchRoom(room) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!("BranchRoom answers a room");
        };
        room
    };
    assert_eq!(room_of("j-7/teach"), Some("j-7".into()));
    assert_eq!(room_of("j-8/teach"), None, "j-8 is members-only");
    assert_eq!(room_of("j-9/teach"), None, "j-9 is archived");
    assert_eq!(room_of("j-6/teach"), None, "chat holds no j-6");
    assert_eq!(room_of("dev"), None, "no rule matches dev");
}

#[test]
fn a_status_is_answered_the_room_it_is_told_in() {
    let chain = world();
    tell(&chain, opened(1, branch("j-7/teach"))).unwrap();
    let room_of = |commit: char, reporter: u64| {
        let asked = Query::StatusRoom {
            repo: "project".into(),
            commit: commit.to_string().repeat(40),
            reporter: Principal::Account(reporter),
        };
        let Reply::StatusRoom(room) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!("StatusRoom answers a room");
        };
        room
    };
    assert_eq!(room_of('1', BO_ACCOUNT), None, "no reporter is named yet");
    let reporters = Op::SetReporters {
        reporters: vec![Principal::Account(BO_ACCOUNT)],
    };
    chain
        .submit(Origin::Signed(ADA.to_vec()), PROGRAM, &reporters)
        .unwrap();
    assert_eq!(room_of('1', BO_ACCOUNT), Some("j-7".into()));
    assert_eq!(room_of('1', ADA_ACCOUNT), None, "ada is not a reporter");
    assert_eq!(room_of('4', BO_ACCOUNT), None, "no mirrored change is at 4");
    archive(&chain, "j-7");
    assert_eq!(room_of('1', BO_ACCOUNT), None, "j-7 is archived");
}
