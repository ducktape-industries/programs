//! A change's conversation: forge registers its changes with conversations, answers who reads and
//! what each is called, and leaves each event's notice and follows at the change's own address.
mod common;

use common::*;
use conversations::message::Status;
use conversations::{Access, Address, Notice, Posting, Readers};
use program::{Error, ExecCtx, ProgramId, QueryCtx, Reply as Wanted};
use store::Item;
use store::standings::{LinkStandings, On, Stage};

const HEARD: Item<Vec<conversations::Op>> = Item::new("heard");
const RUNNING: Item<Vec<ProgramId>> = Item::new("running");
const WATCHER: &str = "watcher";
const REPO: &str = "project";

struct Talk;

impl Program for Talk {
    const NAME: &'static str = conversations::PROGRAM;
    type Op = conversations::Op;
    type Query = ();
    type Reply = Vec<conversations::Op>;

    fn execute(ctx: &ExecCtx, op: conversations::Op) -> Result<(), Error> {
        ctx.sent_by(forge::PROGRAM)?;
        let mut heard = HEARD.get(ctx)?.unwrap_or_default();
        heard.push(op);
        HEARD.put(ctx, &heard);
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<conversations::Op>, Error> {
        Ok(HEARD.get(ctx)?.unwrap_or_default())
    }
}

struct Deaf;

impl Program for Deaf {
    const NAME: &'static str = conversations::PROGRAM;
    type Op = conversations::Op;
    type Query = ();
    type Reply = ();

    fn execute(_ctx: &ExecCtx, _op: conversations::Op) -> Result<(), Error> {
        Err(program::invalid("conversations refuses what forge sends"))
    }

