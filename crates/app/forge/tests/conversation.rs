//! A change's conversation: forge answers whoever keeps the conversations who reads and answers there
//! and what it is called, and leaves each event's notice and who takes part at its own address.
use crate::common;

use common::talk::{TALK, heard, seat, told};
use common::*;
use forge::tables::CUSTODY;
use messaging_trait::{Address, News, Post, Said, Status};
use ownership::Party;
use program::within::Sealed;
use resource_trait::{Access, Described, Part, To, What};
use store::standings::{LinkStandings, On, Stage};

const REPO: &str = "project";

/// A program that takes nothing it is asked by a trait.
struct Deaf;

impl Program for Deaf {
    const NAME: &'static str = "deaf";
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &::program::QueryCtx, (): ()) -> Result<(), ::program::Error> {
        Ok(())
    }
}

fn talked() -> MemorySandbox {
    talking(founded())
}

fn talking(mut sandbox: MemorySandbox) -> MemorySandbox {
    seat(&mut sandbox);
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
    Address::of(common::talk::change_one(REPO))
}

fn took_part(ops: &[messaging_trait::Op]) -> Vec<u64> {
    let joined = ops.iter().filter_map(|op| match op {
        messaging_trait::Op::Changed {
            resource,
            news: News::Joined(account),
        } if *resource == change_one().resource => Some(*account),
        _ => None,
    });
    joined.collect()
}

fn asked(sandbox: &MemorySandbox, query: resource_trait::Query) -> resource_trait::Reply {
    let asked = Sealed::of::<resource_trait::Op>(&query);
    sandbox.chain.query(forge::PROGRAM, &asked).unwrap()
}

fn answered(sandbox: &MemorySandbox, query: Query) -> Reply {
    abi::decode(&ask(sandbox, &query).unwrap()).unwrap()
}

