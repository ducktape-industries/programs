//! A repository in an account's space: the account, and whom it lists on the space's key, create
//! there, and the repository is its creator's; an account the identity role does not hold has no
//! space; plain names are as they were.

mod common;
use common::*;

fn create_op(repo: &str) -> Op {
    Op::Create {
        repo: repo.into(),
        hash: HashKind::Sha1,
    }
}

fn owner_of(sandbox: &MemorySandbox, repo: &str) -> Principal {
    let asked = Query::Repo { repo: repo.into() };
    let Reply::Repo { repo, .. } = abi::decode(&ask(sandbox, &asked).unwrap()).unwrap() else {
        panic!("a repo")
    };
    repo.repo.owner
}

#[test]
fn an_account_and_whom_it_lists_create_in_its_space() {
    let sandbox = founded();
    act(&sandbox, OWNER, &create_op("~11/notes")).unwrap();
    assert_eq!(owner_of(&sandbox, "~11/notes"), person(OWNER));
    let theirs = create_op("~11/theirs");
    assert_eq!(refused(&sandbox, WRITER, &theirs).code, code::UNAUTHORIZED);
    sandbox
        .list_on(OWNER, &forge::space_key(11), &[person(WRITER)])
        .unwrap();
    act(&sandbox, WRITER, &theirs).unwrap();
    assert_eq!(owner_of(&sandbox, "~11/theirs"), person(WRITER));
    let unlisted = create_op("~11/unlisted");
    let refusal = refused(&sandbox, STRANGER, &unlisted);
    assert_eq!(refusal.code, code::UNAUTHORIZED);
}

#[test]
fn the_space_decides_who_creates_and_not_who_writes_a_repository() {
    let sandbox = founded();
    act(&sandbox, OWNER, &create_op("~11/notes")).unwrap();
    sandbox
        .list_on(OWNER, &forge::space_key(11), &[person(WRITER)])
        .unwrap();
    let configure = Op::Configure {
        repo: "~11/notes".into(),
        settings: Settings::default(),
    };
    let refusal = refused(&sandbox, WRITER, &configure);
    assert_eq!(refusal.code, code::UNAUTHORIZED);
}

#[test]
fn where_no_program_fills_the_access_role_a_space_is_its_accounts_alone() {
    let unbound: program::Roles = MockHost::roles()
        .iter()
        .filter(|(role, _)| *role != "access")
        .map(|(role, program)| (role.to_owned(), program.clone()))
        .collect();
    let sandbox = MemorySandbox::with_roles(unbound);
    sandbox.chain.init(forge::PROGRAM, &bounds()).unwrap();
    act(&sandbox, OWNER, &create_op("~11/notes")).unwrap();
    let refusal = refused(&sandbox, WRITER, &create_op("~11/theirs"));
    assert_eq!(refusal.code, code::UNAUTHORIZED);
    act(&sandbox, WRITER, &create_op("theirs")).unwrap();
}

#[test]
fn an_account_the_identity_role_does_not_hold_has_no_space() {
    let sandbox = founded();
    let nobodys = create_op("~99/notes");
    assert_eq!(refused(&sandbox, OWNER, &nobodys).code, code::INVALID_INPUT);
}

#[test]
fn a_name_that_is_no_repository_name_is_refused_and_plain_names_stay() {
    let sandbox = founded();
    for bad in ["~11", "~011/notes", "~11/notes/more", "11/notes"] {
        assert_eq!(
            refused(&sandbox, OWNER, &create_op(bad)).code,
            code::INVALID_INPUT,
            "{bad}"
        );
    }
    act(&sandbox, STRANGER, &create_op("plain")).unwrap();
    assert_eq!(owner_of(&sandbox, "plain"), person(STRANGER));
}
