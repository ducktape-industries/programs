// Who changes the programs role: the validators' vote, or the account that holds a name, at
// least `NOTICE` blocks ahead, only the code of a program that fills a role; who holds a name,
// and what the vote's word does to the changes accounts made.

use ::program::{AccountNumber, Error, ExecCtx, Principal, QueryCtx};
use identity_contract::mock::HostIdentity;
use identity_contract::{Kind, Profile};

use super::landed::{announced, with_a_listener};
use super::*;
use crate::rules::{BY, OWNERS};
use crate::{Holder, LET_UPDATE_KIND, NOTICE, Pending};

mod two_writers;

const CAROL: AccountNumber = 7;
const DAN: AccountNumber = 8;
const EVE: AccountNumber = 9;
const FORGES_OWN: AccountNumber = 40;
const TIP: u64 = 10;
const EARLIEST: u64 = TIP + 1 + NOTICE;

fn seated() -> (MockHost, BlobId) {
    let store = MockHost::default();
    crate::rules::init(
        &store.exec(env(0, Origin::Root)),
        genesis(
            ["chat", "forge", "activity", "files"]
                .map(|program| entry(program, BlobId::Sha256([1; 32])))
                .into(),
            vec![View {
                name: "lens".into(),
                view: BlobId::Sha256([2; 32]),
            }],
            vec!["activity".into()],
        ),
    )
    .unwrap();
    store.identity(vec![Profile {
        number: FORGES_OWN,
        name: "forge".into(),
        kind: Kind::System("forge".into()),
    }]);
    let blobs = blobs_role(&store);
    fold_to(&store, TIP + 1);
    let handed = [
        ("chat", CAROL),
        ("forge", DAN),
        ("activity", EVE),
        ("lens", CAROL),
    ];
    for (name, account) in handed {
        run(&store, vote(), own(name, Holder::Account(account))).unwrap();
    }
    let code = readable(&store, &blobs, b"wasm");
    (store, code)
}

fn by(account: AccountNumber) -> Env {
    Env {
        height: TIP + 1,
        ..MockHost::env(crate::PROGRAM)
    }
    .signed([account as u8; 32], Some(account))
}

fn vote() -> Env {
    authority(TIP + 1)
}

fn run(store: &MockHost, env: Env, op: Op) -> Result<(), Error> {
    let op = over_what_runs(store, &env, op);
    store.attempt(|| Programs::execute(&store.exec(env), op))
}

fn refusal(store: &MockHost, env: Env, op: Op) -> Error {
    let op = over_what_runs(store, &env, op);
    store.refused(|| Programs::execute(&store.exec(env), op))
}

fn refused(store: &MockHost, env: Env, op: Op) -> String {
    refusal(store, env, op).code
}

fn at(height: u64, change: Change) -> Op {
    Op::ScheduleOver {
        scheduled: Scheduled { height, change },
        expected: None,
    }
}

fn set(program: &str, code: BlobId) -> Change {
    Change::Set(entry(program, code))
}

fn cancel_at(height: u64, program: &str) -> Op {
    Op::Cancel {
        height,
        program: program.into(),
    }
}

fn own(program: &str, holder: Holder) -> Op {
    Op::Own {
        program: program.into(),
        holder,
    }
}

fn owner(store: &MockHost, name: &str) -> Option<Holder> {
    let asked = Query::Owner(name.into());
    match Programs::query(&store.query(env(TIP + 1, Origin::Root)), asked).unwrap() {
        Reply::Owner { holder, .. } => holder,
        other => panic!("{other:?}"),
    }
}

fn waiting(store: &MockHost) -> Vec<(u64, String, Option<AccountNumber>)> {
    let asked = Query::Scheduled {
        page: PageRequest::default(),
    };
    match Programs::query(&store.query(env(TIP + 1, Origin::Root)), asked).unwrap() {
        Reply::Scheduled(page) => page
            .items
            .into_iter()
            .map(|Pending { height, change, by }| (height, change.program().to_owned(), by))
            .collect(),
        other => panic!("{other:?}"),
    }
}

fn code_at(store: &MockHost, height: u64, program: &str) -> Option<BlobId> {
    match Programs::query(&store.query(env(height, Origin::Root)), Query::At(height)).unwrap() {
        Reply::Programs(entries) => entries
            .into_iter()
            .find(|entry| entry.program == program)
            .map(|entry| entry.code),
        other => panic!("{other:?}"),
    }
}

fn views_at(store: &MockHost, height: u64) -> Vec<String> {
    match Programs::query(
        &store.query(env(height, Origin::Root)),
        Query::ViewsAt { at_height: height },
    )
    .unwrap()
    {
        Reply::Views(views) => views.into_iter().map(|view| view.name).collect(),
        other => panic!("{other:?}"),
    }
}

fn view_of(name: &str, code: BlobId) -> Change {
    Change::SetView(View {
        name: name.into(),
        view: code,
    })
}

