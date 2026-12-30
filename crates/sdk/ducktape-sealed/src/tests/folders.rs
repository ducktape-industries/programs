//! What a person keeps in encrypted folders by commands alone.
use files_contract::Layout;
use mls_view::Device as _;

use super::*;
use crate::folders::Policies;

const FINANCE: &str = "/shared/finance";

fn remove(computer: &Computer, path: &str, all: bool) -> Result<(), Stop> {
    let person = computer.person()?;
    block_on(person.remove(path, all, None))
}

fn mkdir(computer: &Computer, path: &str) -> Result<(), Stop> {
    let person = computer.person()?;
    block_on(person.mkdir(path, None))
}

fn rename(computer: &Computer, from: &str, to: &str) -> Result<(), Stop> {
    let person = computer.person()?;
    block_on(person.rename(from, to, None))
}

/// Encrypts a folder to whom a policy of Ada's names: Bo and herself.
fn seals(chain: &MockChain, ada: &Computer, folder: &str) -> Result<(), Stop> {
    let policy = ownership::Op::Create {
        name: "Finance".into(),
        write: ownership::Writers::Listed(vec![ownership::Party::Account(BO)]),
    };
    let policy = chain.submit(signed(LAPTOP), ownership::PROGRAM, &policy);
    let policy: u64 = abi::decode(&policy.unwrap()).unwrap();
    let policies = Policies {
        read: policy,
        recover: policy,
        audit: policy,
    };
    let person = ada.person()?;
    block_on(person.seal_folder(folder, policies, Layout::Shared))
}

#[test]
fn a_person_keeps_files_in_their_own_folder() {
    let chain = network();
    let ada = Computer::new(&chain, LAPTOP);
    assert!(
        ada.list("").unwrap().is_empty(),
        "made by the first command"
    );
    mkdir(&ada, "notes").unwrap();
    ada.put("notes/plan.md", "Nine o'clock", false).unwrap();
    assert_eq!(ada.list("").unwrap(), ["notes/"]);
    assert_eq!(ada.list("notes").unwrap(), ["plan.md"]);
    assert_eq!(ada.get("notes/plan.md").unwrap(), "Nine o'clock");

    let over = ada.put("notes/plan.md", "Ten o'clock", false);
    assert!(matches!(over, Err(Stop::Taken(_))));
    ada.put("notes/plan.md", "Ten o'clock", true).unwrap();
    rename(&ada, "notes/plan.md", "notes/today.md").unwrap();
    assert_eq!(ada.get("notes/today.md").unwrap(), "Ten o'clock");
    assert!(matches!(ada.get("notes/plan.md"), Err(Stop::NothingAt(_))));

    assert!(matches!(
        remove(&ada, "notes", false),
        Err(Stop::HoldsMore(_))
    ));
    remove(&ada, "notes", true).unwrap();
    assert!(ada.list("").unwrap().is_empty());
}

#[test]
fn a_file_goes_only_where_its_folder_stands() {
    let chain = network();
    let ada = Computer::new(&chain, LAPTOP);
    let lost = ada.put("letters/bo.md", "Dear Bo", false);
    assert!(matches!(lost, Err(Stop::NothingAt(_))));
    mkdir(&ada, "letters").unwrap();
    assert!(matches!(mkdir(&ada, "letters"), Err(Stop::Taken(_))));
    let over = ada.put("letters", "Dear Bo", true);
    assert!(matches!(over, Err(Stop::IsAFolder(_))));
    assert!(matches!(ada.get("letters"), Err(Stop::IsAFolder(_))));
    let above = ada.put("../plan.md", "Nine o'clock", false);
    assert!(matches!(above, Err(Stop::NotAPath(_))));
}

#[test]
fn nothing_is_written_where_everyone_can_read_it() {
    let chain = network();
    let ada = Computer::new(&chain, LAPTOP);
    let open = ada.put("/shared/plan.md", "Nine o'clock", false);
    assert!(matches!(open, Err(Stop::NotSealed(_))));
    ada.put("plan.md", "Nine o'clock", false).unwrap();
    let out = rename(&ada, "plan.md", "/shared/plan.md");
    assert!(matches!(out, Err(Stop::StaysInItsFolder(_))));
    let person = ada.person().unwrap();
    let said = block_on(person.mkdir("letters", Some("Letters to Bo")));
    assert!(matches!(said, Err(Stop::MessageIsPublic)));
}

#[test]
fn words_are_found_on_this_computer() {
    let chain = network();
    let ada = Computer::new(&chain, LAPTOP);
    mkdir(&ada, "letters").unwrap();
    ada.put("letters/bo.md", "The tulips are up", false)
        .unwrap();
    ada.put("plan.md", "Nine o'clock", false).unwrap();
    let person = ada.person().unwrap();
    let found = block_on(person.find("", "tulips")).unwrap();
    let paths: Vec<String> = found.into_iter().map(|(path, _)| path).collect();
    assert_eq!(paths.len(), 1);
    assert!(paths[0].ends_with("/letters/bo.md"));
}

