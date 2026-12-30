//! Every screen of this view, replayed from the forge program's own bytes.
//!
//! `crates/app/forge/fixtures/replies.bin` holds the program's real `Respond`
//! bytes; nothing here builds a reply by hand. The fake host decodes one and
//! hands it back, so an unhandled ask is a panic and a screen that reads a
//! field the program does not send cannot compile.
use super::*;
use crate::api::{Ask, SubmitForge};
use crate::state::{ChangeTab, Filter, RepoTab};
use forge::{
    ChangeFilter, ChangeState, MergeStanding, MergeWay, Op, PageRequest, PageResponse, Query, Reply,
};
use view::methods::{
    ChainFacts, Facts, FactsAsk, FactsPage, HostSession, KeyState, Session, WatchKey,
};
use view::methods::{Query as ProgramQuery, Submit};
use view::testing::TestAppContext;
use view::{Entity, Theme, wire};

use identity::{Identity, Ownership, Party};

#[path = "../../forge/fixtures/loader.rs"]
mod loader;

pub(crate) fn bytes(name: &str) -> Vec<u8> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../forge/fixtures");
    loader::bytes(&dir, name)
}

fn reply(name: &str) -> Reply {
    borsh::from_slice(&bytes(name)).unwrap_or_else(|error| panic!("decode {name}: {error}"))
}

fn many_cards() -> Reply {
    let mut many = reply("repo-cards");
    if let Reply::RepoCards { page, .. } = &mut many {
        let first = page.items[0].clone();
        let card = |name: &str, owner: u64, branches: u64, open: u64, active: u64| {
            let mut card = first.clone();
            card.name = name.to_owned();
            card.repo.owner = forge::Principal::Account(owner);
            card.repo.refs_count = branches;
            card.repo.last_activity = active;
            card.branches = branches;
            card.tags = 0;
            card.open_changes = open;
            card
        };
        let headed = |mut card: forge::RepoCard, summary: &str, about: &str, checks| {
            if let Some(head) = card.head.as_mut() {
                head.summary = summary.to_owned();
                head.about = (!about.is_empty()).then(|| about.to_owned());
                head.checks = checks;
            }
            card
        };
        let checks = |passed, failed, pending| forge::Checks {
            passed,
            failed,
            pending,
        };
        let mut unborn = card("design", 2, 0, 0, 1_088_406);
        unborn.head = None;
        page.items = vec![
            headed(
                card("programs", 1, 42, 5, 1_173_388),
                "view: Files and Forge on the system v2 kit",
                "The network's programs, their SDK and the app's views.",
                checks(4, 0, 1),
            ),
            headed(
                card("app", 2, 17, 2, 1_172_940),
                "phone: keep the capsule over the keyboard",
                "The desktop and phone app: host, renderer and shell.",
                checks(3, 0, 0),
            ),
            headed(
                card("core", 1, 9, 1, 1_170_512),
                "kernel: resume a parked frame on its answer",
                "The node: consensus, state, blobs and the kernel.",
                checks(2, 1, 0),
            ),
            unborn,
            headed(
                card("services", 9, 3, 0, 990_215),
                "Bump the node image",
                "",
                checks(0, 0, 0),
            ),
            first.clone(),
        ];
    }
    many
}

fn refusal(name: &str) -> view::host::Error {
    let refusal: abi::Refusal =
        borsh::from_slice(&bytes(name)).unwrap_or_else(|error| panic!("decode {name}: {error}"));
    view::host::Error::new(&refusal.reason, &refusal.sentence)
}

pub(crate) const SCHEMA_OID: &str = "5c4e3a5c4e3a5c4e3a5c4e3a5c4e3a5c4e3a5c4e";
pub(crate) const SCHEMA_PATH: &[u8] = b"crates/protocols/messaging/versions/001.schema";
const MESSAGING_001: &str = include_str!("../../../protocols/messaging/versions/001.schema");

const PICTURED: &str = "# Plan\n\n```mermaid\nflowchart LR\n  A[Start] --> B[End]\n```\n\n```json-render\n{\"root\":\"line\",\"elements\":{\"line\":{\"type\":\"Text\",\"props\":{\"text\":\"Greeter\"}}}}\n```\n";

fn text_blob(oid: &str, text: &str) -> Reply {
    Reply::Blob {
        height: 1,
        blob: forge::BlobView {
            oid: oid.to_owned(),
            size: text.len() as u64,
            content: forge::Content::Text,
            range: forge::ByteRange {
                offset: 0,
                len: text.len() as u64,
            },
            bytes: text.as_bytes().to_vec(),
        },
    }
}

fn pictured_change() -> Reply {
    let mut answered = reply("change");
    if let Reply::Change { change, .. } = &mut answered {
        change.body = PICTURED.into();
    }
    answered
}

pub(crate) fn shows_the_documents_pictures(cx: &mut TestAppContext, document: &str) {
    let flow = format!("{document}-1");
    cx.simulate_bounds(&format!("{flow}-room"), (0., 0.), (100_000., 400.));
    cx.run_until_parked();
    for shown in ["Start", "End", "Greeter"] {
        assert!(cx.has_text(shown), "{shown}: {:?}", cx.texts());
    }
    cx.simulate_click(&format!("{flow}-switch"));
    cx.run_until_parked();
    assert!(!cx.has_text("Start"), "its source: {:?}", cx.texts());
}

pub(crate) fn readme_oid(cx: &TestAppContext) -> String {
    let asked = cx.host().requests::<Ask>().into_iter();
    let mut blobs = asked.filter_map(|query| match query {
        Query::Blob { oid, .. } => Some(oid),
        _ => None,
    });
    blobs.next_back().expect("the README was read")
}

fn change_fixture(mode: &str) -> &'static str {
    match mode {
        "reviewed" => "change-reviewed",
        "merged" => "change-merged",
        "closed" => "change-closed",
        "outdated" => "change-outdated",
        _ => "change",
    }
}

/// What forge answers for how a fixture's change merges, from the fixture itself.
fn merge_standing(mode: &str) -> MergeStanding {
    let Reply::Change {
        change,
        source_head,
        target_head,
        ..
    } = reply(change_fixture(mode))
    else {
        panic!("{mode}: a change")
    };
    let heads = source_head.zip(target_head);
    let way = match heads.filter(|_| change.state == ChangeState::Open) {
        Some((source, target)) if mode == "diverged" => MergeWay::SquashMerge {
            expected_into: target,
            expected_from: source,
        },
        Some((source, target)) => MergeWay::Merge {
            expected_into: target,
            expected_from: source.clone(),
            result: source,
        },
        None => MergeWay::Blocked {
            why: "This change is no longer open".to_owned(),
        },
    };
    MergeStanding {
        way,
        review_required: false,
        left: None,
    }
}

fn merges(cx: &mut TestAppContext, standing: impl Into<abi::open::Open<MergeStanding>>) {
    let standing = standing.into();
    cx.host().handle::<Ask>(move |query| {
        Ok(match query {
            Query::MergeStanding { .. } => Reply::MergeStanding(standing.clone()),
            query => answer(&query, "default"),
        })
    });
    cx.host().stand::<forge::Forge>().moved();
    cx.run_until_parked();
}

fn answer(query: &Query, mode: &str) -> Reply {
    match query {
        Query::MergeStanding { .. } => Reply::MergeStanding(merge_standing(mode).into()),
        Query::MergeAskedAt { .. } => Reply::MergeAskedAt(None),
        Query::RepoCards { .. } if mode == "empty" => reply("repo-cards-empty"),
        Query::RepoCards { .. } if mode == "many" => many_cards(),
        Query::RepoCards { page } if mode == "many-cards" => paged_cards(page),
        Query::RepoCards { .. } => reply("repo-cards"),
        Query::Repo { .. } if mode == "unborn" => unborn(),
        Query::Repo { .. } => reply("repo"),
        Query::RepoCard { .. } => Reply::RepoCard(card(mode)),
        Query::RefsUnder { .. } | Query::RefsNamed { .. } => of_refs(refs(mode), query),
        Query::Archived { .. } if mode == "archived" => reply("archived"),
        Query::Archived { .. } => reply("unarchived"),
        Query::Tree {
            page: PageRequest { after: None, .. },
            path,
            ..
        } if path.is_empty() => reply("tree"),
        Query::Tree { path, .. } if path.is_empty() => reply("tree-next"),
        Query::Tree { .. } => reply("tree-directory"),
        Query::Blob { oid, .. } => match oid.as_str() {
            screen_tests::RUST_OID => screen_tests::rust_blob(),
            SCHEMA_OID => text_blob(SCHEMA_OID, MESSAGING_001),
            "95d586e774a04676a07a142f0e2f97a4f32562cb" => reply("blob-binary"),
            "b90a09e55e43808905fe881245853c1b35b3fb82" => reply("blob-oversize"),
            oid if mode == "pictured" => text_blob(oid, PICTURED),
            _ => reply("blob"),
        },
        Query::Log {
            page: PageRequest { after: None, .. },
            ..
        } => reply("log"),
        Query::Log { .. } => reply("log-next"),
        Query::Diff { .. } if mode == "release" => release_diff(100, 1000),
        Query::Diff { .. } if mode == "wide" => release_diff(264, 3),
        Query::Diff { .. } => reply("diff-text"),
        Query::Compare { .. } if mode == "diverged" => reply("compare-diverged"),
        Query::Compare { .. } => reply("compare"),
        Query::Compares { from, .. } if mode == "many-refs" => compares(from, from.len()),
        Query::Compares { from, .. } if mode == "short-compares" => compares(from, 40),
        Query::Compares { .. } => reply("compares"),
        Query::ChangesListed { filter, page, .. } => {
            Reply::ChangesListed(paged(changes(filter, mode), page))
        }
        Query::Change {
            page: PageRequest { after: None, .. },
            ..
        } if mode == "pictured" => pictured_change(),
        Query::Change {
            page: PageRequest { after: None, .. },
            ..
        } => reply(change_fixture(mode)),
        Query::Change { .. } => reply("change-reviews-next"),
        Query::ReviewRequests { .. } if mode == "judgment-empty" => reply("review-requests-empty"),
        Query::ReviewRequests { .. } => reply("review-requests"),
        Query::Statuses { .. } => reply("statuses"),
        Query::MergeLine { .. } => Reply::MergeLine {
            height: 1,
            staged: None,
            page: forge::PageResponse {
                height: 1,
                items: Vec::new(),
                next: None,
            },
        },
        other => panic!("no fixture for {other:?}"),
    }
}

const ROWS: usize = 100;

pub(crate) fn paged<T: Clone>(rows: Vec<T>, page: &PageRequest) -> forge::PageRows<T> {
    let before = page.after.as_ref().map_or(0, |after| {
        let at: [u8; 8] = after
            .as_slice()
            .try_into()
            .expect("a cursor of this fake's");
        u64::from_be_bytes(at) as usize
    });
    let most = page.bounded(ROWS as u64).limit() as usize;
    let end = rows.len().min(before + most);
    forge::PageRows {
        items: rows[before..end].to_vec(),
        next: (end < rows.len()).then(|| (end as u64).to_be_bytes().to_vec()),
    }
}

fn paged_cards(asked: &PageRequest) -> Reply {
    let mut answered = reply("repo-cards");
    if let Reply::RepoCards { page, .. } = &mut answered {
        let first = page.items[0].clone();
        let named = |n: usize| forge::RepoCard {
            name: format!("repository-{n:03}"),
            ..first.clone()
        };
        let cards = paged((0..120).map(named).collect(), asked);
        (page.items, page.next) = (cards.items, cards.next);
    }
    answered
}

fn changes(filter: &ChangeFilter, mode: &str) -> Vec<forge::ChangeSummary> {
    let closed = filter.state == Some(ChangeState::Closed);
    let name = match (closed, mode) {
        (true, _) => "changes-filtered",
        (false, "empty") => "changes-empty",
        (false, _) => "changes",
    };
    let Reply::Changes { page, .. } = reply(name) else {
        panic!("{name} is a page of changes");
    };
    let mut changes = page.items;
    let many = !closed && mode == "many-changes";
    if many {
        let first = changes[0].clone();
        changes = (1..=300)
            .map(|n| forge::ChangeSummary {
                n,
                title: format!("{} ({n})", first.title),
                ..first.clone()
            })
            .collect();
    }
    changes.reverse();
    changes
}

fn refs_in(name: &str) -> Vec<forge::RefInfo> {
    match reply(name) {
        Reply::Refs { page, .. } => page.items,
        _ => panic!("{name} is a page of refs"),
    }
}

fn refs(mode: &str) -> Vec<forge::RefInfo> {
    let many = match mode {
        "unborn" => return Vec::new(),
        "many-refs" | "short-compares" => 120,
        _ => 0,
    };
    let many = (0..many).map(|n| forge::RefInfo {
        name: format!("refs/heads/feature/many-{n:03}").into_bytes(),
        target: format!("{n:040x}"),
    });
    let mut refs: Vec<_> = refs_in("refs")
        .into_iter()
        .chain(refs_in("refs-next"))
        .collect();
    refs.extend(many);
    refs
}

// The first `most` of `from`, each counted as the fixture's first branch is.
fn compares(from: &[forge::Revision], most: usize) -> Reply {
    let mut answered = reply("compares");
    if let Reply::Compares { compared, .. } = &mut answered {
        let tally = compared[0].tally.clone();
        *compared = from
            .iter()
            .take(most)
            .map(|from| forge::Compared {
                from: from.clone(),
                tally: tally.clone(),
            })
            .collect();
    }
    answered
}

pub(crate) fn of_refs(mut refs: Vec<forge::RefInfo>, query: &Query) -> Reply {
    refs.sort_by(|a, b| a.name.cmp(&b.name));
    match query {
        Query::RefsUnder { prefix, page, .. } => {
            refs.retain(|info| info.name.starts_with(prefix));
            Reply::RefsUnder(paged(refs, page))
        }
        Query::RefsNamed { names, .. } => {
            refs.retain(|info| names.contains(&info.name));
            Reply::RefsNamed(refs)
        }
        other => panic!("not a question about refs: {other:?}"),
    }
}

fn card(mode: &str) -> forge::RepoCard {
    let Reply::RepoCards { page, .. } = reply("repo-cards") else {
        panic!("a page of cards");
    };
    let open = ChangeFilter {
        state: Some(ChangeState::Open),
        ..ChangeFilter::default()
    };
    let refs = refs(mode);
    let under = |prefix: &[u8]| {
        let refs = refs.iter().filter(|info| info.name.starts_with(prefix));
        refs.count() as u64
    };
    forge::RepoCard {
        branches: under(b"refs/heads/"),
        tags: under(b"refs/tags/"),
        open_changes: changes(&open, mode).len() as u64,
        ..page.items[0].clone()
    }
}

fn unborn() -> Reply {
    let mut answered = reply("repo");
    if let Reply::Repo { repo, .. } = &mut answered {
        repo.repo.refs_count = 0;
    }
    answered
}

fn release_diff(files: u64, lines: u64) -> Reply {
    let files: Vec<forge::FileDiff> = (0..files)
        .map(|n| {
            let rows = (0..lines)
                .map(|at| forge::DiffLine {
                    kind: forge::LineKind::Added,
                    old_line: None,
                    new_line: Some(at + 1),
                    text: forge::LineText::Utf8(format!(
                        "pub fn f{n}_{at}(x: u64) -> u64 {{ x ^ {at} }}\n"
                    )),
                })
                .collect();
            forge::FileDiff {
                old_path: None,
                new_path: Some(format!("src/gen/file_{n:03}.rs").into_bytes()),
                status: forge::FileStatus::Added,
                old_oid: None,
                new_oid: Some(format!("{n:040x}")),
                old_kind: None,
                new_kind: Some(forge::EntryKind::File),
                old_size: 0,
                new_size: 40_000,
                content: forge::Content::Text,
                additions: lines,
                deletions: 0,
                hunks: vec![forge::DiffHunk {
                    old: forge::LineRange { start: 0, count: 0 },
                    new: forge::LineRange {
                        start: 1,
                        count: lines,
                    },
                    lines: rows,
                }],
            }
        })
        .collect();
    Reply::Diff {
        height: 1,
        base: Some("base".into()),
        head: "head".into(),
        total_files: files.len() as u64,
        page: forge::PageResponse {
            height: 1,
            items: files,
            next: None,
        },
    }
}

const READ_FIRST: usize = 128;

fn asks_the_rest(query: &Query) -> bool {
    let is_diff = matches!(query, Query::Diff { .. });
    is_diff && query.page().is_some_and(|page| page.after.is_some())
}

/// The "wide" diff, 264 files of three lines each, in two pages.
fn answer_in_pages(query: &Query) -> Reply {
    let mut answered = answer(query, "wide");
    if let Reply::Diff { page, .. } = &mut answered {
        if asks_the_rest(query) {
            page.items.drain(..READ_FIRST);
        } else {
            page.items.truncate(READ_FIRST);
            page.next = Some(vec![1]);
        }
    }
    answered
}

const FORGE: u64 = 900;

fn accounts() -> Vec<identity::Account> {
    let row = |number, name: &str, control| identity::Account {
        number,
        card: identity::Card {
            name: name.into(),
            avatar: None,
            bio: None,
            updated_at: 0,
        },
        control,
    };
    let user = |number: u64| identity::Control::User {
        keys: vec![identity::Key {
            scheme: abi::Scheme::Ed25519,
            key: number.to_be_bytes().to_vec(),
            label: None,
            added_at: 0,
        }],
    };
    let forge = identity::Control::System {
        program: forge::PROGRAM.into(),
    };
    let gone = identity::Control::Program {
        manager: 1,
        category: identity::Category::Agent,
        life: identity::Life::Revoked,
        script: None,
    };
    let left = identity::Control::User { keys: Vec::new() };
    vec![
        row(1, "Ada", user(1)),
        row(2, "Rae", user(2)),
        row(4, "Tal", user(4)),
        row(5, "Gonda", left),
        row(9, "Wren", user(9)),
        row(FORGE, forge::PROGRAM, forge),
        row(6, "Gone", gone),
    ]
}

/// The block the notice that closes a change ran in.
const CLOSED_IN: u64 = 8_000;