#[test]
fn an_accounts_change_lands_no_sooner_than_notice_blocks_after_it_is_made() {
    let (store, code) = seated();
    assert_eq!(
        refused(&store, by(CAROL), at(EARLIEST - 1, set("chat", code))),
        code::INVALID_INPUT,
        "one block short of the notice"
    );
    run(&store, by(CAROL), at(EARLIEST, set("chat", code))).unwrap();
    assert_eq!(waiting(&store), [(EARLIEST, "chat".into(), Some(CAROL))]);
    assert_ne!(code_at(&store, EARLIEST - 1, "chat"), Some(code));
    assert_eq!(code_at(&store, EARLIEST, "chat"), Some(code));
    fold_to(&store, EARLIEST);
    assert_eq!(code_at(&store, EARLIEST, "chat"), Some(code));
    assert!(waiting(&store).is_empty());
    assert!(
        !BY.has(
            &store.query(env(EARLIEST, Origin::Root)),
            &(EARLIEST, "chat".into())
        ),
        "fold clears who made it"
    );
}

#[test]
fn an_account_changes_a_name_it_holds_but_never_a_role_or_a_hook() {
    let (store, code) = seated();
    let cases: Vec<(&str, Env, Change)> = vec![
        (
            "a role's program the vote holds",
            by(EVE),
            set("valset", code),
        ),
        ("the programs role itself", by(EVE), set("programs", code)),
        (
            "a publish that fills a role",
            by(EVE),
            Change::Publish {
                entry: entry("chat", code),
                roles: vec!["scheduler".into()],
            },
        ),
        ("set a hook", by(EVE), Change::SetHook("chat".into())),
        (
            "remove a hook",
            by(EVE),
            Change::RemoveHook("activity".into()),
        ),
        (
            "remove a hooked program",
            by(EVE),
            Change::Remove("activity".into()),
        ),
        (
            "no account",
            by(EVE).signed([9; 32], None),
            set("chat", code),
        ),
        (
            "a chain frame",
            Env {
                sender: Some(Principal::Root),
                ..by(EVE)
            }
            .root(),
            set("chat", code),
        ),
    ];
    for (what, env, change) in cases {
        assert_eq!(
            refused(&store, env, at(EARLIEST, change)),
            code::UNAUTHORIZED,
            "{what}"
        );
    }
    run(&store, by(EVE), at(EARLIEST, set("activity", code))).unwrap();
    run(
        &store,
        by(DAN),
        at(EARLIEST, Change::Remove("forge".into())),
    )
    .unwrap();
    run(&store, by(CAROL), at(EARLIEST + 1, set("chat", code))).unwrap();
    run(&store, by(DAN), at(EARLIEST, set("o/trade", code))).unwrap();
    run(
        &store,
        by(DAN),
        at(
            EARLIEST + 1,
            Change::Publish {
                entry: entry("o/board", code),
                roles: Vec::new(),
            },
        ),
    )
    .unwrap();
    let through_harness = by(CAROL).from_program("harness", Some(CAROL));
    let again = at(EARLIEST + 2, set_with("chat", code, 1));
    run(&store, through_harness, again).unwrap();
    assert_eq!(
        waiting(&store),
        [
            (EARLIEST, "activity".into(), Some(EVE)),
            (EARLIEST, "forge".into(), Some(DAN)),
            (EARLIEST, "o/trade".into(), Some(DAN)),
            (EARLIEST + 1, "chat".into(), Some(CAROL)),
            (EARLIEST + 1, "o/board".into(), Some(DAN)),
            (EARLIEST + 2, "chat".into(), Some(CAROL)),
        ]
    );
    fold_to(&store, EARLIEST + 2);
    assert_eq!(code_at(&store, EARLIEST + 2, "o/trade"), Some(code));
    assert_eq!(code_at(&store, EARLIEST + 2, "chat"), Some(code));
    assert_eq!(code_at(&store, EARLIEST + 2, "forge"), None);
}

#[test]
fn the_holder_of_a_roles_program_sets_its_code_and_only_the_vote_moves_it() {
    let (store, code) = seated();
    let holders = Holder::Accounts(vec![CAROL, DAN]);
    let egress = MockHost::role(abi::role::EGRESS);
    run(&store, vote(), own(&egress, holders)).unwrap();
    let vote_only: Vec<(&str, Change)> = vec![
        ("remove", Change::Remove(egress.clone())),
        (
            "publish with no roles",
            Change::Publish {
                entry: entry(&egress, code),
                roles: Vec::new(),
            },
        ),
        (
            "rename",
            Change::Rename {
                from: egress.clone(),
                to: "o/egress".into(),
            },
        ),
    ];
    for (what, change) in vote_only {
        let refused = refusal(&store, by(CAROL), at(EARLIEST, change));
        assert_eq!(refused.code, code::UNAUTHORIZED, "{what}");
        assert!(refused.message.contains("fills a role"), "{what}");
    }
    assert_eq!(
        refused(&store, by(EVE), at(EARLIEST, set(&egress, code))),
        code::UNAUTHORIZED,
        "a stranger"
    );
    run(&store, by(CAROL), at(EARLIEST, set(&egress, code))).unwrap();
    let again = at(EARLIEST + 1, set_with(&egress, code, 1));
    run(&store, by(DAN), again).unwrap();
    run(&store, by(DAN), cancel_at(EARLIEST + 1, &egress)).unwrap();
    assert_eq!(waiting(&store), [(EARLIEST, egress.clone(), Some(CAROL))]);
    fold_to(&store, EARLIEST);
    assert_eq!(code_at(&store, EARLIEST, &egress), Some(code));
    let read = store.query(env(EARLIEST, Origin::Root));
    let roles = crate::rules::roles_at(&read, EARLIEST).unwrap();
    assert!(crate::role_bound(&roles, &egress), "a Set leaves its roles");
}

