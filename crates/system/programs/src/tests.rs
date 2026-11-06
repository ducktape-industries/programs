// The program natively over `program::MockHost`: what the founding suite checks on the host, without the host.
// Who may change the programs role is `tests/access.rs`.

mod access;
mod landed;
mod namespaces;
mod over;
mod readers;
mod renames;
mod sections;
mod sources;

use ::program::{BlobId, Env, MockHost, Origin, Program, code};
use store::PageRequest;

use crate::{
    CODE_KIND, Change, Entry, Genesis, Holder, Op, Programs, Query, Reply, Scheduled, View,
};

fn env(height: u64, origin: Origin) -> Env {
    Env {
        height,
        origin,
        sender: None,
        ..MockHost::env(crate::PROGRAM)
    }
}

const VALIDATOR: u8 = 5;

fn blobs_role(store: &MockHost) -> MockHost {
    let valset = MockHost::default();
    let genesis = valset::Genesis {
        validators: vec![valset::Member {
            key: vec![VALIDATOR; 32],
            address: None,
            halo: "validator.example.org:9100".into(),
        }],
        member_cap: 4,
        queries: abi::role::validators::QueryPolicy::Signed,
    };
    valset::Valset::init(
        &valset.exec(MockHost::env(valset::PROGRAM).root()),
        &abi::encode(&genesis),
    )
    .unwrap();
    let blobs = MockHost::default();
    blobs.sibling::<valset::Valset>(MockHost::role(abi::role::VALIDATORS), &valset);
    store.sibling::<blobs::Blobs>(MockHost::role(abi::role::BLOBS), &blobs);
    blobs
}

fn put(blobs: &MockHost, kind: &str, body: &[u8]) -> (BlobId, u64) {
    let entry = blobs::Entry::of(&blob::frame(kind, body).unwrap()).unwrap();
    let id = entry.id;
    let put = blobs::Op::Put { blobs: vec![entry] };
    blobs::Blobs::execute(&blobs.exec(MockHost::env(blobs::PROGRAM)), put).unwrap();
    (id, abi::decode(&blobs.take_output()).unwrap())
}

fn receipted(blobs: &MockHost, bundle: u64) {
    let validator = MockHost::env(blobs::PROGRAM).signed(vec![VALIDATOR; 32], None);
    blobs::Blobs::execute(&blobs.exec(validator), blobs::Op::Receipt { bundle }).unwrap();
}

fn held(blobs: &MockHost, kind: &str, body: &[u8]) -> BlobId {
    let (id, bundle) = put(blobs, kind, body);
    receipted(blobs, bundle);
    id
}

fn fold_to(store: &MockHost, height: u64) {
    crate::rules::fold(&store.exec(env(height, Origin::Root)), height).unwrap();
}

fn authority(height: u64) -> Env {
    env(
        height,
        Origin::Program(MockHost::role(abi::role::VALIDATORS)),
    )
}

fn entry(program: &str, code: BlobId) -> Entry {
    Entry {
        program: program.into(),
        code,
        params: vec![],
    }
}

fn genesis(programs: Vec<Entry>, views: Vec<View>, hooks: Vec<String>) -> Genesis {
    let roles = MockHost::roles();
    let seats: std::collections::BTreeSet<String> =
        roles.iter().map(|(_, program)| program.clone()).collect();
    let seats = seats
        .into_iter()
        .map(|program| entry(&program, BlobId::Sha256([3; 32])));
    Genesis {
        programs: programs.into_iter().chain(seats).collect(),
        views,
        hooks,
        roles,
        namespaces: Vec::new(),
    }
}

fn seat(program: &str) -> bool {
    crate::role_bound(&MockHost::roles(), program)
}

fn founded() -> (MockHost, BlobId) {
    let (store, blobs) = founded_with_blobs();
    (store, held(&blobs, CODE_KIND, b"wasm"))
}

fn founded_with_blobs() -> (MockHost, MockHost) {
    let store = MockHost::default();
    crate::rules::init(
        &store.exec(env(0, Origin::Root)),
        genesis(
            vec![entry("boot", BlobId::Sha256([1; 32]))],
            vec![View {
                name: "lens".into(),
                view: BlobId::Sha256([2; 32]),
            }],
            vec!["boot".into()],
        ),
    );
    let blobs = blobs_role(&store);
    fold_to(&store, 1);
    (store, blobs)
}