fn message(seq: u64, author: forge::Principal, text: &str) -> messaging_trait::Message {
    messaging_trait::Message {
        at: messaging_trait::Address::of(of_change(1)),
        seq,
        message_id: format!("m{seq}"),
        blocks: vec![messaging_trait::Block::paragraph(text)],
        ..messaging_trait::Message::by(author)
    }
}

fn forge_lines() -> Vec<messaging_trait::Message> {
    let reviews = ["change-reviewed", "change-reviews-next"]
        .into_iter()
        .flat_map(|name| match reply(name) {
            Reply::Change { reviews, .. } => reviews.items,
            _ => panic!("{name} is a change"),
        });
    let forge_line = |seq: u64, message_id: String| messaging_trait::Message {
        message_id,
        ..message(seq, forge::Principal::Account(FORGE), "raw forge text")
    };
    let review_line = |seq: u64, id: u64| messaging_trait::Message {
        blocks: vec![messaging_trait::Block::Notice(messaging_trait::Notice {
            kind: forge::NOTICE.into(),
            group: format!("review {id} project 1"),
            subject: "project #1".into(),
            link: None,
            status: messaging_trait::message::Status::Note,
            detail: format!("review {id}: commented"),
            concerns: Vec::new(),
        })],
        ..forge_line(seq, format!("forge:{seq:016x}"))
    };
    let mut rows = vec![forge_line(1, "forge:0000000000000001".into())];
    for review in reviews {
        rows.push(review_line(rows.len() as u64 + 1, review.id));
    }
    rows.push(message(
        rows.len() as u64 + 1,
        forge::Principal::Account(2),
        "Reading it now",
    ));
    rows.push(forge_line(
        rows.len() as u64 + 1,
        "forge:00000000000000ff".into(),
    ));
    rows
}

fn of_change(n: u64) -> messaging_trait::Resource {
    forge::change_conversation(forge::PROGRAM, "project", n)
}

fn chat_answer(query: messaging_trait::Query) -> messaging_trait::Reply {
    match query {
        messaging_trait::Query::Messages { at, .. } => {
            messaging_trait::Reply::Messages(PageResponse {
                height: 1,
                items: match at.resource.id.as_str() {
                    "project:1" => forge_lines().into_iter().rev().collect(),
                    "project:2" => (1..=2)
                        .rev()
                        .map(|seq| messaging_trait::Message {
                            at: at.clone(),
                            message_id: format!("forge:{seq:016x}"),
                            ..message(seq, forge::Principal::Account(FORGE), "raw forge text")
                        })
                        .collect(),
                    _ => Vec::new(),
                },
                next: None,
            })
        }
        messaging_trait::Query::PostedIn { message_ids } => {
            let ran = message_ids.iter().map(|_| Some(CLOSED_IN));
            messaging_trait::Reply::PostedIn(ran.collect())
        }
        other => panic!("unexpected question of the conversation: {other:?}"),
    }
}

fn access_answer(query: access::Query) -> access::Reply {
    match query {
        access::Query::List { program, key }
            if program == forge::PROGRAM && key == forge::repo_key("project") =>
        {
            access::Reply::List(Some(Ownership::Listed(vec![Party::Account(9)])))
        }
        access::Query::List { .. } => access::Reply::List(None),
        access::Query::Writers { key, .. } if key == forge::repo_key("project") => {
            access::Reply::Writers(access_contract::Writers::Listed {
                at: key,
                owner: Some(Party::Account(1)),
                list: Ownership::Listed(vec![Party::Account(9)]),
            })
        }
        access::Query::Writers { .. } => access::Reply::Writers(access_contract::Writers::Anyone),
        other => panic!("unexpected access query: {other:?}"),
    }
}

/// Who each change of the repository's list lets in, and whom it takes off.
pub(crate) fn amended_lists(cx: &TestAppContext) -> Vec<(Vec<u64>, Vec<u64>)> {
    let sent = cx.host().requests::<Submit<access::Access>>();
    let accounts = |parties: &[Party]| parties.iter().filter_map(Party::account).collect();
    sent.iter()
        .map(|op| match op {
            access::Op::Amend {
                program,
                key,
                add,
                remove,
            } if program == forge::PROGRAM && *key == forge::repo_key("project") => {
                (accounts(add), accounts(remove))
            }
            op => panic!("one writer in or out is sent as that alone: {op:?}"),
        })
        .collect()
}

/// When each block of this host's node came.
const ACTIVE: u64 = 1_767_000_000_000;

/// The one block an ask reaches, of a node that lists every one.
fn listed(asked: &FactsAsk) -> FactsPage {
    let height = asked.before.map_or(1_200_000, |before| before - 1);
    let block = Facts {
        height,
        time: ACTIVE,
        ..Facts::default()
    };
    FactsPage {
        blocks: vec![block],
        listed_from: None,
    }
}

pub(crate) fn configure(cx: &mut TestAppContext, mode: &'static str) {
    cx.host().measure_text();
    cx.host().handle::<ChainFacts>(|asked| Ok(listed(&asked)));
    cx.host()
        .handle::<Ask>(move |query| Ok(answer(&query, mode)));
    cx.host()
        .handle::<ProgramQuery<messaging_trait::Asked>>(|query| Ok(chat_answer(query)));
    cx.host()
        .handle::<Submit<messaging_trait::Asked>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host()
        .handle::<SubmitForge>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host()
        .handle::<ProgramQuery<access::Access>>(|query| Ok(access_answer(query)));
    cx.host()
        .handle::<Submit<access::Access>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host()
        .handle::<ProgramQuery<ownership::Ownership>>(|query| {
            Ok(match query {
                ownership::Query::Record { .. } => ownership::Reply::Record(None),
                ownership::Query::Effective { key, .. } => {
                    ownership::Reply::Policy(project_writers(&key))
                }
                query => panic!("unexpected ownership query: {query:?}"),
            })
        });
    cx.host()
        .handle::<ProgramQuery<programs::Programs>>(|query| {
            Ok(match query {
                programs::Query::Roles => {
                    programs::Reply::Roles(abi::Roles::from_iter([(abi::role::ACCESS, "access")]))
                }
                programs::Query::Program(program) if program == "chat" => {
                    programs::Reply::Program {
                        height: 1,
                        entry: Some(programs::Entry {
                            program,
                            code: abi::BlobId::Sha256([1; 32]),
                            params: Vec::new(),
                        }),
                    }
                }
                query => panic!("unexpected programs query: {query:?}"),
            })
        });
    cx.host().handle::<view::methods::BlobSection>(|_| {
        let title = b"ducktape.view.manifest\nChannels\n\n\n640\n0123abcd\n\n\nnone\n";
        Ok(Some(view::methods::Sectioned {
            section: Some(title.to_vec()),
        }))
    });
    cx.host().mints(0);
    let opened = std::sync::atomic::AtomicU32::new(0);
    cx.host().handle::<view::methods::CodeOpen>(move |_| {
        Ok(opened.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1)
    });
    cx.host().handle::<view::methods::CodeClose>(|_| Ok(()));
    cx.host()
        .handle::<ProgramQuery<Identity>>(|query| Ok(known(&query)));
}

fn project_writers(key: &[u8]) -> Option<ownership::Policy> {
    let project = forge::owned_repo_key("project");
    (key == project.as_slice()).then(|| ownership::Policy {
        id: 2,
        owner: ownership::Party::Account(1),
        name: "project writers".into(),
        write: ownership::Writers::Listed(vec![ownership::Party::Account(9)]),
        retired: false,
        switched_to: None,
    })
}

pub(crate) fn known(query: &identity::Query) -> identity::Reply {
    let answered = identity::mock::held(&accounts(), query);
    answered.unwrap_or_else(|| panic!("unexpected identity query: {query:?}"))
}

fn seat(key: &[u8], account: Option<u64>) -> Session {
    Session {
        signer: abi::hex(key),
        account,
        connected: true,
        chain_id: "testnet#0a1b2c3d".into(),
        ..Session::default()
    }
}

pub(crate) fn booted(mode: &'static str) -> (TestAppContext, Entity<Forge>) {
    booted_as(mode, 2)
}

pub(crate) fn booted_as(mode: &'static str, account: u64) -> (TestAppContext, Entity<Forge>) {
    booted_beside(mode, account, &TestAppContext::new())
}

/// A pane on the device `other` is on: one store between them.
pub(crate) fn booted_beside(
    mode: &'static str,
    account: u64,
    other: &TestAppContext,
) -> (TestAppContext, Entity<Forge>) {
    booted_with(account, other, |cx| configure(cx, mode))
}

fn booted_with(
    account: u64,
    other: &TestAppContext,
    hosted: impl FnOnce(&mut TestAppContext),
) -> (TestAppContext, Entity<Forge>) {
    let mut cx = TestAppContext::new();
    cx.host().share_store(&other.host());
    cx.simulate_resize(1180., 760.);
    hosted(&mut cx);
    let props = cx.host().stream::<HostSession>();
    let view = cx.open::<Forge>();
    cx.run_until_parked();
    props.send(seat(b"reviewer", Some(account)));
    cx.run_until_parked();
    (cx, view)
}

pub(crate) fn put_back(mode: &'static str, account: u64, older: &TestAppContext) -> TestAppContext {
    let left = older.snapshot().expect("the view is saved");
    let mut cx = TestAppContext::new();
    cx.simulate_resize(1180., 760.);
    configure(&mut cx, mode);
    let props = cx.host().stream::<HostSession>();
    cx.restore_dressed::<Forge>(&left, as_an_older_view_left_it)
        .expect("the view is back");
    cx.run_until_parked();
    props.send(seat(b"reviewer", Some(account)));
    cx.run_until_parked();
    cx
}

fn as_an_older_view_left_it(forge: &mut Forge) {
    forge.records = Default::default();
    for form in forge.forms.values_mut() {
        form.began = None;
    }
}

fn project_open(mode: &'static str) -> TestAppContext {
    let mut cx = TestAppContext::new();
    configure(&mut cx, mode);
    let props = cx.host().stream::<HostSession>();
    cx.open::<Forge>();
    props.send(seat(b"reviewer", Some(2)));
    cx.run_until_parked();
    cx.simulate_click("forge-repo-project-open");
    cx.run_until_parked();
    cx
}

#[test]
fn a_block_that_left_every_answer_as_it_was_asks_and_draws_nothing() {
    let mut cx = project_open("default");
    let (renders, asked) = (cx.renders(), cx.host().requests::<Ask>().len());
    cx.host().stand::<forge::Forge>().moved();
    cx.host().stand::<messaging_trait::Asked>().moved();
    cx.host().stand::<Identity>().moved();
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Ask>().len(), asked);
    assert_eq!(cx.renders(), renders);
}

#[test]
fn a_refused_read_is_answered_once_what_it_reads_moves() {
    let mut cx = project_open("default");
    cx.host().handle::<Ask>(|query| match query {
        Query::Log { .. } => Err(refusal("refused-not-found")),
        query => Ok(answer(&query, "default")),
    });
    cx.simulate_click("forge-tab-commits");
    cx.run_until_parked();
    let sentence = refusal("refused-not-found").message;
    assert!(cx.has_text(&sentence), "{:?}", cx.texts());
    let renders = cx.renders();
    cx.host().stand::<forge::Forge>().moved();
    cx.run_until_parked();
    assert!(cx.has_text(&sentence));
    assert_eq!(cx.renders(), renders, "a refusal that holds drew nothing");
    cx.host()
        .handle::<Ask>(|query| Ok(answer(&query, "default")));
    cx.host().stand::<forge::Forge>().moved();
    cx.run_until_parked();
    assert!(!cx.has_text(&sentence), "{:?}", cx.texts());
    assert!(cx.has_text("Feature"), "{:?}", cx.texts());
}

#[test]
fn a_refused_conversation_is_answered_once_it_moves() {
    let mut cx = project_open("default");
    cx.host()
        .handle::<ProgramQuery<messaging_trait::Asked>>(|query| match query {
            messaging_trait::Query::Messages { .. } => Err(view::host::Error::new(
                "not_connected",
                "the node is not connected",
            )),
            query => Ok(chat_answer(query)),
        });
    cx.simulate_click("forge-tab-changes");
    cx.run_until_parked();
    cx.simulate_click("forge-change-1");
    cx.run_until_parked();
    assert!(
        cx.find("forge-conversation-refused").is_some(),
        "{:?}",
        cx.texts()
    );
    let conversations = cx.host().stand::<messaging_trait::Asked>();
    let renders = cx.renders();
    conversations.moved();
    cx.run_until_parked();
    assert!(cx.find("forge-conversation-refused").is_some());
    assert_eq!(cx.renders(), renders, "a refusal that holds drew nothing");
    cx.host()
        .handle::<ProgramQuery<messaging_trait::Asked>>(|query| Ok(chat_answer(query)));
    conversations.moved();
    cx.run_until_parked();
    assert!(
        cx.find("forge-conversation-refused").is_none(),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("Reading it now"), "{:?}", cx.texts());
}

#[test]
fn a_conversation_is_being_read_until_it_is_known_whose_lines_it_holds() {
    let mut cx = TestAppContext::new();
    configure(&mut cx, "default");
    cx.host().never::<ProgramQuery<Identity>>();
    let props = cx.host().stream::<HostSession>();
    let view = cx.open::<Forge>();
    props.send(seat(b"reviewer", Some(2)));
    cx.run_until_parked();
    cx.simulate_click("forge-repo-project-open");
    cx.run_until_parked();
    cx.simulate_click("forge-tab-changes");
    cx.run_until_parked();
    cx.simulate_click("forge-change-1");
    cx.run_until_parked();
    view.read(|forge| {
        let lines = forge.talk_lines().expect("the change's conversation");
        assert!(!lines.rows().is_empty(), "its lines are read");
    });
    assert!(
        cx.is_reading("Reading the conversation"),
        "{:?}",
        cx.texts()
    );
    assert!(!cx.has_text("Reading it now"), "{:?}", cx.texts());
}

pub(crate) fn opened(mode: &'static str) -> (TestAppContext, Entity<Forge>) {
    opened_as(mode, 2)
}

pub(crate) fn opened_as(mode: &'static str, account: u64) -> (TestAppContext, Entity<Forge>) {
    let (mut cx, view) = booted_as(mode, account);
    cx.simulate_click("forge-repo-project-open");
    cx.run_until_parked();
    (cx, view)
}

fn disabled(cx: &TestAppContext, id: &str) -> bool {
    let Some(wire::Node::Container(view::wire::ContainerNode {
        interactivity: Some(interactivity),
        ..
    })) = cx.find(id)
    else {
        panic!("{id} button")
    };
    interactivity.aria.disabled == Some(true) && interactivity.on_click.is_none()
}

fn seated(key: &[u8], account: Option<u64>) -> (TestAppContext, Entity<Forge>) {
    let mut cx = TestAppContext::new();
    configure(&mut cx, "judgment");
    let props = cx.host().stream::<HostSession>();
    let view = cx.open::<Forge>();
    cx.run_until_parked();
    props.send(seat(key, account));
    cx.run_until_parked();
    cx.simulate_click("forge-repo-project-open");
    cx.run_until_parked();
    cx.simulate_click("forge-tab-changes");
    cx.run_until_parked();
    (cx, view)
}

fn judged(cx: &TestAppContext) -> Vec<forge::Principal> {
    cx.host()
        .requests::<Ask>()
        .into_iter()
        .filter_map(|query| match query {
            Query::ReviewRequests { principal, .. } => Some(principal),
            _ => None,
        })
        .collect()
}

#[test]
fn the_badge_is_a_dot_while_a_change_waits_on_my_judgment() {
    use view::methods::HostBadge;
    let (cx, _) = booted("default");
    assert_eq!(cx.host().requests::<HostBadge>().last(), Some(&1));
    let (mut cx, _) = booted("judgment-empty");
    assert_eq!(cx.host().requests::<HostBadge>().last(), Some(&0));
    cx.simulate_click("forge-repo-project-open");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<HostBadge>(), [0]);
    let (cx, _) = seated(b"stranger", None);
    assert_eq!(cx.host().requests::<HostBadge>().last(), Some(&0));
}

#[test]
fn a_key_without_an_account_writes_nothing() {
    let (mut cx, view) = seated(b"stranger", None);
    let key = cx.host().stream::<WatchKey>();
    key.send(KeyState::Open(abi::hex(b"stranger")));
    cx.run_until_parked();
    view.read(|forge| {
        assert_eq!(forge.my_account(), None);
        assert_eq!(forge.me_principal(), None);
        assert!(!forge.may_write());
    });
    assert!(disabled(&cx, "forge-filter-judgment"));
    assert!(disabled(&cx, "forge-filter-authored"));
    assert!(cx.find("forge-nobody").is_some());
    assert!(cx.has_text("Create account"), "{:?}", cx.texts());
    assert!(judged(&cx).is_empty());
    cx.simulate_click("forge-nobody-account");
    assert_eq!(cx.host().requests::<HostShow>(), [Place::Account]);
    key.send(KeyState::Locked);
    cx.run_until_parked();
    assert!(
        !cx.has_text("Create account"),
        "they may have one: {:?}",
        cx.texts()
    );
    assert!(cx.has_text("Unlock"), "{:?}", cx.texts());
}

/// Forge as whoever opened it by a link that only reads finds it: no key opens, and no account is told.
fn visited(mut cx: TestAppContext) -> (TestAppContext, Entity<Forge>) {
    let session = cx.host().stream::<HostSession>();
    let key = cx.host().stream::<WatchKey>();
    let view = cx.open::<Forge>();
    cx.run_until_parked();
    session.send(seat(b"", None));
    key.send(KeyState::Absent);
    cx.run_until_parked();
    (cx, view)
}

fn visited_on_the_desk(mode: &'static str) -> (TestAppContext, Entity<Forge>) {
    let mut cx = TestAppContext::new();
    cx.simulate_resize(1180., 760.);
    configure(&mut cx, mode);
    visited(cx)
}

fn step(cx: &mut TestAppContext, onto: &str) {
    cx.simulate_click(onto);
    cx.run_until_parked();
}