#[test]
fn a_stranger_is_refused_by_name_of_the_holder_and_how_it_hands_a_name_on() {
    let (store, code) = seated();
    let changes = [
        set("chat", code),
        view_of("lens", code),
        Change::Remove("chat".into()),
    ];
    for change in changes {
        let refused = refusal(&store, by(EVE), at(EARLIEST, change.clone()));
        assert_eq!(refused.code, code::UNAUTHORIZED, "{change:?}");
        let says = &refused.message;
        assert!(says.contains("account 7") && says.contains("Own"), "{says}");
    }
    let refused = refusal(&store, by(EVE), at(EARLIEST, set("files", code)));
    assert_eq!(refused.code, code::UNAUTHORIZED);
    let says = &refused.message;
    assert!(
        says.contains("the validators' vote") && says.contains("Own"),
        "{says}"
    );
    assert!(waiting(&store).is_empty());
    run(&store, by(CAROL), at(EARLIEST, set("chat", code))).unwrap();
    run(&store, vote(), at(EARLIEST, set("files", code))).unwrap();
}

#[test]
fn the_first_account_to_set_a_free_name_holds_it_through_its_removal() {
    let (store, code) = seated();
    assert_eq!(owner(&store, "o/trade"), None);
    run(&store, by(DAN), at(EARLIEST, set("o/trade", code))).unwrap();
    assert_eq!(
        owner(&store, "o/trade"),
        Some(Holder::Account(DAN)),
        "held from its schedule, before it lands"
    );
    assert_eq!(
        refused(&store, by(EVE), at(EARLIEST + 1, set("o/trade", code))),
        code::UNAUTHORIZED,
        "a second account within the notice"
    );
    run(&store, by(EVE), at(EARLIEST, view_of("o/market", code))).unwrap();
    assert_eq!(owner(&store, "o/market"), Some(Holder::Account(EVE)));
    let then = |height: u64, account| Env {
        height,
        ..by(account)
    };
    let removed = EARLIEST + 1 + NOTICE;
    let removal = at(removed, Change::Remove("o/trade".into()));
    run(&store, then(EARLIEST + 1, DAN), removal).unwrap();
    fold_to(&store, removed);
    assert_eq!(code_at(&store, removed, "o/trade"), None);
    fold_to(&store, removed + 1);
    let again = at(removed + 1 + NOTICE, set("o/trade", code));
    assert_eq!(
        refused(&store, then(removed + 1, EVE), again.clone()),
        code::UNAUTHORIZED,
        "a removal keeps the holder"
    );
    assert_eq!(owner(&store, "o/trade"), Some(Holder::Account(DAN)));
    run(&store, then(removed + 1, DAN), again).unwrap();
}

#[test]
fn a_founded_name_is_the_votes_and_its_holder_or_the_vote_hands_it_on() {
    let (store, code) = seated();
    assert_eq!(owner(&store, "files"), Some(Holder::Vote));
    assert_eq!(
        refused(&store, by(EVE), own("files", Holder::Account(EVE))),
        code::UNAUTHORIZED,
        "a stranger takes no name"
    );
    assert_eq!(
        refused(&store, by(EVE), own("ghost", Holder::Account(EVE))),
        code::NOT_FOUND,
        "nobody holds a free name to hand on"
    );
    run(&store, vote(), own("files", Holder::Account(EVE))).unwrap();
    run(&store, by(EVE), at(EARLIEST, set("files", code))).unwrap();
    run(&store, by(EVE), own("files", Holder::Account(DAN))).unwrap();
    assert_eq!(owner(&store, "files"), Some(Holder::Account(DAN)));
    let refused_eve = refusal(&store, by(EVE), at(EARLIEST + 1, set("files", code)));
    assert_eq!(refused_eve.code, code::UNAUTHORIZED);
    assert!(refused_eve.message.contains("account 8"), "{refused_eve:?}");
    assert_eq!(
        refused(&store, by(EVE), cancel_at(EARLIEST, "files")),
        code::UNAUTHORIZED,
        "nor cancels its own change once it handed the name on"
    );
    run(&store, by(DAN), cancel_at(EARLIEST, "files")).unwrap();
    run(&store, by(DAN), own("files", Holder::Vote)).unwrap();
    assert_eq!(
        refused(&store, by(DAN), at(EARLIEST, set("files", code))),
        code::UNAUTHORIZED
    );
    run(&store, vote(), own("files", Holder::Account(CAROL))).unwrap();
    assert_eq!(owner(&store, "files"), Some(Holder::Account(CAROL)));
    run(&store, vote(), at(5_000, set("o/new", code))).unwrap();
    assert_eq!(
        owner(&store, "o/new"),
        Some(Holder::Vote),
        "the vote's first set"
    );
    assert_eq!(
        refused(&store, by(EVE), at(5_001, set("o/new", code))),
        code::UNAUTHORIZED
    );
}