#[test]
fn a_change_opened_has_its_people_take_part_and_is_told_to_its_reviewers() {
    let sandbox = talked();
    opened(&sandbox, vec![person(WRITER)]);
    let ops = heard(&sandbox);
    assert_eq!(took_part(&ops), [11, 12], "its author and its reviewer");
    let [opening] = told(&ops).try_into().ok().expect("one notice");
    assert_eq!(opening.at, change_one());
    assert_eq!(
        opening.message_id,
        messaging_trait::message_id(forge::PROGRAM, "notice-1")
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
    assert_eq!(opening.by, Some(11));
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
fn a_review_is_told_to_the_author_with_its_words_and_its_reviewer_takes_part() {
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
    assert_eq!(took_part(&ops), [11, 12, 12]);
    let notices = told(&ops);
    let review = notices.last().expect("the review's notice");
    assert_eq!(
        review.message_id,
        messaging_trait::message_id(forge::PROGRAM, "notice-2")
    );
    assert_eq!(review.notice.group, "review 1 project 1");
    assert_eq!(review.notice.detail, "review 1: commented");
    assert_eq!(
        review.notice.concerns,
        [11],
        "the author; the reviewer acted"
    );
    assert_eq!(review.by, Some(12));
    assert_eq!(review.text.as_deref(), Some("Reads right."));
}

#[test]
fn a_commit_and_a_review_are_called_by_the_first_line_somebody_wrote() {
    let sandbox = talked();
    let feature = opened(&sandbox, vec![person(WRITER)]);
    let review = Op::ReviewSubmit {
        repo: REPO.into(),
        n: 1,
        review: forge::ReviewDraft {
            commit_oid: feature.to_hex(),
            base_oid: None,
            verdict: forge::Verdict::Comment,
            body: "\n## Reads right.\nNothing else.".into(),
            comments: Vec::new(),
        },
    };
    act(&sandbox, WRITER, &review).unwrap();
    let described = |kind: &str, id: String, part: Vec<Part>| {
        let kind = kind.to_owned();
        let what = What::Object { kind, id, part };
        match asked(&sandbox, resource_trait::Query::Describe { what }) {
            resource_trait::Reply::Described(described) => described,
            other => panic!("{other:?}"),
        }
    };
    let title = |described: Option<Described>| described?.label.map(|label| label.title);
    let review = |id: &str| {
        let part = Part {
            kind: forge_trait::REVIEW_KIND.into(),
            id: id.into(),
        };
        described(forge::CHANGE_KIND, forge::change_id(REPO, 1), vec![part])
    };
    let commit = |oid: &str| {
        let id = forge_trait::commit_id(REPO, oid);
        described(forge_trait::COMMIT_KIND, id, Vec::new())
    };
    assert_eq!(title(review("1")).as_deref(), Some("Reads right."));
    assert_eq!(review("1").map(|review| review.at), Some(change_one()));
    assert_eq!(review("2"), None);
    assert_eq!(title(commit(&feature.to_hex())).as_deref(), Some("step"));
    assert_eq!(commit(&"0123456789".repeat(4)), None);
    assert_eq!(commit("0123456"), None, "a commit is named by its whole id");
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
    assert_eq!(review.by, Some(11));
}

#[test]
fn a_refusal_of_what_forge_tells_never_refuses_forge_s_write() {
    let mut sandbox = founded();
    sandbox.chain.seat::<Deaf>(TALK);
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
fn a_change_is_open_to_anyone_and_named_for_its_title() {
    let sandbox = talked();
    opened(&sandbox, Vec::new());
    let access = |kind: &str, id: &str| {
        let query = resource_trait::Query::Access {
            kind: kind.into(),
            id: id.into(),
        };
        match asked(&sandbox, query) {
            resource_trait::Reply::Access(access) => access,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(access(forge::CHANGE_KIND, "project:1"), Some(Access::OPEN));
    assert_eq!(access(forge::CHANGE_KIND, "project:2"), None);
    assert_eq!(access("repo", "project:1"), None);
    assert_eq!(access(forge::CHANGE_KIND, "project"), None);
    let what = What::Object {
        kind: forge::CHANGE_KIND.into(),
        id: "project:1".into(),
        part: Vec::new(),
    };
    let named = asked(&sandbox, resource_trait::Query::Describe { what });
    let resource_trait::Reply::Described(Some(named)) = named else {
        panic!("change 1 is described")
    };
    assert_eq!(named.at, change_one());
    let label = named.label.expect("a change has a title");
    assert_eq!(label.title, "project #1: Feature");
    assert_eq!(label.path, ["project", "change", "1"]);
    let missing = Query::Conversation {
        repo: REPO.into(),
        n: 2,
    };
    assert_eq!(answered(&sandbox, missing), Reply::Conversation(None));
}

#[test]
fn a_reviewer_posts_at_the_change_and_answers_nothing_said_there_to_nobody_by_name() {
    let sandbox = talked();
    opened(&sandbox, vec![person(WRITER)]);
    let let_to = |to: To| {
        let query = resource_trait::Query::Admits {
            kind: forge::CHANGE_KIND.into(),
            id: "project:1".into(),
            to,
            who: vec![person(WRITER), person(STRANGER)],
        };
        match asked(&sandbox, query) {
            resource_trait::Reply::Admits(admitted) => admitted,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(let_to(To::Post), [person(WRITER), person(STRANGER)]);
    assert_eq!(let_to(To::Answer), [person(STRANGER)]);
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
    let sandbox = talked();
    opened(&sandbox, Vec::new());
    for said in 2..=7 {
        let post = Post {
            at: change_one(),
            message_id: format!("said-{said}"),
            said: Said::typed("ship it"),
            author: None,
        };
        let post = Sealed::of::<messaging_trait::Op>(&messaging_trait::Op::Post(post));
        let writer = Origin::Signed(WRITER.to_vec());
        sandbox.chain.submit(writer, TALK, &post).unwrap();
    }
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

#[test]
fn whatever_of_forges_has_an_owner_is_called_by_its_key_and_opens_at_its_repository_or_change() {
    let sandbox = talked();
    let called = |key: Vec<u8>| {
        let what = What::Item { key };
        let named = asked(&sandbox, resource_trait::Query::Describe { what });
        let resource_trait::Reply::Described(named) = named else {
            panic!("Describe answers what a thing is called")
        };
        named.map(|named| named.label.expect("forge names what it keeps"))
    };
    let review = forge::tables::REVIEWS.key(&(REPO.to_owned(), 1_u64, 3_u64));
    for (key, title, path) in [
        (forge::owned_repo_key(REPO), "project", vec!["project"]),
        (forge::owned_settings_key(REPO), "project", vec!["project"]),
        (
            forge::owned_change_key(REPO, 1),
            "project #1",
            vec!["project", "change", "1"],
        ),
        (
            review,
            "project #1, review 3",
            vec!["project", "change", "1"],
        ),
    ] {
        let label = called(key).expect(title);
        assert_eq!(
            (label.title.as_str(), label.path),
            (title, path.into_iter().map(str::to_owned).collect())
        );
    }
    assert_eq!(called(b"else/project".to_vec()), None);
}