#[test]
fn whoever_only_reads_is_asked_for_no_account_and_offered_nothing_that_writes() {
    for only_reads in [false, true] {
        let (mut cx, view) = match only_reads {
            true => visited_on_the_desk("reviewed"),
            false => booted("reviewed"),
        };
        let offered = |cx: &TestAppContext, controls: &[&str]| {
            for control in controls {
                assert_eq!(cx.find(control).is_some(), !only_reads, "{control}");
            }
        };
        view.read(|forge| assert_eq!(forge.may_write(), !only_reads));
        offered(&cx, &["forge-new-repo"]);
        step(&mut cx, "forge-repo-project-open");
        step(&mut cx, "forge-tab-refs");
        assert!(cx.find("forge-refs-list").is_some());
        offered(&cx, &["forge-compare-refs/heads/clean"]);
        step(&mut cx, "forge-tab-settings");
        assert!(cx.find("forge-settings-force").is_some(), "what it allows");
        let changes_it = [
            "forge-settings-head",
            "forge-settings-save",
            "forge-settings-grant",
        ];
        offered(&cx, &changes_it);
        step(&mut cx, "forge-tab-changes");
        assert!(cx.find("forge-nobody").is_none(), "{:?}", cx.texts());
        assert!(cx.find("forge-filter-open").is_some());
        let mine = [
            "forge-filter-judgment",
            "forge-filter-authored",
            "forge-filter-involves",
        ];
        offered(&cx, &mine);
        step(&mut cx, "forge-change-1");
        assert!(cx.find("forge-change-body-text").is_some());
        let acts = [
            "forge-edit-change",
            "forge-close-change",
            "forge-merge",
            "forge-reply",
        ];
        offered(&cx, &acts);
        step(&mut cx, "forge-change-tab-files");
        assert!(cx.has_text("added"), "its lines are read");
        offered(
            &cx,
            &["forge-start-review", "forge-gutter-src/lib.rs-new-5"],
        );
    }
}

#[test]
fn whoever_only_reads_a_file_is_offered_no_edit_of_it() {
    for only_reads in [false, true] {
        let (mut cx, view) = match only_reads {
            true => visited_on_the_desk("many"),
            false => booted("many"),
        };
        apart_tests::reads(&mut cx, &view, "programs");
        assert!(cx.find("forge-editor-find").is_some());
        assert_eq!(cx.find("forge-editor-edit").is_some(), !only_reads);
    }
}

#[test]
fn whoever_only_reads_is_told_of_no_way_to_begin_what_they_cannot() {
    for only_reads in [false, true] {
        let shown = |mode| match only_reads {
            true => visited_on_the_desk(mode).0,
            false => booted(mode).0,
        };
        let says = |cx: &TestAppContext, said: &str| cx.texts().iter().any(|text| text == said);
        let empty = shown("empty");
        let begins = "Create one with New repository, then push to it.";
        assert_eq!(says(&empty, begins), !only_reads, "{:?}", empty.texts());
        let shows = "Repositories made on this network show here.";
        assert_eq!(says(&empty, shows), only_reads, "{:?}", empty.texts());
        let mut unborn = shown("unborn");
        step(&mut unborn, "forge-repo-project-open");
        step(&mut unborn, "forge-tab-code");
        assert!(unborn.has_text("No commits yet"), "{:?}", unborn.texts());
        assert_eq!(unborn.find("forge-push-copy").is_some(), !only_reads);
        assert_eq!(unborn.find("forge-git-guide").is_some(), !only_reads);
        let shows = "Code pushed to this ref shows here.";
        assert_eq!(says(&unborn, shows), only_reads, "{:?}", unborn.texts());
    }
}

#[test]
fn a_session_that_was_not_read_asks_nobody_for_an_account_until_one_is() {
    let (mut cx, _) = seated(b"stranger", None);
    let sessions = cx.host().stream::<HostSession>();
    let key = KeyState::Open(abi::hex(b"stranger"));
    cx.host().stream::<WatchKey>().send(key);
    sessions.refuse("unavailable", "the key is locked");
    cx.run_until_parked();
    cx.simulate_seconds(15);
    let says_so = |cx: &TestAppContext| cx.find("forge-session-unread").is_some();
    assert!(says_so(&cx), "none is read yet: {:?}", cx.texts());
    assert!(cx.find("forge-nobody").is_none(), "{:?}", cx.texts());
    sessions.send(seat(b"stranger", None));
    cx.run_until_parked();
    assert!(!says_so(&cx), "{:?}", cx.texts());
    assert!(cx.find("forge-nobody").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_second_device_key_reads_as_the_same_person() {
    let (mut cx, view) = seated(b"tester-laptop", Some(1));
    cx.simulate_click("forge-filter-authored");
    cx.run_until_parked();
    let authored = cx.host().requests::<Ask>().into_iter().any(|query| {
        matches!(query, Query::ChangesListed { filter, .. }
            if filter.author == Some(forge::Principal::Account(1)))
    });
    assert!(authored, "my changes are my account's");
    view.read(|forge| assert_eq!(forge.me_principal(), Some(forge::Principal::Account(1))));
    cx.simulate_click("forge-filter-judgment");
    cx.run_until_parked();
    let judged = judged(&cx);
    assert!(!judged.is_empty());
    assert!(
        judged
            .iter()
            .all(|who| *who == forge::Principal::Account(1)),
        "{judged:?}"
    );
}

#[test]
fn an_account_gained_later_is_who_forge_judges() {
    let mut cx = TestAppContext::new();
    configure(&mut cx, "judgment");
    let props = cx.host().stream::<HostSession>();
    let view = cx.open::<Forge>();
    cx.run_until_parked();
    props.send(seat(b"reviewer", None));
    cx.run_until_parked();
    cx.simulate_click("forge-repo-project-open");
    cx.run_until_parked();
    cx.simulate_click("forge-tab-changes");
    cx.run_until_parked();
    assert!(disabled(&cx, "forge-filter-judgment"));
    props.send(seat(b"reviewer", Some(2)));
    cx.run_until_parked();
    view.read(|forge| assert_eq!(forge.my_account(), Some(2)));
    assert!(cx.find("forge-nobody").is_none());
    cx.simulate_click("forge-filter-judgment");
    cx.run_until_parked();
    assert_eq!(judged(&cx), [forge::Principal::Account(2)]);
}

#[test]
fn the_root_wears_the_shared_theme_and_is_accessible() {
    let (mut cx, _) = booted("default");
    let dark = Theme::dark();
    cx.set_global(dark);
    let style = cx.style("forge");
    assert_eq!(
        style
            .background
            .as_ref()
            .and_then(|fill| fill.color())
            .and_then(|background| background.as_solid()),
        Some(dark.background)
    );
    assert_eq!(style.text.color, Some(dark.foreground));
}

#[test]
fn the_repositories_list_shows_every_column_of_the_plan() {
    let (mut cx, _) = booted("default");
    assert!(cx.has_text("Repositories"));
    assert!(cx.has_text("project"), "{:?}", cx.texts());
    assert!(cx.has_text("main"), "the default head is a badge");
    assert!(cx.has_text("Ada"), "the owner key resolves to a name");
    let Reply::RepoCards { page, .. } = reply("repo-cards") else {
        panic!("the repo cards fixture")
    };
    let card = &page.items[0];
    let head = card.head.as_ref().expect("the story's head commit");
    assert!(
        cx.has_text(&card.branches.to_string()),
        "the branches column"
    );
    assert!(cx.has_text("Passing"), "the checks on its head");
    for column in ["Name", "Owner", "Branches", "Changes", "Last active"] {
        assert!(cx.has_text(column), "{column}: {:?}", cx.texts());
    }
    let active = card.repo.last_activity;
    assert!(cx.has_text(&design::day(ACTIVE)), "{:?}", cx.texts());
    assert!(
        cx.texts()
            .iter()
            .any(|text| text.contains(head.summary.as_str())),
        "the row shows its last commit: {:?}",
        cx.texts()
    );
    cx.simulate_click("forge-repo-project-activity");
    assert_eq!(
        cx.host().visited(view::methods::LinkPlace::Here),
        [format!("duck://explorer/block/{active}")]
    );
}

#[test]
fn a_repository_last_active_in_a_block_the_node_lists_no_more_says_its_number_in_explorer() {
    let from_a_later_one = |cx: &mut TestAppContext| {
        configure(cx, "default");
        cx.host().handle::<ChainFacts>(|asked| {
            Ok(FactsPage {
                blocks: Vec::new(),
                listed_from: asked.before,
            })
        });
    };
    let (cx, _) = booted_with(2, &TestAppContext::new(), from_a_later_one);
    let Reply::RepoCards { page, .. } = reply("repo-cards") else {
        panic!("the repo cards fixture")
    };
    let active = page.items[0].repo.last_activity;
    assert!(cx.has_text(&words::block(active)), "{:?}", cx.texts());
}

#[test]
fn the_day_a_repository_was_last_active_is_asked_for_once() {
    let mut cx = project_open("default");
    let days = |cx: &TestAppContext| cx.host().requests::<ChainFacts>();
    let asked = days(&cx);
    let heights: std::collections::BTreeSet<_> = asked.iter().map(|asked| asked.before).collect();
    assert_eq!(heights.len(), asked.len(), "{asked:?}");
    assert!(!asked.is_empty());
    cx.host().stand::<forge::Forge>().moved();
    cx.run_until_parked();
    assert_eq!(days(&cx).len(), asked.len());
}

#[test]
fn an_empty_program_explains_how_a_repository_begins() {
    let (cx, _) = booted("empty");
    assert!(cx.has_text("No repositories yet"));
    assert!(
        cx.texts()
            .iter()
            .any(|text| text.contains("Create one with New repository"))
    );
}

#[test]
fn an_unborn_repo_says_so_instead_of_resolving_forever() {
    let (cx, _) = opened("unborn");
    assert!(cx.has_text("No commits yet"), "{:?}", cx.texts());
    assert!(!cx.is_reading(&words::READING_README.said));
}

#[test]
fn an_unborn_repository_has_no_history_and_says_so_with_its_address() {
    let (mut cx, _) = opened("unborn");
    cx.simulate_click("forge-tab-commits");
    cx.run_until_parked();
    assert!(cx.has_text("No commits yet"), "{:?}", cx.texts());
    assert!(cx.find("forge-log-loading").is_none() && !cx.has_text("Retry"));
    assert!(
        cx.texts().iter().any(|text| text
            .contains("git push duck://testnet-0a1b2c3d/@ducktape-industries/forge/project main")),
        "{:?}",
        cx.texts()
    );
}

#[test]
fn a_refused_read_keeps_its_reason_and_offers_one_retry() {
    let mut cx = TestAppContext::new();
    cx.host()
        .handle::<Ask>(|_| Err(refusal("refused-object-not-held")));
    cx.host()
        .handle::<ProgramQuery<Identity>>(|query| Ok(known(&query)));
    cx.open::<Forge>();
    cx.run_until_parked();
    let sentence = "object ffffffffffffffffffffffffffffffffffffffff is not held by this node";
    assert!(cx.has_text(sentence), "{:?}", cx.texts());
    let lists = |cx: &TestAppContext| {
        let asked = cx.host().requests::<Ask>();
        asked
            .iter()
            .filter(|query| matches!(query, Query::RepoCards { .. }))
            .count()
    };
    let asked = lists(&cx);
    cx.simulate_click("forge-repos-list-retry");
    cx.run_until_parked();
    assert_eq!(
        lists(&cx),
        asked + 2,
        "Retry asks the list again, and once more as forge's blocks are followed"
    );
    assert!(cx.has_text(sentence), "and the reason stays while it holds");
}

#[test]
fn creating_a_repository_validates_its_name_then_shows_the_submission() {
    let (mut cx, view) = booted("default");
    cx.simulate_click("forge-new-repo");
    assert!(cx.has_text("New repository"));
    assert!(
        cx.has_text(say!(letters_digits_dot_dash_underscore)),
        "{:?}",
        cx.texts()
    );
    cx.simulate_click("forge-new-repo-submit");
    cx.run_until_parked();
    let nameless = "Give the repository a name.";
    assert!(cx.has_text(nameless), "{:?}", cx.texts());
    assert!(
        !cx.has_text(say!(letters_digits_dot_dash_underscore)),
        "in the place of the rule"
    );
    cx.simulate_input("forge-new-repo-name", "not a name");
    cx.run_until_parked();
    assert!(!cx.has_text(nameless), "{:?}", cx.texts());
    let spaced = "No spaces. Use letters, digits, dot, dash, underscore.";
    assert!(cx.has_text(spaced), "as it is typed: {:?}", cx.texts());
    cx.simulate_click("forge-new-repo-submit");
    cx.run_until_parked();
    assert!(cx.has_text(spaced), "{:?}", cx.texts());
    assert!(cx.host().requests::<SubmitForge>().is_empty());
    cx.simulate_input("forge-new-repo-name", "ledger");
    cx.simulate_click("forge-new-repo-submit");
    cx.run_until_parked();
    view.read(|forge| assert!(forge.new_repos.is_empty()));
    cx.simulate_click("forge-new-repo");
    assert!(
        cx.has_text(
            "Pick SHA-1 to push an existing Git project. The format is fixed once created."
        )
    );
    cx.simulate_input("forge-new-repo-name", "imported");
    cx.simulate_click("forge-new-repo-sha1");
    cx.simulate_click("forge-new-repo-submit");
    cx.run_until_parked();
    let created: Vec<(String, abi::HashKind)> = cx
        .host()
        .requests::<SubmitForge>()
        .iter()
        .filter_map(|op| match op {
            Op::Create { repo, hash } => Some((repo.clone(), *hash)),
            _ => None,
        })
        .collect();
    assert_eq!(
        created,
        [
            ("ledger".to_owned(), abi::HashKind::Sha256),
            ("imported".to_owned(), abi::HashKind::Sha1),
        ]
    );
    view.read(|forge| assert!(forge.new_repos.is_empty()));
}

fn focused(cx: &TestAppContext) -> Option<String> {
    cx.focused().and_then(wire::Node::key).map(str::to_owned)
}

#[test]
fn a_new_repository_form_opens_focused_and_enter_creates() {
    let (mut cx, view) = booted("default");
    cx.simulate_click("forge-new-repo");
    cx.run_until_parked();
    assert_eq!(focused(&cx).as_deref(), Some("forge-new-repo-name"));
    cx.simulate_input("forge-new-repo-name", "ledger");
    cx.simulate_submit("forge-new-repo-name");
    cx.run_until_parked();
    view.read(|forge| assert!(forge.new_repos.is_empty(), "the form closed"));
    assert!(
        cx.host()
            .requests::<SubmitForge>()
            .iter()
            .any(|op| matches!(op, forge::Op::Create { repo, .. } if repo == "ledger")),
        "Enter created it"
    );
}

#[test]
fn a_refused_repository_keeps_its_name_in_the_form() {
    let (mut cx, _) = booted("default");
    cx.simulate_click("forge-new-repo");
    cx.run_until_parked();
    cx.simulate_input("forge-new-repo-name", "ledger");
    cx.host()
        .refuse::<SubmitForge>("already_exists", "ledger is taken");
    cx.simulate_submit("forge-new-repo-name");
    cx.run_until_parked();
    let name = cx.field_text("forge-new-repo-name");
    assert_eq!(name.as_deref(), Some("ledger"));
    let said = cx.texts().iter().any(|text| text.contains("is taken"));
    assert!(said, "{:?}", cx.texts());
}

#[test]
fn a_repository_refused_after_the_reader_left_says_so_and_keeps_its_name() {
    let (mut cx, view) = booted("default");
    cx.simulate_click("forge-new-repo");
    cx.run_until_parked();
    cx.simulate_input("forge-new-repo-name", "ledger");
    cx.host().never::<SubmitForge>();
    cx.simulate_submit("forge-new-repo-name");
    cx.run_until_parked();
    cx.simulate_click("forge-repo-project-open");
    cx.run_until_parked();
    cx.host()
        .refuse::<SubmitForge>("already_exists", "ledger is taken");
    cx.host().answer_held::<SubmitForge>();
    cx.run_until_parked();
    let said = cx.texts().iter().any(|text| text.contains("is taken"));
    assert!(said, "{:?}", cx.texts());
    cx.update(&view, |forge, _, cx| forge.open_repos(cx));
    cx.run_until_parked();
    let name = cx.field_text("forge-new-repo-name");
    assert_eq!(name.as_deref(), Some("ledger"));
}

#[test]
fn a_repository_opens_with_its_header_ref_picker_and_tabs() {
    let (cx, view) = opened("default");
    view.read(|forge| assert_eq!(forge.nav().repo.as_deref(), Some("project")));
    assert!(
        cx.has_text("owner Ada · 6 refs · active"),
        "{:?}",
        cx.texts()
    );
    assert!(
        cx.texts()
            .iter()
            .any(|text| text
                .starts_with("duck://testnet-0a1b2c3d/@ducktape-industries/forge/project")),
        "{:?}",
        cx.texts()
    );
    for tab in RepoTab::ALL {
        assert!(
            cx.find(&format!("forge-tab-{}", tab.slug())).is_some(),
            "{} tab",
            tab.label()
        );
    }
    assert!(cx.find("forge-ref-refs/heads/clean").is_none());
    let mut cx = cx;
    cx.simulate_click("forge-ref-picker");
    cx.run_until_parked();
    assert!(cx.find("forge-ref-refs/heads/clean").is_some());
    assert!(cx.find("forge-ref-refs/heads/conflict").is_some());
    assert!(cx.has_text("Branches 5"), "{:?}", cx.texts());
    assert!(cx.has_text("Tags 1"), "{:?}", cx.texts());
    cx.update(&view, |forge, window, cx| {
        forge.close_dropdown(crate::state::Menu::Ref, window, cx)
    });
    cx.run_until_parked();
    assert!(cx.find("forge-ref-picker-menu").is_none());
}

#[test]
fn the_changes_tab_counts_on_every_tab() {
    let (cx, _) = opened("default");
    let tab = cx.node("forge-tab-changes");
    let texts: Vec<String> = tab
        .children()
        .iter()
        .flat_map(|child| child.children().iter().chain(std::iter::once(child)))
        .filter_map(|node| node.text().map(str::to_owned))
        .collect();
    assert!(
        texts.iter().any(|text| text.parse::<u64>().is_ok()),
        "the README tab shows the count: {texts:?}"
    );
}

#[test]
fn the_repository_tabs_move_on_an_arrow_and_open_on_enter() {
    let (mut cx, view) = opened("default");
    let list = cx.interactivity("forge-tab-list");
    assert_eq!(list.role, Some(view::Role::TabList));
    assert!(list.focusable && list.tab_stop == Some(true));
    assert!(!cx.interactivity("forge-tab-code").focusable);
    view.read(|forge| assert_eq!(forge.nav().tab, RepoTab::Readme));
    assert!(cx.interactivity("forge-tab-readme").aria.active_descendant);
    cx.simulate_focus("forge-tab-list");
    cx.simulate_key_down("forge-tab-list", "right");
    view.read(|forge| assert_eq!(forge.nav().tab, RepoTab::Readme));
    let code = cx.interactivity("forge-tab-code");
    assert!(code.aria.active_descendant);
    assert_eq!(code.aria.selected, Some(false));
    assert!(!cx.interactivity("forge-tab-readme").aria.active_descendant);
    cx.simulate_key_down("forge-tab-list", "enter");
    cx.run_until_parked();
    view.read(|forge| assert_eq!(forge.nav().tab, RepoTab::Code));
    assert_eq!(cx.interactivity("forge-tab-code").aria.selected, Some(true));
    cx.simulate_key_down("forge-tab-list", "right");
    cx.simulate_click("forge-tab-refs");
    cx.run_until_parked();
    view.read(|forge| {
        assert_eq!(forge.nav().tab, RepoTab::Refs);
        assert_eq!(forge.on_page.tab_cursor, None);
    });
    assert!(cx.interactivity("forge-tab-refs").aria.active_descendant);
}

#[test]
fn the_about_panel_docks_what_the_repo_record_carries() {
    let (mut cx, view) = opened("default");
    cx.simulate_click("forge-dock-about");
    cx.run_until_parked();
    view.read(|forge| assert_eq!(forge.nav().dock, Some(crate::state::Dock::About)));
    assert!(cx.has_text("sha1"), "{:?}", cx.texts());
    assert!(cx.has_text("64 bytes"), "the founded inline blob bound");
    assert!(cx.has_text("Wren"), "the granted writer");
    cx.simulate_click("forge-dock-close");
    cx.run_until_parked();
    view.read(|forge| assert!(forge.nav().dock.is_none()));
}

#[test]
fn a_repo_opens_on_its_readme_and_code_holds_the_tree() {
    let (mut cx, view) = opened("default");
    cx.simulate_click("forge-ref-picker");
    cx.run_until_parked();
    cx.simulate_click("forge-ref-refs/heads/clean");
    cx.run_until_parked();
    view.read(|forge| {
        assert_eq!(forge.head_name(), b"refs/heads/clean".to_vec());
        assert_eq!(forge.nav().tab, RepoTab::Readme, "README first");
    });
    assert!(cx.find("forge-repo-header").is_some());
    assert!(cx.find("forge-readme-body").is_some(), "{:?}", cx.texts());
    assert!(cx.find("forge-tree").is_none(), "no tree on the front page");
    cx.simulate_click("forge-tab-code");
    cx.run_until_parked();
    assert!(cx.has_text("README.md"), "{:?}", cx.texts());
    assert!(cx.has_text("empty.txt"));
    assert!(cx.find("forge-code-empty").is_some(), "nothing open yet");
    cx.simulate_input("forge-tree-search", "empty");
    cx.run_until_parked();
    assert!(
        cx.find("forge-tree-README.md").is_none(),
        "the filter drops the row"
    );
    assert!(cx.find("forge-tree-no-file").is_none());
    cx.simulate_input("forge-tree-search", "nowhere");
    cx.run_until_parked();
    let said = cx.interactivity("forge-tree-no-file");
    assert_eq!(said.role, Some(view::Role::Status));
    assert!(cx.find("forge-tree-src").is_some(), "a folder stays");
    cx.simulate_input("forge-tree-search", "");
    cx.simulate_click("forge-tree-empty.txt");
    cx.run_until_parked();
    view.read(|forge| assert!(forge.nav().blob.is_some()));
    assert!(cx.find("forge-blob-lines").is_some(), "{:?}", cx.texts());
    assert!(cx.has_text("one"), "the first source line is drawn");
    cx.simulate_click("forge-tree-README.md");
    cx.run_until_parked();
    assert!(cx.find("forge-blob-markdown").is_some());
    assert!(cx.find("forge-blob-lines").is_none());
    cx.simulate_click("forge-editor-tab-close-0");
    cx.run_until_parked();
    view.read(|forge| assert!(forge.nav().blob.is_none()));
}

#[test]
fn a_long_line_of_a_file_or_a_diff_is_reached_sideways() {
    use wire::list::UniformListHorizontalSizing::Unconstrained;
    let moves_sideways = |cx: &TestAppContext, list: &str| {
        let Some(wire::Node::UniformList {
            horizontal_sizing, ..
        }) = cx.find(list)
        else {
            panic!("no list {list}: {:?}", cx.texts());
        };
        *horizontal_sizing == Unconstrained
    };
    let (mut cx, _) = opened("default");
    cx.simulate_click("forge-tab-code");
    cx.run_until_parked();
    cx.simulate_click("forge-tree-empty.txt");
    cx.run_until_parked();
    assert!(moves_sideways(&cx, "forge-blob-lines"));
    assert!(
        cx.find("forge-lines-of-project/empty.txt").is_some(),
        "another file's lines begin at their own start"
    );
    cx.simulate_click("forge-tab-changes");
    cx.run_until_parked();
    cx.simulate_click("forge-change-1");
    cx.run_until_parked();
    cx.simulate_click("forge-change-tab-files");
    cx.run_until_parked();
    assert!(moves_sideways(&cx, "forge-diff"));
    assert!(!moves_sideways(&cx, "forge-file-tree-rows"));
}

#[test]
fn a_schema_file_draws_its_shapes_and_a_pressed_field_opens_its_type() {
    let (mut cx, view) = opened("default");
    cx.simulate_click("forge-tab-code");
    cx.run_until_parked();
    cx.update(&view, |forge, _, cx| {
        forge.open_file(SCHEMA_PATH.to_vec(), SCHEMA_OID.to_owned(), cx);
    });
    cx.run_until_parked();
    assert!(cx.find("forge-blob-schema").is_some(), "{:?}", cx.texts());
    assert!(cx.find("forge-blob-lines").is_none());
    assert!(cx.has_text("(Op, Answer)"), "{:?}", cx.texts());
    assert!(cx.find("forge-schema-Op/Post").is_some());
    assert!(cx.find("forge-schema-Answer/Taken").is_some());
    assert!(cx.find("forge-schema-Op/Post/2-opened").is_none());
    cx.simulate_click("forge-schema-Op/Post/2");
    cx.run_until_parked();
    assert!(cx.find("forge-schema-Op/Post/2-opened").is_some());
    assert!(cx.find("forge-schema-Op/Post/2/There").is_some());
    cx.simulate_click("forge-schema-Op/Post/2");
    cx.run_until_parked();
    assert!(cx.find("forge-schema-Op/Post/2-opened").is_none());
}

#[test]
fn a_filter_field_is_named_apart_from_its_hint() {
    let (mut cx, _view) = opened("default");
    cx.simulate_click("forge-tab-code");
    cx.run_until_parked();
    for (key, name, hint) in [
        (
            "forge-rail-search",
            "Filter repositories",
            "Search repositories",
        ),
        ("forge-tree-search", "Filter the file tree", "Filter files"),
    ] {
        let Some(wire::Node::Field {
            options,
            placeholder,
            ..
        }) = cx.find(key)
        else {
            panic!("no field {key}");
        };
        assert_eq!((options.label.as_str(), placeholder.as_str()), (name, hint));
    }
}

#[test]
fn a_readme_and_a_change_draw_their_fences_as_their_pictures() {
    let (mut cx, _) = opened("pictured");
    let oid = readme_oid(&cx);
    let readme = format!("forge-blob-{oid}-forge-readme-body");
    shows_the_documents_pictures(&mut cx, &readme);
    cx.simulate_click("forge-tab-changes");
    cx.run_until_parked();
    cx.simulate_click("forge-change-1");
    cx.run_until_parked();
    shows_the_documents_pictures(&mut cx, "project#1-body-forge-change-body-text");
}

#[test]
fn a_relative_link_opens_its_file_in_the_code_tab() {
    let (mut cx, view) = opened("default");
    cx.simulate_click("forge-ref-picker");
    cx.run_until_parked();
    cx.simulate_click("forge-ref-refs/heads/clean");
    cx.run_until_parked();
    let follow = |cx: &mut TestAppContext, dir: &[u8], dest: &str| {
        cx.update(&view, |forge, _, cx| forge.follow_link(dir, dest, cx));
        cx.run_until_parked();
    };
    follow(&mut cx, b"docs", "../src");
    view.read(|forge| {
        assert_eq!(forge.nav().tab, RepoTab::Code);
        assert!(forge.nav().expanded.contains(b"src".as_slice()));
    });
    let child = view.read(|forge| {
        forge
            .tree_rows()
            .into_iter()
            .find(|row| row.depth == 1 && !row.is_dir())
            .expect("a file inside src")
            .path
    });
    cx.update(&view, |forge, _, cx| {
        forge.nav_close_blob(cx);
        forge.open_tab(RepoTab::Readme, cx);
        forge.nav.expanded.clear();
    });
    cx.run_until_parked();
    follow(&mut cx, b"", &format!("./{}#top", path_of(&child)));
    view.read(|forge| {
        assert_eq!(forge.nav().tab, RepoTab::Code);
        assert_eq!(forge.nav().blob.as_ref().map(|(p, _)| p), Some(&child));
    });
    assert!(cx.find("forge-blob").is_some());
    follow(&mut cx, b"src", "../README.md");
    view.read(|forge| assert_eq!(forge.nav().tab, RepoTab::Readme));
    follow(&mut cx, b"", "missing.md");
    assert!(
        cx.has_text("No missing.md on this ref."),
        "{:?}",
        cx.texts()
    );
    assert!(cx.lies_over_content("forge-notice"));
    cx.simulate_seconds(15);
    let stands = cx.has_text("No missing.md on this ref.");
    assert!(stands, "nothing else says it: {:?}", cx.texts());
    cx.simulate_click("forge-notice-dismiss");
    cx.run_until_parked();
    assert!(cx.find("forge-notice").is_none(), "{:?}", cx.texts());
    follow(&mut cx, b"", "missing.md");
    assert!(cx.find("forge-notice").is_some(), "{:?}", cx.texts());
    cx.update(&view, |forge, _, cx| forge.open_tab(RepoTab::Commits, cx));
    cx.run_until_parked();
    assert!(cx.find("forge-notice").is_none(), "the reader went on");
    cx.update(&view, |forge, _, cx| forge.open_tab(RepoTab::Readme, cx));
    cx.run_until_parked();
    follow(&mut cx, b"", "https://x.example");
    assert_eq!(
        cx.host().visited(view::methods::LinkPlace::Here),
        vec!["https://x.example"]
    );
}

#[test]
fn an_open_file_is_handed_to_the_host_once_and_let_go_once_it_closes() {
    let (mut cx, view) = opened("default");
    cx.simulate_click("forge-ref-picker");
    cx.run_until_parked();
    cx.simulate_click("forge-ref-refs/heads/clean");
    cx.run_until_parked();
    cx.update(&view, |forge, _, cx| {
        forge.follow_link(b"docs", "../src", cx)
    });
    cx.run_until_parked();
    let child = view.read(|forge| {
        forge
            .tree_rows()
            .into_iter()
            .find(|row| row.depth == 1 && !row.is_dir())
            .expect("a file inside src")
            .path
    });
    let name = path_of(&child).to_string();
    cx.update(&view, |forge, _, cx| {
        forge.follow_link(b"", &format!("./{name}"), cx)
    });
    cx.run_until_parked();
    cx.update(&view, |_, _, cx| cx.notify());
    cx.run_until_parked();
    let asked = cx.host().requests::<view::methods::CodeOpen>();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].language, name);
    let Some(view::wire::Node::RichText { code_line, .. }) = cx.find("forge-blob-code-1") else {
        panic!("the file's first row is one rich text");
    };
    assert_eq!(
        code_line.as_ref().map(|line| (line.source, line.line)),
        Some((1, 0))
    );
    cx.update(&view, |forge, _, cx| forge.nav_close_blob(cx));
    cx.run_until_parked();
    cx.update(&view, |_, _, cx| cx.notify());
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<view::methods::CodeClose>(), vec![1]);
    assert_eq!(cx.host().requests::<view::methods::CodeOpen>().len(), 1);
}