#[test]
fn a_computer_added_later_opens_the_folder_once_another_hands_it_the_key() {
    let chain = network();
    let ada = Computer::new(&chain, LAPTOP);
    ada.put("plan.md", "Nine o'clock", false).unwrap();
    joins(&chain, (ADA, LAPTOP), PHONE);
    let phone = Computer::new(&chain, PHONE);
    assert!(matches!(phone.get("plan.md"), Err(Stop::KeyAsked(_))));
    ada.list("").unwrap();
    assert_eq!(phone.get("plan.md").unwrap(), "Nine o'clock");

    leaves(&chain, PHONE);
    ada.put("later.md", "Ten o'clock", false).unwrap();
    assert!(matches!(phone.get("later.md"), Err(Stop::OnNoAccount)));
    assert_eq!(ada.get("plan.md").unwrap(), "Nine o'clock");
}

#[test]
fn a_folder_another_app_on_the_same_key_holds_is_handed_over_or_replaced_as_the_person_says_so() {
    let chain = network();
    let ada = Computer::new(&chain, LAPTOP);
    ada.put("plan.md", "Nine o'clock", false).unwrap();
    let other = Computer::new(&chain, LAPTOP);
    let starts_again = |computer: &Computer| {
        let person = computer.person().unwrap();
        block_on(person.starts_again(""))
    };
    assert!(matches!(other.list(""), Err(Stop::KeyElsewhere(_))));
    assert!(matches!(starts_again(&other), Err(Stop::KeyElsewhere(_))));
    assert_eq!(ada.get("plan.md").unwrap(), "Nine o'clock", "it goes on");
    assert_eq!(other.get("plan.md").unwrap(), "Nine o'clock", "by its key");

    let mut third = Computer::new(&chain, LAPTOP);
    third.again = true;
    starts_again(&third).unwrap();
    assert!(third.list("").unwrap().is_empty());
}

#[test]
fn a_groups_folder_opens_for_a_reader_once_its_readers_are_brought_up_to_date() {
    let chain = network();
    let ada = Computer::new(&chain, LAPTOP);
    let bo = Computer::new(&chain, DESK);
    seals(&chain, &ada, FINANCE).unwrap();
    let budget = "/shared/finance/budget.csv";
    ada.put(budget, "rent,900", false).unwrap();
    assert!(matches!(bo.get(budget), Err(Stop::Shut { .. })));

    let person = ada.person().unwrap();
    block_on(person.brings_readers_up(FINANCE)).unwrap();
    drop(person);
    assert_eq!(bo.get(budget).unwrap(), "rent,900");
    assert_eq!(bo.list(FINANCE).unwrap(), ["budget.csv"]);
}

#[test]
fn what_is_encrypted_is_not_encrypted_again() {
    let chain = network();
    let ada = Computer::new(&chain, LAPTOP);
    ada.put("plan.md", "Nine o'clock", false).unwrap();
    seals(&chain, &ada, FINANCE).unwrap();
    for folder in ["letters", FINANCE, "/shared/finance/2027"] {
        let again = seals(&chain, &ada, folder);
        assert!(matches!(again, Err(Stop::SealedAlready(_))), "{folder}");
    }
}

#[test]
fn a_folder_that_cannot_be_encrypted_stays_as_it_was() {
    let chain = network();
    let ada = Computer::new(&chain, LAPTOP);
    let papers = files::Op::Commit {
        base: None,
        message: "Papers".into(),
        changes: [FINANCE, "/shared/finance/2027"]
            .map(|path| files::Change::Mkdir { path: path.into() })
            .to_vec(),
    };
    (chain.submit(signed(LAPTOP), files::PROGRAM, &papers)).unwrap();
    let Err(Stop::Failed(refusal)) = seals(&chain, &ada, FINANCE) else {
        panic!("only an empty folder is encrypted");
    };
    assert!(refusal.message.contains("holds files already"));

    let person = ada.person().unwrap();
    let nobodys = Policies {
        read: 99,
        recover: 99,
        audit: 99,
    };
    let garden = "/shared/garden";
    let refused = block_on(person.seal_folder(garden, nobodys, Layout::Shared));
    assert!(matches!(refused, Err(Stop::Failed(_))));
    for path in [FINANCE, garden] {
        let guarded = files_contract::ask::Guarded { path: path.into() };
        assert_eq!(
            block_on(person.hand.query(guarded)).unwrap(),
            None,
            "{path}"
        );
    }
    let stat = files_contract::ask::Stat {
        path: garden.into(),
        at: None,
    };
    let (_, there) = block_on(person.hand.query(stat)).unwrap();
    assert!(there.is_none(), "no folder is left either");
}

#[test]
fn a_folder_a_device_still_opens_is_not_started_again() {
    let chain = network();
    let ada = Computer::new(&chain, LAPTOP);
    ada.list("").unwrap();
    seals(&chain, &ada, FINANCE).unwrap();
    for folder in ["", FINANCE] {
        let person = ada.person().unwrap();
        let again = block_on(person.starts_again(folder));
        assert!(matches!(again, Err(Stop::StillOpens)));
    }
    for open in ["/", "/shared/garden"] {
        let person = ada.person().unwrap();
        let again = block_on(person.starts_again(open));
        assert!(matches!(again, Err(Stop::NotSealed(_))), "{open}");
    }
}
