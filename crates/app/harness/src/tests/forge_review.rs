//! Accepted review requests open or reuse the reviewer's conversation of each change.
//! Other notices retain the binding, opener, mirror and canonical routing order.
use ::program::{HashKind, Ownership, Party};
use gitcore::wire::pktline;
use gitcore::{
    Commit, Hash, Kind, MemoryObjects, Mode, Object, Objects, Oid, Signature, Tree, TreeEntry,
};

use super::forge_commit::forged;
use super::forge_tools::{answered, seeded, turn, world as tooled};
use super::*;

const REPO: &str = "notes";

fn signature() -> Signature {
    Signature {
        name: b"Ada".to_vec(),
        email: b"ada@example.com".to_vec(),
        time: 1_700_000_000,
        offset_minutes: 0,
    }
}

fn step(parent: Option<Oid>, text: &str) -> (Oid, Vec<u8>) {
    let mut store = MemoryObjects::new(Hash::Sha1);
    let file = store.put(Kind::Blob, text.as_bytes()).unwrap();
    let entry = TreeEntry {
        mode: Mode::Regular,
        name: b"notes.md".to_vec(),
        id: file,
    };
    let tree = Tree {
        entries: vec![entry],
    };
    let tree = store.put(Kind::Tree, &tree.serialize()).unwrap();
    let commit = Commit {
        tree,
        parents: parent.into_iter().collect(),
        author: signature(),
        committer: signature(),
        extra: Vec::new(),
        message: format!("{text}\n").into_bytes(),
    };
    let id = store.put(Kind::Commit, &commit.serialize()).unwrap();
    let objects: Vec<Object> = store
        .ids()
        .map(|held| store.get(held).unwrap().unwrap())
        .collect();
    (id, gitcore::pack::write(objects, Hash::Sha1).unwrap())
}

fn push(world: &World, pack: Vec<u8>, old: Oid, new: Oid, branch: &str) {
    let mut request = Vec::new();
    let line = format!("{old} {new} refs/heads/{branch}\0report-status side-band-64k");
    pktline::push(&mut request, line.as_bytes());
    request.extend_from_slice(pktline::flush());
    let pack = world.chain.put_blob(forge::PACK_KIND, pack).unwrap();
    let op = forge::Op::Push {
        repo: REPO.into(),
        request,
        pack: Some(pack),
    };
    world
        .chain
        .submit(signed(ADA), forge::PROGRAM, &op)
        .unwrap();
}

fn opened(world: &World, branch: &str) -> u64 {
    let open = forge::Op::ChangeOpen {
        repo: REPO.into(),
        from: forge::Revision::Ref(format!("refs/heads/{branch}").into_bytes()),
        into: b"refs/heads/main".to_vec(),
        title: format!("Teach {branch}"),
        body: "Why it changes.".into(),
        reviewers: vec![Principal::Account(world.agent)],
    };
    let made = world
        .chain
        .submit(signed(ADA), forge::PROGRAM, &open)
        .unwrap();
    let forge::OpReply::Change { n, .. } = abi::decode(&made).unwrap() else {
        panic!("an open answers Change")
    };
    n
}

fn change_place(n: u64) -> String {
    let resource = forge::change_conversation(forge::PROGRAM, REPO, n);
    Place::Resource {
        resource,
        root: None,
    }
    .key()
}

fn founded(world: &World) -> Oid {
    let create = forge::Op::Create {
        repo: REPO.into(),
        hash: HashKind::Sha1,
    };
    world
        .chain
        .submit(signed(ADA), forge::PROGRAM, &create)
        .unwrap();
    let (main, pack) = step(None, "first");
    push(world, pack, Hash::Sha1.zero(), main, "main");
    main
}

fn notices_in(world: &World, thread: u64) -> Vec<String> {
    let chain = &world.chain;
    let bodies = frames(chain, thread).into_iter().chain(held(chain, thread));
    bodies
        .filter_map(|body| match body {
            body if body.heard_input() && body.text().contains(" why=notice ") => Some(body.text()),
            _ => None,
        })
        .collect()
}

fn told(texts: &[String], n: u64, words: &str) -> usize {
    let about = format!("{REPO} #{n}: ");
    texts
        .iter()
        .filter(|text| text.contains(&about) && text.contains(words))
        .count()
}

fn bodies(world: &World) -> Vec<Body> {
    let chain = &world.chain;
    let threads = world.threads().into_iter();
    threads
        .flat_map(|row| frames(chain, row.id).into_iter().chain(held(chain, row.id)))
        .collect()
}