#[test]
fn a_folder_opens_its_children_inline_and_keeps_its_state() {
    let (mut cx, view) = opened("default");
    cx.simulate_click("forge-ref-picker");
    cx.run_until_parked();
    cx.simulate_click("forge-ref-refs/heads/clean");
    cx.simulate_click("forge-tab-code");
    cx.run_until_parked();
    let before = view.read(|forge| forge.tree_rows());
    let src = before
        .iter()
        .position(|row| row.path == b"src" && row.is_dir())
        .expect("src is a directory of the root");
    assert!(before.iter().all(|row| row.depth == 0));
    cx.simulate_click("forge-tree-src");
    cx.run_until_parked();
    let asked = cx.host().requests::<Ask>();
    assert!(
        asked
            .iter()
            .any(|query| matches!(query, Query::Tree { path, .. } if path == b"src")),
        "expanding reads the folder lazily"
    );
    let after = view.read(|forge| forge.tree_rows());
    assert_eq!(after[..=src], before[..=src]);
    let children: Vec<_> = after[src + 1..]
        .iter()
        .take_while(|row| row.depth == 1)
        .collect();
    assert!(!children.is_empty(), "{after:?}");
    assert!(children.iter().all(|row| row.path.starts_with(b"src/")));
    assert_eq!(after[src + 1 + children.len()..], before[src + 1..]);
    let child = path_of(&children[0].path);
    assert!(cx.find(&format!("forge-tree-{child}")).is_some());
    cx.simulate_click("forge-tab-readme");
    cx.run_until_parked();
    cx.simulate_click("forge-tab-code");
    cx.run_until_parked();
    view.read(|forge| assert!(forge.nav().expanded.contains(b"src".as_slice())));
    assert!(cx.find(&format!("forge-tree-{child}")).is_some());
    cx.simulate_click("forge-tree-src");
    cx.run_until_parked();
    assert_eq!(view.read(|forge| forge.tree_rows()), before);
}

#[test]
fn a_folder_row_is_named_without_its_glyph() {
    let (mut cx, _) = opened("default");
    cx.simulate_click("forge-ref-picker");
    cx.run_until_parked();
    cx.simulate_click("forge-ref-refs/heads/clean");
    cx.simulate_click("forge-tab-code");
    cx.run_until_parked();
    let aria = |cx: &TestAppContext| match cx.find("forge-tree-src") {
        Some(wire::Node::Container(row)) => row.interactivity.as_ref().unwrap().aria.clone(),
        _ => panic!("the src row"),
    };
    let shut = aria(&cx);
    assert_eq!(shut.label.as_deref(), Some("src"));
    assert_eq!(shut.expanded, Some(false));
    cx.simulate_click("forge-tree-src");
    cx.run_until_parked();
    let open = aria(&cx);
    assert_eq!(open.label.as_deref(), Some("src"));
    assert_eq!(open.expanded, Some(true));
}

fn path_of(path: &[u8]) -> String {
    String::from_utf8_lossy(path).into_owned()
}

#[test]
fn the_tree_walks_by_keyboard() {
    use crate::tree::Key;
    let (mut cx, view) = opened("default");
    cx.simulate_click("forge-ref-picker");
    cx.run_until_parked();
    cx.simulate_click("forge-ref-refs/heads/clean");
    cx.simulate_click("forge-tab-code");
    cx.run_until_parked();
    let press = |cx: &mut TestAppContext, key| {
        cx.update(&view, |forge, _, cx| forge.tree_key(key, cx));
        cx.run_until_parked();
    };
    let cursor = |cx: &mut TestAppContext| {
        let _ = cx;
        view.read(|forge| forge.nav().cursor.clone().map(|path| path_of(&path)))
    };
    press(&mut cx, Key::Up);
    assert_eq!(cursor(&mut cx).as_deref(), Some("src"));
    let Some(wire::Node::Container(row)) = cx.find("forge-tree-src") else {
        panic!("the src row");
    };
    assert!(
        row.interactivity.as_ref().unwrap().aria.active_descendant
            && !row.interactivity.as_ref().unwrap().focusable
    );
    press(&mut cx, Key::Right);
    view.read(|forge| assert!(forge.nav().expanded.contains(b"src".as_slice())));
    press(&mut cx, Key::Right);
    let child = cursor(&mut cx).expect("stepped into src");
    assert!(child.starts_with("src/"), "{child}");
    press(&mut cx, Key::Left);
    assert_eq!(cursor(&mut cx).as_deref(), Some("src"), "left steps out");
    press(&mut cx, Key::Left);
    view.read(|forge| assert!(forge.nav().expanded.is_empty(), "left folds"));
    press(&mut cx, Key::Down);
    press(&mut cx, Key::Enter);
    view.read(|forge| {
        let (path, _) = forge.nav().blob.clone().expect("enter opens the file");
        assert_eq!(Some(path), forge.nav().cursor.clone());
    });
    press(&mut cx, Key::Up);
    assert_eq!(cursor(&mut cx).as_deref(), Some("src"));
}

#[test]
fn an_oversize_blob_is_a_header_not_a_body() {
    let (mut cx, view) = opened("default");
    cx.simulate_click("forge-ref-picker");
    cx.run_until_parked();
    cx.simulate_click("forge-ref-refs/heads/clean");
    cx.simulate_click("forge-tab-code");
    cx.run_until_parked();
    cx.update(&view, |forge, _, cx| {
        forge.open_file(
            b"large.txt".to_vec(),
            "b90a09e55e43808905fe881245853c1b35b3fb82".into(),
            cx,
        )
    });
    cx.run_until_parked();
    assert!(cx.has_text("Too large to show"), "{:?}", cx.texts());
    assert!(cx.find("forge-blob-lines").is_none());
    assert!(cx.find("forge-editor-edit").is_none());
    cx.update(&view, |forge, _, cx| {
        forge.open_file(
            b"image.bin".to_vec(),
            "95d586e774a04676a07a142f0e2f97a4f32562cb".into(),
            cx,
        )
    });
    cx.run_until_parked();
    assert!(cx.has_text("Binary file"));
    assert!(cx.find("forge-editor-edit").is_none());
}