#[test]
fn a_name_with_no_record_that_runs_is_listed_or_waits_is_the_votes() {
    let (store, code) = seated();
    run(&store, by(DAN), at(EARLIEST, set("o/trade", code))).unwrap();
    let ctx = store.exec(env(TIP, Origin::Root));
    for name in ["chat", "lens", "o/trade"] {
        OWNERS.remove(&ctx, &name.to_owned());
    }
    for name in ["chat", "lens", "o/trade"] {
        assert_eq!(owner(&store, name), Some(Holder::Vote), "{name}");
    }
    assert_eq!(owner(&store, "ghost"), None);
    assert_eq!(
        refused(&store, by(CAROL), at(EARLIEST + 1, set("chat", code))),
        code::UNAUTHORIZED
    );
    assert_eq!(
        refused(&store, by(DAN), at(EARLIEST + 1, set("o/trade", code))),
        code::UNAUTHORIZED
    );
    run(&store, vote(), own("chat", Holder::Account(CAROL))).unwrap();
    run(&store, by(CAROL), at(EARLIEST + 1, set("chat", code))).unwrap();
}

#[test]
fn every_account_a_holder_lists_changes_the_name_and_hands_it_on() {
    let (store, code) = seated();
    let both = Holder::Accounts(vec![CAROL, DAN]);
    run(&store, vote(), own("files", both.clone())).unwrap();
    assert_eq!(owner(&store, "files"), Some(both));
    run(&store, by(DAN), at(EARLIEST, set("files", code))).unwrap();
    let again = at(EARLIEST + 1, set_with("files", code, 1));
    run(&store, by(CAROL), again).unwrap();
    let stranger = refusal(&store, by(EVE), at(EARLIEST + 2, set("files", code)));
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    let says = &stranger.message;
    assert!(
        says.contains("accounts 7, 8") && says.contains("Own"),
        "{says}"
    );
    run(&store, by(DAN), cancel_at(EARLIEST + 1, "files")).unwrap();
    assert_eq!(
        refused(&store, by(EVE), own("files", Holder::Account(EVE))),
        code::UNAUTHORIZED
    );
    for who in [vote(), by(CAROL)] {
        assert_eq!(
            refused(&store, who, own("files", Holder::Accounts(Vec::new()))),
            code::INVALID_INPUT,
            "a list of no accounts"
        );
    }
    run(
        &store,
        by(DAN),
        own("files", Holder::Accounts(vec![DAN, EVE])),
    )
    .unwrap();
    assert_eq!(
        refused(&store, by(CAROL), at(EARLIEST + 3, set("files", code))),
        code::UNAUTHORIZED,
        "an account the new list leaves out"
    );
    let by_the_new_holder = at(EARLIEST + 3, set_with("files", code, 2));
    run(&store, by(EVE), by_the_new_holder).unwrap();
}

#[test]
fn a_change_the_vote_left_waiting_holds_the_name_against_accounts() {
    let (store, code) = seated();
    run(&store, vote(), at(5_000, set("chat", code))).unwrap();
    let another = set_with("chat", code, 2);
    assert_eq!(
        refused(&store, by(CAROL), at(EARLIEST, another)),
        code::WRONG_STATE
    );
    run(&store, vote(), cancel_at(5_000, "chat")).unwrap();
    run(&store, by(CAROL), at(EARLIEST, set("chat", code))).unwrap();
}

#[test]
fn the_votes_removal_takes_the_names_changes_along_and_the_name_stays_its_holders() {
    let (store, code) = seated();
    run(&store, by(CAROL), at(EARLIEST, set("chat", code))).unwrap();
    run(&store, by(DAN), at(EARLIEST, set("forge", code))).unwrap();
    run(
        &store,
        vote(),
        at(EARLIEST + 2, Change::Remove("chat".into())),
    )
    .unwrap();
    assert_eq!(
        waiting(&store),
        [
            (EARLIEST, "forge".into(), Some(DAN)),
            (EARLIEST + 2, "chat".into(), None),
        ]
    );
    fold_to(&store, EARLIEST + 2);
    assert_eq!(code_at(&store, EARLIEST + 2, "chat"), None);
    fold_to(&store, EARLIEST + 3);
    let later = |account| Env {
        height: EARLIEST + 3,
        ..by(account)
    };
    let again = at(EARLIEST + 3 + NOTICE, set("chat", code));
    assert_eq!(
        refused(&store, later(EVE), again.clone()),
        code::UNAUTHORIZED
    );
    run(&store, later(CAROL), again).unwrap();
}

#[test]
fn the_votes_change_takes_every_change_an_account_made_to_its_name_along() {
    let (store, code) = seated();
    run(&store, by(CAROL), at(EARLIEST + 5, set("chat", code))).unwrap();
    run(&store, by(CAROL), at(EARLIEST + 9, set("chat", code))).unwrap();
    run(&store, by(DAN), at(EARLIEST + 5, set("forge", code))).unwrap();
    run(&store, by(EVE), at(EARLIEST, view_of("o/trade", code))).unwrap();
    run(&store, by(EVE), at(EARLIEST, set("o/board", code))).unwrap();
    run(&store, by(CAROL), at(EARLIEST, view_of("lens", code))).unwrap();
    run(&store, vote(), at(EARLIEST + 5, set("chat", code))).unwrap();
    run(
        &store,
        vote(),
        at(EARLIEST + 5, Change::Remove("forge".into())),
    )
    .unwrap();
    run(&store, vote(), at(EARLIEST + 1, set("o/trade", code))).unwrap();
    run(&store, vote(), at(EARLIEST + 1, view_of("o/board", code))).unwrap();
    run(
        &store,
        vote(),
        at(EARLIEST + 1, Change::RemoveView("lens".into())),
    )
    .unwrap();
    assert_eq!(
        waiting(&store),
        [
            (EARLIEST + 1, "lens".into(), None),
            (EARLIEST + 1, "o/board".into(), None),
            (EARLIEST + 1, "o/trade".into(), None),
            (EARLIEST + 5, "chat".into(), None),
            (EARLIEST + 5, "forge".into(), None),
        ]
    );
}

