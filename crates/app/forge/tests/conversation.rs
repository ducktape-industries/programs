//! A change's conversation: forge registers its changes with conversations, answers who reads and
//! what each is called, and leaves each event's notice and follows at the change's own address.
use crate::common;

use common::talk::{Talk, heard, told};
use common::*;
use conversations::message::Status;
use conversations::{Access, Address, Posting, Readers};
use forge::tables::CUSTODY;
use ownership::Party;
use program::{Error, ExecCtx, QueryCtx};
use store::standings::{LinkStandings, On, Stage};

const REPO: &str = "project";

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

/// conversations where one message was said, the seventh of whatever conversation it is asked for.
struct Saying;

impl Program for Saying {
    const NAME: &'static str = conversations::PROGRAM;
    type Op = conversations::Op;
    type Query = conversations::Query;
    type Reply = conversations::Reply;

    fn execute(_ctx: &ExecCtx, _op: conversations::Op) -> Result<(), Error> {
        Ok(())
    }

    fn query(_ctx: &QueryCtx, query: conversations::Query) -> Result<conversations::Reply, Error> {
        let conversations::Query::Quotes { sources, .. } = query else {
            return Err(program::invalid("only what was said is asked here"));
        };
        let said = |seq: u64| {
            (seq == 7).then(|| conversations::MsgRow {
                seq,
                blocks: vec![conversations::Block::paragraph("ship it")],
                ..conversations::MsgRow::by(Principal::Root)
            })
        };
        let items = sources.into_iter().map(|source| {
            let row = said(source.1);
            (source, row)
        });
        Ok(conversations::Reply::Quoted(conversations::PageResponse {
            height: 0,
            items: items.collect(),
            next: None,
        }))
    }
}

fn talked() -> MemorySandbox {
    talking(founded())
}

fn talking(mut sandbox: MemorySandbox) -> MemorySandbox {
    sandbox.chain.seat::<Talk>(conversations::PROGRAM);
    sandbox.chain.register(conversations::PROGRAM, 904);
    create(&sandbox, REPO, HashKind::Sha1);
    sandbox
}

fn opened(sandbox: &MemorySandbox, reviewers: Vec<Principal>) -> Oid {
    opened_saying(sandbox, reviewers, "")
}

fn opened_saying(sandbox: &MemorySandbox, reviewers: Vec<Principal>, body: &str) -> Oid {
    let feature = pushed(sandbox);
    act(sandbox, OWNER, &opening(reviewers, body)).unwrap();
    feature
}

fn pushed(sandbox: &MemorySandbox) -> Oid {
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
    feature
}

fn opening(reviewers: Vec<Principal>, body: &str) -> Op {
    Op::ChangeOpen {
        repo: REPO.into(),
        from: forge::Revision::Ref(b"refs/heads/feature".to_vec()),
        into: b"refs/heads/main".to_vec(),
        title: "Feature".into(),
        body: body.into(),
        reviewers,
    }
}

fn told_of_a_change_by(
    sandbox: &MemorySandbox,
    author: &[u8],
    reviewers: Vec<Principal>,
) -> (String, Vec<u64>) {
    act(sandbox, author, &opening(reviewers, "")).unwrap();
    let opening = told(&heard(sandbox)).pop().expect("its opening notice");
    (opening.notice.detail, opening.notice.concerns)
}

fn as_owner(sandbox: &MemorySandbox, op: &ownership::Op) -> Vec<u8> {
    let owner = Origin::Signed(OWNER.to_vec());
    sandbox.chain.submit(owner, ownership::PROGRAM, op).unwrap()
}