#[test]
fn an_edit_holds_its_tab_and_a_moved_branch_turns_its_commit_to_a_new_branch() {
    let (mut cx, view) = opened("default");
    cx.simulate_click("forge-ref-picker");
    cx.run_until_parked();
    cx.simulate_click("forge-ref-refs/heads/clean");
    cx.simulate_click("forge-tab-code");
    cx.run_until_parked();
    cx.update(&view, |forge, _, cx| {
        forge.open_file(
            b"src/config.rs".to_vec(),
            screen_tests::RUST_OID.to_owned(),
            cx,
        )
    });
    cx.run_until_parked();
    assert!(cx.find("forge-editor-edit").is_some());
    cx.update(&view, |forge, _, cx| {
        use crate::commit::{Pushed, Sent};
        use crate::editor::{Destination, Saving};
        forge.edit_file(cx);
        let editor = forge.editor_here().cloned().expect("project's editor");
        let edit = forge.open_edit().map(|edit| edit.key());
        let edit = edit.expect("the open file is edited");
        let rev = forge.open_edit().map(|edit| edit.rev.clone());
        assert_eq!(rev, Some(b"refs/heads/clean".to_vec()));
        let at = forge
            .editor_tabs()
            .iter()
            .position(|tab| tab.path == b"src/config.rs")
            .unwrap();
        forge.close_tab(at, cx);
        assert_eq!(forge.editor_tabs().len(), 1);
        assert!(forge.open_edit().is_some());
        forge.open_commit_form(cx);
        forge.pick_destination(Destination::Browsed, cx);
        let sent = || Sent {
            target: b"refs/heads/clean".to_vec(),
            browsed: b"refs/heads/clean".to_vec(),
            message: "m".to_owned(),
        };
        editor.update(cx, |editor, cx| {
            editor.committed(&edit, Ok(Pushed::Behind), sent(), cx)
        });
        let form = |forge: &Forge| forge.open_edit().and_then(|edit| edit.commit.clone());
        let behind = form(forge).expect("the dialog stays open");
        assert_eq!(behind.destination, Destination::NewBranch);
        assert!(matches!(behind.saving, Some(Saving::Failed(_))));
        let refused = Pushed::Refused("stale info".to_owned());
        editor.update(cx, |editor, cx| {
            editor.committed(&edit, Ok(refused), sent(), cx)
        });
        let said = match form(forge).and_then(|form| form.saving) {
            Some(Saving::Failed(said)) => said,
            _ => String::new(),
        };
        assert!(said.ends_with("was refused: stale info"), "{said}");
        assert!(forge.open_edit().is_some());
    });
}

#[test]
fn an_edited_file_outlives_the_app_that_held_it_and_stands_in_its_own_repository() {
    let on_the_file = |cx: &mut TestAppContext, view: &Entity<Forge>| {
        cx.simulate_click("forge-repo-project-open");
        cx.simulate_click("forge-ref-picker");
        cx.run_until_parked();
        cx.simulate_click("forge-ref-refs/heads/clean");
        cx.simulate_click("forge-tab-code");
        cx.run_until_parked();
        cx.update(view, |forge, _, cx| {
            forge.open_file(
                b"src/config.rs".to_vec(),
                screen_tests::RUST_OID.to_owned(),
                cx,
            )
        });
        cx.run_until_parked();
    };
    let written =
        |view: &Entity<Forge>| view.read(|forge| forge.open_edit().map(|edit| edit.text.text()));
    let (mut cx, view) = booted("default");
    on_the_file(&mut cx, &view);
    cx.simulate_click("forge-editor-edit");
    cx.run_until_parked();
    let (_, unwritten) = booted_beside("default", 2, &cx);
    unwritten.read(|forge| assert!(forge.editors.is_empty(), "nothing is written yet"));
    cx.simulate_input("forge-edit-text", "// mine");
    cx.run_until_parked();
    let mine = written(&view);
    assert!(mine.is_some());

    let (mut cx, view) = booted_beside("default", 2, &cx);
    view.read(|forge| {
        let editor = forge.editors["project"].get();
        assert!(editor.tabs.iter().any(|tab| tab.path == b"src/config.rs"));
        assert!(forge.open_edit().is_none(), "no repository is open");
    });
    on_the_file(&mut cx, &view);
    assert_eq!(written(&view), mine);
    cx.simulate_click("forge-edit-cancel");
    cx.run_until_parked();
    let (_, view) = booted_beside("default", 2, &cx);
    view.read(|forge| assert!(forge.editors.is_empty(), "cancelled, it is gone"));
}

fn marked(node: &wire::Node) -> Vec<(String, bool)> {
    fn walk(node: &wire::Node, inside: bool, out: &mut Vec<(String, bool)>) {
        let inside = inside
            || node
                .interactivity()
                .and_then(|interactivity| interactivity.role)
                == Some(view::Role::ListMarker);
        match node {
            wire::Node::Text(text) => out.push((text.content.to_string(), inside)),
            wire::Node::RichText { text, .. } => out.push((text.to_string(), inside)),
            _ => {}
        }
        for child in node.children() {
            walk(child, inside, out);
        }
    }
    let mut out = Vec::new();
    walk(node, false, &mut out);
    out
}

#[test]
fn a_files_line_is_named_with_its_number_and_a_diffs_numbers_and_signs_are_markers() {
    let (mut cx, _view) = opened("default");
    cx.simulate_click("forge-tab-code");
    cx.run_until_parked();
    cx.simulate_click("forge-tree-empty.txt");
    cx.run_until_parked();
    let line = cx.interactivity("forge-blob-cell-1");
    assert_eq!(line.role, Some(view::Role::GridCell));
    assert_eq!(line.aria.label.as_deref(), Some("one, line 1"));
    cx.simulate_click("forge-tab-commits");
    cx.run_until_parked();
    cx.simulate_click("forge-commit-26607f522099476177a45a8058a93108fba5a84d");
    cx.run_until_parked();
    let diff = marked(cx.find("forge-commit-diff").expect("the commit's diff"));
    assert!(
        diff.iter().any(|(text, marker)| text == "+" && *marker),
        "{diff:?}"
    );
    assert!(
        diff.iter().any(|(text, marker)| text == "1" && *marker),
        "{diff:?}"
    );
    let code: Vec<_> = diff.iter().filter(|(_, marker)| !marker).collect();
    assert!(
        code.iter()
            .all(|(text, _)| text.parse::<u64>().is_err() && text != "+"),
        "no number or sign outside a marker: {code:?}"
    );
}

#[test]
fn commits_follows_the_cursor_and_opens_one_commit_with_its_diff() {
    let (mut cx, view) = opened("default");
    cx.simulate_click("forge-tab-commits");
    cx.run_until_parked();
    let asked = cx.host().requests::<Ask>();
    assert!(
        asked.iter().any(|query| matches!(
            query,
            Query::Log {
                page: PageRequest { after: Some(_), .. },
                ..
            }
        )),
        "the log follows its cursor"
    );
    view.read(|forge| {
        let log = forge.logs.get(&forge.log_query()).expect("the log is read");
        assert_eq!(log.rows().len(), 2, "both pages are one list");
        assert_eq!(log.count(), 2, "and the list ends with them");
    });
    assert!(cx.has_text("Feature"), "{:?}", cx.texts());
    cx.simulate_click("forge-commit-26607f522099476177a45a8058a93108fba5a84d");
    cx.run_until_parked();
    assert!(cx.has_text("Review these bytes."), "{:?}", cx.texts());
    assert!(cx.has_text("ebfb8b62…4e16"), "the parent is named");
    assert!(
        cx.find("forge-commit-diff-file-src/lib.rs").is_some(),
        "a commit's diff names its files above the rows"
    );
    assert!(cx.find("forge-commit-diff").is_some());
    cx.simulate_click("forge-commit-close");
    cx.run_until_parked();
    view.read(|forge| assert!(forge.nav().commit.is_none()));
}

#[test]
fn a_commit_with_many_files_keeps_its_diff_under_a_scrolling_strip() {
    let (mut cx, view) = opened("wide");
    cx.simulate_click("forge-tab-commits");
    cx.run_until_parked();
    cx.simulate_click("forge-commit-26607f522099476177a45a8058a93108fba5a84d");
    cx.run_until_parked();
    let strip = cx.style("forge-commit-diff-files");
    assert_eq!(pixels(strip.size.height), Some(8. * 21. + 8.), "capped");
    assert!(
        matches!(
            cx.find("forge-commit-diff-strip"),
            Some(wire::Node::UniformList { count: 264, .. })
        ),
        "and scrolls its rows past the cap"
    );
    let drawn = |cx: &TestAppContext| {
        cx.find("forge-commit-diff-strip")
            .map_or(0, |strip| strip.children().len())
    };
    assert!(drawn(&cx) < 64, "{} of 264 files drawn", drawn(&cx));
    assert!(
        cx.style("forge-commit-diff-file-src/gen/file_000.rs")
            .size
            .width
            .is_some(),
        "a row is as wide as the strip"
    );
    let list = cx.interactivity("forge-commit-diff-files");
    assert_eq!(list.role, Some(view::Role::ListBox));
    assert!(
        list.focusable && list.tab_stop == Some(true),
        "one Tab stop"
    );
    cx.simulate_focus("forge-commit-diff-files");
    for _ in 0..150 {
        cx.simulate_key_down("forge-commit-diff-files", "down");
    }
    cx.run_until_parked();
    cx.simulate_viewport(8);
    assert!(
        cx.interactivity("forge-commit-diff-file-src/gen/file_150.rs")
            .aria
            .active_descendant,
        "the file walked to is drawn and claimed"
    );
    cx.simulate_key_down("forge-commit-diff-files", "enter");
    cx.run_until_parked();
    view.read(|forge| {
        assert_eq!(
            forge.nav().diff_path.as_deref(),
            Some(b"src/gen/file_150.rs".as_slice())
        )
    });
    assert!(cx.has_text("src/gen/file_150.rs · added · +3 −0"));
    let Some(wire::Node::UniformList { count, .. }) = cx.find("forge-commit-diff-strip") else {
        panic!("the strip");
    };
    assert_eq!(*count, 264, "the strip lists every file still");
    assert!(
        cx.interactivity("forge-commit-diff-file-src/gen/file_150.rs")
            .aria
            .selected
            == Some(true)
    );
    cx.simulate_click("forge-commit-files-all");
    cx.run_until_parked();
    view.read(|forge| assert!(forge.nav().diff_path.is_none()));
    assert!(cx.find("forge-commit-files-all").is_none());
    assert_eq!(
        lit_rows(&cx, "forge-commit-diff-files", Role::ListBoxOption),
        Vec::<String>::new()
    );
    cx.simulate_click("forge-commit-diff-file-src/gen/file_000.rs");
    cx.run_until_parked();
    view.read(|forge| assert!(forge.nav().diff_path.is_some()));
    cx.simulate_click("forge-commit-close");
    cx.run_until_parked();
    cx.simulate_click("forge-commit-26607f522099476177a45a8058a93108fba5a84d");
    cx.run_until_parked();
    view.read(|forge| assert!(forge.nav().diff_path.is_none()));
}

#[test]
fn refs_carry_their_distance_from_the_default_head_and_open_a_draft() {
    let (mut cx, view) = opened("default");
    cx.simulate_click("forge-tab-refs");
    cx.run_until_parked();
    assert!(cx.has_text("clean"), "{:?}", cx.texts());
    assert!(
        cx.texts()
            .iter()
            .any(|text| text.contains("1 ahead") && text.contains("fast-forward")),
        "{:?}",
        cx.texts()
    );
    assert!(
        cx.texts()
            .iter()
            .any(|text| text.contains("forbids force pushes and ref deletions"))
    );
    let row = wire::Node::Container(control(&cx, "forge-ref-row-refs/heads/clean"));
    assert!(
        holds(&row, "forge-ref-row-refs/heads/clean-open")
            && holds(&row, "forge-compare-refs/heads/clean")
    );
    let open = wire::Node::Container(control(&cx, "forge-ref-row-refs/heads/clean-open"));
    assert!(!holds(&open, "forge-compare-refs/heads/clean"));
    cx.simulate_click("forge-compare-refs/heads/clean");
    cx.run_until_parked();
    view.read(|forge| {
        let form = forge.change_form().expect("a change draft");
        assert_eq!(form.from, b"refs/heads/clean".to_vec());
        assert_eq!(form.into, b"refs/heads/main".to_vec());
    });
    assert!(cx.has_text("New change"));
}

#[test]
fn settings_shows_only_what_the_contract_exposes_and_grants_by_account() {
    let (mut cx, _) = opened_as("default", 1);
    cx.simulate_click("forge-tab-settings");
    cx.run_until_parked();
    assert!(cx.has_text("Allow force pushes"));
    assert!(cx.has_text("Allow ref deletion"));
    assert!(cx.has_text("Wren"), "the granted writer resolves to a name");
    cx.simulate_click("forge-settings-force");
    cx.simulate_click("forge-settings-head");
    cx.simulate_click("forge-ref-refs/heads/clean");
    cx.simulate_click("forge-settings-save");
    cx.run_until_parked();
    assert!(cx.host().requests::<SubmitForge>().iter().any(|op| matches!(
        op,
        Op::SettingsEdit { repo, head: Some(head), allow_force: Some(true), allow_delete: None }
            if repo == "project" && head == b"refs/heads/clean"
    )));
    cx.simulate_input("forge-settings-grant-input", "acct:4");
    cx.simulate_click("forge-settings-grant");
    cx.run_until_parked();
    assert_eq!(amended_lists(&cx), [(vec![4], vec![])]);
    cx.simulate_input("forge-settings-grant-input", "gon");
    cx.run_until_parked();
    assert!(
        cx.find("forge-grant-pick-6").is_none(),
        "a revoked agent is offered nowhere"
    );
    assert!(
        cx.find("forge-grant-pick-5").is_none(),
        "nor a revoked user"
    );
    cx.simulate_input("forge-settings-grant-input", "ra");
    cx.run_until_parked();
    assert!(cx.find("forge-grant-pick-2").is_some(), "Rae matches");
    assert!(cx.find("forge-grant-pick-1").is_none(), "Ada does not");
    assert!(
        cx.find(&format!("forge-grant-pick-{FORGE}")).is_none(),
        "no program"
    );
    cx.simulate_click("forge-grant-pick-2");
    cx.run_until_parked();
    let filled = cx.field_text("forge-settings-grant-input");
    assert_eq!(filled.as_deref(), Some("2"));
    assert!(
        cx.find("forge-grant-pick-2").is_none(),
        "a number searches nothing"
    );
    cx.simulate_click("forge-settings-grant");
    cx.run_until_parked();
    assert_eq!(amended_lists(&cx)[1], (vec![2], vec![]));
    cx.simulate_input("forge-settings-grant-input", "acct:9");
    cx.simulate_click("forge-settings-grant");
    cx.run_until_parked();
    let sent = amended_lists(&cx).len();
    assert_eq!(sent, 2, "a writer is granted nothing more");
    assert!(cx.has_text(say!(they_can_write_here_already)));
    cx.simulate_click("forge-settings-revoke-acct-9");
    cx.run_until_parked();
    assert_eq!(amended_lists(&cx)[2], (vec![], vec![9]));
}

#[test]
fn enter_in_the_grant_field_grants_for_the_owner_only() {
    let (mut cx, _) = opened_as("default", 1);
    cx.simulate_click("forge-tab-settings");
    cx.run_until_parked();
    cx.simulate_input("forge-settings-grant-input", "acct:7");
    cx.simulate_submit("forge-settings-grant-input");
    cx.run_until_parked();
    assert_eq!(amended_lists(&cx), [(vec![7], vec![])]);
    let (mut cx, _) = opened_as("default", 2);
    cx.simulate_click("forge-tab-settings");
    cx.run_until_parked();
    assert!(
        matches!(
            cx.find("forge-settings-grant-input"),
            Some(wire::Node::Field {
                on_submit: None,
                ..
            })
        ),
        "a reader's Enter grants nothing"
    );
}

#[test]
fn the_definition_card_stays_where_the_pointer_came_onto_its_name() {
    let (mut cx, view) = opened("default");
    let pointed = |x: f32, word: std::ops::Range<usize>| crate::editor::Pointed {
        line: 3,
        word,
        at: (x, 10.),
    };
    let editor = view.read(|forge| forge.editor_here().cloned());
    let editor = editor.expect("project's editor");
    let mut onto = |x: f32, word: std::ops::Range<usize>| {
        cx.update(&editor, |editor, _, cx| {
            editor.point(Some(pointed(x, word)), cx);
            editor.pointed.clone()
        })
    };
    assert_eq!(onto(4., 2..6), Some(pointed(4., 2..6)));
    assert_eq!(onto(40., 2..6), Some(pointed(4., 2..6)));
    assert_eq!(onto(60., 8..9), Some(pointed(60., 8..9)));
}

#[test]
fn the_narrow_window_folds_the_rail_and_the_dock_into_toggles() {
    let (mut cx, _) = opened("default");
    cx.simulate_resize(720., 600.);
    cx.run_until_parked();
    assert!(cx.find("forge-toggle-rail").is_some());
    assert!(cx.find("forge-rail").is_none(), "the rail folds away");
    cx.simulate_click("forge-toggle-rail");
    cx.run_until_parked();
    assert!(cx.find("forge-rail").is_some());
}

#[test]
fn narrow_side_panes_do_not_follow_the_repositories_toggle() {
    let (mut cx, _) = opened("default");
    cx.simulate_resize(760., 800.);
    cx.run_until_parked();
    cx.simulate_click("forge-tab-code");
    cx.run_until_parked();
    assert!(
        cx.find("forge-tree").is_some(),
        "no file open: the tree is the screen"
    );
    cx.simulate_click("forge-tree-README.md");
    cx.run_until_parked();
    assert!(
        cx.find("forge-tree").is_none(),
        "a file open takes the tree's place"
    );
    cx.simulate_click("forge-toggle-rail");
    cx.run_until_parked();
    assert!(cx.find("forge-rail").is_some(), "the rail unfolds");
    assert!(
        cx.find("forge-tree").is_none(),
        "the tree does not follow the rail"
    );
    cx.simulate_click("forge-editor-tab-close-0");
    cx.run_until_parked();
    assert!(
        cx.find("forge-tree").is_some(),
        "the file closed: the tree is back"
    );

    let (mut cx, _) = change_screen("default", ChangeTab::Files);
    cx.simulate_resize(760., 800.);
    cx.run_until_parked();
    assert!(cx.find("forge-rail").is_none());
    assert!(
        cx.find("forge-file-tree").is_some(),
        "the file list stays beside the diff"
    );
}