#[test]
fn the_votes_change_over_an_accounts_removal_meets_what_runs() {
    let (store, code) = seated();
    run(
        &store,
        by(CAROL),
        at(EARLIEST, Change::Remove("chat".into())),
    )
    .unwrap();
    assert_eq!(
        refused(&store, vote(), at(EARLIEST + 1, view_of("chat", code))),
        code::ALREADY_EXISTS,
        "chat runs till the vote removes it"
    );
    assert_eq!(waiting(&store), [(EARLIEST, "chat".into(), Some(CAROL))]);
    run(
        &store,
        vote(),
        at(EARLIEST + 10, Change::Remove("chat".into())),
    )
    .unwrap();
    assert_eq!(waiting(&store), [(EARLIEST + 10, "chat".into(), None)]);
}

#[test]
fn the_votes_removal_of_what_only_an_account_would_add_leaves_nothing_waiting() {
    let (store, code) = seated();
    run(&store, by(CAROL), at(EARLIEST, set("o/trade", code))).unwrap();
    run(&store, by(DAN), at(EARLIEST, view_of("o/board", code))).unwrap();
    run(
        &store,
        vote(),
        at(EARLIEST + 10, Change::Remove("o/trade".into())),
    )
    .unwrap();
    run(
        &store,
        vote(),
        at(EARLIEST + 10, Change::RemoveView("o/board".into())),
    )
    .unwrap();
    assert!(waiting(&store).is_empty());
    assert_eq!(
        refused(
            &store,
            by(EVE),
            at(EARLIEST, Change::Remove("ghost".into()))
        ),
        code::NOT_FOUND
    );
}

#[test]
fn the_votes_cancel_of_a_change_already_gone_is_done() {
    let (store, code) = seated();
    run(&store, by(CAROL), at(EARLIEST, set("chat", code))).unwrap();
    run(&store, by(CAROL), cancel_at(EARLIEST, "chat")).unwrap();
    run(&store, vote(), cancel_at(EARLIEST, "chat")).unwrap();
    assert_eq!(
        refused(&store, by(DAN), cancel_at(EARLIEST, "chat")),
        code::UNAUTHORIZED,
        "a stranger's is refused"
    );
}

#[test]
fn only_a_names_holder_cancels_an_accounts_change_and_only_the_vote_the_votes() {
    let (store, code) = seated();
    for (height, params) in (EARLIEST..EARLIEST + 3).zip(1..) {
        let change = set_with("chat", code, params);
        run(&store, by(CAROL), at(height, change)).unwrap();
    }
    assert_eq!(
        refused(&store, by(DAN), cancel_at(EARLIEST, "chat")),
        code::UNAUTHORIZED,
        "a stranger"
    );
    run(&store, by(CAROL), cancel_at(EARLIEST + 2, "chat")).unwrap();
    run(&store, by(CAROL), cancel_at(EARLIEST + 1, "chat")).unwrap();
    let through_harness = by(CAROL).from_program("harness", Some(CAROL));
    run(&store, through_harness, cancel_at(EARLIEST, "chat")).unwrap();
    let read = store.query(env(TIP + 1, Origin::Root));
    for height in EARLIEST..EARLIEST + 3 {
        assert!(
            !BY.has(&read, &(height, "chat".into())),
            "cancel clears {height}"
        );
    }
    run(&store, vote(), at(EARLIEST, set("chat", code))).unwrap();
    assert_eq!(
        refused(&store, by(CAROL), cancel_at(EARLIEST, "chat")),
        code::UNAUTHORIZED,
        "the vote's change"
    );
    run(&store, vote(), at(EARLIEST, set("valset", code))).unwrap();
    assert_eq!(
        refused(&store, by(CAROL), cancel_at(EARLIEST, "valset")),
        code::UNAUTHORIZED,
        "a role's program"
    );
    run(&store, vote(), cancel_at(EARLIEST, "chat")).unwrap();
    run(&store, vote(), cancel_at(EARLIEST, "valset")).unwrap();
    assert!(waiting(&store).is_empty());
}

#[test]
fn the_votes_change_clears_a_stale_maker() {
    let (store, code) = seated();
    let stale = |height: u64| {
        let ctx = store.exec(env(TIP, Origin::Root));
        BY.put(&ctx, &(height, "chat".into()), &CAROL);
    };
    stale(EARLIEST);
    run(&store, vote(), at(EARLIEST, set("chat", code))).unwrap();
    assert_eq!(waiting(&store), [(EARLIEST, "chat".into(), None)]);
    stale(EARLIEST + 1);
    run(
        &store,
        vote(),
        at(EARLIEST + 1, Change::Remove("chat".into())),
    )
    .unwrap();
    assert_eq!(
        waiting(&store),
        [
            (EARLIEST, "chat".into(), None),
            (EARLIEST + 1, "chat".into(), None)
        ]
    );
}