fn posts(world: &World) -> Vec<String> {
    let bodies = bodies(world).into_iter();
    bodies
        .filter_map(|body| match body {
            body if body.heard_input() => Some(body.text()),
            _ => None,
        })
        .collect()
}

fn job_room(world: &World, channel: &str) -> u64 {
    let create = chat::Op::CreateChannel {
        channel_id: channel.into(),
        name: channel.into(),
        post_policy: chat::PostPolicy::Open,
    };
    world
        .chain
        .submit(signed(ADA), chat::PROGRAM, &create)
        .unwrap();
    bound_to(world, channel.into())
}

fn bound_to(world: &World, channel: String) -> u64 {
    let open = Op::OpenThread {
        agent: world.agent,
        place: Place::Channel { channel },
    };
    let made = world.chain.submit(signed(ADA), PROGRAM, &open).unwrap();
    abi::decode(&made).unwrap()
}

fn opened_by_tool(world: &World, thread: u64) -> (u64, String) {
    let chain = &world.chain;
    world.post(
        ADA,
        "j-9",
        "m1",
        &format!("<@{}> open a change", world.agent),
    );
    chain.at(2, 0);
    learn(chain, Some(WINDOW));
    let dev = seeded(world, thread);
    let open = json!({ "repo": REPO, "from": "dev", "into": "main", "title": "dev's own" });
    turn(chain, 7, &[("o1", "forge_change_open", open)]);
    let n = answered(chain, thread, "o1")["number"].as_u64().unwrap();
    (n, dev)
}

fn approved(world: &World, n: u64, head: &str, body: &str) {
    let review = forge::Op::ReviewSubmit {
        repo: REPO.into(),
        n,
        review: forge::ReviewDraft {
            commit_oid: head.into(),
            base_oid: None,
            verdict: forge::Verdict::Approve,
            body: body.into(),
            comments: Vec::new(),
        },
    };
    world
        .chain
        .submit(signed(ADA), forge::PROGRAM, &review)
        .unwrap();
}

fn notices_outside(world: &World, threads: &[u64]) -> Vec<String> {
    let others = world.threads().into_iter();
    others
        .filter(|row| !threads.contains(&row.id))
        .flat_map(|row| notices_in(world, row.id))
        .collect()
}

#[test]
fn a_reviewer_hears_forges_request_and_each_new_head_once_it_answers_forge() {
    let world = forged(10_000);
    let main = founded(&world);
    let zero = Hash::Sha1.zero();
    let (feature, pack) = step(Some(main), "second");
    push(&world, pack, zero, feature, "feature");
    let (other, pack) = step(Some(main), "third");
    push(&world, pack, zero, other, "other");

    manager_only(&world);
    let unheard = opened(&world, "feature");
    let noticed: Vec<String> = bodies(&world)
        .into_iter()
        .filter_map(|body| match body {
            Body::Notice { text } => Some(text),
            _ => None,
        })
        .collect();
    let [dropped] = &noticed[..] else {
        panic!("{noticed:?}")
    };
    assert!(
        dropped.starts_with("dropped a notice from account"),
        "{dropped}"
    );
    assert!(
        posts(&world).is_empty(),
        "an agent that answers only its manager hears nothing of forge"
    );

    answering(
        &world,
        Ownership::Listed(vec![Party::Program(forge::PROGRAM.into())]),
    );
    let n = opened(&world, "other");
    let (tip, pack) = step(Some(feature), "fourth");
    push(&world, pack, feature, tip, "feature");
    let heard = posts(&world);
    let open = format!("{REPO} #{n}: Teach other running — opened, review requested");
    let head = format!("{REPO} #{unheard}: Teach feature running — new head {tip}");
    let told = |words: &str| {
        heard
            .iter()
            .filter(|text| text.contains(" why=notice "))
            .filter(|text| text.contains(words))
            .count()
    };
    assert_eq!(
        (told(&open), told(&head), heard.len()),
        (1, 0, 1),
        "{heard:?}"
    );
}