#[test]
fn about_left_open_does_not_lay_a_change_s_details_over_it() {
    let (mut cx, _) = opened("default");
    cx.simulate_resize(760., 800.);
    cx.run_until_parked();
    cx.simulate_click("forge-dock-about");
    cx.run_until_parked();
    assert!(cx.find("forge-about").is_some());
    cx.simulate_click("forge-tab-changes");
    cx.run_until_parked();
    cx.simulate_click("forge-change-1");
    cx.run_until_parked();
    assert!(cx.find("forge-details-over").is_none(), "{:?}", cx.texts());
}

#[test]
fn the_repositories_keep_their_table_at_the_width_a_window_opens() {
    let (mut cx, _) = booted("default");
    let column = |cx: &TestAppContext| cx.style("forge-repo-project-activity-cell").size.width;
    for width in [640., 768.] {
        cx.simulate_resize(width, 600.);
        cx.run_until_parked();
        assert!(
            cx.find("forge-repos-columns").is_some(),
            "header at {width}"
        );
        assert!(column(&cx).is_some(), "activity column at {width}");
        assert!(cx.find("forge-narrow-bar").is_none(), "bar at {width}");
    }
    cx.simulate_resize(560., 600.);
    cx.run_until_parked();
    assert!(cx.find("forge-repos-columns").is_none());
    assert!(
        column(&cx).is_none(),
        "a wrapped fact is as wide as it reads"
    );
    let Reply::RepoCards { page, .. } = reply("repo-cards") else {
        panic!("the repo cards fixture")
    };
    for card in &page.items {
        let branches = view::design::plural(card.branches, "branch", "branches");
        assert!(cx.has_text(&branches), "{branches}: {:?}", cx.texts());
    }
}

#[test]
fn the_rail_is_a_list_box_whose_enter_opens_the_active_repository() {
    let (mut cx, view) = opened("default");
    let rail = cx.interactivity("forge-rail-list");
    assert_eq!(rail.role, Some(view::Role::ListBox));
    assert!(rail.focusable && rail.tab_stop == Some(true));
    let project = cx.interactivity("forge-rail-repo-project");
    assert_eq!(project.role, Some(view::Role::ListBoxOption));
    assert!(!project.focusable && project.aria.active_descendant);
    assert_eq!(project.aria.selected, Some(true));
    let rows: Vec<String> = cx
        .find("forge-rail-list")
        .expect("the rail")
        .children()
        .iter()
        .filter_map(|row| row.key().map(str::to_owned))
        .collect();
    cx.simulate_focus("forge-rail-list");
    cx.simulate_key_down("forge-rail-list", "end");
    let last = rows.last().expect("a repository");
    assert!(cx.interactivity(last).aria.active_descendant);
    cx.update(&view, |forge, _, cx| forge.open_repos(cx));
    cx.run_until_parked();
    assert!(
        cx.find("forge-rail-list").is_none(),
        "the list screen has no rail"
    );
    cx.simulate_click("forge-repo-project-open");
    cx.run_until_parked();
    cx.simulate_focus("forge-rail-list");
    cx.simulate_key_down("forge-rail-list", "home");
    cx.simulate_key_down("forge-rail-list", "enter");
    cx.run_until_parked();
    let name = rows[0].trim_start_matches("forge-rail-repo-");
    view.read(|forge| assert_eq!(forge.nav().repo.as_deref(), Some(name)));
}

#[test]
fn a_walk_of_the_repositories_ends_with_a_move() {
    let (mut cx, view) = booted("default");
    let lit = |cx: &TestAppContext| lit_rows(cx, "forge-repos-list", Role::Row);
    cx.simulate_focus("forge-repos-list");
    cx.simulate_key_down("forge-repos-list", "right");
    assert_eq!(lit(&cx).len(), 1, "the arrows light the row they walk");
    cx.simulate_click("forge-repo-project-open");
    cx.run_until_parked();
    cx.update(&view, |forge, _, cx| forge.open_repos(cx));
    cx.run_until_parked();
    assert_eq!(lit(&cx), Vec::<String>::new(), "back at rest");
}

#[test]
fn a_snapshot_restores_the_same_screen_without_replaying_events() {
    let (mut cx, view) = opened("default");
    cx.simulate_click("forge-tab-changes");
    cx.run_until_parked();
    cx.simulate_click("forge-change-1");
    cx.run_until_parked();
    cx.update(&view, |forge, _, cx| {
        forge.open_change_tab(ChangeTab::Files, cx);
        forge.toggle_viewed(b"src/lib.rs", cx);
    });
    cx.run_until_parked();
    let snapshot = cx.snapshot().unwrap();

    let mut restored = TestAppContext::new();
    configure(&mut restored, "default");
    let view = restored.restore::<Forge>(&snapshot).unwrap();
    restored.run_until_parked();
    view.read(|forge| {
        assert_eq!(forge.nav().repo.as_deref(), Some("project"));
        assert_eq!(forge.nav().change, Some(1));
        assert_eq!(forge.nav().change_tab, ChangeTab::Files);
        assert!(forge.viewed.contains("project#1:src/lib.rs"));
    });
    assert!(
        !restored.host().requests::<Ask>().is_empty(),
        "a restored view reads again"
    );
}

#[test]
fn judgment_is_its_own_query_keyed_by_the_readers_account() {
    let (mut cx, view) = opened("judgment");
    cx.simulate_click("forge-tab-changes");
    cx.run_until_parked();
    cx.simulate_click("forge-filter-judgment");
    cx.run_until_parked();
    view.read(|forge| assert_eq!(forge.filter, Filter::Judgment));
    assert!(
        cx.host()
            .requests::<Ask>()
            .iter()
            .any(|query| matches!(query, Query::ReviewRequests { principal, .. } if *principal == forge::Principal::Account(2))),
        "the reader is their account, from the session"
    );
    assert!(cx.has_text("Review requested"), "{:?}", cx.texts());
}

#[test]
fn an_empty_judgment_says_nothing_waits_on_you() {
    let (mut cx, _) = opened("judgment-empty");
    cx.simulate_click("forge-tab-changes");
    cx.run_until_parked();
    cx.simulate_click("forge-filter-judgment");
    cx.run_until_parked();
    assert!(cx.has_text("Nothing waits on you"), "{:?}", cx.texts());
}

pub(crate) fn change_screen(mode: &'static str, tab: ChangeTab) -> (TestAppContext, Entity<Forge>) {
    change_screen_as(mode, tab, 2)
}

pub(crate) fn change_screen_as(
    mode: &'static str,
    tab: ChangeTab,
    account: u64,
) -> (TestAppContext, Entity<Forge>) {
    let (mut cx, view) = opened_as(mode, account);
    cx.simulate_click("forge-tab-changes");
    cx.run_until_parked();
    cx.simulate_click("forge-change-1");
    cx.run_until_parked();
    cx.simulate_click(&format!("forge-change-tab-{}", tab.slug()));
    cx.run_until_parked();
    (cx, view)
}

#[path = "change_tests.rs"]
mod change_tests;

#[path = "line_tests.rs"]
mod line_tests;

#[path = "press_tests.rs"]
mod press_tests;

#[path = "screen_tests.rs"]
mod screen_tests;

#[path = "log_tests.rs"]
mod log_tests;

#[path = "phone_tests.rs"]
mod phone_tests;

#[path = "amend_tests.rs"]
mod amend_tests;

#[path = "narrow_tests.rs"]
mod narrow_tests;

#[path = "unseen_tests.rs"]
mod unseen_tests;

#[path = "policies_tests.rs"]
mod policies_tests;

#[path = "faces_tests.rs"]
mod faces_tests;

#[path = "ci_tests.rs"]
mod ci_tests;

#[path = "card_tests.rs"]
mod card_tests;

#[path = "link_tests.rs"]
mod link_tests;

#[path = "landing_tests.rs"]
mod landing_tests;

#[path = "apart_tests.rs"]
mod apart_tests;

#[path = "stands_tests.rs"]
mod stands_tests;

#[path = "via_tests.rs"]
mod via_tests;

#[path = "two_writers.rs"]
mod two_writers;

#[test]
fn copy_puts_the_address_on_the_clipboard_without_opening_the_repository() {
    let (mut cx, view) = booted("default");
    let copied = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let seen = copied.clone();
    cx.host()
        .handle::<view::methods::ClipboardWrite>(move |text| {
            *seen.borrow_mut() = text;
            Ok(())
        });
    cx.simulate_click("forge-repo-project-copy");
    cx.run_until_parked();
    assert_eq!(
        *copied.borrow(),
        "duck://testnet-0a1b2c3d/@ducktape-industries/forge/project"
    );
    assert_eq!(cx.answers(), [(1, "Copied")]);
    view.read(|forge| assert!(forge.nav.repo.is_none(), "copy is not open"));
}

#[test]
fn a_repositorys_copy_is_seen_before_the_mouse_is_over_its_row() {
    let (cx, _) = booted("default");
    assert_eq!(cx.style("forge-repo-project-copy").visibility, None);
}

#[test]
fn the_small_press_targets_are_at_least_24_px_each_way() {
    let at_least_24 = |cx: &TestAppContext, key: &str| {
        let floor = &cx.style(key).min_size;
        let (width, height) = (pixels(floor.width), pixels(floor.height));
        assert!(
            width >= Some(24.) && height >= Some(24.),
            "{key}: {width:?} × {height:?}"
        );
    };
    let (cx, _) = booted("default");
    for key in ["forge-repo-project-copy", "forge-repo-project-activity"] {
        at_least_24(&cx, key);
    }
    let (cx, _) = opened("default");
    at_least_24(&cx, "forge-repo-activity");
}

pub(crate) fn pixels(length: Option<impl std::fmt::Display>) -> Option<f32> {
    let length = length?.to_string();
    match length.strip_suffix("rem") {
        Some(rems) => Some(rems.parse::<f32>().ok()? * view::design::ROOT as f32),
        None => length.strip_suffix("px")?.parse().ok(),
    }
}

pub(crate) fn control(cx: &TestAppContext, key: &str) -> wire::ContainerNode {
    match cx.find(key) {
        Some(wire::Node::Container(node)) => node.clone(),
        other => panic!("{key} is no container: {other:?}"),
    }
}

pub(crate) fn holds(node: &wire::Node, key: &str) -> bool {
    node.children()
        .iter()
        .any(|child| child.key() == Some(key) || holds(child, key))
}

#[test]
fn a_repository_row_is_a_grid_row_whose_press_is_a_button_beside_its_controls() {
    let (cx, _view) = booted("default");
    let row = control(&cx, "forge-repo-project");
    assert_eq!(
        row.interactivity.as_ref().unwrap().role,
        Some(view::Role::Row)
    );
    assert!(
        !row.interactivity.as_ref().unwrap().focusable
            && row.interactivity.as_ref().unwrap().on_click.is_none()
    );
    let open = control(&cx, "forge-repo-project-open");
    assert_eq!(
        open.interactivity.as_ref().unwrap().role,
        Some(view::Role::Button)
    );
    assert!(
        !open.interactivity.as_ref().unwrap().focusable
            && open.interactivity.as_ref().unwrap().on_click.is_some()
    );
    assert!(open.interactivity.as_ref().unwrap().aria.active_descendant);
    let open = wire::Node::Container(open);
    for sibling in ["forge-repo-project-copy", "forge-repo-project-activity"] {
        assert!(!holds(&open, sibling), "{sibling} is inside the press");
    }
}

#[test]
fn the_repositories_grid_walks_cells_and_enter_presses_the_active_one() {
    let (mut cx, view) = booted("default");
    cx.simulate_resize(1000., 600.);
    cx.run_until_parked();
    let copied = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let seen = copied.clone();
    cx.host()
        .handle::<view::methods::ClipboardWrite>(move |text| {
            *seen.borrow_mut() = text;
            Ok(())
        });
    let grid = cx.interactivity("forge-repos-list");
    assert_eq!(grid.role, Some(view::Role::Grid));
    assert!(grid.focusable && grid.tab_stop == Some(true));
    let rows: Vec<String> = cx
        .find("forge-repos-list")
        .expect("the grid")
        .children()
        .iter()
        .filter(|node| {
            node.interactivity()
                .is_some_and(|row| row.role == Some(view::Role::Row))
        })
        .filter_map(|node| node.key().map(str::to_owned))
        .filter(|key| key != "forge-repos-columns")
        .collect();
    assert!(!rows.is_empty(), "{:?}", cx.texts());
    let header = cx.interactivity("forge-repos-columns");
    assert_eq!(header.role, Some(view::Role::Row));
    assert_eq!(
        cx.interactivity("forge-repos-column-name").role,
        Some(view::Role::ColumnHeader)
    );
    let at = usize::from(rows.len() > 1);
    cx.simulate_focus("forge-repos-list");
    if at == 1 {
        cx.simulate_key_down("forge-repos-list", "down");
    }
    let name = rows[at].trim_start_matches("forge-repo-").to_owned();
    assert!(
        cx.interactivity(&format!("forge-repo-{name}-open"))
            .aria
            .active_descendant
    );
    cx.simulate_key_down("forge-repos-list", "right");
    let copy = cx.interactivity(&format!("forge-repo-{name}-copy"));
    assert!(copy.aria.active_descendant && !copy.focusable);
    assert!(
        !cx.interactivity(&format!("forge-repo-{name}-open"))
            .aria
            .active_descendant
    );
    cx.simulate_key_down("forge-repos-list", "enter");
    cx.run_until_parked();
    assert_eq!(
        *copied.borrow(),
        format!("duck://testnet-0a1b2c3d/@ducktape-industries/forge/{name}")
    );
    assert_eq!(cx.answers(), [(1, "Copied")]);
    view.read(|forge| assert!(forge.nav.repo.is_none(), "copy is not open"));
    cx.simulate_key_down("forge-repos-list", "right");
    assert!(
        cx.interactivity(&format!("forge-repo-{name}-activity"))
            .aria
            .active_descendant
    );
    cx.simulate_key_down("forge-repos-list", "enter");
    cx.run_until_parked();
    assert_eq!(cx.host().visited(view::methods::LinkPlace::Here).len(), 1);
    cx.simulate_key_down("forge-repos-list", "home");
    cx.simulate_key_down("forge-repos-list", "enter");
    cx.run_until_parked();
    view.read(|forge| assert_eq!(forge.nav().repo.as_deref(), Some(name.as_str())));
}

#[test]
fn the_ref_menu_takes_the_keys_on_open_and_gives_them_back() {
    use wire::keyboard::{Key, Named};
    let (mut cx, view) = opened("default");
    let focused = |cx: &TestAppContext| -> Vec<String> {
        cx.host()
            .requests::<view::methods::HostWidget>()
            .iter()
            .filter_map(|command| match command {
                wire::WidgetCommand::Focus { target } => target.last().and_then(|id| match id {
                    wire::ElementIdWire::Name(name) => Some(name.to_string()),
                    _ => None,
                }),
                _ => None,
            })
            .collect()
    };
    cx.simulate_click("forge-ref-picker");
    cx.run_until_parked();
    assert_eq!(
        focused(&cx).last().map(String::as_str),
        Some("forge-ref-picker-filter")
    );
    let Some(wire::Node::Field { claims, .. }) = cx.find("forge-ref-picker-filter") else {
        panic!("the filter box");
    };
    let claimed: Vec<&Key> = claims.iter().map(|claim| &claim.key).collect();
    for key in [Named::ArrowUp, Named::ArrowDown, Named::Escape] {
        assert!(claimed.contains(&&Key::Named(key)), "{key:?}");
    }
    assert!(
        !claimed.contains(&&Key::Named(Named::Enter)),
        "Enter submits"
    );
    let menu = cx.interactivity("forge-ref-picker-menu");
    assert_eq!(menu.role, Some(view::Role::Menu));
    assert!(menu.focusable && menu.on_key_down.is_some());
    assert!(
        cx.find("forge-menu-overlay").is_some(),
        "the menu floats in the overlay"
    );
    let items: Vec<String> = {
        let mut items = Vec::new();
        fn gather(node: &wire::Node, items: &mut Vec<String>) {
            if node
                .interactivity()
                .is_some_and(|item| item.role == Some(view::Role::MenuItemRadio))
            {
                items.push(node.key().unwrap_or_default().to_owned());
            }
            node.children()
                .iter()
                .for_each(|child| gather(child, items));
        }
        gather(
            cx.find("forge-ref-picker-menu").expect("the menu"),
            &mut items,
        );
        items
    };
    assert!(items.len() >= 2, "{items:?}");
    assert_eq!(items[0], "forge-ref-refs/heads/main", "the default first");
    assert!(cx.interactivity(&items[0]).aria.active_descendant);
    assert!(!cx.interactivity(&items[0]).focusable);
    cx.simulate_field_key("forge-ref-picker-filter", "escape");
    cx.run_until_parked();
    assert!(cx.find("forge-ref-picker-menu").is_none());
    assert_eq!(
        focused(&cx).last().map(String::as_str),
        Some("forge-ref-picker")
    );
    cx.simulate_click("forge-ref-picker");
    cx.run_until_parked();
    cx.simulate_field_key("forge-ref-picker-filter", "down");
    cx.run_until_parked();
    assert!(cx.interactivity(&items[1]).aria.active_descendant);
    cx.simulate_submit("forge-ref-picker-filter");
    cx.run_until_parked();
    let picked = items[1].trim_start_matches("forge-ref-").to_owned();
    view.read(|forge| {
        assert_eq!(forge.nav().rev.as_deref(), Some(picked.as_bytes()));
        assert_eq!(forge.menu(), None);
    });
    assert_eq!(
        focused(&cx).last().map(String::as_str),
        Some("forge-ref-picker")
    );
    cx.simulate_click("forge-ref-picker");
    cx.run_until_parked();
    assert!(cx.interactivity(&items[1]).aria.active_descendant);
    cx.simulate_focus("forge-ref-picker-menu");
    cx.simulate_key_down("forge-ref-picker-menu", "up");
    cx.simulate_key_down("forge-ref-picker-menu", "enter");
    cx.run_until_parked();
    view.read(|forge| {
        assert_eq!(
            forge.nav().rev.as_deref(),
            Some(b"refs/heads/main".as_slice())
        );
        assert_eq!(forge.menu(), None);
    });
}

