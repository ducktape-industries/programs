//! A program that tells the workspace by the `hierarchy` trait: it is asked and told by the
//! `personal` one from then on, whatever hooks an earlier build of it named, and one that keeps
//! nothing for one account has its resources stay out of a kept folder.
use ::program::implements::Called;
use ::program::{Error, MockHost, Sibling, code};
use hierarchy_trait::{Made, Op as Tells, Query as Asks, Reply as Kept};

use crate::state::KEEPING;
use crate::tests_kept::{MINE, ORTHORY, TECH, file, host, kept_folder, pages_keeps};
use crate::*;

const PAGES: &str = "ducktape-industries/pages";
const UNDER_MINE: &str = "@ducktape-industries/pages/71";

fn beside_pages(
    answers: impl Fn(&personal_trait::Query) -> Result<bool, Error> + 'static,
) -> MockHost {
    let host = host();
    let pages: Sibling = Box::new(move |_, request| {
        let asked = Called::opened::<personal_trait::Op, personal_trait::Query>(request);
        let asked = asked.expect("a program that tells by trait is asked by trait");
        answers(&asked).map(|is_alone| abi::encode(&personal_trait::Reply::Alone(is_alone)))
    });
    host.borrow_mut().siblings.insert(PAGES.into(), pages);
    host
}

fn orthorys_alone(asked: &personal_trait::Query) -> Result<bool, Error> {
    let personal_trait::Query::Alone { resource, account } = asked;
    Ok(resource.starts_with('7') && *account == ORTHORY)
}

fn tells(host: &MockHost, op: Tells) -> Result<(), Error> {
    let env = MockHost::env(PROGRAM).from_program(PAGES, None);
    host.attempt(|| hierarchy_trait::take::<Hierarchy>(&host.exec(env), op))
}

fn made(address: &str, under: Option<&str>, by: u64) -> Tells {
    Tells::Made(vec![Made {
        address: address.into(),
        members: Vec::new(),
        under: under.map(str::to_owned),
        by: Some(by),
    }])
}

fn kept_for(host: &MockHost, addresses: &[&str]) -> Vec<Option<u64>> {
    let ctx = host.query(MockHost::env(PROGRAM).from_program(PAGES, None));
    let addresses = addresses.iter().map(|at| (*at).to_owned()).collect();
    let Kept::Kept(kept) =
        hierarchy_trait::answer::<Hierarchy>(&ctx, Asks::Kept { addresses }).unwrap();
    kept
}

fn told(host: &MockHost) -> Vec<(String, Option<u64>)> {
    let to_pages = (host.take_emissions().into_iter()).filter(|sent| sent.target == PAGES);
    let told = to_pages.map(|sent| {
        let op = Called::opened::<personal_trait::Op, personal_trait::Op>(&sent.payload);
        let Some(personal_trait::Op::Kept { resource, owner }) = op else {
            panic!("a program that tells by trait is told by trait");
        };
        (resource, owner)
    });
    told.collect()
}

#[test]
fn a_program_that_tells_by_trait_is_asked_and_told_by_it_though_an_earlier_build_named_hooks() {
    let host = beside_pages(orthorys_alone);
    pages_keeps(&host);
    tells(&host, made(MINE, None, ORTHORY)).unwrap();
    let ctx = host.query(MockHost::env(PROGRAM));
    assert!(!KEEPING.has(&ctx, &PAGES.to_owned()));
    let folder = Parent::Folder(kept_folder(&host, ORTHORY));
    told(&host);
    file(&host, ORTHORY, MINE, folder).unwrap();
    assert_eq!(told(&host), [("7".to_owned(), Some(ORTHORY))]);
    tells(&host, made(UNDER_MINE, Some(MINE), ORTHORY)).unwrap();
    assert_eq!(told(&host), [("71".to_owned(), Some(ORTHORY))]);
    let theirs = tells(&host, made(UNDER_MINE, Some(MINE), TECH));
    assert_eq!(theirs.unwrap_err().code, code::UNAUTHORIZED);
    let kept = kept_for(&host, &[MINE, "@ducktape-industries/pages/8", UNDER_MINE]);
    assert_eq!(kept, [Some(ORTHORY), None, Some(ORTHORY)]);
}

#[test]
fn a_program_that_keeps_nothing_for_one_account_has_its_resources_stay_out() {
    let host = beside_pages(|_| Err(Error::new(code::UNSUPPORTED, "pages keeps nothing so")));
    tells(&host, made(MINE, None, ORTHORY)).unwrap();
    let folder = Parent::Folder(kept_folder(&host, ORTHORY));
    let refused = file(&host, ORTHORY, MINE, folder).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert_eq!(kept_for(&host, &[MINE]), [None]);
}