#[test]
fn a_name_an_accounts_removal_frees_is_held_until_it_lands() {
    let (store, code) = seated();
    run(
        &store,
        by(CAROL),
        at(EARLIEST, Change::Remove("chat".into())),
    )
    .unwrap();
    run(
        &store,
        by(CAROL),
        at(EARLIEST, Change::RemoveView("lens".into())),
    )
    .unwrap();
    assert_eq!(
        refused(&store, by(CAROL), at(EARLIEST + 1, view_of("chat", code))),
        code::WRONG_STATE,
        "a view of chat"
    );
    assert_eq!(
        refused(&store, by(CAROL), at(EARLIEST + 1, set("lens", code))),
        code::WRONG_STATE,
        "a program lens"
    );
    run(&store, by(CAROL), cancel_at(EARLIEST, "chat")).unwrap();
    run(&store, by(CAROL), cancel_at(EARLIEST, "lens")).unwrap();
    assert!(waiting(&store).is_empty());
    assert!(code_at(&store, EARLIEST + 1, "chat").is_some());
    assert_eq!(views_at(&store, EARLIEST + 1), ["lens"]);
}

const OWNERS_GROUP: ownership::GroupId = 1;

struct Groups;

impl Program for Groups {
    const NAME: &'static str = "ownership";
    type Op = ();
    type Query = ownership::Query;
    type Reply = ownership::Reply;

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, query: ownership::Query) -> Result<ownership::Reply, Error> {
        Ok(match query {
            ownership::Query::InGroup { group, account } => {
                ownership::Reply::InGroup(group == OWNERS_GROUP && account == CAROL)
            }
            ownership::Query::Group { id } => {
                let owners = ownership::Group {
                    id,
                    name: "owners".into(),
                    manager: ownership::Party::Vote,
                };
                ownership::Reply::Group((id == OWNERS_GROUP).then_some(owners))
            }
            other => panic!("programs asks ownership only InGroup and Group, not {other:?}"),
        })
    }
}

#[test]
fn a_group_holds_a_name_for_each_account_ownership_lists_in_it() {
    let (store, code) = seated();
    store.sibling::<Groups>(MockHost::role(abi::role::OWNERSHIP), &MockHost::default());
    assert_eq!(
        refused(
            &store,
            by(DAN),
            own("forge", Holder::Group(OWNERS_GROUP + 1))
        ),
        code::NOT_FOUND,
        "no such group"
    );
    run(&store, by(DAN), own("forge", Holder::Group(OWNERS_GROUP))).unwrap();
    assert_eq!(owner(&store, "forge"), Some(Holder::Group(OWNERS_GROUP)));
    assert_eq!(
        refused(&store, by(DAN), at(EARLIEST, set("forge", code))),
        code::UNAUTHORIZED,
        "the old holder"
    );
    run(&store, by(CAROL), own("forge", Holder::Group(OWNERS_GROUP))).unwrap();
    run(&store, by(CAROL), at(EARLIEST, set("forge", code))).unwrap();
    assert_eq!(waiting(&store), [(EARLIEST, "forge".into(), Some(CAROL))]);
}

#[test]
fn a_refusal_names_whom_to_ask_and_how() {
    let (store, blobs) = founded_with_blobs();
    fold_to(&store, TIP + 1);
    let code = readable(&store, &blobs, b"wasm");
    let of_the_vote = refusal(&store, by(DAN), at(EARLIEST, set("boot", code))).message;
    assert!(
        of_the_vote.contains("to send this op as a vote of the role programs"),
        "{of_the_vote}"
    );
    run(&store, vote(), own("boot", Holder::Account(CAROL))).unwrap();
    let of_carol = refusal(&store, by(DAN), at(EARLIEST, set("boot", code))).message;
    assert!(
        of_carol.contains(&format!("belongs to account {CAROL}, who")),
        "{of_carol}"
    );
    let over = Op::ScheduleOver {
        scheduled: Scheduled {
            height: EARLIEST,
            change: set("boot", code),
        },
        expected: None,
    };
    let stale = store
        .refused(|| Programs::execute(&store.exec(by(CAROL)), over))
        .message;
    assert!(!stale.contains("BlobId("), "{stale}");
}