#[test]
fn escape_in_a_menu_closes_it_once() {
    let (mut cx, _view) = opened("default");
    let back_to_picker = |cx: &TestAppContext| -> usize {
        cx.host()
            .requests::<view::methods::HostWidget>()
            .iter()
            .filter(|command| {
                matches!(command, wire::WidgetCommand::Focus { target }
                    if target.last() == Some(&wire::ElementIdWire::Name("forge-ref-picker".into())))
            })
            .count()
    };
    for list in [false, true] {
        cx.simulate_click("forge-ref-picker");
        cx.run_until_parked();
        let before = back_to_picker(&cx);
        match list {
            false => cx.simulate_field_key("forge-ref-picker-filter", "escape"),
            true => {
                cx.simulate_focus("forge-ref-picker-menu");
                cx.simulate_key_down("forge-ref-picker-menu", "escape");
            }
        }
        cx.run_until_parked();
        assert!(cx.find("forge-ref-picker-menu").is_none());
        assert_eq!(back_to_picker(&cx) - before, 1, "closed once");
    }
}

#[test]
fn a_dropdown_leaves_the_window_where_it_was() {
    fn paths(
        node: &wire::Node,
        above: &mut Vec<wire::ElementIdWire>,
        out: &mut Vec<Vec<wire::ElementIdWire>>,
    ) {
        let id = node.identity().cloned();
        if let Some(id) = &id {
            above.push(id.clone());
            out.push(above.clone());
        }
        node.children()
            .iter()
            .for_each(|child| paths(child, above, out));
        if id.is_some() {
            above.pop();
        }
    }
    let window = |cx: &TestAppContext| {
        let mut out = Vec::new();
        paths(cx.root(), &mut Vec::new(), &mut out);
        let named = |name: &str| wire::ElementIdWire::Name(name.into());
        let marks = [named("folded"), named("unfolded")];
        out.retain(|path| path.contains(&named("forge")));
        out.retain(|path| !marks.iter().any(|mark| path.contains(mark)));
        out
    };
    let (mut cx, _view) = opened("default");
    let closed = window(&cx);
    cx.simulate_click("forge-ref-picker");
    cx.run_until_parked();
    assert!(
        cx.find("forge-ref-picker-menu").is_some(),
        "the menu is open"
    );
    assert_eq!(window(&cx), closed);
    cx.simulate_field_key("forge-ref-picker-filter", "escape");
    cx.run_until_parked();
    assert!(
        cx.find("forge-ref-picker-menu").is_none(),
        "the menu is closed"
    );
    assert_eq!(window(&cx), closed);
}

#[test]
fn the_tree_claims_a_row_on_entry_and_end_reaches_the_last() {
    let (mut cx, view) = opened("default");
    cx.simulate_click("forge-ref-picker");
    cx.run_until_parked();
    cx.simulate_click("forge-ref-refs/heads/clean");
    cx.simulate_click("forge-tab-code");
    cx.run_until_parked();
    let tree = cx.interactivity("forge-tree-rows");
    assert_eq!(tree.role, Some(view::Role::Tree));
    assert!(tree.focusable && tree.tab_stop == Some(true));
    let rows = view.read(|forge| forge.tree_rows());
    let first = format!("forge-tree-{}", path_of(&rows[0].path));
    let last = format!("forge-tree-{}", path_of(&rows[rows.len() - 1].path));
    view.read(|forge| assert_eq!(forge.nav().cursor, None));
    assert!(cx.interactivity(&first).aria.active_descendant);
    cx.simulate_focus("forge-tree-rows");
    cx.simulate_key_down("forge-tree-rows", "end");
    cx.run_until_parked();
    view.read(|forge| {
        assert_eq!(
            forge.nav().cursor.as_deref(),
            Some(rows[rows.len() - 1].path.as_slice())
        )
    });
    assert!(cx.interactivity(&last).aria.active_descendant);
    assert!(!cx.interactivity(&first).aria.active_descendant);
    cx.simulate_key_down("forge-tree-rows", "home");
    cx.run_until_parked();
    assert!(cx.interactivity(&first).aria.active_descendant);
}

#[test]
fn no_tree_row_is_lit_until_the_arrows_walk_it() {
    let (mut cx, _) = opened("default");
    cx.simulate_click("forge-tab-code");
    cx.run_until_parked();
    let lit = |cx: &TestAppContext| lit_rows(cx, "forge-tree-rows", Role::TreeItem);
    assert_eq!(lit(&cx), Vec::<String>::new(), "at rest");
    cx.simulate_click("forge-tree-src");
    cx.run_until_parked();
    assert_eq!(lit(&cx), Vec::<String>::new(), "after a press on a folder");
    cx.simulate_focus("forge-tree-rows");
    cx.simulate_key_down("forge-tree-rows", "down");
    assert_eq!(lit(&cx).len(), 1, "the arrows lit the row they walked to");
}

#[test]
fn the_keys_go_on_from_the_tree_row_pressed() {
    use crate::tree::Key;
    let (mut cx, view) = opened("default");
    cx.simulate_click("forge-tab-code");
    cx.run_until_parked();
    let press = |cx: &mut TestAppContext, key| {
        cx.update(&view, |forge, _, cx| forge.tree_key(key, cx));
        cx.run_until_parked();
    };
    press(&mut cx, Key::End);
    cx.simulate_click("forge-tree-src");
    cx.run_until_parked();
    press(&mut cx, Key::Down);
    let cursor = view.read(|forge| forge.nav().cursor.clone().map(|path| path_of(&path)));
    assert!(
        cursor
            .as_deref()
            .is_some_and(|path| path.starts_with("src/")),
        "{cursor:?}"
    );
}

#[test]
fn a_forge_link_opens_its_repository() {
    let mut cx = TestAppContext::new();
    configure(&mut cx, "default");
    let props = cx.host().stream::<HostSession>();
    let routes = cx.host().stream::<view::methods::HostRoute>();
    let view = cx.open::<Forge>();
    cx.run_until_parked();
    props.send(seat(b"", None));
    cx.run_until_parked();
    routes.send("project".into());
    cx.run_until_parked();
    view.read(|forge| assert_eq!(forge.nav().repo.as_deref(), Some("project")));
    routes.send("project/1".into());
    cx.run_until_parked();
    view.read(|forge| {
        assert_eq!(
            (forge.nav().repo.as_deref(), forge.nav().change),
            (Some("project"), Some(1))
        )
    });
    routes.send("project/src/lib.rs".into());
    cx.run_until_parked();
    view.read(|forge| {
        let open = forge.nav().blob.as_ref().map(|(path, _)| path.clone());
        assert_eq!(
            (forge.nav().tab, open),
            (RepoTab::Code, Some(b"src/lib.rs".to_vec()))
        )
    });
    routes.send(String::new());
    cx.run_until_parked();
    view.read(|forge| assert!(forge.nav().repo.is_none()));
}

#[test]
fn the_commit_list_is_a_list_box_whose_enter_opens_the_active_commit() {
    let (mut cx, view) = opened("default");
    cx.simulate_click("forge-tab-commits");
    cx.run_until_parked();
    let list = cx.interactivity("forge-log-list");
    assert_eq!(list.role, Some(view::Role::ListBox));
    assert!(list.focusable && list.tab_stop == Some(true));
    let first = cx.interactivity("forge-commit-26607f522099476177a45a8058a93108fba5a84d");
    assert_eq!(first.role, Some(view::Role::ListBoxOption));
    assert!(!first.focusable && first.aria.active_descendant);
    cx.simulate_focus("forge-log-list");
    cx.simulate_key_down("forge-log-list", "down");
    let second: String = cx
        .find("forge-log")
        .expect("the log")
        .children()
        .iter()
        .filter_map(|row| row.key())
        .nth(1)
        .expect("a second commit")
        .to_owned();
    assert!(cx.interactivity(&second).aria.active_descendant);
    cx.simulate_key_down("forge-log-list", "enter");
    cx.run_until_parked();
    let oid = second.trim_start_matches("forge-commit-").to_owned();
    view.read(|forge| assert_eq!(forge.nav().commit.as_deref(), Some(oid.as_str())));
}

fn lit_rows(cx: &TestAppContext, root: &str, role: Role) -> Vec<String> {
    fn walk(cx: &TestAppContext, node: &wire::Node, role: Role, out: &mut Vec<String>) {
        if let Some(key) = node.key()
            && node.interactivity().is_some_and(|it| it.role == Some(role))
            && node.style().is_some()
            && cx.style(key).background.is_some()
        {
            out.push(key.to_owned());
        }
        for child in node.children() {
            walk(cx, child, role, out);
        }
    }
    let mut out = Vec::new();
    walk(cx, cx.node(root), role, &mut out);
    out
}

#[test]
fn no_list_row_is_lit_until_the_arrows_walk_it() {
    let (cx, _) = booted("default");
    assert_eq!(
        lit_rows(&cx, "forge-repos-list", Role::Row),
        Vec::<String>::new(),
        "the repositories at rest"
    );
    let (mut cx, _) = opened("default");
    cx.simulate_click("forge-tab-commits");
    cx.run_until_parked();
    let rows = |cx: &TestAppContext| lit_rows(cx, "forge-log-list", Role::ListBoxOption);
    assert_eq!(rows(&cx), Vec::<String>::new(), "the commits at rest");
    cx.simulate_focus("forge-log-list");
    cx.simulate_key_down("forge-log-list", "down");
    let lit = rows(&cx);
    assert_eq!(lit.len(), 1, "{lit:?}");
}

fn list_box<'a>(cx: &'a TestAppContext, id: &str) -> &'a view::StyleRefinement {
    assert!(
        matches!(cx.find(id), Some(wire::Node::Container(_))),
        "no list {id}"
    );
    cx.style(id)
}

#[test]
fn the_commit_list_leaves_the_scrolling_and_the_gutter_to_its_rows() {
    let (mut cx, _) = opened("default");
    cx.simulate_click("forge-tab-commits");
    cx.run_until_parked();
    let list = list_box(&cx, "forge-log-list");
    assert_eq!((list.overflow.y, list.padding.right), (None, None));
    assert!(
        matches!(cx.find("forge-log"), Some(wire::Node::UniformList { .. })),
        "the commits are a virtual list"
    );
    let rows = cx.style("forge-log");
    assert_eq!(rows.padding.right, None, "the gutter is the host's");
}

#[test]
fn an_arrow_on_the_commit_list_scrolls_its_rows_to_the_commit_moved_to() {
    let (mut cx, _) = opened("default");
    cx.simulate_click("forge-tab-commits");
    cx.run_until_parked();
    cx.simulate_focus("forge-log-list");
    cx.simulate_key_down("forge-log-list", "down");
    let Some(wire::Node::UniformList { scroll_request, .. }) = cx.find("forge-log") else {
        panic!("the commits are a virtual list");
    };
    assert_eq!(scroll_request.map(|request| request.index), Some(1));
}

#[test]
fn the_change_list_leaves_the_scrolling_to_its_rows() {
    let (mut cx, _) = opened("many-changes");
    cx.simulate_click("forge-tab-changes");
    cx.run_until_parked();
    let list = list_box(&cx, "forge-changes-list");
    assert_eq!(list.overflow.y, None);
    cx.simulate_focus("forge-changes-list");
    cx.simulate_key_down("forge-changes-list", "down");
    let Some(wire::Node::UniformList { scroll_request, .. }) = cx.find("forge-changes-rows") else {
        panic!("the changes are a virtual list");
    };
    assert_eq!(scroll_request.map(|request| request.index), Some(1));
}

#[test]
fn a_long_change_list_draws_the_changes_on_screen_and_opens_one_by_keyboard() {
    let (mut cx, view) = opened("many-changes");
    cx.simulate_click("forge-tab-changes");
    cx.run_until_parked();
    let Some(wire::Node::UniformList {
        count, children, ..
    }) = cx.find("forge-changes-rows")
    else {
        panic!("the changes are a virtual list");
    };
    assert_eq!(*count, ROWS + 1, "a page of changes, and that more come");
    assert!(
        children.len() < 64,
        "{} of 300 changes drawn",
        children.len()
    );
    assert!(
        cx.style("forge-change-300").size.width.is_some(),
        "a row is as wide as the list: its counts on the right, its rule across"
    );
    cx.simulate_focus("forge-changes-list");
    for _ in 0..50 {
        cx.simulate_key_down("forge-changes-list", "down");
    }
    cx.run_until_parked();
    cx.simulate_viewport(12);
    assert!(
        cx.interactivity("forge-change-250").aria.active_descendant,
        "the change walked to is drawn and claimed"
    );
    cx.simulate_key_down("forge-changes-list", "enter");
    cx.run_until_parked();
    view.read(|forge| assert_eq!(forge.nav().change, Some(250)));
}

#[test]
fn the_repositories_are_read_a_screen_at_a_time_and_a_press_reads_on() {
    let (mut cx, view) = booted("many-cards");
    cx.run_until_parked();
    let read = |view: &Entity<Forge>| {
        view.read(|forge| forge.cards[&crate::sync::repos_query()].rows().len())
    };
    assert_eq!(read(&view), 50);
    cx.simulate_click("forge-repos-more");
    cx.run_until_parked();
    assert_eq!(read(&view), 100);
}

#[test]
fn a_long_change_list_is_read_a_page_at_a_time_as_its_end_comes_into_view() {
    let (mut cx, _) = opened("many-changes");
    cx.simulate_click("forge-tab-changes");
    cx.run_until_parked();
    let count = |cx: &TestAppContext| match cx.find("forge-changes-rows") {
        Some(wire::Node::UniformList { count, .. }) => *count,
        _ => panic!("the changes are a virtual list"),
    };
    assert_eq!(count(&cx), ROWS + 1);
    cx.simulate_range("forge-changes-rows", 85..ROWS + 1);
    cx.run_until_parked();
    assert_eq!(
        count(&cx),
        2 * ROWS + 1,
        "the next page, and that more come"
    );
}

