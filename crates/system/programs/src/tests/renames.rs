// A program or a view renamed in place: its entry, roles, hook and holder move to a new owner/name
// id, and Renames answers every rename that still holds; a new id names its owner and its slug.

use ::program::AccountNumber;

use super::*;
use crate::Standing;

const CAROL: AccountNumber = 7;
const EVE: AccountNumber = 9;

fn rename(from: &str, to: &str) -> Change {
    Change::Rename {
        from: from.into(),
        to: to.into(),
    }
}

fn renamed(from: &str, to: &str) -> (String, String) {
    (from.to_owned(), to.to_owned())
}

fn renames(store: &MockHost, height: u64) -> Vec<(String, String)> {
    let asked = Query::Renames(height);
    match Programs::query(&store.query(env(height, Origin::Root)), asked).unwrap() {
        Reply::Renames(renames) => renames,
        other => panic!("{other:?}"),
    }
}

fn owner(store: &MockHost, name: &str) -> Option<Holder> {
    let asked = Query::Owner(name.into());
    match Programs::query(&store.query(env(1, Origin::Root)), asked).unwrap() {
        Reply::Owner { holder, .. } => holder,
        other => panic!("{other:?}"),
    }
}

fn code_of(store: &MockHost, height: u64, program: &str) -> Option<BlobId> {
    match Programs::query(&store.query(env(height, Origin::Root)), Query::At(height)).unwrap() {
        Reply::Programs(entries) => entries
            .into_iter()
            .find(|entry| entry.program == program)
            .map(|entry| entry.code),
        other => panic!("{other:?}"),
    }
}

fn by(account: AccountNumber) -> Env {
    Env {
        height: 1,
        ..MockHost::env(crate::PROGRAM)
    }
    .signed([account as u8; 32], Some(account))
}

#[test]
fn a_rename_moves_the_entry_its_hook_and_its_holder_to_the_new_id() {
    let (store, _) = founded();
    let boot = BlobId::Sha256([1; 32]);
    schedule(&store, 5, rename("boot", "o/boot")).unwrap();
    assert_eq!(
        owner(&store, "o/boot"),
        Some(Holder::Vote),
        "claimed as it is scheduled"
    );
    assert_eq!(programs(&store, 4), ["boot"]);
    assert_eq!(programs(&store, 5), ["o/boot"]);
    assert_eq!(code_of(&store, 5, "o/boot"), Some(boot));
    assert_eq!(hooks(&store, 5), ["o/boot"]);
    assert_eq!(renames(&store, 4), Vec::<(String, String)>::new());
    assert_eq!(renames(&store, 5), [renamed("boot", "o/boot")]);
    fold_to(&store, 5);
    for height in [5, 6, 50] {
        assert_eq!(
            renames(&store, height),
            [renamed("boot", "o/boot")],
            "{height}"
        );
    }
    assert_eq!(programs(&store, 6), ["o/boot"]);
    assert_eq!(
        owner(&store, "boot"),
        Some(Holder::Vote),
        "the old id stays held"
    );
}