#[test]
fn a_program_that_sends_as_other_accounts_changes_by_the_vote_alone() {
    let store = MockHost::default();
    let mut founded = genesis(
        vec![entry("chat", BlobId::Sha256([1; 32]))],
        Vec::new(),
        Vec::new(),
    );
    founded.roles = MockHost::roles_with(abi::role::CROSSPOND, "chat");
    crate::rules::init(&store.exec(env(0, Origin::Root)), founded).unwrap();
    let blobs = blobs_role(&store);
    fold_to(&store, TIP + 1);
    let code = readable(&store, &blobs, b"wasm");
    assert_eq!(
        refused(&store, vote(), own("chat", Holder::Account(CAROL))),
        code::UNAUTHORIZED,
        "the vote hands it to an account"
    );
    OWNERS.put(
        &store.exec(env(TIP + 1, Origin::Root)),
        &"chat".to_owned(),
        &Holder::Account(CAROL),
    );
    let refused = refusal(&store, by(CAROL), at(EARLIEST, set("chat", code)));
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert!(
        refused.message.contains("sends as other accounts"),
        "{}",
        refused.message
    );
    let_updates(&store, DAN);
    let refused = refusal(&store, by(DAN), at(EARLIEST, set("chat", code)));
    assert_eq!(
        refused.code,
        code::UNAUTHORIZED,
        "an account let update every other name that runs"
    );
    run(&store, vote(), own("chat", Holder::Vote)).unwrap();
    run(&store, vote(), at(EARLIEST, set("chat", code))).unwrap();
}

#[test]
fn the_approvals_role_is_held_like_any_other_role() {
    let store = MockHost::default();
    let mut founded = genesis(
        vec![entry("chat", BlobId::Sha256([1; 32]))],
        Vec::new(),
        Vec::new(),
    );
    founded.roles = MockHost::roles_with(abi::role::APPROVALS, "chat");
    crate::rules::init(&store.exec(env(0, Origin::Root)), founded).unwrap();
    let blobs = blobs_role(&store);
    fold_to(&store, TIP + 1);
    let code = readable(&store, &blobs, b"wasm");
    run(&store, vote(), own("chat", Holder::Account(CAROL))).unwrap();
    assert_eq!(owner(&store, "chat"), Some(Holder::Account(CAROL)));
    run(&store, by(CAROL), at(EARLIEST, set("chat", code))).unwrap();
}

fn let_update(account: AccountNumber, may: bool) -> Op {
    Op::LetUpdate { account, may }
}

fn may_update(store: &MockHost, account: AccountNumber) -> Option<bool> {
    let asked = Query::MayUpdate { account };
    match Programs::query(&store.query(env(TIP + 1, Origin::Root)), asked).unwrap() {
        Reply::MayUpdate(may) => may,
        other => panic!("{other:?}"),
    }
}

#[test]
fn only_the_vote_lets_an_account_update_what_runs_and_the_account_gives_it_back() {
    let (store, code) = seated();
    assert_eq!(
        refused(&store, by(CAROL), let_update(DAN, true)),
        code::UNAUTHORIZED,
        "a stranger lets it"
    );
    run(&store, by(DAN), let_update(DAN, true)).unwrap();
    assert_eq!(may_update(&store, DAN), Some(false), "asking lets nobody");
    assert_eq!(
        refused(&store, by(DAN), at(EARLIEST, set("chat", code))),
        code::UNAUTHORIZED,
        "it only asked"
    );
    run(&store, vote(), let_update(DAN, true)).unwrap();
    assert_eq!(may_update(&store, DAN), Some(true));
    run(&store, by(DAN), let_update(DAN, true)).unwrap();
    assert_eq!(
        may_update(&store, DAN),
        Some(true),
        "asking again takes nothing back"
    );
    assert_eq!(may_update(&store, EVE), None);
    assert_eq!(
        refused(&store, by(CAROL), let_update(DAN, false)),
        code::UNAUTHORIZED,
        "a stranger takes it back"
    );
    run(&store, by(DAN), let_update(DAN, false)).unwrap();
    assert_eq!(may_update(&store, DAN), None);
    assert_eq!(
        refused(&store, by(DAN), at(EARLIEST, set("chat", code))),
        code::UNAUTHORIZED,
        "it gave the right back"
    );
    assert_eq!(
        refused(&store, vote(), let_update(DAN, true)),
        code::WRONG_STATE,
        "a vote that passes once it asks no more"
    );
    assert_eq!(may_update(&store, DAN), None);
    let_updates(&store, DAN);
    run(&store, vote(), let_update(DAN, false)).unwrap();
    assert_eq!(may_update(&store, DAN), Some(false), "it asks on");
    run(&store, vote(), let_update(DAN, true)).unwrap();
    assert_eq!(may_update(&store, DAN), Some(true), "it asked all along");
}

fn let_updates(store: &MockHost, account: AccountNumber) {
    run(store, by(account), let_update(account, true)).unwrap();
    run(store, vote(), let_update(account, true)).unwrap();
}

#[test]
fn that_the_vote_let_an_account_update_what_runs_is_announced_once_at_programs_own_address() {
    let (store, _) = seated();
    store.take_emissions();
    let told = |by: Env, may| {
        run(&store, with_a_listener(by), let_update(DAN, may)).unwrap();
        announced(&store)
    };
    assert_eq!(told(by(DAN), true), [], "it only asked");
    let lets = told(vote(), true);
    let [said] = lets.as_slice() else {
        panic!("one announcement: {lets:?}");
    };
    assert_eq!(said.addresses, [crate::PROGRAM]);
    assert_eq!(said.kind, LET_UPDATE_KIND);
    assert_eq!(said.event, abi::encode(&DAN));
    assert_eq!(told(vote(), true), [], "it may already");
    assert_eq!(told(vote(), false), []);
}