#[test]
fn review_requests_open_independent_bound_conversations_without_a_canonical_dispatcher() {
    let world = forged(10_000);
    let main = founded(&world);
    answering(
        &world,
        Ownership::Listed(vec![Party::Program(forge::PROGRAM.into())]),
    );
    let canonical = world.mention("before-reviews", "keep this separate");
    world
        .chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread: canonical })
        .unwrap();
    let mut requests = Vec::new();
    for branch in ["first-review", "second-review"] {
        let (head, pack) = step(Some(main), branch);
        push(&world, pack, Hash::Sha1.zero(), head, branch);
        let n = opened(&world, branch);
        let row = world
            .threads()
            .into_iter()
            .find(|row| row.place == change_place(n))
            .unwrap();
        assert!(!row.closed);
        assert_ne!(row.asking, Asking::Idle);
        assert_eq!(
            told(&notices_in(&world, row.id), n, "opened, review requested"),
            1
        );
        requests.push((n, row.id));
    }
    assert_ne!(requests[0].1, requests[1].1);
    assert!(notices_in(&world, canonical).is_empty());
    assert_eq!(world.threads().len(), requests.len() + 1);
}

#[test]
fn adding_a_reviewer_opens_the_room_and_a_later_request_reopens_a_closed_binding() {
    let world = forged(10_000);
    let main = founded(&world);
    answering(
        &world,
        Ownership::Listed(vec![Party::Program(forge::PROGRAM.into())]),
    );
    let (head, pack) = step(Some(main), "needs-review");
    push(&world, pack, Hash::Sha1.zero(), head, "needs-review");
    let open = forge::Op::ChangeOpen {
        repo: REPO.into(),
        from: forge::Revision::Ref(b"refs/heads/needs-review".to_vec()),
        into: b"refs/heads/main".to_vec(),
        title: "Ask later".into(),
        body: String::new(),
        reviewers: Vec::new(),
    };
    world
        .chain
        .submit(signed(ADA), forge::PROGRAM, &open)
        .unwrap();
    let edit = |reviewers| {
        world
            .chain
            .submit(
                signed(ADA),
                forge::PROGRAM,
                &forge::Op::ChangeEdit {
                    repo: REPO.into(),
                    n: 1,
                    title: None,
                    body: None,
                    reviewers: Some(reviewers),
                },
            )
            .unwrap();
    };
    edit(vec![Principal::Account(world.agent)]);
    let room = change_place(1);
    let first = world
        .threads()
        .into_iter()
        .find(|row| row.place == room)
        .unwrap();
    assert_eq!(
        told(&notices_in(&world, first.id), 1, "review requested"),
        1
    );
    edit(Vec::new());
    world
        .chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread: first.id })
        .unwrap();
    edit(vec![Principal::Account(world.agent)]);
    let second = world
        .threads()
        .into_iter()
        .find(|row| row.place == room && !row.closed)
        .unwrap();
    assert_ne!(first.id, second.id);
    assert_eq!(
        told(&notices_in(&world, second.id), 1, "review requested"),
        1
    );
    edit(Vec::new());
    edit(vec![Principal::Account(world.agent)]);
    assert_eq!(
        told(&notices_in(&world, second.id), 1, "review requested"),
        2
    );
    assert_eq!(
        world
            .threads()
            .iter()
            .filter(|row| row.place == room && !row.closed)
            .count(),
        1
    );
}

#[test]
fn a_notice_outside_forges_namespace_does_not_create_a_reviewer_conversation() {
    let world = forged(10_000);
    let main = founded(&world);
    let canonical = world.mention("ordinary-notice", "keep the default routing");
    manager_only(&world);
    let (head, pack) = step(Some(main), "unrequested");
    push(&world, pack, Hash::Sha1.zero(), head, "unrequested");
    world
        .chain
        .submit(
            signed(ADA),
            forge::PROGRAM,
            &forge::Op::ChangeOpen {
                repo: REPO.into(),
                from: forge::Revision::Ref(b"refs/heads/unrequested".to_vec()),
                into: b"refs/heads/main".to_vec(),
                title: "No review requested".into(),
                body: String::new(),
                reviewers: vec![Principal::Account(world.agent)],
            },
        )
        .unwrap();
    answering(&world, Ownership::Anyone);
    world
        .chain
        .submit(
            signed(ADA),
            ::conversations::PROGRAM,
            &::conversations::Op::Notify {
                at: ::conversations::Address::of(forge::change_conversation(
                    forge::PROGRAM,
                    REPO,
                    1,
                )),
                message_id: "not-a-forge-request".into(),
                notice: ::conversations::Notice {
                    kind: forge::NOTICE.into(),
                    group: format!("requested {REPO} 1"),
                    subject: "An ordinary notice".into(),
                    link: None,
                    status: ::conversations::message::Status::Running,
                    detail: "review requested".into(),
                    concerns: vec![world.agent],
                },
                by: None,
                text: Some(format!("<@{}>", world.agent)),
            },
        )
        .unwrap();
    assert_eq!(world.threads().len(), 1);
    assert_eq!(notices_in(&world, canonical).len(), 1);
}