    fn query(_ctx: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

struct Roster;

impl Program for Roster {
    const NAME: &'static str = "programs";
    type Op = Vec<ProgramId>;
    type Query = programs_contract::Query;
    type Reply = programs_contract::Reply;

    fn execute(ctx: &ExecCtx, running: Vec<ProgramId>) -> Result<(), Error> {
        RUNNING.put(ctx, &running);
        Ok(())
    }

    fn query(
        ctx: &QueryCtx,
        query: programs_contract::Query,
    ) -> Result<programs_contract::Reply, Error> {
        let programs_contract::Query::Program(program) = query else {
            return Err(program::invalid("the test's roster answers only Program"));
        };
        let runs = RUNNING.get(ctx)?.unwrap_or_default().contains(&program);
        let entry = runs.then(|| programs_contract::Entry {
            program,
            code: BlobId::Sha256([0; 32]),
            params: Vec::new(),
        });
        Ok(programs_contract::Reply::Program { height: 0, entry })
    }
}

struct Watcher;

impl Program for Watcher {
    const NAME: &'static str = WATCHER;
    type Op = ();
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, (): ()) -> Result<(), Error> {
        let watch = Op::Watch { deliver: vec![1] };
        ctx.emit(forge::PROGRAM, &watch, Wanted::None);
        Ok(())
    }

    fn query(_ctx: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

fn talked() -> MemorySandbox {
    let mut sandbox = founded();
    sandbox.chain.seat::<Talk>(conversations::PROGRAM);
    sandbox.chain.register(conversations::PROGRAM, 904);
    create(&sandbox, REPO, HashKind::Sha1);
    sandbox
}

fn heard(sandbox: &MemorySandbox) -> Vec<conversations::Op> {
    sandbox.chain.query(conversations::PROGRAM, &()).unwrap()
}

fn opened(sandbox: &MemorySandbox, reviewers: Vec<Principal>) -> Oid {
    opened_saying(sandbox, reviewers, "")
}

fn opened_saying(sandbox: &MemorySandbox, reviewers: Vec<Principal>, body: &str) -> Oid {
    let mut source = MemoryObjects::new(Hash::Sha1);
    let root = file_commit(&mut source, &[], 1, &[("a", b"1\n")]);
    let feature = file_commit(&mut source, &[root], 2, &[("a", b"2\n")]);
    let zero = Hash::Sha1.zero();
    let pack = pack_of(&source, &all_ids(&source));
    let made = [
        (zero, root, "refs/heads/main"),
        (zero, feature, "refs/heads/feature"),
    ];
    push(sandbox, OWNER, REPO, &made, &pack).unwrap();
    let open = Op::ChangeOpen {
        repo: REPO.into(),
        from: forge::Revision::Ref(b"refs/heads/feature".to_vec()),
        into: b"refs/heads/main".to_vec(),
        title: "Feature".into(),
        body: body.into(),
        reviewers,
    };
    act(sandbox, OWNER, &open).unwrap();
    feature
}

fn change_one() -> Address {
    Address::of(forge::change_conversation(forge::PROGRAM, REPO, 1))
}

struct Told {
    at: Address,
    message_id: String,
    notice: Notice,
    by: Option<Principal>,
    text: Option<String>,
}

fn told(ops: &[conversations::Op]) -> Vec<Told> {
    let notified = ops.iter().filter_map(|op| match op {
        conversations::Op::Notify {
            at,
            message_id,
            notice,
            by,
            text,
        } => Some(Told {
            at: at.clone(),
            message_id: message_id.clone(),
            notice: notice.clone(),
            by: by.clone(),
            text: text.clone(),
        }),
        _ => None,
    });
    notified.collect()
}

fn followed(ops: &[conversations::Op]) -> Vec<u64> {
    let follows = ops.iter().filter_map(|op| match op {
        conversations::Op::Follow {
            resource,
            account,
            following: true,
        } if *resource == change_one().resource => Some(*account),
        _ => None,
    });
    follows.collect()
}

fn answered(sandbox: &MemorySandbox, query: Query) -> Reply {
    abi::decode(&ask(sandbox, &query).unwrap()).unwrap()
}

#[test]
fn a_change_opened_is_followed_by_its_people_and_told_to_its_reviewers() {
    let sandbox = talked();
    opened(&sandbox, vec![person(WRITER)]);
    let ops = heard(&sandbox);
    assert_eq!(followed(&ops), [11, 12], "its author and its reviewer");
    let [opening] = told(&ops).try_into().ok().expect("one notice");
    assert_eq!(opening.at, change_one());
    assert_eq!(
        opening.message_id,
        conversations::namespace::id(forge::PROGRAM, "notice-1")
    );
    assert_eq!(opening.notice.kind, forge::NOTICE);
    assert_eq!(opening.notice.group, "opened project 1");
    assert_eq!(opening.notice.subject, "project #1: Feature");
    assert_eq!(opening.notice.detail, "opened, review requested");
    assert_eq!(
        opening.notice.concerns,
        [12],
        "the reviewer, never the author"
    );
    assert_eq!(
        opening.notice.link,
        ducklink::path(forge::PROGRAM, &["project", "change", "1"])
    );
    assert_eq!(
        opening.notice.link.as_deref(),
        Some("@ducktape-industries/forge/project/change/1"),
        "a namespaced program's link names its owner, or it does not open"
    );
    assert_eq!(opening.by, Some(person(OWNER)));
    assert_eq!(
        opening.text.as_deref(),
        Some("<@12>"),
        "the reviewer it asks moves next"
    );
}

#[test]
fn leaving_a_merge_line_is_told_in_the_change_s_room_and_a_close_there_is_told_closed_alone() {
    let sandbox = talked();
    let feature = opened(&sandbox, vec![person(WRITER)]);
    let require = Op::RequireStatus {
        repo: REPO.into(),
        context: "merge".into(),
        reporter: person(WRITER),
        required: true,
    };
    act(&sandbox, OWNER, &require).unwrap();
    let ask = Op::MergeAsk {
        repo: REPO.into(),
        n: 1,
        expected_from: feature.to_hex(),
    };
    act(&sandbox, OWNER, &ask).unwrap();
    let leave = Op::MergeLeave {
        repo: REPO.into(),
        n: 1,
    };
    act(&sandbox, OWNER, &leave).unwrap();
    let notices = told(&heard(&sandbox));
    let left = notices.last().expect("the leaving's notice");
    assert_eq!(left.at, change_one());
    assert_eq!(left.notice.group, "left project 1");
    assert_eq!(
        left.notice.detail,
        "left its merge line into main without landing: it was taken out of the merge line"
    );
    assert_eq!(left.notice.status, Status::Note);
    assert_eq!(
        left.notice.concerns,
        [11, 12],
        "the author and the reviewer"
    );
    assert_eq!(left.by, None);
    act(&sandbox, OWNER, &ask).unwrap();
    let close = Op::ChangeClose {
        repo: REPO.into(),
        n: 1,
    };
    act(&sandbox, OWNER, &close).unwrap();
    let groups: Vec<String> = told(&heard(&sandbox))
        .into_iter()
        .map(|told| told.notice.group)
        .collect();
    assert_eq!(
        groups,
        ["opened project 1", "left project 1", "closed project 1"],
        "a change that closes in its line is told closed alone"
    );
}

#[test]
fn a_change_opened_with_no_reviewer_is_told_to_its_repository_s_owner_unless_they_opened_it() {
    let sandbox = talked();
    opened(&sandbox, Vec::new());
    let [opening] = told(&heard(&sandbox)).try_into().ok().expect("one notice");
    assert_eq!(opening.notice.detail, "opened");
    assert!(opening.notice.concerns.is_empty(), "the owner opened it");
}

#[test]
fn a_review_is_told_to_the_author_with_its_words_and_its_reviewer_follows() {
    let sandbox = talked();
    let feature = opened(&sandbox, vec![person(WRITER)]);
    let review = Op::ReviewSubmit {
        repo: REPO.into(),
        n: 1,
        review: forge::ReviewDraft {
            commit_oid: feature.to_hex(),
            base_oid: None,
            verdict: forge::Verdict::Comment,
            body: "Reads right.".into(),
            comments: Vec::new(),
        },
    };
    act(&sandbox, WRITER, &review).unwrap();
    let ops = heard(&sandbox);
    assert_eq!(followed(&ops), [11, 12, 12]);
    let notices = told(&ops);
    let review = notices.last().expect("the review's notice");
    assert_eq!(
        review.message_id,
        conversations::namespace::id(forge::PROGRAM, "notice-2")
    );
    assert_eq!(review.notice.group, "review 1 project 1");
    assert_eq!(review.notice.detail, "review 1: commented");
    assert_eq!(
        review.notice.concerns,
        [11],
        "the author; the reviewer acted"
    );
    assert_eq!(review.by, Some(person(WRITER)));
    assert_eq!(review.text.as_deref(), Some("Reads right."));
}

#[test]
fn an_approval_tags_the_author_before_its_words_and_a_change_with_no_reviewer_tags_no_one() {
    let sandbox = talked();
    let feature = opened(&sandbox, vec![person(WRITER)]);
    let review = Op::ReviewSubmit {
        repo: REPO.into(),
        n: 1,
        review: forge::ReviewDraft {
            commit_oid: feature.to_hex(),
            base_oid: None,
            verdict: forge::Verdict::Approve,
            body: "Reads right.".into(),
            comments: Vec::new(),
        },
    };
    act(&sandbox, WRITER, &review).unwrap();
    let notices = told(&heard(&sandbox));
    let approval = notices.last().expect("the approval's notice");
    assert_eq!(approval.text.as_deref(), Some("<@11>\nReads right."));
    let unreviewed = talked();
    opened(&unreviewed, Vec::new());
    let [opening] = told(&heard(&unreviewed))
        .try_into()
        .ok()
        .expect("one notice");
    assert_eq!(opening.text, None);
}

#[test]
fn whoever_a_change_s_body_mentions_is_told_it_opened() {
    let sandbox = talked();
    let body = "<@13> please look; `<@12>` is code, <@99> holds no account and <@11> opened it.";
    opened_saying(&sandbox, Vec::new(), body);
    let [opening] = told(&heard(&sandbox)).try_into().ok().expect("one notice");
    assert_eq!(opening.notice.detail, "opened");
    assert_eq!(
        opening.notice.concerns,
        [13],
        "the account it mentions; never code, a number no account holds or who acted"
    );
}

#[test]
fn whoever_a_review_s_words_mention_is_told_it_though_no_reviewer_is_asked() {
    let sandbox = talked();
    let feature = opened(&sandbox, Vec::new());
    let review = Op::ReviewSubmit {
        repo: REPO.into(),
        n: 1,
        review: forge::ReviewDraft {
            commit_oid: feature.to_hex(),
            base_oid: None,
            verdict: forge::Verdict::Comment,
            body: "Fixed; <@13> please look again.".into(),
            comments: vec![forge::LineComment {
                path: b"a".to_vec(),
                side: forge::Side::New,
                line: 1,
                body: "<@12> this line".into(),
            }],
        },
    };
    act(&sandbox, OWNER, &review).unwrap();
    let notices = told(&heard(&sandbox));
    let review = notices.last().expect("the review's notice");
    assert_eq!(review.notice.group, "review 1 project 1");
    assert_eq!(
        review.notice.concerns,
        [12, 13],
        "each account its body or a line comment mentions; its author acted"
    );
    assert_eq!(review.by, Some(person(OWNER)));
}

#[test]
fn a_conversations_that_refuses_what_forge_tells_never_refuses_forge_s_write() {
    let mut sandbox = founded();
    sandbox.chain.seat::<Deaf>(conversations::PROGRAM);
    sandbox.chain.register(conversations::PROGRAM, 904);
    create(&sandbox, REPO, HashKind::Sha1);
    opened(&sandbox, vec![person(WRITER)]);
    let Reply::Conversation(Some(resource)) = answered(
        &sandbox,
        Query::Conversation {
            repo: REPO.into(),
            n: 1,
        },
    ) else {
        panic!("the change opened")
    };
    assert_eq!(Address::of(resource), change_one());
}

#[test]
fn conversations_reads_a_change_as_open_to_anyone_and_named_for_its_title() {
    let sandbox = talked();
    opened(&sandbox, Vec::new());
    let discussable = |kind: &str, id: &str| {
        let query = Query::Discussable {
            kind: kind.into(),
            id: id.into(),
        };
        match answered(&sandbox, query) {
            Reply::Discussable(access) => access,
            other => panic!("{other:?}"),
        }
    };
    let open = Access {
        readers: Readers::Anyone,
        group: None,
        posting: Posting::Anyone,
        hears_posts: false,
        moving: false,
    };
    assert_eq!(discussable(forge::CHANGE_KIND, "project:1"), Some(open));
    assert_eq!(discussable(forge::CHANGE_KIND, "project:2"), None);
    assert_eq!(discussable("repo", "project:1"), None);
    assert_eq!(discussable(forge::CHANGE_KIND, "project"), None);
    let label = Query::Label {
        kind: forge::CHANGE_KIND.into(),
        id: "project:1".into(),
    };
    let Reply::Label(Some(label)) = answered(&sandbox, label) else {
        panic!("change 1 has a label")
    };
    assert_eq!(label.title, "project #1: Feature");
    assert_eq!(label.path, ["project", "change", "1"]);
    let missing = Query::Conversation {
        repo: REPO.into(),
        n: 2,
    };
    assert_eq!(answered(&sandbox, missing), Reply::Conversation(None));
}

#[test]
fn discuss_registers_the_discussable_label_and_link_hooks() {
    let sandbox = talked();
    act(&sandbox, STRANGER, &Op::Discuss).unwrap();
    let ops = heard(&sandbox);
    let [conversations::Op::Register { hooks }] = ops.as_slice() else {
        panic!("{ops:?}")
    };
    let tag = |query: &Query| abi::encode(query)[0];
    let empty = || (String::new(), String::new());
    let (kind, id) = empty();
    assert_eq!(
        hooks.discussable.query,
        tag(&Query::Discussable { kind, id })
    );
    let (kind, id) = empty();
    let label = hooks.label.as_ref().expect("a label hook");
    assert_eq!(label.query, tag(&Query::Label { kind, id }));
    let link = hooks.link.as_ref().expect("a link hook");
    assert_eq!(link.query, tag(&Query::Link { tail: vec![] }));
    assert!(hooks.may_post.is_none());
}

#[test]
fn unwatch_drops_a_watcher_only_once_it_no_longer_runs() {
    let mut sandbox = talked();
    sandbox.chain.seat::<Watcher>(WATCHER);
    sandbox.chain.register(WATCHER, 905);
    sandbox.chain.seat::<Roster>("programs");
    let anyone = || Origin::Signed(STRANGER.to_vec());
    sandbox.chain.submit(anyone(), WATCHER, &()).unwrap();
    let running = vec![WATCHER.to_owned()];
    sandbox
        .chain
        .submit(anyone(), "programs", &running)
        .unwrap();
    let watching = |sandbox: &MemorySandbox| -> Vec<String> {
        let all = forge::tables::WATCHERS.all(&sandbox.reads(1)).unwrap();
        all.into_iter().map(|(program, _)| program).collect()
    };
    let unwatch = Op::Unwatch {
        program: WATCHER.into(),
    };
    let error = refused(&sandbox, STRANGER, &unwatch);
    assert_eq!(error.code, program::code::WRONG_STATE, "{error:?}");
    assert_eq!(watching(&sandbox), [WATCHER]);
    sandbox
        .chain
        .submit(anyone(), "programs", &Vec::<ProgramId>::new())
        .unwrap();
    act(&sandbox, STRANGER, &unwatch).unwrap();
    assert!(watching(&sandbox).is_empty());
}

fn stands(sandbox: &MemorySandbox) -> Stage {
    let asked = Query::LinkStandings(LinkStandings {
        paths: vec![vec![REPO.into(), "change".into(), "1".into()]],
        page: forge::PageRequest::first(1),
    });
    let Reply::LinkStandings(page) = answered(sandbox, asked) else {
        panic!("how the change stands")
    };
    let (_, standing) = page.items.into_iter().next().expect("one link");
    standing.expect("a change that exists").stage
}

fn waits_on(account: u64) -> Stage {
    Stage::Waiting {
        on: On::Account(account),
    }
}

fn decide(sandbox: &MemorySandbox, at: Oid, verdict: forge::Verdict) {
    reviews(sandbox, WRITER, at, verdict);
}

fn reviews(sandbox: &MemorySandbox, reviewer: &[u8], at: Oid, verdict: forge::Verdict) {
    let review = Op::ReviewSubmit {
        repo: REPO.into(),
        n: 1,
        review: forge::ReviewDraft {
            commit_oid: at.to_hex(),
            base_oid: None,
            verdict,
            body: "Read.".into(),
            comments: Vec::new(),
        },
    };
    act(sandbox, reviewer, &review).unwrap();
}

fn pushed_after(sandbox: &MemorySandbox) -> Oid {
    let mut source = MemoryObjects::new(Hash::Sha1);
    let root = file_commit(&mut source, &[], 1, &[("a", b"1\n")]);
    let feature = file_commit(&mut source, &[root], 2, &[("a", b"2\n")]);
    let next = file_commit(&mut source, &[feature], 3, &[("a", b"3\n")]);
    let pack = pack_of(&source, &all_ids(&source));
    let moved = [(feature, next, "refs/heads/feature")];
    push(sandbox, OWNER, REPO, &moved, &pack).unwrap();
    next
}

#[test]
fn an_open_change_waits_on_whoever_moves_next_until_it_is_over() {
    let sandbox = talked();
    let feature = opened(&sandbox, vec![person(WRITER)]);
    assert_eq!(stands(&sandbox), waits_on(12), "its reviewer reads first");
    decide(&sandbox, feature, forge::Verdict::RequestChanges);
    assert_eq!(stands(&sandbox), waits_on(11), "its author answers");
    let next = pushed_after(&sandbox);
    assert_eq!(stands(&sandbox), waits_on(12), "a new head is unread");
    decide(&sandbox, next, forge::Verdict::Approve);
    assert_eq!(stands(&sandbox), waits_on(11), "its author merges");
    let require = Op::RequireStatus {
        repo: REPO.into(),
        context: "merge".into(),
        reporter: person(WRITER),
        required: true,
    };
    act(&sandbox, OWNER, &require).unwrap();
    let ask = Op::MergeAsk {
        repo: REPO.into(),
        n: 1,
        expected_from: next.to_hex(),
    };
    act(&sandbox, OWNER, &ask).unwrap();
    let on_its_checks = Stage::Waiting {
        on: On::Words("its checks".into()),
    };
    assert_eq!(stands(&sandbox), on_its_checks);
    let close = Op::ChangeClose {
        repo: REPO.into(),
        n: 1,
    };
    act(&sandbox, OWNER, &close).unwrap();
    let closed = Stage::Over {
        word: "Closed".into(),
        tone: program::preview::Tone::Quiet,
    };
    assert_eq!(stands(&sandbox), closed);
}

#[test]
fn a_change_waits_on_the_first_reviewer_it_still_asks() {
    let sandbox = talked();
    let feature = opened(&sandbox, vec![person(WRITER), person(STRANGER)]);
    assert_eq!(stands(&sandbox), waits_on(12));
    reviews(&sandbox, OWNER, feature, forge::Verdict::Comment);
    assert_eq!(stands(&sandbox), waits_on(12), "nobody asked has answered");
    reviews(&sandbox, WRITER, feature, forge::Verdict::Approve);
    assert_eq!(stands(&sandbox), waits_on(13), "the other still owes one");
    reviews(&sandbox, STRANGER, feature, forge::Verdict::Comment);
    assert_eq!(stands(&sandbox), waits_on(11), "each has answered");
}

#[test]
fn a_change_link_names_the_change_s_conversation() {
    let sandbox = talked();
    opened(&sandbox, Vec::new());
    let named = |tail: &[&str]| {
        let tail = tail.iter().map(|part| part.to_string()).collect();
        let Reply::Link(linked) = answered(&sandbox, Query::Link { tail }) else {
            panic!("what a link names")
        };
        linked.map(|linked| (linked.kind, linked.id, linked.seq))
    };
    let here = change_one().resource;
    let change = Some((here.kind, here.id, None));
    assert_eq!(named(&["project", "change", "1"]), change);
    assert_eq!(named(&["project", "1"]), change);
    assert_eq!(named(&["project"]), None);
}