fn change_one() -> Address {
    Address::of(forge::change_conversation(forge::PROGRAM, REPO, 1))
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
        "left its merge line into main without landing: account 11 took it out of the merge line"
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
fn a_change_that_asks_no_review_concerns_nobody_where_its_author_may_land_it() {
    let sandbox = talking(founded_under_ownership());
    let let_the_writer_in = ownership::Op::AmendItem {
        program: forge::PROGRAM.into(),
        key: CUSTODY.key(&REPO.to_owned()),
        name: "writers".into(),
        add: vec![Party::Account(12)],
        remove: Vec::new(),
        like: None,
    };
    as_owner(&sandbox, &let_the_writer_in);
    pushed(&sandbox);
    let nobody = ("opened".to_owned(), Vec::new());
    for author in [OWNER, WRITER] {
        let told = told_of_a_change_by(&sandbox, author, Vec::new());
        assert_eq!(told, nobody, "{}", String::from_utf8_lossy(author));
    }
}

#[test]
fn a_change_that_asks_no_review_is_told_to_the_owners_where_its_author_may_not_land_it() {
    let sandbox = talking(founded_under_ownership());
    pushed(&sandbox);
    let told_to = |accounts: &[u64]| ("opened".to_owned(), accounts.to_vec());
    let told = told_of_a_change_by(&sandbox, STRANGER, Vec::new());
    assert_eq!(told, told_to(&[11]), "its owner");
    let told = told_of_a_change_by(&sandbox, STRANGER, vec![person(STRANGER)]);
    assert_eq!(told, told_to(&[11]), "its author alone is no reviewer");
    let team = ownership::Op::CreateGroup {
        name: "team".into(),
        manager: Party::Account(11),
        members: vec![12, 13],
    };
    let team = Party::Group(abi::decode(&as_owner(&sandbox, &team)).unwrap());
    let hand_over = ownership::Op::Transfer {
        program: forge::PROGRAM.into(),
        key: CUSTODY.key(&REPO.to_owned()),
        to: team,
    };
    as_owner(&sandbox, &hand_over);
    let told = told_of_a_change_by(&sandbox, OWNER, Vec::new());
    assert_eq!(told, told_to(&[12, 13]), "whose it is now, not its maker");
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
fn forge_registers_the_discussable_label_and_link_hooks_as_its_code_lands() {
    let sandbox = talked();
    let older = program::BlobId::Sha256([1; 32]);
    sandbox.chain.upgrade(forge::PROGRAM, older).unwrap();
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
    let change = Some((here.kind.clone(), here.id.clone(), None));
    let said = Some((here.kind, here.id, Some(7)));
    assert_eq!(named(&["project", "change", "1"]), change);
    assert_eq!(named(&["project", "change", "1", "7"]), said);
    assert_eq!(named(&["project", "1"]), change);
    assert_eq!(named(&["project"]), None);
}

#[test]
fn a_change_link_with_a_number_after_it_is_called_by_what_was_said_of_the_change() {
    let mut sandbox = founded();
    sandbox.chain.seat::<Saying>(conversations::PROGRAM);
    sandbox.chain.register(conversations::PROGRAM, 904);
    create(&sandbox, REPO, HashKind::Sha1);
    opened(&sandbox, Vec::new());
    let link =
        |tail: &[&str]| -> Vec<String> { tail.iter().map(|part| part.to_string()).collect() };
    let asked = Query::LinkPreviews(store::labels::LinkPreviews {
        paths: vec![
            link(&["project", "change", "1", "7"]),
            link(&["project", "change", "1", "8"]),
            link(&["project", "change", "2", "7"]),
        ],
        page: PageRequest::every(),
    });
    let Reply::LinkPreviews(labels) = answered(&sandbox, asked) else {
        panic!("what each link is called")
    };
    let labels: Vec<Option<String>> = labels.items.into_iter().map(|(_, label)| label).collect();
    let [said, unsaid, elsewhere] = labels.as_slice() else {
        panic!("a label for each link: {labels:?}")
    };
    let said = said.as_deref().unwrap_or_default();
    assert!(said.starts_with("project #1: Feature · "), "{said}");
    assert!(said.ends_with(": ship it"), "{said}");
    assert_eq!((unsaid, elsewhere), (&None, &None));
}
