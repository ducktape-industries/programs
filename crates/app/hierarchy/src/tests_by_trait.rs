//! A program that tells the workspace by the `hierarchy` trait: it is asked and told by the
//! `personal` one from then on, whatever hooks an earlier build of it named, and one that keeps
//! nothing for one account has its resources stay out of a kept folder. What somebody makes under
//! nothing is at the top level at once, and what is only told of moves nowhere.
use ::program::implements::Called;
use ::program::{Error, MockHost, Program, Sibling, code};
use hierarchy_trait::{Made, Op as Tells, Query as Asks, Reply as Kept};

use crate::state::KEEPING;
use crate::tests::{filed, level};
use crate::tests_kept::{MINE, ORTHORY, TECH, file, host, kept_folder, pages_keeps};
use crate::*;

const PAGES: &str = "ducktape-industries/pages";
const UNDER_MINE: &str = "@ducktape-industries/pages/71";
const ELSEWHERE: &str = "@ducktape-industries/pages/8";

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
    tells_as(host, PAGES, op)
}

pub(crate) fn tells_as(host: &MockHost, program: &str, op: Tells) -> Result<(), Error> {
    let env = MockHost::env(PROGRAM).from_program(program, None);
    host.attempt(|| hierarchy_trait::take::<Hierarchy>(&host.exec(env), op))
}

pub(crate) fn made(address: &str, under: Option<&str>, by: u64) -> Tells {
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
    let kept = kept_for(&host, &[MINE, ELSEWHERE, UNDER_MINE]);
    assert_eq!(kept, [Some(ORTHORY), None, Some(ORTHORY)]);
}

fn told_of(address: &str) -> Tells {
    Tells::Made(vec![Made {
        address: address.into(),
        members: Vec::new(),
        under: None,
        by: None,
    }])
}

fn ungrouped(host: &MockHost) -> Vec<String> {
    let asked = Query::Ungrouped {
        program: PAGES.into(),
        page: PageRequest::first(50),
    };
    let ctx = host.query(MockHost::env(PROGRAM));
    let Reply::Ungrouped(rows) = Hierarchy::query(&ctx, asked).unwrap() else {
        panic!("ungrouped answers another reply");
    };
    rows.items
}

#[test]
fn what_somebody_makes_under_nothing_goes_last_at_the_top_whoever_makes_it() {
    let host = host();
    tells(&host, made(MINE, None, ORTHORY)).unwrap();
    tells(&host, made(UNDER_MINE, None, TECH)).unwrap();
    assert_eq!(level(&host, Parent::Top), [MINE, UNDER_MINE]);
    assert!(ungrouped(&host).is_empty());

    let from_a_linked_network = made(ELSEWHERE, None, abi::FOREIGN | TECH);
    tells(&host, from_a_linked_network).unwrap();
    assert_eq!(level(&host, Parent::Top), [MINE, UNDER_MINE]);
    assert_eq!(ungrouped(&host), [ELSEWHERE]);
}

#[test]
fn what_is_told_of_with_no_maker_or_for_its_members_alone_moves_nowhere() {
    let host = host();
    for _ in ["as it was made before", "as it ends", "as it goes on again"] {
        tells(&host, told_of(MINE)).unwrap();
        assert!(level(&host, Parent::Top).is_empty());
        assert_eq!(ungrouped(&host), [MINE]);
    }
    let for_two_alone = Tells::Made(vec![Made {
        address: ELSEWHERE.into(),
        members: vec![ORTHORY, TECH],
        under: None,
        by: Some(ORTHORY),
    }]);
    tells(&host, for_two_alone).unwrap();
    assert!(level(&host, Parent::Top).is_empty());
    assert_eq!(ungrouped(&host), [MINE]);

    tells(&host, made(UNDER_MINE, Some(MINE), TECH)).unwrap();
    tells(&host, told_of(UNDER_MINE)).unwrap();
    let its_place = Some(Parent::Entry(MINE.into()));
    assert_eq!(filed(&host, UNDER_MINE), its_place);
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