#[test]
fn a_red_check_told_at_a_landed_change_opens_a_turn_once_its_conversation_closed() {
    let world = forged(10_000);
    let chain = &world.chain;
    let main = founded(&world);
    let (head, pack) = step(Some(main), "landed");
    push(&world, pack, Hash::Sha1.zero(), head, "landed");
    let made = forge::Op::ChangeOpen {
        repo: REPO.into(),
        from: forge::Revision::Ref(b"refs/heads/landed".to_vec()),
        into: b"refs/heads/main".to_vec(),
        title: "Landed".into(),
        body: String::new(),
        reviewers: Vec::new(),
    };
    chain.submit(signed(ADA), forge::PROGRAM, &made).unwrap();
    let its_change = forge::change_conversation(forge::PROGRAM, REPO, 1);
    let open = Op::OpenThread {
        agent: world.agent,
        place: Place::Resource {
            resource: its_change.clone(),
            root: None,
        },
    };
    let made = chain.submit(signed(ADA), PROGRAM, &open).unwrap();
    let builder: u64 = abi::decode(&made).unwrap();
    chain
        .submit(signed(ADA), PROGRAM, &Op::Close { thread: builder })
        .unwrap();
    let red = ::conversations::Op::Notify {
        at: ::conversations::Address::of(its_change),
        message_id: "red".into(),
        notice: ::conversations::Notice {
            kind: "check".into(),
            group: "check 9".into(),
            subject: format!("tests on {REPO} main"),
            link: None,
            status: ::conversations::message::Status::Failed,
            detail: "failed at 0123456789ab".into(),
            concerns: vec![world.agent],
        },
        by: None,
        text: Some(format!("<@{}>", world.agent)),
    };
    let asked_before = called(chain).len();
    chain
        .submit(signed(ADA), ::conversations::PROGRAM, &red)
        .unwrap();
    let told = notices_outside(&world, &[builder]);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains("failed at 0123456789ab"), "{told:?}");
    assert_eq!(called(chain).len(), asked_before + 1);
}

#[test]
fn a_change_is_heard_in_the_conversation_that_opened_it_whomever_the_agent_answers() {
    let world = tooled();
    manager_only(&world);
    let job = job_room(&world, "j-9");
    let (n, dev) = opened_by_tool(&world, job);
    approved(&world, n, &dev, "Reads right.");
    let in_job = notices_in(&world, job);
    let elsewhere = notices_outside(&world, &[job]);
    assert_eq!(
        [told(&in_job, n, "approved"), in_job.len(), elsewhere.len()],
        [1, 1, 0],
        "{in_job:#?}\n{elsewhere:#?}"
    );
}

#[test]
fn a_change_where_a_stranger_opened_its_conversation_asks_an_agent_that_answers_few_nothing() {
    let world = forged(10_000);
    let main = founded(&world);
    manager_only(&world);
    let (head, pack) = step(Some(main), "strange");
    push(&world, pack, Hash::Sha1.zero(), head, "strange");
    let n = opened(&world, "strange");
    let place = Place::Resource {
        resource: forge::change_conversation(forge::PROGRAM, REPO, n),
        root: None,
    };
    let agent = world.agent;
    world
        .chain
        .submit(signed(BO), PROGRAM, &Op::OpenThread { agent, place })
        .unwrap();
    let (tip, pack) = step(Some(head), "stranger");
    push(&world, pack, head, tip, "strange");
    assert!(posts(&world).is_empty(), "{:?}", posts(&world));
}

#[test]
fn a_reviewers_conversation_hears_its_change_without_answering_there() {
    let world = forged(10_000);
    let main = founded(&world);
    answering(
        &world,
        Ownership::Listed(vec![Party::Program(forge::PROGRAM.into())]),
    );
    let (head, pack) = step(Some(main), "review");
    push(&world, pack, Hash::Sha1.zero(), head, "review");
    let n = opened(&world, "review");
    let row = world
        .threads()
        .into_iter()
        .find(|row| row.place == change_place(n))
        .expect("the review request binds the reviewer's conversation to the change");
    assert!(!row.closed);
    let resource = forge::change_conversation(forge::PROGRAM, REPO, n);
    let chain = &world.chain;
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let answering = crate::answering::at(&ctx, &resource.key(), None).unwrap();
    assert!(
        answering.at_its_part.is_empty(),
        "a reviewer answers nowhere it only reviews"
    );
}