#[test]
fn an_account_let_update_what_runs_puts_new_code_under_every_name_and_does_nothing_else() {
    let (store, code) = seated();
    let_updates(&store, DAN);
    let held = Op::OwnNamespace {
        namespace: "o".into(),
        holder: Holder::Account(CAROL),
    };
    run(&store, vote(), held).unwrap();
    run(&store, by(CAROL), at(EARLIEST, set("o/later", code))).unwrap();
    let updated = EARLIEST + 1;
    for name in ["chat", "files", "o/later"] {
        run(&store, by(DAN), at(updated, set(name, code))).unwrap();
        assert_eq!(code_at(&store, updated, name), Some(code), "{name}");
    }
    run(&store, by(DAN), at(updated, view_of("lens", code))).unwrap();
    let params = Entry {
        params: vec![1],
        ..entry("chat", code)
    };
    let more_than_new_code = [
        Change::Set(params),
        set("o/new", code),
        view_of("o/market", code),
        Change::Remove("chat".into()),
        Change::RemoveView("lens".into()),
        Change::SetHook("chat".into()),
        publish("chat", code, &[]),
        Change::Rename {
            from: "chat".into(),
            to: "o/chat".into(),
        },
    ];
    for change in more_than_new_code {
        let shown = format!("{change:?}");
        assert!(
            run(&store, by(DAN), at(updated + 1, change)).is_err(),
            "{shown}"
        );
    }
    assert_eq!(
        refused(&store, by(DAN), own("chat", Holder::Account(DAN))),
        code::UNAUTHORIZED
    );
    assert!(
        run(&store, by(DAN), at(EARLIEST - 1, set("activity", code))).is_err(),
        "sooner than the notice"
    );
    let kept = ["chat", "files", "o/later"].map(|name| owner(&store, name));
    let holders = [
        Some(Holder::Account(CAROL)),
        Some(Holder::Vote),
        Some(Holder::Account(CAROL)),
    ];
    assert_eq!(kept, holders);
    run(&store, by(CAROL), cancel_at(updated, "chat")).unwrap();
    assert_ne!(
        code_at(&store, updated, "chat"),
        Some(code),
        "its holder cancels it"
    );
}

#[test]
fn an_update_records_a_name_with_no_record_as_the_votes_not_the_updaters() {
    let (store, code) = seated();
    let_updates(&store, DAN);
    OWNERS.remove(&store.exec(env(TIP, Origin::Root)), &"files".to_owned());
    run(&store, by(DAN), at(EARLIEST, set("files", code))).unwrap();
    assert_eq!(owner(&store, "files"), Some(Holder::Vote));
}

#[test]
fn the_program_that_acts_with_the_right_is_the_votes_alone_to_change_while_it_has_it() {
    let (store, code) = seated();
    let forge = || at(EARLIEST, set("forge", code));
    run(&store, by(DAN), forge()).unwrap();
    run(&store, by(FORGES_OWN), let_update(FORGES_OWN, true)).unwrap();
    assert_eq!(
        refused(&store, vote(), let_update(FORGES_OWN, true)),
        code::WRONG_STATE,
        "its holder's change waits, which the vote may not have seen"
    );
    assert_eq!(may_update(&store, FORGES_OWN), Some(false));
    run(&store, by(DAN), cancel_at(EARLIEST, "forge")).unwrap();
    run(&store, by(CAROL), at(EARLIEST, set("chat", code))).unwrap();
    run(&store, vote(), let_update(FORGES_OWN, true)).unwrap();
    let its_holders = [
        set("forge", code),
        Change::Remove("forge".into()),
        publish("forge", code, &[]),
        Change::Rename {
            from: "forge".into(),
            to: "o/forge".into(),
        },
    ];
    for change in its_holders {
        let refused = refusal(&store, by(DAN), at(EARLIEST, change.clone()));
        assert_eq!(refused.code, code::UNAUTHORIZED, "{change:?}");
        let says = &refused.message;
        assert!(says.contains("only the validators' vote"), "{says}");
    }
    run(&store, by(DAN), at(EARLIEST, set("o/new", code))).unwrap();
    run(&store, by(FORGES_OWN), forge()).unwrap();
    run(&store, by(DAN), cancel_at(EARLIEST, "forge")).unwrap();
    run(&store, vote(), forge()).unwrap();
    run(&store, vote(), cancel_at(EARLIEST, "forge")).unwrap();
    run(&store, by(FORGES_OWN), let_update(FORGES_OWN, false)).unwrap();
    run(&store, by(DAN), forge()).unwrap();
}

#[test]
fn a_name_removed_while_its_program_had_the_right_is_not_its_holders_to_take_again() {
    let (store, code) = seated();
    let_updates(&store, FORGES_OWN);
    run(&store, vote(), at(TIP + 2, Change::Remove("forge".into()))).unwrap();
    fold_to(&store, TIP + 2);
    run(&store, vote(), own("chat", Holder::Account(DAN))).unwrap();
    let later = Env {
        height: TIP + 2,
        ..by(DAN)
    };
    let takes_it = [
        set("forge", code),
        publish("forge", code, &[]),
        Change::Rename {
            from: "chat".into(),
            to: "forge".into(),
        },
    ];
    for change in takes_it {
        assert_eq!(
            refused(&store, later.clone(), at(EARLIEST + 1, change.clone())),
            code::UNAUTHORIZED,
            "{change:?}"
        );
    }
}