fn program(store: &MockHost, height: u64, name: &str) -> Option<(String, BlobId)> {
    let asked = Query::Program(name.into());
    match Programs::query(&store.query(env(height, Origin::Root)), asked).unwrap() {
        Reply::Program { entry, .. } => entry.map(|entry| (entry.program, entry.code)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_old_id_asked_as_a_program_answers_the_program_under_the_id_it_runs_as() {
    let (store, _) = founded();
    let boot = BlobId::Sha256([1; 32]);
    schedule(&store, 5, rename("boot", "o/boot")).unwrap();
    assert_eq!(program(&store, 4, "boot"), Some(("boot".into(), boot)));
    assert_eq!(program(&store, 4, "o/boot"), None);
    assert_eq!(program(&store, 5, "boot"), Some(("o/boot".into(), boot)));
    assert_eq!(program(&store, 5, "o/boot"), Some(("o/boot".into(), boot)));
    fold_to(&store, 5);
    schedule(&store, 10, rename("o/boot", "o/boot2")).unwrap();
    assert_eq!(program(&store, 10, "boot"), Some(("o/boot2".into(), boot)));
    assert_eq!(
        program(&store, 10, "o/boot"),
        Some(("o/boot2".into(), boot))
    );
    assert_eq!(program(&store, 10, "never"), None);
}

#[test]
fn an_id_a_rename_moved_away_from_stays_retired() {
    let (store, blob) = founded();
    schedule(&store, 5, rename("boot", "o/boot")).unwrap();
    let waiting = schedule(&store, 8, Change::Set(entry("boot", blob))).unwrap_err();
    assert_eq!(waiting.code, code::ALREADY_EXISTS);
    fold_to(&store, 5);
    let landed = schedule(&store, 8, Change::Set(entry("boot", blob))).unwrap_err();
    assert_eq!(landed.code, code::ALREADY_EXISTS);
    let back = schedule(&store, 9, rename("o/boot", "boot")).unwrap_err();
    assert_eq!(back.code, code::ALREADY_EXISTS);
    assert_eq!(programs(&store, 9), ["o/boot"]);
}

#[test]
fn a_renamed_id_renamed_again_answers_each_old_id_with_the_one_that_runs() {
    let (store, _) = founded();
    schedule(&store, 5, rename("boot", "o/boot")).unwrap();
    fold_to(&store, 5);
    schedule(&store, 10, rename("o/boot", "o/boot2")).unwrap();
    assert_eq!(renames(&store, 7), [renamed("boot", "o/boot")]);
    let both = [renamed("boot", "o/boot2"), renamed("o/boot", "o/boot2")];
    assert_eq!(renames(&store, 10), both, "the second rename still due");
    fold_to(&store, 10);
    assert_eq!(renames(&store, 10), both);
}

#[test]
fn a_role_program_is_renamed_by_the_vote_and_its_roles_follow_it() {
    let (store, _) = founded();
    let identity = MockHost::role(abi::role::IDENTITY);
    schedule(&store, 5, rename(&identity, "o/identity")).unwrap();
    let filled = |height| roles(&store, height).get(abi::role::IDENTITY).cloned();
    assert_eq!(filled(4), Some(identity.clone()));
    assert_eq!(filled(5), Some("o/identity".to_owned()));
    fold_to(&store, 5);
    assert_eq!(filled(5), Some("o/identity".to_owned()));
    assert_eq!(renames(&store, 5), [renamed(&identity, "o/identity")]);
}

#[test]
fn an_account_renames_an_id_it_holds_and_never_a_role_program() {
    let (store, _) = founded();
    let own = Op::Own {
        program: "boot".into(),
        holder: Holder::Account(CAROL),
    };
    Programs::execute(&store.exec(authority(1)), own).unwrap();
    let lands = 2 + crate::NOTICE;
    let at = |who: &Env, change: Change| {
        let scheduled = Scheduled {
            height: lands,
            change,
        };
        let op = Op::ScheduleOver {
            scheduled,
            expected: None,
        };
        over_what_runs(&store, who, op)
    };
    let stranger = at(&by(EVE), rename("boot", "eve/boot"));
    let refused = store.refused(|| Programs::execute(&store.exec(by(EVE)), stranger));
    assert_eq!(refused.code, code::UNAUTHORIZED, "{refused:?}");
    let identity = MockHost::role(abi::role::IDENTITY);
    let a_role = at(&by(CAROL), rename(&identity, "carol/identity"));
    let refused = store.refused(|| Programs::execute(&store.exec(by(CAROL)), a_role));
    assert_eq!(refused.code, code::UNAUTHORIZED, "{refused:?}");
    let renamed = at(&by(CAROL), rename("boot", "carol/boot"));
    Programs::execute(&store.exec(by(CAROL)), renamed).unwrap();
    assert_eq!(owner(&store, "carol/boot"), Some(Holder::Account(CAROL)));
    assert_eq!(programs(&store, lands), ["carol/boot"]);
}

#[test]
fn no_program_or_view_takes_an_id_under_the_kernel_owner() {
    let (store, code) = founded();
    let refused = |change| schedule(&store, 5, change).unwrap_err().code;
    assert_eq!(
        refused(Change::Set(entry("kernel/reads", code))),
        code::INVALID_INPUT
    );
    assert_eq!(refused(rename("boot", "kernel/boot")), code::INVALID_INPUT);
}

#[test]
fn a_rename_lands_only_from_a_listed_id_onto_a_free_one_that_names_its_owner() {
    let (store, code) = founded();
    let refused = |change| schedule(&store, 5, change).unwrap_err().code;
    assert_eq!(
        refused(rename("ghost", "o/ghost")),
        code::NOT_FOUND,
        "nothing to rename"
    );
    assert_eq!(
        refused(rename("boot", "boot2")),
        code::INVALID_INPUT,
        "a new id names its owner"
    );
    assert_eq!(
        refused(rename("boot", "o/Boot")),
        code::INVALID_INPUT,
        "one spelling"
    );
    assert_eq!(
        refused(rename("boot", "lens")),
        code::ALREADY_EXISTS,
        "a listed view"
    );
    schedule(&store, 5, Change::Set(entry("o/new", code))).unwrap();
    assert_eq!(
        refused(rename("boot", "o/new")),
        code::ALREADY_EXISTS,
        "a program waiting under it"
    );
    schedule(&store, 6, rename("lens", "o/lens")).unwrap();
    assert_eq!(
        views(&store, 6),
        [("o/lens".into(), BlobId::Sha256([2; 32]))]
    );
    assert_eq!(renames(&store, 6), [renamed("lens", "o/lens")]);
}

#[test]
fn a_new_id_names_its_owner_and_an_id_with_a_holder_keeps_its_bare_name() {
    let (store, code) = founded();
    let changes = [
        Change::Set(entry("new", code)),
        Change::SetView(View {
            name: "new".into(),
            view: code,
        }),
        publish("new", code, &[]),
    ];
    for change in changes {
        let refused = schedule(&store, 5, change).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{refused:?}");
        assert!(refused.message.contains("<owner>/new"), "{refused:?}");
    }
    schedule(&store, 5, Change::Set(entry("boot", code))).unwrap();
    schedule(&store, 6, Change::Set(entry("o/new", code))).unwrap();
}

#[test]
fn no_two_ids_write_the_same_with_the_slash_as_a_dash() {
    let (store, code) = founded();
    schedule(&store, 5, Change::Set(entry("a-b/c", code))).unwrap();
    let view = Change::SetView(View {
        name: "a/b-c".into(),
        view: code,
    });
    for (height, change) in [
        (4, Change::Set(entry("a/b-c", code))),
        (4, rename("boot", "a/b-c")),
        (4, view),
        (6, Change::Set(entry("a/b-c", code))),
    ] {
        let refused = schedule(&store, height, change).unwrap_err();
        assert_eq!(refused.code, code::ALREADY_EXISTS, "{height}: {refused:?}");
        assert!(refused.message.contains("a-b/c"), "{refused:?}");
    }
    schedule(&store, 6, Change::Set(entry("a/b-d", code))).unwrap();
}

#[test]
fn a_new_owned_id_is_refused_the_slug_of_a_bare_id_that_runs() {
    let store = MockHost::default();
    let bare = entry("a-b-c", BlobId::Sha256([1; 32]));
    crate::rules::init(
        &store.exec(env(0, Origin::Root)),
        genesis(vec![bare], vec![], vec![]),
    )
    .unwrap();
    let blobs = blobs_role(&store);
    fold_to(&store, 1);
    let code = readable(&store, &blobs, b"wasm");
    for id in ["a-b/c", "a/b-c"] {
        let refused = schedule(&store, 5, Change::Set(entry(id, code))).unwrap_err();
        assert_eq!(refused.code, code::ALREADY_EXISTS, "{id}: {refused:?}");
    }
    schedule(&store, 5, rename("a-b-c", "a-b/c")).unwrap();
}

#[test]
fn a_removed_id_keeps_its_slug_while_it_is_held() {
    let (store, code) = founded();
    schedule(&store, 5, Change::Set(entry("a-b/c", code))).unwrap();
    schedule(&store, 6, Change::Remove("a-b/c".into())).unwrap();
    fold_to(&store, 6);
    let refused = schedule(&store, 9, Change::Set(entry("a/b-c", code))).unwrap_err();
    assert_eq!(refused.code, code::ALREADY_EXISTS, "{refused:?}");
}

#[test]
fn a_rename_and_a_set_of_its_new_id_at_one_height_run_the_new_code_under_the_new_id() {
    let (store, code) = founded();
    let identity = MockHost::role(abi::role::IDENTITY);
    let changes = [
        rename("boot", "a/boot"),
        Change::Set(entry("a/boot", code)),
        rename(&identity, "o/identity"),
        Change::Set(entry("o/identity", code)),
    ];
    for change in changes {
        schedule(&store, 5, change).unwrap();
    }
    let lands = |store: &MockHost| {
        for (id, gone) in [("a/boot", "boot"), ("o/identity", identity.as_str())] {
            assert_eq!(code_of(store, 5, id), Some(code), "{id}");
            assert_eq!(code_of(store, 5, gone), None, "{gone}");
        }
    };
    lands(&store);
    fold_to(&store, 5);
    lands(&store);
    assert_eq!(
        renames(&store, 5),
        [renamed("boot", "a/boot"), renamed(&identity, "o/identity")]
    );
}

#[test]
fn a_rename_over_the_code_it_expects_lands_and_a_cancelled_one_renames_nothing() {
    let (store, _) = founded();
    let over = |expected| Op::ScheduleOver {
        scheduled: Scheduled {
            height: 5,
            change: rename("boot", "o/boot"),
        },
        expected: Some(expected),
    };
    let wrong = Programs::execute(&store.exec(authority(1)), over(BlobId::Sha256([2; 32])));
    assert_eq!(wrong.unwrap_err().code, code::WRONG_STATE);
    Programs::execute(&store.exec(authority(1)), over(BlobId::Sha256([1; 32]))).unwrap();
    assert_eq!(renames(&store, 5), [renamed("boot", "o/boot")]);
    let cancel = Op::Cancel {
        height: 5,
        program: "boot".into(),
    };
    Programs::execute(&store.exec(authority(1)), cancel).unwrap();
    assert_eq!(renames(&store, 5), Vec::<(String, String)>::new());
    assert_eq!(programs(&store, 5), ["boot"]);
}

#[test]
fn a_rename_lands_on_an_id_nothing_takes_when_its_sender_may_change_that_id() {
    let (store, _) = founded();
    let own = |program: &str, holder| Op::Own {
        program: program.into(),
        holder,
    };
    let carols = own("boot", Holder::Account(CAROL));
    Programs::execute(&store.exec(authority(1)), carols).unwrap();
    let reserved = own("carol/boot", Holder::Account(EVE));
    Programs::execute(&store.exec(authority(1)), reserved).unwrap();
    let lands = 2 + crate::NOTICE;
    let at = |who: &Env, change: Change| {
        let scheduled = Scheduled {
            height: lands,
            change,
        };
        let op = Op::ScheduleOver {
            scheduled,
            expected: None,
        };
        over_what_runs(&store, who, op)
    };
    let held = at(&by(CAROL), rename("boot", "carol/boot"));
    let refused = store.refused(|| Programs::execute(&store.exec(by(CAROL)), held));
    assert_eq!(refused.code, code::UNAUTHORIZED, "{refused:?}");
    let by_the_vote = at(&authority(1), rename("boot", "carol/boot"));
    Programs::execute(&store.exec(authority(1)), by_the_vote).unwrap();
    assert_eq!(owner(&store, "carol/boot"), Some(Holder::Account(CAROL)));
    assert_eq!(programs(&store, lands), ["carol/boot"]);
}

#[test]
fn a_rename_never_lands_on_an_id_another_waiting_rename_lands_on() {
    let (store, _) = founded();
    schedule(&store, 6, rename("boot", "o/x")).unwrap();
    let refused = schedule(&store, 5, rename("lens", "o/x")).unwrap_err();
    assert_eq!(refused.code, code::ALREADY_EXISTS, "{refused:?}");
}

#[test]
fn every_old_id_answers_the_program_it_runs_as_once_each_rename_is_folded() {
    let (store, _) = founded();
    let boot = BlobId::Sha256([1; 32]);
    schedule(&store, 5, rename("boot", "o/boot")).unwrap();
    fold_to(&store, 5);
    schedule(&store, 10, rename("o/boot", "o/boot2")).unwrap();
    fold_to(&store, 10);
    for id in ["boot", "o/boot", "o/boot2"] {
        assert_eq!(
            program(&store, 11, id),
            Some(("o/boot2".into(), boot)),
            "{id}"
        );
    }
    assert_eq!(program(&store, 11, "never"), None);
}

#[test]
fn a_rename_onto_an_id_since_removed_holds_no_longer() {
    let (store, code) = founded();
    schedule(&store, 5, Change::Set(entry("o/new", code))).unwrap();
    schedule(&store, 6, rename("o/new", "o/newer")).unwrap();
    fold_to(&store, 6);
    schedule(&store, 9, Change::Remove("o/newer".into())).unwrap();
    assert_eq!(renames(&store, 8), [renamed("o/new", "o/newer")]);
    assert_eq!(program(&store, 8, "o/new"), Some(("o/newer".into(), code)));
    let none = Vec::<(String, String)>::new();
    assert_eq!(renames(&store, 9), none, "the removal still due");
    assert_eq!(program(&store, 9, "o/new"), None);
    fold_to(&store, 9);
    assert_eq!(renames(&store, 9), none);
    assert_eq!(program(&store, 9, "o/new"), None);
}

#[test]
fn a_program_asked_by_the_id_it_runs_as_reads_its_own_row_alone() {
    let (store, _) = founded();
    schedule(&store, 5, rename("boot", "o/boot")).unwrap();
    fold_to(&store, 5);
    let before = store.borrow().work;
    assert!(program(&store, 6, "o/boot").is_some());
    let after = store.borrow().work;
    assert_eq!(after.scanned - before.scanned, 0, "no landed rename");
    assert_eq!(after.gets - before.gets, 4, "the rows of its own name");
}

fn standing(store: &MockHost, at_height: u64, name: &str) -> Standing {
    let names = vec![name.to_owned()];
    let asked = Query::Standing { names, at_height };
    match Programs::query(&store.query(env(1, Origin::Root)), asked).unwrap() {
        Reply::Standing(mut standing) => standing.remove(0),
        other => panic!("{other:?}"),
    }
}

fn runs(store: &MockHost, height: u64, name: &str) -> (Vec<String>, Option<(String, BlobId)>) {
    let standing = standing(store, height, name);
    assert_eq!(standing.view, None);
    let program = standing.program.map(|entry| (entry.program, entry.code));
    (standing.names, program)
}

fn waits(store: &MockHost, name: &str) -> Vec<u64> {
    let waits = standing(store, 1, name).waits.into_iter();
    waits.map(|waits| waits.height).collect()
}

#[test]
fn what_stands_under_a_name_at_a_height_is_what_the_roster_there_runs_its_program_as() {
    let (store, code) = founded();
    let boot = BlobId::Sha256([1; 32]);
    schedule(&store, 5, rename("boot", "o/boot")).unwrap();
    schedule(&store, 7, Change::Set(entry("o/boot", code))).unwrap();
    schedule(&store, 9, rename("o/boot", "o/kernel")).unwrap();
    let everywhere = |store: &MockHost| {
        for (height, names, listed) in [
            (4, &["boot"][..], boot),
            (5, &["o/boot", "boot"], boot),
            (7, &["o/boot", "boot"], code),
            (9, &["o/kernel", "o/boot", "boot"], code),
        ] {
            for asked in names {
                let (called, program) = runs(store, height, asked);
                assert_eq!(called, names, "{asked} {height}");
                assert_eq!(program, Some((names[0].to_owned(), listed)));
            }
            assert_eq!(code_of(store, height, names[0]), Some(listed));
        }
        let nothing_yet = (vec!["o/boot".to_owned()], None);
        assert_eq!(runs(store, 4, "o/boot"), nothing_yet);
    };
    everywhere(&store);
    fold_to(&store, 4);
    everywhere(&store);
}

#[test]
fn each_name_an_app_ran_by_answers_them_all_and_no_other_apps() {
    let (store, code) = founded();
    schedule(&store, 5, rename("boot", "o/boot")).unwrap();
    schedule(&store, 6, Change::Set(entry("o/other", code))).unwrap();
    fold_to(&store, 6);
    schedule(&store, 8, rename("o/boot", "o/kernel")).unwrap();
    for name in ["boot", "o/boot", "o/kernel"] {
        assert_eq!(runs(&store, 8, name).0, ["o/kernel", "o/boot", "boot"]);
    }
    assert_eq!(runs(&store, 7, "boot").0, ["o/boot", "boot"]);
    assert_eq!(runs(&store, 8, "o/other").0, ["o/other"]);
    assert_eq!(runs(&store, 8, "o/never").0, ["o/never"]);
}

#[test]
fn the_changes_that_wait_for_one_name_are_answered_soonest_first() {
    let (store, code) = founded();
    schedule(&store, 5, Change::Set(entry("o/one", code))).unwrap();
    schedule(&store, 300, set_with("o/one", code, 1)).unwrap();
    schedule(&store, 6, Change::Set(entry("o/other", code))).unwrap();
    assert_eq!(waits(&store, "o/one"), [5, 300]);
    assert_eq!(waits(&store, "o/other"), [6]);
    assert!(waits(&store, "o/never").is_empty());
}

#[test]
fn asking_for_one_name_reads_no_more_when_more_names_run_and_wait() {
    let (store, code) = founded();
    schedule(&store, 5, rename("boot", "o/boot")).unwrap();
    let reads = |store: &MockHost| {
        store.borrow_mut().work = Default::default();
        assert_eq!(
            program(store, 4, "boot"),
            Some(("boot".into(), BlobId::Sha256([1; 32])))
        );
        assert_eq!(standing(store, 5, "boot").waits.len(), 1);
        let work = store.borrow().work;
        (work.gets, work.scanned)
    };
    let one_more_as_it_comes_due = |store: &MockHost| {
        let read_for = |names: &[&str]| {
            store.borrow_mut().work = Default::default();
            let asked = Query::Standing {
                names: names.iter().copied().map(String::from).collect(),
                at_height: 5,
            };
            Programs::query(&store.query(env(5, Origin::Root)), asked).unwrap();
            let work = store.borrow().work;
            (work.gets, work.scanned)
        };
        let (one, two) = (read_for(&["boot"]), read_for(&["boot", "lens"]));
        (two.0 - one.0, two.1 - one.1)
    };
    let among_few = (reads(&store), one_more_as_it_comes_due(&store));
    for other in 0..20 {
        schedule(
            &store,
            3,
            Change::Set(entry(&format!("o/other{other}"), code)),
        )
        .unwrap();
        schedule(
            &store,
            6,
            Change::Set(entry(&format!("o/later{other}"), code)),
        )
        .unwrap();
    }
    fold_to(&store, 3);
    assert_eq!(
        (reads(&store), one_more_as_it_comes_due(&store)),
        among_few,
        "whose turn it is rests on them all, and a query works that out once"
    );
}

#[test]
fn a_network_from_before_names_were_indexed_answers_the_same_and_indexes_at_its_next_op() {
    let (store, code) = founded();
    let boot = BlobId::Sha256([1; 32]);
    schedule(&store, 5, rename("boot", "o/boot")).unwrap();
    fold_to(&store, 5);
    schedule(&store, 8, rename("o/boot", "o/kernel")).unwrap();
    schedule(&store, 9, Change::Set(entry("o/kernel", code))).unwrap();
    let answers = |store: &MockHost| {
        assert_eq!(program(store, 6, "boot"), Some(("o/boot".into(), boot)));
        assert_eq!(program(store, 8, "boot"), Some(("o/kernel".into(), boot)));
        assert_eq!(program(store, 9, "boot"), Some(("o/kernel".into(), code)));
        let (names, runs_as) = runs(store, 9, "o/kernel");
        assert_eq!(names, ["o/kernel", "o/boot", "boot"]);
        assert_eq!(runs_as, Some(("o/kernel".into(), code)));
        assert_eq!(runs(store, 6, "boot").0, ["o/boot", "boot"]);
        assert_eq!(standing(store, 9, "boot").waits.len(), 2);
    };
    answers(&store);
    let indexed = store.borrow().state.clone();
    let before_names = |key: &[u8]| {
        let written = [
            &b"touching/"[..],
            b"program-name/",
            b"called/",
            b"names-indexed",
        ];
        !written.iter().any(|prefix| key.starts_with(prefix))
    };
    store.borrow_mut().state.retain(|key, _| before_names(key));
    assert_ne!(store.borrow().state, indexed);
    answers(&store);
    fold_to(&store, 5);
    assert_eq!(
        store.borrow().state,
        indexed,
        "the rows each change writes as it is scheduled"
    );
}

#[test]
fn a_page_of_programs_carries_each_code_and_no_params() {
    let (store, code) = founded();
    schedule(&store, 5, Change::Set(entry("o/new", code))).unwrap();
    let listed = |height| {
        let mut listed = Vec::new();
        let mut after = None;
        loop {
            let page = PageRequest {
                after,
                limit: Some(1),
            };
            let asked = Query::Programs { page };
            let ctx = store.query(env(height, Origin::Root));
            let Reply::Running(page) = Programs::query(&ctx, asked).unwrap() else {
                panic!("a page of what runs");
            };
            let running = page.items.into_iter();
            listed.extend(running.map(|running| (running.program, running.code)));
            after = page.next;
            if after.is_none() {
                listed.retain(|(program, _)| !seat(program));
                return listed;
            }
        }
    };
    let boot = ("boot".to_owned(), BlobId::Sha256([1; 32]));
    let new = ("o/new".to_owned(), code);
    assert_eq!(listed(4), std::slice::from_ref(&boot));
    assert_eq!(listed(5), [boot.clone(), new.clone()]);
    fold_to(&store, 5);
    assert_eq!(listed(5), [boot, new]);
}