fn programs(store: &MockHost, height: u64) -> Vec<String> {
    match Programs::query(&store.query(env(height, Origin::Root)), Query::At(height)).unwrap() {
        Reply::Programs(entries) => entries
            .into_iter()
            .map(|e| e.program)
            .filter(|program| !seat(program))
            .collect(),
        other => panic!("{other:?}"),
    }
}

fn hooks(store: &MockHost, height: u64) -> Vec<String> {
    match Programs::query(
        &store.query(env(height, Origin::Root)),
        Query::Hooks(height),
    )
    .unwrap()
    {
        Reply::Hooks(hooks) => hooks,
        other => panic!("{other:?}"),
    }
}

fn over_what_runs(store: &MockHost, env: &Env, op: Op) -> Op {
    match op {
        Op::ScheduleOver { scheduled, .. } => {
            let found = crate::rules::found_under(&store.exec(env.clone()), &scheduled);
            let expected = found.ok().and_then(|[before, _]| before);
            Op::ScheduleOver {
                scheduled,
                expected,
            }
        }
        op => op,
    }
}

fn schedule(store: &MockHost, height: u64, change: Change) -> Result<(), ::program::Error> {
    let op = Op::ScheduleOver {
        scheduled: Scheduled { height, change },
        expected: None,
    };
    let op = over_what_runs(store, &authority(1), op);
    Programs::execute(&store.exec(authority(1)), op)
}

#[test]
fn a_frame_that_acts_as_no_account_never_schedules_or_cancels() {
    let (store, code) = founded();
    let over = Op::ScheduleOver {
        scheduled: Scheduled {
            height: 5,
            change: Change::Set(entry("o/new", code)),
        },
        expected: None,
    };
    let cancel = Op::Cancel {
        height: 5,
        program: "o/new".into(),
    };
    let own = Op::Own {
        program: "o/new".into(),
        holder: Holder::Vote,
    };
    for origin in [
        Origin::Signed(vec![9]),
        Origin::Root,
        Origin::Program("probe".into()),
        Origin::Program(MockHost::role(abi::role::PROGRAMS)),
    ] {
        for op in [over.clone(), cancel.clone(), own.clone()] {
            let refused =
                store.refused(|| Programs::execute(&store.exec(env(1, origin.clone())), op));
            assert_eq!(refused.code, code::UNAUTHORIZED);
        }
    }
    Programs::execute(&store.exec(authority(1)), over).unwrap();
    Programs::execute(&store.exec(authority(1)), cancel).unwrap();
    Programs::execute(&store.exec(authority(1)), own).unwrap();
}

#[test]
fn a_change_lands_only_held_code_in_the_future() {
    let (store, code) = founded();
    let set = Change::Set(entry("o/new", code));
    assert_eq!(
        schedule(&store, 1, set.clone()).unwrap_err().code,
        code::INVALID_INPUT
    );
    let unheld = Change::Set(entry("o/new", BlobId::Sha256([7; 32])));
    assert_eq!(
        schedule(&store, 5, unheld).unwrap_err().code,
        code::NOT_FOUND
    );
    schedule(&store, 5, set.clone()).unwrap();
    assert_eq!(
        schedule(&store, 5, set).unwrap_err().code,
        code::ALREADY_EXISTS
    );
}

#[test]
fn a_scheduled_change_is_seen_at_its_height_and_folded_by_the_next_op() {
    let (store, code) = founded();
    schedule(&store, 5, Change::Set(entry("o/new", code))).unwrap();
    schedule(&store, 6, Change::Remove("boot".into())).unwrap();
    assert_eq!(programs(&store, 4), ["boot"]);
    assert_eq!(programs(&store, 5), ["boot", "o/new"]);
    assert_eq!(programs(&store, 6), ["o/new"]);
    fold_to(&store, 6);
    assert_eq!(programs(&store, 6), ["o/new"]);
    let Reply::Scheduled(page) = Programs::query(
        &store.query(env(6, Origin::Root)),
        Query::Scheduled {
            page: PageRequest::default(),
        },
    )
    .unwrap() else {
        panic!()
    };
    assert!(page.items.is_empty(), "folded changes leave the schedule");
    let Reply::Program { height, entry } = Programs::query(
        &store.query(env(6, Origin::Root)),
        Query::Program("o/new".into()),
    )
    .unwrap() else {
        panic!()
    };
    assert_eq!((height, entry.map(|e| e.code)), (6, Some(code)));
}

