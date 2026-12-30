//! Files on a `MockChain` beside the access program: who owns a path, the list its owner sets
//! there, the gate deciding each commit by the nearest list, and a list moving and going with
//! its path.
use ::program::{MockChain, Origin, Ownership, Party};
use access_role::Writers;
use identity_role::mock::Profiles as _;

use super::*;

const ADA: &[u8] = b"ada";
const BO: &[u8] = b"bo";
const CY: &[u8] = b"cy";
const DEE: &[u8] = b"dee";

fn chain() -> MockChain {
    let mut chain = MockChain::default();
    chain.seat::<Files>(PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<Roster>(programs::PROGRAM);
    for (program, number) in [(PROGRAM, 900), ("access", 901), ("harness", 902)] {
        chain.register(program, number);
    }
    for (key, number, name) in [(ADA, 1, "ada"), (BO, 2, "bo"), (CY, 3, "cy")] {
        chain.hold(key, number);
        chain.profile(profile(number, name));
    }
    chain
}

fn text_change(chain: &MockChain, path: &str, text: &str) -> Change {
    let chunk = chain.put_blob(CHUNK, text.as_bytes().to_vec()).unwrap();
    Change::Put {
        path: path.into(),
        exec: false,
        meta: BTreeMap::new(),
        content: Content::Chunks {
            size: text.len() as u64,
            chunks: vec![chunk],
        },
    }
}

fn commit_as(chain: &MockChain, origin: Origin, changes: Vec<Change>) -> Result<(), Error> {
    let Reply::Head(head) = chain.query(PROGRAM, &Query::Head).unwrap() else {
        panic!("a head");
    };
    let op = Op::Commit {
        base: head.map(|row| row.id),
        message: "work".into(),
        changes,
    };
    chain.submit(origin, PROGRAM, &op).map(drop)
}

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn write(chain: &MockChain, key: &[u8], path: &str) -> Result<(), Error> {
    let text = String::from_utf8(key.to_vec()).unwrap();
    let change = text_change(chain, path, &text);
    commit_as(chain, signed(key), vec![change])
}

fn list(chain: &MockChain, key: &[u8], path: &str, list: Option<Ownership>) -> Result<(), Error> {
    let set = access::Op::Set {
        program: PROGRAM.into(),
        key: path.into(),
        list,
    };
    chain.submit(signed(key), "access", &set).map(drop)
}

fn accounts(numbers: &[u64]) -> Ownership {
    Ownership::Listed(numbers.iter().copied().map(Party::Account).collect())
}

fn asked(chain: &MockChain, query: access::Query) -> access::Reply {
    chain.query("access", &query).unwrap()
}

fn owner(chain: &MockChain, path: &str) -> Option<Party> {
    let query = access::Query::Resource {
        program: PROGRAM.into(),
        key: path.into(),
    };
    match asked(chain, query) {
        access::Reply::Resource(resource) => resource.owner,
        other => panic!("{other:?}"),
    }
}

fn listed(chain: &MockChain, path: &str) -> Option<Ownership> {
    let query = access::Query::List {
        program: PROGRAM.into(),
        key: path.into(),
    };
    match asked(chain, query) {
        access::Reply::List(list) => list,
        other => panic!("{other:?}"),
    }
}

fn code_of(result: Result<(), Error>) -> String {
    result.expect_err("refused").code
}

fn text(chain: &MockChain, path: &str) -> String {
    let read = Query::Read {
        path: path.into(),
        at: None,
        offset: 0,
        len: u64::MAX,
    };
    let Reply::Contents(contents) = chain.query(PROGRAM, &read).unwrap() else {
        panic!("contents");
    };
    String::from_utf8(contents.bytes).unwrap()
}

#[test]
fn a_commit_by_the_files_trait_answers_to_the_list_too() {
    let chain = chain();
    write(&chain, ADA, "/docs/a").unwrap();
    list(&chain, ADA, "/docs/a", Some(Ownership::Owner)).unwrap();
    let Reply::Head(Some(head)) = chain.query(PROGRAM, &Query::Head).unwrap() else {
        panic!("a head");
    };
    let commit = |key: &[u8]| {
        let change = files_trait::Change::Remove {
            path: "/docs/a".into(),
        };
        let commit = files_trait::Op::Commit(files_trait::Commit {
            base: Some(files_trait::Snapshot::named(head.id)),
            message: "gone".into(),
            changes: vec![change],
        });
        let sent = ::program::within::Sealed::of::<files_trait::Op>(&commit);
        chain.submit(signed(key), PROGRAM, &sent).map(drop)
    };
    assert_eq!(code_of(commit(BO)), code::UNAUTHORIZED);
    commit(ADA).unwrap();
}

#[test]
fn a_commit_by_the_files_trait_reads_as_files_own_does() {
    let commit = files_trait::Op::Commit(files_trait::Commit {
        base: None,
        message: "gone".into(),
        changes: vec![files_trait::Change::Remove {
            path: "/docs/a".into(),
        }],
    });
    let own = Op::Commit {
        base: None,
        message: "gone".into(),
        changes: vec![Change::Remove {
            path: "/docs/a".into(),
        }],
    };
    let sent = ::program::within::Sealed::of::<files_trait::Op>(&commit);
    assert_eq!(
        crate::describe_by_trait(&sent.bytes()),
        Some(crate::describe(&own))
    );
    let keep = files_trait::Op::Commit(files_trait::Commit {
        base: None,
        message: "mine".into(),
        changes: vec![files_trait::Change::Keep {
            path: "/docs/a".into(),
        }],
    });
    let guard = Op::Guard {
        path: "/docs/a".into(),
    };
    let sent = ::program::within::Sealed::of::<files_trait::Op>(&keep);
    assert_eq!(
        crate::describe_by_trait(&sent.bytes()),
        Some(crate::describe(&guard))
    );
}

#[test]
fn a_path_no_list_covers_is_anyones_and_its_maker_owns_it_and_the_folders_it_made() {
    let chain = chain();
    write(&chain, ADA, "/docs/a").unwrap();
    write(&chain, BO, "/docs/a").unwrap();
    write(&chain, BO, "/docs/b").unwrap();
    assert_eq!(owner(&chain, "/docs"), Some(Party::Account(1)));
    assert_eq!(owner(&chain, "/docs/a"), Some(Party::Account(1)));
    assert_eq!(owner(&chain, "/docs/b"), Some(Party::Account(2)));
    let writers = access::Query::Writers {
        program: PROGRAM.into(),
        key: "/docs/a".into(),
    };
    assert_eq!(
        asked(&chain, writers),
        access::Reply::Writers(Writers::Anyone)
    );
}

#[test]
fn the_nearest_list_decides_every_write_and_only_the_owner_sets_one() {
    let chain = chain();
    write(&chain, ADA, "/docs/a").unwrap();
    assert_eq!(
        code_of(list(&chain, BO, "/docs", Some(Ownership::Owner))),
        code::UNAUTHORIZED
    );
    list(&chain, ADA, "/docs", Some(accounts(&[2]))).unwrap();
    write(&chain, BO, "/docs/a").unwrap();
    write(&chain, BO, "/docs/new/deep").unwrap();
    assert_eq!(code_of(write(&chain, CY, "/docs/a")), code::UNAUTHORIZED);
    assert_eq!(
        text(&chain, "/docs/a"),
        "bo",
        "a refused commit leaves the head as it was"
    );
    list(&chain, BO, "/docs/new", Some(Ownership::Anyone)).unwrap();
    write(&chain, CY, "/docs/new/deep").unwrap();
    assert_eq!(
        code_of(write(&chain, CY, "/docs/other")),
        code::UNAUTHORIZED
    );
}

#[test]
fn a_home_stays_the_account_it_was_made_for_and_its_folder_is_the_chains() {
    let chain = chain();
    write(&chain, BO, "/home/ada/from-bo").unwrap();
    assert_eq!(owner(&chain, "/home/ada"), Some(Party::Account(1)));
    assert_eq!(
        code_of(list(&chain, BO, "/home/ada", Some(Ownership::Owner))),
        code::UNAUTHORIZED
    );
    list(&chain, ADA, "/home/ada", Some(Ownership::Owner)).unwrap();
    assert_eq!(
        code_of(write(&chain, BO, "/home/ada/from-bo")),
        code::UNAUTHORIZED
    );
    write(&chain, ADA, "/home/ada/from-bo").unwrap();
    let folder = vec![Change::Mkdir {
        path: "/home/cy".into(),
    }];
    assert_eq!(
        code_of(commit_as(&chain, signed(CY), folder.clone())),
        code::UNAUTHORIZED
    );
    commit_as(&chain, Origin::Root, folder).unwrap();
    chain.hold(DEE, 4);
    chain.profile(profile(4, "ada"));
    assert_eq!(owner(&chain, "/home/ada"), Some(Party::Account(1)));
}

fn home_of(chain: &MockChain, account: u64) -> Option<String> {
    let asked = Query::Homes {
        accounts: vec![account],
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Homes(homes) => homes.into_iter().next().flatten(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn whoever_takes_a_name_gets_a_home_of_their_own_and_never_the_one_made_under_it() {
    let chain = chain();
    assert_eq!(home_of(&chain, 1).as_deref(), Some("/home/ada"));
    write(&chain, ADA, "/home/ada/config.toml").unwrap();
    list(&chain, ADA, "/home/ada", Some(Ownership::Owner)).unwrap();
    chain.profile(profile(1, "ann"));
    chain.hold(DEE, 4);
    chain.profile(profile(4, "ada"));
    assert_eq!(home_of(&chain, 1).as_deref(), Some("/home/ada"));
    assert_eq!(home_of(&chain, 4).as_deref(), Some("/home/ada-4"));
    assert_eq!(
        code_of(write(&chain, DEE, "/home/ada/config.toml")),
        code::UNAUTHORIZED
    );
    assert_eq!(
        code_of(list(&chain, DEE, "/home/ada", None)),
        code::UNAUTHORIZED
    );
    write(&chain, ADA, "/home/ada/config.toml").unwrap();
    write(&chain, DEE, "/home/ada-4/config.toml").unwrap();
    assert_eq!(owner(&chain, "/home/ada-4"), Some(Party::Account(4)));
}

#[test]
fn a_name_that_reads_as_another_accounts_home_gets_one_of_its_own() {
    let chain = chain();
    chain.hold(DEE, 4);
    for name in ["ada-1", "account-1", "bo-2"] {
        chain.profile(profile(4, name));
        assert_eq!(home_of(&chain, 4), Some(format!("/home/{name}-4")));
        assert_eq!(owner(&chain, &format!("/home/{name}")), None);
    }
    chain.profile(profile(4, "a/b"));
    assert_eq!(home_of(&chain, 4).as_deref(), Some("/home/account-4"));
    assert_eq!(home_of(&chain, 99), None);
}

#[test]
fn a_home_nobody_made_is_the_one_accounts_named_so_whoever_has_a_name_that_holds_it() {
    let chain = chain();
    for (number, name) in [(4, "Ada"), (5, "ada lovelace"), (6, "little ada")] {
        chain.profile(profile(number, name));
    }
    let theirs = Some(Party::Account(1));
    assert_eq!(owner(&chain, "/home/ada"), theirs);
    assert_eq!(owner(&chain, "/home/ad"), None);
    chain.profile(profile(7, "ada"));
    assert_eq!(owner(&chain, "/home/ada"), None, "two are named so");
}

#[test]
fn a_numbered_home_somebody_else_makes_is_recorded_to_the_account_its_number_names() {
    let chain = chain();
    write(&chain, ADA, "/home/ada/a").unwrap();
    chain.hold(DEE, 4);
    chain.profile(profile(4, "ada"));
    write(&chain, BO, "/home/ada-4/tools/hello.toml").unwrap();
    assert_eq!(owner(&chain, "/home/ada-4"), Some(Party::Account(4)));
    assert_eq!(home_of(&chain, 4).as_deref(), Some("/home/ada-4"));
    write(&chain, BO, "/home/bo-4/a").unwrap();
    assert_eq!(owner(&chain, "/home/bo-4"), None, "not the home 4 has");
}

#[test]
fn a_folder_made_ahead_of_an_account_is_never_its_home() {
    let chain = chain();
    write(&chain, BO, "/home/zed/tools/hello.toml").unwrap();
    chain.hold(DEE, 4);
    chain.profile(profile(4, "zed"));
    assert_eq!(home_of(&chain, 4).as_deref(), Some("/home/zed-4"));
    assert_eq!(owner(&chain, "/home/zed"), None);
}

#[test]
fn homes_made_before_they_were_recorded_go_to_the_account_that_guards_them() {
    let mut chain = chain();
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    write(&chain, ADA, "/home/ada/a").unwrap();
    write(&chain, BO, "/home/bo/b").unwrap();
    write(&chain, CY, "/home/cy/c").unwrap();
    let guard = Op::Guard {
        path: "/home/ada".into(),
    };
    chain.submit(signed(ADA), PROGRAM, &guard).unwrap();
    let recorded = [
        crate::state::HOMES.prefix().as_bytes().to_vec(),
        crate::state::HOME_OF.prefix().as_bytes().to_vec(),
        crate::state::HOMES_RECORDED.key(),
    ];
    let host = chain.host(PROGRAM);
    host.borrow_mut()
        .state
        .retain(|key, _| !recorded.iter().any(|prefix| key.starts_with(prefix)));
    chain.hold(DEE, 4);
    chain.profile(profile(4, "ada"));
    let replaced = identity_role::Kind::Program {
        category: identity_role::Category::Agent,
        manager: 1,
        script: None,
        standing: identity_role::Standing::Revoked,
    };
    chain.profile(Profile {
        kind: replaced,
        ..profile(5, "cy")
    });
    chain.profile(profile(6, "bo"));
    write(&chain, DEE, "/shared/first").unwrap();
    assert_eq!(
        home_of(&chain, 3).as_deref(),
        Some("/home/cy"),
        "a revoked account claims no name"
    );
    assert_eq!(home_of(&chain, 1).as_deref(), Some("/home/ada"));
    assert_eq!(home_of(&chain, 4).as_deref(), Some("/home/ada-4"));
    assert_eq!(
        owner(&chain, "/home/bo"),
        None,
        "two are named so and no guard says whose it is"
    );
}

#[test]
fn a_home_made_before_params_name_the_homes_folder_stays_its_accounts() {
    let named = ROOTS.with(|roots| roots.take());
    let chain = chain();
    write(&chain, ADA, "/home/ada/a").unwrap();
    ROOTS.with(|roots| roots.replace(named));
    assert_eq!(home_of(&chain, 1).as_deref(), Some("/home/ada"));
    write(&chain, BO, "/shared/first").unwrap();
    assert_eq!(home_of(&chain, 1).as_deref(), Some("/home/ada"));
    assert_eq!(owner(&chain, "/home/ada"), Some(Party::Account(1)));
}

#[test]
fn the_chat_folders_are_chats_and_each_file_in_them_its_uploaders() {
    let chain = chain();
    write(&chain, ADA, "/chat/general/m1/a").unwrap();
    write(&chain, BO, "/chat/general/m2/b").unwrap();
    let chat = Some(Party::Program("chat".into()));
    for folder in ["/chat", "/chat/general", "/chat/general/m1"] {
        assert_eq!(owner(&chain, folder), chat, "{folder}");
        assert_eq!(
            code_of(list(&chain, ADA, folder, Some(Ownership::Owner))),
            code::UNAUTHORIZED,
            "no uploader sets a list on {folder}"
        );
    }
    assert_eq!(owner(&chain, "/chat/general/m1/a"), Some(Party::Account(1)));
    list(&chain, BO, "/chat/general/m2/b", Some(Ownership::Owner)).unwrap();
    let removed = |path: &str| vec![Change::Remove { path: path.into() }];
    for (who, path) in [(ADA, "/chat/general/m2/b"), (BO, "/chat/general")] {
        assert_eq!(
            code_of(commit_as(&chain, signed(who), removed(path))),
            code::UNAUTHORIZED,
            "{path}"
        );
    }
    let folder = vec![Change::Mkdir {
        path: "/chat/random".into(),
    }];
    assert_eq!(
        code_of(commit_as(&chain, signed(CY), folder)),
        code::UNAUTHORIZED
    );
    commit_as(&chain, signed(BO), removed("/chat/general/m2/b")).unwrap();
    commit_as(&chain, signed(ADA), removed("/chat/general/m1/a")).unwrap();
}

#[test]
fn a_move_carries_the_lists_at_and_below_its_path_and_a_remove_drops_them() {
    let chain = chain();
    write(&chain, ADA, "/docs/a/x").unwrap();
    list(&chain, ADA, "/docs/a", Some(Ownership::Owner)).unwrap();
    list(&chain, ADA, "/docs/a/x", Some(accounts(&[2]))).unwrap();
    let moved = vec![Change::Move {
        from: "/docs/a".into(),
        to: "/docs/b".into(),
    }];
    assert_eq!(
        code_of(commit_as(&chain, signed(BO), moved.clone())),
        code::UNAUTHORIZED
    );
    commit_as(&chain, signed(ADA), moved).unwrap();
    assert_eq!(listed(&chain, "/docs/a"), None);
    assert_eq!(listed(&chain, "/docs/b"), Some(Ownership::Owner));
    assert_eq!(listed(&chain, "/docs/b/x"), Some(accounts(&[2])));
    let removed = vec![Change::Remove {
        path: "/docs/b".into(),
    }];
    commit_as(&chain, signed(ADA), removed).unwrap();
    assert_eq!(listed(&chain, "/docs/b"), None);
    assert_eq!(listed(&chain, "/docs/b/x"), None);
}

#[test]
fn the_folders_owner_removes_what_others_made_inside_it() {
    let chain = chain();
    write(&chain, ADA, "/docs/a").unwrap();
    write(&chain, BO, "/docs/b").unwrap();
    list(&chain, BO, "/docs/b", Some(Ownership::Owner)).unwrap();
    let removed = |path: &str| vec![Change::Remove { path: path.into() }];
    assert_eq!(
        code_of(commit_as(&chain, signed(CY), removed("/docs/b"))),
        code::UNAUTHORIZED
    );
    commit_as(&chain, signed(ADA), removed("/docs/b")).unwrap();
}

#[test]
fn the_chain_writes_anywhere_whatever_a_list_says() {
    let chain = chain();
    write(&chain, ADA, "/docs/a").unwrap();
    list(&chain, ADA, "/docs", Some(Ownership::Owner)).unwrap();
    let change = text_change(&chain, "/docs/a", "chain");
    commit_as(&chain, Origin::Root, vec![change]).unwrap();
    assert_eq!(text(&chain, "/docs/a"), "chain");
}

#[test]
fn a_listed_program_writes_for_any_account_it_sends_for() {
    let chain = chain();
    write(&chain, ADA, "/docs/a").unwrap();
    let harness = Ownership::Listed(vec![Party::Program("harness".into())]);
    list(&chain, ADA, "/docs", Some(harness)).unwrap();
    assert_eq!(code_of(write(&chain, BO, "/docs/a")), code::UNAUTHORIZED);
    let change = text_change(&chain, "/docs/a", "from harness");
    commit_as(&chain, Origin::Program("harness".into()), vec![change]).unwrap();
}

#[test]
fn setting_a_list_in_a_commit_is_retired() {
    let chain = chain();
    write(&chain, ADA, "/docs/a").unwrap();
    let retired = vec![Change::SetOwnership {
        path: "/docs/a".into(),
        write: Some(Ownership::Owner),
    }];
    assert_eq!(
        code_of(commit_as(&chain, signed(ADA), retired)),
        code::UNAUTHORIZED
    );
}

#[test]
fn a_file_beneath_a_chat_message_is_its_creators_alone_with_no_list() {
    let chain = chain();
    let file = "/chat/general/message-1/image.png";
    write(&chain, ADA, file).unwrap();
    assert_eq!(listed(&chain, file), None);
    assert_eq!(code_of(write(&chain, BO, file)), code::UNAUTHORIZED);
    write(&chain, BO, "/chat/general/message-1/notes.txt").unwrap();
    write(&chain, ADA, file).unwrap();
    assert_eq!(text(&chain, file), "ada");
    let writers = access::Query::Writers {
        program: PROGRAM.into(),
        key: file.into(),
    };
    let alone = Writers::Listed {
        at: file.into(),
        owner: Some(Party::Account(1)),
        list: Ownership::Owner,
    };
    assert_eq!(asked(&chain, writers), access::Reply::Writers(alone));
    let remove = || vec![Change::Remove { path: file.into() }];
    let refused = commit_as(&chain, signed(BO), remove());
    assert_eq!(code_of(refused), code::UNAUTHORIZED);
    commit_as(&chain, signed(ADA), remove()).unwrap();
}

#[test]
fn a_list_keeps_the_account_that_set_it_when_another_takes_its_owners_name() {
    let chain = chain();
    write(&chain, ADA, "/home/ada/scout/config").unwrap();
    list(&chain, ADA, "/home/ada/scout", Some(Ownership::Owner)).unwrap();
    chain.profile(profile(1, "ada l"));
    chain.profile(profile(2, "ada"));
    assert_eq!(
        owner(&chain, "/home/ada/scout"),
        Some(Party::Account(1)),
        "the list's owner is an account, not a name"
    );
    assert_eq!(
        code_of(write(&chain, BO, "/home/ada/scout/config")),
        code::UNAUTHORIZED,
        "the name's new holder"
    );
    write(&chain, ADA, "/home/ada/scout/config").unwrap();
}