#[test]
fn a_title_searched_is_found_past_the_changes_read() {
    let (mut cx, _) = opened("many-changes");
    cx.simulate_click("forge-tab-changes");
    cx.run_until_parked();
    assert!(cx.find("forge-change-7").is_none());
    cx.simulate_input("forge-changes-search", "(7)");
    cx.run_until_parked();
    assert!(cx.find("forge-change-7").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_repository_opens_without_reading_its_refs_or_its_changes() {
    let (cx, _) = opened("many-refs");
    let asked = cx.host().requests::<Ask>();
    let count = |kind: fn(&Query) -> bool| asked.iter().filter(|query| kind(query)).count();
    let listings = count(|query| {
        let changes = matches!(query, Query::Changes { .. } | Query::ChangesListed { .. });
        let refs = matches!(query, Query::Refs { .. } | Query::RefsUnder { .. });
        changes | refs
    });
    assert_eq!(listings, 0, "{asked:?}");
    assert_eq!(count(|query| matches!(query, Query::RepoCard { .. })), 1);
}

#[test]
fn the_ref_list_leaves_the_scrolling_to_its_rows() {
    let (mut cx, _) = opened("default");
    cx.simulate_click("forge-tab-refs");
    cx.run_until_parked();
    let grid = list_box(&cx, "forge-refs-list");
    assert_eq!(grid.overflow.y, None);
    assert!(
        matches!(
            cx.find("forge-refs-rows"),
            Some(wire::Node::UniformList { .. })
        ),
        "the refs are a virtual list"
    );
    cx.simulate_focus("forge-refs-list");
    cx.simulate_key_down("forge-refs-list", "down");
    let Some(wire::Node::UniformList { scroll_request, .. }) = cx.find("forge-refs-rows") else {
        panic!("the refs are a virtual list");
    };
    assert_eq!(scroll_request.map(|request| request.index), Some(1));
}

#[test]
fn a_long_ref_list_draws_the_refs_on_screen_and_picks_one_by_keyboard() {
    let (mut cx, view) = opened("many-refs");
    cx.simulate_click("forge-tab-refs");
    cx.run_until_parked();
    assert_eq!(refs_read(&view), ROWS, "a page of 126 refs is read");
    let drawn = ref_rows(&cx).len();
    assert!(drawn > 0 && drawn < 64, "{drawn} refs drawn");
    cx.simulate_focus("forge-refs-list");
    for _ in 0..90 {
        cx.simulate_key_down("forge-refs-list", "down");
    }
    cx.run_until_parked();
    cx.simulate_viewport(20);
    let name = view.read(|forge| forge.refs[&forge.refs_query()].rows()[90].name.clone());
    let named = String::from_utf8_lossy(&name);
    assert!(
        cx.interactivity(&format!("forge-ref-row-{named}-open"))
            .aria
            .active_descendant,
        "the ref walked to is drawn and claimed"
    );
    cx.simulate_key_down("forge-refs-list", "enter");
    cx.run_until_parked();
    view.read(|forge| assert_eq!(forge.head_name(), name));
    assert!(ref_rows(&cx).len() < 64);
}

fn refs_read(view: &Entity<Forge>) -> usize {
    view.read(|forge| forge.refs[&forge.refs_query()].rows().len())
}

fn ref_rows(cx: &TestAppContext) -> Vec<String> {
    cx.find("forge-refs-rows")
        .expect("the refs")
        .children()
        .iter()
        .filter_map(|slot| slot.children().first()?.key().map(str::to_owned))
        .filter(|key| key.starts_with("forge-ref-row-"))
        .collect()
}

#[test]
fn the_change_list_is_a_list_box_whose_enter_opens_the_active_change() {
    let (mut cx, view) = opened("default");
    cx.simulate_click("forge-tab-changes");
    cx.run_until_parked();
    let list = cx.interactivity("forge-changes-list");
    assert_eq!(list.role, Some(view::Role::ListBox));
    assert!(list.focusable && list.tab_stop == Some(true));
    let row = cx.interactivity("forge-change-1");
    assert_eq!(row.role, Some(view::Role::ListBoxOption));
    assert!(!row.focusable && row.aria.active_descendant);
    cx.simulate_focus("forge-changes-list");
    cx.simulate_key_down("forge-changes-list", "enter");
    cx.run_until_parked();
    view.read(|forge| assert_eq!(forge.nav().change, Some(1)));
}

#[test]
fn the_ref_list_is_a_grid_whose_right_reaches_compare() {
    let (mut cx, view) = opened("default");
    cx.simulate_click("forge-tab-refs");
    cx.run_until_parked();
    let grid = cx.interactivity("forge-refs-list");
    assert_eq!(grid.role, Some(view::Role::Grid));
    assert!(grid.focusable && grid.tab_stop == Some(true));
    let rows = ref_rows(&cx);
    assert!(
        cx.interactivity(&format!("{}-open", rows[0]))
            .aria
            .active_descendant
    );
    cx.simulate_focus("forge-refs-list");
    cx.simulate_key_down("forge-refs-list", "down");
    let branch = &rows[1];
    let named = &branch["forge-ref-row-".len()..];
    assert!(
        cx.interactivity(&format!("{branch}-open"))
            .aria
            .active_descendant
    );
    cx.simulate_key_down("forge-refs-list", "right");
    let compare = cx.interactivity(&format!("forge-compare-{named}"));
    assert!(compare.aria.active_descendant && !compare.focusable);
    cx.simulate_key_down("forge-refs-list", "enter");
    cx.run_until_parked();
    view.read(|forge| {
        let form = forge.change_form().expect("a change draft");
        assert_eq!(form.from, named.as_bytes());
    });
}

#[test]
fn a_reader_who_may_not_write_has_no_compare_cell() {
    let (mut cx, view) = seated(b"stranger", None);
    view.read(|forge| assert!(!forge.may_write()));
    cx.simulate_click("forge-tab-refs");
    cx.run_until_parked();
    let rows = ref_rows(&cx);
    cx.simulate_focus("forge-refs-list");
    cx.simulate_key_down("forge-refs-list", "down");
    cx.simulate_key_down("forge-refs-list", "right");
    let branch = &rows[1];
    let named = &branch["forge-ref-row-".len()..];
    assert!(
        cx.interactivity(&format!("{branch}-open"))
            .aria
            .active_descendant,
        "the ref stays the active cell"
    );
    let compare = cx.interactivity(&format!("forge-compare-{named}"));
    assert!(compare.aria.disabled == Some(true) && !compare.aria.active_descendant);
    cx.simulate_key_down("forge-refs-list", "enter");
    cx.run_until_parked();
    view.read(|forge| assert!(forge.forms.is_empty(), "no draft for a reader"));
}

#[test]
fn a_ref_without_compare_is_a_grid_row_of_one_cell() {
    let (mut cx, view) = opened("default");
    cx.simulate_click("forge-tab-refs");
    cx.run_until_parked();
    let rows = ref_rows(&cx);
    for named in ["refs/heads/main", "refs/tags/v1"] {
        let key = format!("forge-ref-row-{named}");
        assert_eq!(cx.interactivity(&key).role, Some(view::Role::Row), "{key}");
        assert_eq!(
            cx.interactivity(&format!("{key}-open-cell")).role,
            Some(view::Role::GridCell),
            "{key}"
        );
        assert_eq!(
            cx.interactivity(&format!("{key}-open")).role,
            Some(view::Role::Button),
            "{key}"
        );
        assert!(cx.find(&format!("forge-compare-{named}")).is_none());
    }
    assert_eq!(
        cx.interactivity("forge-ref-row-refs/heads/main-open")
            .aria
            .current,
        Some(view::accesskit::AriaCurrent::True)
    );
    let at = |named: &str| {
        rows.iter()
            .position(|key| *key == format!("forge-ref-row-{named}"))
            .unwrap_or_else(|| panic!("{named} is listed: {rows:?}"))
    };
    cx.simulate_focus("forge-refs-list");
    for _ in 0..at("refs/heads/main") {
        cx.simulate_key_down("forge-refs-list", "down");
    }
    cx.simulate_key_down("forge-refs-list", "right");
    assert!(
        cx.interactivity("forge-ref-row-refs/heads/main-open")
            .aria
            .active_descendant
    );
    for _ in at("refs/heads/main")..at("refs/tags/v1") {
        cx.simulate_key_down("forge-refs-list", "down");
    }
    cx.simulate_key_down("forge-refs-list", "enter");
    cx.run_until_parked();
    view.read(|forge| assert_eq!(forge.head_name(), b"refs/tags/v1".to_vec()));
}

#[test]
fn the_window_is_named_for_the_screen() {
    use view::methods::HostTitle;
    let (mut cx, _) = opened("default");
    assert_eq!(
        cx.host().requests::<HostTitle>(),
        ["Repositories", "project"]
    );
    cx.simulate_click("forge-tab-changes");
    cx.run_until_parked();
    cx.host().never::<Ask>();
    cx.simulate_click("forge-change-1");
    cx.run_until_parked();
    assert_eq!(
        cx.host().requests::<HostTitle>(),
        ["Repositories", "project", "project · #1"]
    );
    let (cx, _) = change_screen("default", ChangeTab::Conversation);
    assert_eq!(
        cx.host().requests::<HostTitle>(),
        [
            "Repositories",
            "project",
            "project · #1",
            "project · #1 Review this change"
        ]
    );
}

fn picker_items(cx: &TestAppContext) -> Vec<String> {
    fn gather(node: &wire::Node, items: &mut Vec<String>) {
        if node
            .interactivity()
            .is_some_and(|item| item.role == Some(view::Role::MenuItemRadio))
        {
            items.push(node.key().unwrap_or_default().to_owned());
        }
        node.children()
            .iter()
            .for_each(|child| gather(child, items));
    }
    let mut items = Vec::new();
    if let Some(menu) = cx.find("forge-ref-picker-menu") {
        gather(menu, &mut items);
    }
    items
}

#[test]
fn the_ref_picker_filters_its_branches_and_tags() {
    let (mut cx, view) = opened("default");
    cx.simulate_click("forge-ref-picker");
    cx.run_until_parked();
    let branch = |name: &str| format!("forge-ref-refs/heads/{name}");
    assert_eq!(
        picker_items(&cx),
        ["main", "clean", "conflict", "feature", "unrelated"].map(branch)
    );
    assert!(cx.has_text("Branches 5") && cx.has_text("Tags 1"));
    cx.simulate_input("forge-ref-picker-filter", "CON");
    cx.run_until_parked();
    assert_eq!(picker_items(&cx), [branch("conflict")]);
    assert!(cx.has_text("Branches") && cx.has_text("Tags"));
    cx.simulate_input("forge-ref-picker-filter", "zzz");
    cx.run_until_parked();
    assert!(picker_items(&cx).is_empty());
    assert!(cx.has_text("No branches match"), "{:?}", cx.texts());
    cx.simulate_input("forge-ref-picker-filter", "");
    cx.simulate_click("forge-ref-picker-tags");
    cx.run_until_parked();
    assert_eq!(picker_items(&cx), ["forge-ref-refs/tags/v1"]);
    let Some(wire::Node::Field { placeholder, .. }) = cx.find("forge-ref-picker-filter") else {
        panic!("the filter box");
    };
    assert_eq!(placeholder, "Filter tags");
    cx.simulate_input("forge-ref-picker-filter", "v");
    cx.simulate_submit("forge-ref-picker-filter");
    cx.run_until_parked();
    view.read(|forge| {
        assert_eq!(forge.nav().rev.as_deref(), Some(b"refs/tags/v1".as_slice()));
        assert_eq!(forge.menu(), None);
    });
    cx.simulate_click("forge-ref-picker");
    cx.run_until_parked();
    assert_eq!(picker_items(&cx), ["forge-ref-refs/tags/v1"]);
    assert_eq!(
        cx.interactivity("forge-ref-refs/tags/v1").aria.toggled,
        Some(view::Toggled::True)
    );
}

#[test]
fn the_ref_pickers_tabs_keep_their_arrows_and_a_press_goes_back_to_the_filter() {
    let (mut cx, _view) = opened("default");
    let focused = |cx: &TestAppContext| cx.focused().and_then(wire::Node::key).map(str::to_owned);
    cx.simulate_click("forge-ref-picker");
    cx.run_until_parked();
    cx.simulate_focus("forge-ref-picker-kind");
    cx.simulate_key_down("forge-ref-picker-kind", "right");
    cx.run_until_parked();
    assert_eq!(picker_items(&cx), ["forge-ref-refs/tags/v1"]);
    assert_eq!(
        focused(&cx).as_deref(),
        Some("forge-ref-picker-kind"),
        "the arrows keep the keys on the tabs"
    );
    cx.simulate_enter("forge-ref-picker-kind");
    cx.run_until_parked();
    assert_eq!(focused(&cx).as_deref(), Some("forge-ref-picker-filter"));
    cx.simulate_press("forge-ref-picker-branches");
    cx.run_until_parked();
    assert_eq!(picker_items(&cx).len(), 5);
    assert_eq!(focused(&cx).as_deref(), Some("forge-ref-picker-filter"));
}

#[test]
fn a_long_ref_list_keeps_the_picker_in_the_window() {
    use view::px;
    let rows = |cx: &TestAppContext| {
        let height = cx.style("forge-ref-picker-rows").size.height;
        let (row, inset) = (design::height::ROW as f32, design::spacing::XXS as f32 * 2.);
        (1..=12).find(|rows| height == Some(px(*rows as f32 * row + inset).into()))
    };
    let (mut cx, view) = opened("default");
    cx.simulate_click("forge-ref-picker");
    cx.run_until_parked();
    assert_eq!(rows(&cx), Some(6), "a tall window shows every ref");
    cx.simulate_click("forge-ref-refs/heads/unrelated");
    cx.simulate_resize(1180., 200.);
    cx.simulate_click("forge-ref-picker");
    cx.run_until_parked();
    let shown = rows(&cx).expect("the list is as tall as whole rows");
    assert!(
        shown < 5,
        "a short window shows fewer than the branches: {shown}"
    );
    let mut list = None;
    fn find_list<'a>(node: &'a wire::Node, list: &mut Option<&'a wire::Node>) {
        if matches!(node, wire::Node::UniformList { .. }) {
            *list = Some(node);
        }
        node.children()
            .iter()
            .for_each(|child| find_list(child, list));
    }
    find_list(cx.node("forge-ref-picker-menu"), &mut list);
    let Some(wire::Node::UniformList {
        count,
        scroll_request,
        ..
    }) = list
    else {
        panic!("the items are a virtual list");
    };
    assert_eq!(*count, 5, "every branch is in the list");
    assert_eq!(
        scroll_request
            .as_ref()
            .map(|request| (request.index, request.strategy)),
        Some((4, wire::list::UniformListScrollStrategy::Center)),
        "scrolled to unrelated, the last, with its neighbours"
    );
    view.read(|forge| assert_eq!(forge.menu_row(), 4));
}

#[test]
fn a_long_ref_name_is_cut_in_the_middle_and_whole_on_hover() {
    use crate::ui::components::{name_cell, whole_name};
    const CUT_IN_REFS: &str = "t-1603/trace-unmet-new";
    let long = "people/ada/a-rather-long-branch-name-about-the-perf-work-35";
    let (node, styles, _) = view::testing::lower::<Forge, _>(|_| {
        div()
            .id("names")
            .child(whole_name(
                name_cell(long).id("long"),
                long,
                &Theme::default(),
            ))
            .child(whole_name(
                name_cell(CUT_IN_REFS).id("cut-in-refs"),
                CUT_IN_REFS,
                &Theme::default(),
            ))
            .child(whole_name(
                name_cell("main").id("short"),
                "main",
                &Theme::default(),
            ))
    });
    let [long_cell, cut_cell, short_cell] = node.children() else {
        panic!("three cells: {node:?}");
    };
    for cut in [long_cell, cut_cell] {
        assert!(cut.interactivity().unwrap().tooltip.is_some());
    }
    assert!(
        short_cell
            .interactivity()
            .is_none_or(|it| it.tooltip.is_none())
    );
    let overflow = &styles[long_cell.style().unwrap()].text.text_overflow;
    assert!(
        format!("{overflow:?}").starts_with("Some(TruncateMiddle("),
        "{overflow:?}"
    );
}

#[test]
fn an_archived_repository_wears_its_badge_and_a_live_one_none() {
    let (cx, _) = opened("archived");
    assert!(cx.find("forge-repo-archived").is_some(), "{:?}", cx.texts());
    assert!(cx.has_text("Archived"), "{:?}", cx.texts());
    assert!(cx.has_text("project"), "a link still opens it");
    let (cx, _) = opened("default");
    assert!(cx.find("forge-repo-archived").is_none());
}

#[test]
fn the_refs_tab_reads_the_standing_of_the_branches_it_lists_in_one_ask() {
    let (mut cx, view) = opened("many-refs");
    cx.simulate_click("forge-tab-refs");
    cx.run_until_parked();
    assert_eq!(refs_read(&view), ROWS);
    let asked = cx.host().requests::<Ask>();
    let count = |kind: fn(&Query) -> bool| asked.iter().filter(|query| kind(query)).count();
    let compares = count(|query| matches!(query, Query::Compares { .. }));
    let compare = count(|query| matches!(query, Query::Compare { .. }));
    assert_eq!((compares, compare), (1, 0));
}

#[test]
fn what_is_written_of_a_change_renders_markdown_and_names_whom_it_mentions_on_both_designs() {
    const TEXT: &str = "**Review finding** with `inline`, cc <@1>\n\n```rust\nlet fixed = true;\n```\n\n| Result | State |\n| --- | --- |\n| Check | Good |";
    const REPLY: &str = "**Review finding** with `inline`, cc <@4>\n```rust\nlet fixed = true;\n```\n| Result | State |\n| --- | --- |\n| Check | Good |";
    for phone in [false, true] {
        let (mut cx, view) = booted("reviewed");
        cx.host().handle::<Ask>(|query| {
            let mut reply = answer(&query, "reviewed");
            if let Reply::Change {
                change, reviews, ..
            } = &mut reply
            {
                change.body = "Cuts the retry, cc <@9>".into();
                for review in &mut reviews.items {
                    review.draft.body = TEXT.into();
                }
            }
            Ok(reply)
        });
        cx.host()
            .handle::<ProgramQuery<messaging_trait::Asked>>(|query| {
                let mut reply = chat_answer(query);
                if let messaging_trait::Reply::Messages(page) = &mut reply {
                    for row in &mut page.items {
                        if messaging_trait::plain_text(&row.blocks) == "Reading it now" {
                            row.blocks = messaging_trait::parse_message(REPLY);
                        }
                    }
                }
                Ok(reply)
            });
        if phone {
            cx.simulate_touch(true);
            cx.simulate_resize(390., 844.);
            cx.run_until_parked();
        }
        let repo = if phone {
            "forge-repo-project"
        } else {
            "forge-repo-project-open"
        };
        cx.simulate_click(repo);
        cx.run_until_parked();
        cx.simulate_click("forge-tab-changes");
        cx.run_until_parked();
        let change = if phone {
            "forge-change-project-1"
        } else {
            "forge-change-1"
        };
        cx.simulate_click(change);
        cx.run_until_parked();
        let (reviews, reply) = view.read(|forge| {
            let (_, _, _, reviews) = forge.change().expect("loaded change");
            let reviews: Vec<_> = reviews
                .items
                .iter()
                .map(|review| ("review", "forge-review-body", review.id.to_string()))
                .collect();
            let mut rows = forge.conversation().expect("loaded replies");
            let reply = rows
                .find(|row| row.blocks == messaging_trait::parse_message(REPLY))
                .expect("reply fixture");
            let reply = reply.message_id.to_string();
            (reviews, ("message", "forge-message-body", reply))
        });
        assert!(!reviews.is_empty());
        for (part, drawn_as, id) in reviews.iter().chain([&reply]) {
            let code = format!("project#1-{part}-{id}-{drawn_as}-{id}-1-code");
            assert!(cx.find(&code).is_some(), "{code}, phone={phone}");
            let table = format!("{drawn_as}-{id}-2-table");
            assert!(cx.find(&table).is_some(), "{table}, phone={phone}");
        }
        assert!(
            cx.has_text("Review finding with inline, cc @Tal"),
            "{:?}",
            cx.texts()
        );
        assert!(cx.has_text("Cuts the retry, cc @Wren"), "{:?}", cx.texts());
        assert!(!cx.texts().iter().any(|text| text.contains("<@")));
        assert!(
            cx.has_text("Review finding with inline, cc @Ada"),
            "{:?}",
            cx.texts()
        );
        assert!(
            !cx.texts()
                .iter()
                .any(|text| text.contains("**Review finding**"))
        );
        let verdict = if phone {
            crate::state::verdict_label(forge::Verdict::RequestChanges)
        } else {
            "requested changes"
        };
        assert!(cx.has_text(verdict));
    }
}

#[test]
fn a_copy_answers_on_the_page_it_was_pressed_on_and_not_on_the_next() {
    let (mut cx, view) = booted("default");
    cx.host()
        .handle::<view::methods::ClipboardWrite>(|_| Ok(()));
    cx.simulate_click("forge-repo-project-copy");
    cx.run_until_parked();
    assert_eq!(cx.answers(), [(1, "Copied")]);
    cx.update(&view, |forge, _, cx| forge.open_change(Some(1), cx));
    cx.run_until_parked();
    assert!(cx.answers().is_empty());
}

// Where one answer comes to the first branches alone, the tab asks for the rest until every branch
// it lists stands.
#[test]
fn a_short_answer_of_standings_is_followed_by_the_branches_it_left() {
    let (mut cx, view) = opened("short-compares");
    cx.simulate_click("forge-tab-refs");
    cx.run_until_parked();
    let asked: Vec<usize> = cx
        .host()
        .requests::<Ask>()
        .iter()
        .filter_map(|query| match query {
            Query::Compares { from, .. } => Some(from.len()),
            _ => None,
        })
        .collect();
    view.read(|forge| {
        let listed = forge.refs[&forge.refs_query()].rows().iter();
        let branches: Vec<_> = listed
            .map(|info| &info.name)
            .filter(|name| name.starts_with(b"refs/heads/") && **name != forge.head_name())
            .collect();
        let others = branches.len();
        assert!(others > 80, "{others} branches");
        assert_eq!(asked, [others, others - 40, others - 80]);
        assert!(branches.iter().all(|name| forge.standing(name).is_some()));
        assert!(!forge.comparing_refs());
    });
}