fn roster(store: &MockHost, height: u64) -> (u64, Vec<String>, Vec<String>) {
    match Programs::query(&store.query(env(height, Origin::Root)), Query::Roster).unwrap() {
        Reply::Roster {
            height,
            programs,
            views,
        } => (
            height,
            programs
                .into_iter()
                .map(|e| e.program)
                .filter(|program| !seat(program))
                .collect(),
            views.into_iter().map(|v| v.name).collect(),
        ),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_roster_is_answered_at_the_querys_own_height() {
    let (store, code) = founded();
    schedule(&store, 5, Change::Set(entry("o/new", code))).unwrap();
    let explorer = View {
        name: "o/explorer".into(),
        view: code,
    };
    schedule(&store, 5, Change::SetView(explorer)).unwrap();
    assert_eq!(
        roster(&store, 4),
        (4, vec!["boot".into()], vec!["lens".into()])
    );
    assert_eq!(
        roster(&store, 5),
        (
            5,
            vec!["boot".into(), "o/new".into()],
            vec!["lens".into(), "o/explorer".into()]
        )
    );
}

#[test]
fn a_program_bound_to_a_role_is_never_removed() {
    let (store, code) = founded();
    for role in abi::role::REQUIRED {
        let program = MockHost::role(role);
        let removed = schedule(&store, 5, Change::Remove(program.clone())).unwrap_err();
        assert_eq!(removed.code, code::INVALID_INPUT, "{role}: {program}");
    }
    schedule(&store, 5, Change::Set(entry("identity", code))).unwrap();
}

#[test]
fn the_schedule_pages_in_height_order_and_a_cancel_removes_one_change() {
    let (store, code) = founded();
    for height in [4u64, 30, 200] {
        schedule(&store, height, Change::Set(entry("o/p", code))).unwrap();
    }
    let ask = |store: &MockHost, page: PageRequest| match Programs::query(
        &store.query(env(2, Origin::Root)),
        Query::Scheduled { page },
    )
    .unwrap()
    {
        Reply::Scheduled(page) => page,
        other => panic!("{other:?}"),
    };
    let first = ask(&store, PageRequest::first(2));
    assert_eq!(
        first.items.iter().map(|s| s.height).collect::<Vec<_>>(),
        [4, 30],
        "numeric order, not lexical"
    );
    assert_eq!(first.height, 2);
    let rest = ask(
        &store,
        PageRequest {
            after: first.next,
            limit: Some(2),
        },
    );
    assert_eq!(rest.items[0].height, 200);
    assert_eq!(rest.next, None);
    Programs::execute(
        &store.exec(authority(2)),
        Op::Cancel {
            height: 30,
            program: "o/p".into(),
        },
    )
    .unwrap();
    Programs::execute(
        &store.exec(authority(2)),
        Op::Cancel {
            height: 30,
            program: "o/p".into(),
        },
    )
    .unwrap();
    assert_eq!(ask(&store, PageRequest::default()).items.len(), 2);
}

fn views(store: &MockHost, height: u64) -> Vec<(String, BlobId)> {
    match Programs::query(
        &store.query(env(height, Origin::Root)),
        Query::ViewsAt { at_height: height },
    )
    .unwrap()
    {
        Reply::Views(views) => views.into_iter().map(|v| (v.name, v.view)).collect(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_view_is_listed_apart_from_the_programs_and_scheduled_like_one() {
    let (store, code) = founded();
    assert_eq!(views(&store, 1), [("lens".into(), BlobId::Sha256([2; 32]))]);
    assert_eq!(programs(&store, 1), ["boot"], "a view is never a program");
    let explorer = Change::SetView(View {
        name: "o/explorer".into(),
        view: code,
    });
    let unheld = Change::SetView(View {
        name: "o/explorer".into(),
        view: BlobId::Sha256([7; 32]),
    });
    assert_eq!(
        schedule(&store, 5, unheld).unwrap_err().code,
        code::NOT_FOUND
    );
    let over_a_program = Change::SetView(View {
        name: "boot".into(),
        view: code,
    });
    assert_eq!(
        schedule(&store, 5, over_a_program).unwrap_err().code,
        code::ALREADY_EXISTS
    );
    schedule(&store, 5, explorer).unwrap();
    schedule(&store, 6, Change::RemoveView("lens".into())).unwrap();
    assert_eq!(views(&store, 4).len(), 1);
    assert_eq!(
        views(&store, 5),
        [
            ("lens".into(), BlobId::Sha256([2; 32])),
            ("o/explorer".into(), code)
        ]
    );
    fold_to(&store, 6);
    assert_eq!(views(&store, 6), [("o/explorer".into(), code)]);
    assert_eq!(programs(&store, 6), ["boot"]);
}

fn cancel(store: &MockHost, height: u64, program: &str) -> Result<(), ::program::Error> {
    Programs::execute(
        &store.exec(authority(1)),
        Op::Cancel {
            height,
            program: program.into(),
        },
    )
}

#[test]
fn a_name_is_one_kind_whatever_order_the_changes_are_scheduled_in() {
    let (store, code) = founded();
    let view = |name: &str| {
        Change::SetView(View {
            name: name.into(),
            view: code,
        })
    };
    schedule(&store, 10, view("o/x")).unwrap();
    assert_eq!(
        schedule(&store, 5, Change::Set(entry("o/x", code)))
            .unwrap_err()
            .code,
        code::WRONG_STATE,
        "a program landing before a pending view of its name"
    );
    schedule(&store, 5, Change::Set(entry("o/y", code))).unwrap();
    assert_eq!(
        schedule(&store, 3, view("o/y")).unwrap_err().code,
        code::WRONG_STATE,
        "a view landing before a pending program of its name"
    );
    assert_eq!(
        schedule(&store, 20, Change::Set(entry("lens", code)))
            .unwrap_err()
            .code,
        code::ALREADY_EXISTS,
        "a listed view"
    );
    schedule(&store, 6, Change::Remove("boot".into())).unwrap();
    schedule(&store, 8, view("boot")).unwrap();
    assert_eq!(
        cancel(&store, 6, "boot").unwrap_err().code,
        code::ALREADY_EXISTS,
        "cancelling the removal would leave boot both kinds from 8"
    );
    assert_eq!(views(&store, 10).len(), 3);
    assert_eq!(programs(&store, 10), ["o/y"]);
}

#[test]
fn a_removal_names_one_of_its_own_kind() {
    let (store, code) = founded();
    for change in [
        Change::Remove("ghost".into()),
        Change::RemoveView("ghost".into()),
    ] {
        schedule(&store, 5, change).unwrap();
    }
    assert_eq!(scheduled_heights(&store), Vec::<u64>::new());
    for (change, what) in [
        (Change::Remove("lens".into()), "a view is not a program"),
        (Change::RemoveView("boot".into()), "a program is not a view"),
    ] {
        assert_eq!(
            schedule(&store, 5, change).unwrap_err().code,
            code::NOT_FOUND,
            "{what}"
        );
    }
    schedule(&store, 5, Change::Set(entry("o/new", code))).unwrap();
    schedule(&store, 6, Change::Remove("o/new".into())).unwrap();
    schedule(&store, 4, Change::Remove("o/new".into())).unwrap();
    assert_eq!(scheduled_heights(&store), [5, 6]);
}

fn scheduled_heights(store: &MockHost) -> Vec<u64> {
    match Programs::query(
        &store.query(env(1, Origin::Root)),
        Query::Scheduled {
            page: PageRequest::default(),
        },
    )
    .unwrap()
    {
        Reply::Scheduled(page) => page.items.iter().map(|change| change.height).collect(),
        other => panic!("{other:?}"),
    }
}

fn roles(store: &MockHost, height: u64) -> ::program::Roles {
    match Programs::query(&store.query(env(height, Origin::Root)), Query::Roles).unwrap() {
        Reply::Roles(roles) => roles,
        other => panic!("{other:?}"),
    }
}

fn publish(program: &str, code: BlobId, roles: &[&str]) -> Change {
    Change::Publish {
        entry: entry(program, code),
        roles: roles.iter().map(|role| (*role).to_owned()).collect(),
    }
}

#[test]
fn the_roles_are_the_table_genesis_fills_and_the_votes_publishes_change() {
    let (store, code) = founded();
    assert_eq!(roles(&store, 1), MockHost::roles());
    let egress = MockHost::role(abi::role::EGRESS);
    schedule(
        &store,
        5,
        publish("o/egress-b", code, &[abi::role::EGRESS, "later"]),
    )
    .unwrap();
    let moved = roles(&store, 5);
    assert_eq!(moved.get(abi::role::EGRESS), Some(&"o/egress-b".to_owned()));
    assert_eq!(moved.get("later"), Some(&"o/egress-b".to_owned()));
    assert_eq!(roles(&store, 4).get(abi::role::EGRESS), Some(&egress));
    schedule(&store, 6, publish("o/egress-b", code, &["later"])).unwrap();
    assert_eq!(roles(&store, 6).get(abi::role::EGRESS), None);
    schedule(&store, 7, Change::Remove("o/egress-b".into())).unwrap();
    fold_to(&store, 7);
    assert_eq!(roles(&store, 7).get("later"), None);
    assert_eq!(programs(&store, 7), ["boot"]);
}

#[test]
fn no_change_leaves_a_required_role_unfilled_or_naming_a_program_that_does_not_run() {
    let (store, code) = founded();
    let identity = MockHost::role(abi::role::IDENTITY);
    for (what, change) in [
        (
            "its program published with no role",
            publish(&identity, code, &[]),
        ),
        ("its program removed", Change::Remove(identity.clone())),
    ] {
        let refused = schedule(&store, 5, change).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{what}");
    }
    for (what, roles) in [
        (
            "a role named twice",
            vec![abi::role::EGRESS, abi::role::EGRESS],
        ),
        ("no role name", vec!["Not A Role"]),
    ] {
        let refused = schedule(&store, 5, publish("o/new", code, &roles)).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{what}");
    }
    schedule(
        &store,
        5,
        publish("o/identity-b", code, &[abi::role::IDENTITY]),
    )
    .unwrap();
    schedule(&store, 6, Change::Remove(identity)).unwrap();
    assert_eq!(
        roles(&store, 6).get(abi::role::IDENTITY),
        Some(&"o/identity-b".to_owned())
    );
}

#[test]
fn an_id_lands_only_in_its_one_spelling() {
    let (store, code) = founded();
    let view = |name: &str| {
        Change::SetView(View {
            name: name.into(),
            view: code,
        })
    };
    for (name, class) in [
        ("System", "uppercase"),
        ("\u{0455}ystem", "a Cyrillic look-alike"),
        ("\u{202e}metsys", "a bidi control: reads `system`"),
    ] {
        for change in [Change::Set(entry(name, code)), view(name)] {
            assert_eq!(
                schedule(&store, 5, change).unwrap_err().code,
                code::INVALID_INPUT,
                "{class}"
            );
        }
    }
    schedule(&store, 5, Change::Set(entry("o/system", code))).unwrap();
    schedule(&store, 5, view("o/a-view_2")).unwrap();
    let store = MockHost::default();
    crate::rules::init(
        &store.exec(env(0, Origin::Root)),
        genesis(vec![entry("System", code)], vec![], vec![]),
    );
    schedule(&store, 5, Change::Remove("System".into())).unwrap();
}

#[test]
fn every_query_the_kernel_asks_and_every_reply_it_reads_meet_the_programs_own_at_one_tag() {
    use abi::role::programs;
    let kernel_asks = |query: &programs::Query| match query {
        programs::Query::At(_)
        | programs::Query::Roles
        | programs::Query::Hooks(_)
        | programs::Query::Renames(_) => {}
    };
    let kernel_reads = |reply: &programs::Reply| match reply {
        programs::Reply::Programs(_)
        | programs::Reply::Roles(_)
        | programs::Reply::Hooks(_)
        | programs::Reply::Renames(_) => {}
    };
    for height in [0, 7, u64::MAX] {
        let queries = [
            (programs::Query::At(height), Query::At(height)),
            (programs::Query::Roles, Query::Roles),
            (programs::Query::Hooks(height), Query::Hooks(height)),
            (programs::Query::Renames(height), Query::Renames(height)),
        ];
        for (asked, own) in queries {
            kernel_asks(&asked);
            assert_eq!(abi::decode::<Query>(&abi::encode(&asked)).unwrap(), own);
            assert_eq!(
                abi::decode::<programs::Query>(&abi::encode(&own)).unwrap(),
                asked
            );
        }
    }
    let entries = vec![entry("boot", BlobId::Sha256([1; 32]))];
    let hooked = vec!["boot".to_owned()];
    let renamed = vec![("boot".to_owned(), "o/boot".to_owned())];
    let replies = [
        (
            programs::Reply::Programs(entries.clone()),
            Reply::Programs(entries),
        ),
        (
            programs::Reply::Roles(MockHost::roles()),
            Reply::Roles(MockHost::roles()),
        ),
        (programs::Reply::Hooks(hooked.clone()), Reply::Hooks(hooked)),
        (
            programs::Reply::Renames(renamed.clone()),
            Reply::Renames(renamed),
        ),
    ];
    for (read, own) in replies {
        kernel_reads(&read);
        assert_eq!(abi::decode::<Reply>(&abi::encode(&read)).unwrap(), own);
        assert_eq!(
            abi::decode::<programs::Reply>(&abi::encode(&own)).unwrap(),
            read
        );
    }
}

#[test]
fn a_hook_is_set_and_removed_at_its_height_and_goes_with_its_program() {
    let (store, code) = founded();
    assert_eq!(hooks(&store, 1), ["boot"]);
    assert_eq!(
        schedule(&store, 5, Change::SetHook("ghost".into()))
            .unwrap_err()
            .code,
        code::NOT_FOUND
    );
    assert_eq!(
        schedule(&store, 5, Change::RemoveHook("lens".into()))
            .unwrap_err()
            .code,
        code::NOT_FOUND
    );
    schedule(&store, 5, Change::Set(entry("o/activity", code))).unwrap();
    assert_eq!(
        schedule(&store, 5, Change::SetHook("o/activity".into()))
            .unwrap_err()
            .code,
        code::ALREADY_EXISTS
    );
    schedule(&store, 6, Change::SetHook("o/activity".into())).unwrap();
    schedule(&store, 7, Change::RemoveHook("boot".into())).unwrap();
    schedule(&store, 8, Change::Remove("o/activity".into())).unwrap();
    assert_eq!(hooks(&store, 5), ["boot"]);
    assert_eq!(hooks(&store, 6), ["boot", "o/activity"]);
    assert_eq!(hooks(&store, 7), ["o/activity"]);
    assert_eq!(hooks(&store, 8), Vec::<String>::new());
    fold_to(&store, 8);
    assert_eq!(hooks(&store, 8), Vec::<String>::new());
    schedule(&store, 9, Change::Set(entry("o/activity", code))).unwrap();
    assert_eq!(
        hooks(&store, 9),
        Vec::<String>::new(),
        "a program set again is no hook again"
    );
}

#[test]
fn a_schedule_is_refused_until_the_blobs_role_holds_its_code_as_a_program() {
    let (store, blobs) = founded_with_blobs();
    let (code, bundle) = put(&blobs, CODE_KIND, b"new wasm");
    let set = Change::Set(entry("o/new", code));
    let refused = store.refused(|| schedule(&store, 5, set.clone()));
    assert_eq!(refused.code, code::NOT_FOUND);
    assert!(refused.message.contains("not held"), "{refused:?}");
    receipted(&blobs, bundle);
    schedule(&store, 5, set).unwrap();
    assert_eq!(programs(&store, 5), ["boot", "o/new"]);

    let pack = held(&blobs, "pack", b"not code");
    let refused = store.refused(|| schedule(&store, 6, Change::Set(entry("o/pack", pack))));
    assert_eq!(refused.code, code::INVALID_INPUT);
}

#[test]
fn the_schedule_lists_only_changes_still_to_land_folded_or_not() {
    let (store, code) = founded();
    for height in [5u64, 6, 9] {
        let set = Change::Set(entry(&format!("o/p{height}"), code));
        schedule(&store, height, set).unwrap();
    }
    let ask = |at: u64, page: PageRequest| match Programs::query(
        &store.query(env(at, Origin::Root)),
        Query::Scheduled { page },
    )
    .unwrap()
    {
        Reply::Scheduled(page) => {
            let heights: Vec<u64> = page.items.iter().map(|s| s.height).collect();
            (heights, page.next)
        }
        other => panic!("{other:?}"),
    };
    assert_eq!(ask(4, PageRequest::default()).0, [5, 6, 9]);
    assert_eq!(
        ask(6, PageRequest::default()).0,
        [9],
        "5 and 6 have landed, though no op has folded them"
    );
    let (first, next) = ask(5, PageRequest::first(1));
    assert_eq!(first, [6]);
    let rest = PageRequest {
        after: next,
        limit: Some(1),
    };
    assert_eq!(ask(5, rest), (vec![9], None));
    assert_eq!(ask(9, PageRequest::default()).0, Vec::<u64>::new());
}

#[test]
fn a_list_at_a_named_height_answers_as_the_kernels_queries_do() {
    let (store, code) = founded();
    schedule(&store, 5, Change::Set(entry("o/new", code))).unwrap();
    let explorer = View {
        name: "o/explorer".into(),
        view: code,
    };
    schedule(&store, 5, Change::SetView(explorer)).unwrap();
    schedule(&store, 6, Change::SetHook("o/new".into())).unwrap();
    let ask = |query: Query| Programs::query(&store.query(env(7, Origin::Root)), query).unwrap();
    for at_height in [0, 4, 5, 6] {
        let pairs = [
            (Query::ProgramsAt { at_height }, Query::At(at_height)),
            (Query::HooksAt { at_height }, Query::Hooks(at_height)),
        ];
        for (named, unnamed) in pairs {
            assert_eq!(ask(named.clone()), ask(unnamed), "{named:?}");
        }
    }
    assert_ne!(
        ask(Query::ViewsAt { at_height: 0 }),
        ask(Query::ViewsAt { at_height: 7 }),
        "0 is genesis, not the query's own height"
    );
}

#[test]
fn the_retired_views_tag_is_no_query_and_the_live_ones_keep_theirs() {
    let (store, _) = founded();
    let retired = [&[3u8][..], &borsh::to_vec(&7u64).unwrap()].concat();
    let refused =
        ::program::query::<Programs>(&store.query(env(7, Origin::Root)), &retired).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT, "{refused:?}");
    let undecoded = refused
        .message
        .starts_with(&format!("{}: Query did not decode: ", crate::PROGRAM));
    assert!(undecoded, "{refused:?}");
    let tag = |query: &Query| borsh::to_vec(query).unwrap()[0];
    let live = [
        tag(&Query::Roles),
        tag(&Query::ViewsAt { at_height: 7 }),
        tag(&Query::HooksAt { at_height: 7 }),
    ];
    assert_eq!(live, [4, 10, 11]);
}

#[test]
fn the_retired_schedule_tag_is_no_op_and_the_live_ones_keep_theirs() {
    let (store, code) = founded();
    let scheduled = Scheduled {
        height: 5,
        change: Change::Set(entry("o/new", code)),
    };
    let retired = [&[0u8][..], &borsh::to_vec(&scheduled).unwrap()].concat();
    let sent = ::program::execute::<Programs>(&store.exec(authority(1)), &retired);
    let refused = sent.expect_err("a plain Schedule is no op");
    assert_eq!(refused.code, code::INVALID_INPUT, "{refused:?}");
    let undecoded = refused
        .message
        .starts_with(&format!("{}: Op did not decode: ", crate::PROGRAM));
    assert!(undecoded, "{refused:?}");
    assert_eq!(scheduled_heights(&store), Vec::<u64>::new());
    let tag = |op: &Op| borsh::to_vec(op).unwrap()[0];
    let live = [
        tag(&Op::Cancel {
            height: 5,
            program: "o/new".into(),
        }),
        tag(&Op::Own {
            program: "o/new".into(),
            holder: Holder::Vote,
        }),
        tag(&Op::ScheduleOver {
            scheduled,
            expected: None,
        }),
    ];
    assert_eq!(live, [1, 2, 3]);
}
