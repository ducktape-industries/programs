use std::collections::BTreeSet;

use borsh::BorshSchema;
use borsh::schema::BorshSchemaContainer;

use super::asked;
use crate::answers;
use crate::asks::Asked;
use crate::schema::Callee;
use crate::schema::judge::{BuiltAgainst, Runs, Unmet, meets};

#[allow(dead_code)]
mod library {
    #[derive(borsh::BorshSchema)]
    pub enum Op {
        Lend,
        Return,
    }

    #[derive(borsh::BorshSchema)]
    pub enum Query {
        Title,
        Loans,
    }

    #[derive(borsh::BorshSchema)]
    pub enum Loan {
        Out,
    }

    #[derive(borsh::BorshSchema)]
    pub enum Reply {
        Title(String),
        Loans(Vec<Loan>),
    }

    pub mod before {
        #[derive(borsh::BorshSchema)]
        pub enum Op {
            Lend,
        }

        #[derive(borsh::BorshSchema)]
        pub enum Query {
            Title,
        }

        #[derive(borsh::BorshSchema)]
        pub enum Reply {
            Title(String),
        }
    }

    pub mod framed {
        #[derive(borsh::BorshSchema)]
        pub struct Card {
            pub title: String,
        }

        #[derive(borsh::BorshSchema)]
        pub enum Reply {
            Title(String),
            Loans(Vec<abi::open::Open<Card>>),
        }
    }

    pub mod retired {
        #[derive(borsh::BorshSchema)]
        #[borsh(use_discriminant = true)]
        #[repr(u8)]
        pub enum Query {
            Title,
            Shelves = 2,
        }
    }

    pub mod later {
        #[derive(borsh::BorshSchema)]
        pub enum Loan {
            Out,
            Overdue,
        }

        #[derive(borsh::BorshSchema)]
        pub enum Reply {
            Title(String),
            Loans(Vec<Loan>),
        }
    }
}

use library::{before, framed, later, retired};

fn interface<O: BorshSchema, Q: BorshSchema, R: BorshSchema>() -> BorshSchemaContainer {
    abi::section::schema::interface::<O, Q, R>("library", &[], &[])
}

const ANSWERS: &str = "Title Title\nLoans Loans\n";

fn runs(interface: BorshSchemaContainer) -> Runs {
    let answers = ANSWERS.as_bytes().to_vec();
    let interface = borsh::to_vec(&interface).unwrap();
    Runs::of("library", Ok(Some(interface)), Ok(Some(answers)))
}

fn asks(ops: bool, queries: Option<&str>) -> Asked {
    Asked {
        program: "library".to_owned(),
        callee: Callee::Program("library".to_owned()),
        ops: (!ops).then(BTreeSet::new),
        queries: queries.map(|routes| answers::read(routes.as_bytes()).unwrap()),
    }
}

fn needs(ops: bool, queries: Option<&str>) -> Vec<u8> {
    let whole = interface::<library::Op, library::Query, library::Reply>();
    let part = asked(&whole, &asks(ops, queries)).unwrap();
    assert_eq!(part.validate(), Ok(()));
    borsh::to_vec(&part).unwrap()
}

#[test]
fn a_part_holds_the_queries_asked_with_what_answers_them_and_no_other_type() {
    let whole = interface::<library::Op, library::Query, library::Reply>();
    let of = |ops, queries| asked(&whole, &asks(ops, queries)).unwrap();
    let title = of(false, Some("Title Title"));
    assert!(title.get_definition("Loan").is_none());
    assert!(title.get_definition("String").is_some());
    assert!(
        of(false, Some("Loans Loans"))
            .get_definition("Loan")
            .is_some()
    );
    assert!(of(false, None).get_definition("Loan").is_some());
    let gone = asked(&whole, &asks(false, Some("Shelf Shelf")));
    assert!(gone.unwrap_err().contains("library has no Shelf"));
}

#[test]
fn a_part_holds_a_type_that_only_the_name_of_an_open_says() {
    let whole = interface::<library::Op, library::Query, framed::Reply>();
    let part = asked(&whole, &asks(false, Some("Loans Loans"))).unwrap();
    let needs = BuiltAgainst::read(&borsh::to_vec(&part).unwrap());
    assert_eq!(meets("library", &needs, Some(&runs(whole))), None);
}

#[test]
fn a_program_that_runs_is_held_to_what_is_asked_of_it_and_to_nothing_else() {
    let older = runs(interface::<before::Op, before::Query, before::Reply>());
    let met = |needs: Vec<u8>| meets("library", &BuiltAgainst::read(&needs), Some(&older));
    assert_eq!(met(needs(false, Some("Title Title"))), None);
    for asked in [needs(false, Some("Loans Loans")), needs(true, Some(""))] {
        let unmet = met(asked);
        assert!(matches!(unmet, Some(Unmet::Older(_))), "{unmet:?}");
    }
    let newer = runs(interface::<library::Op, library::Query, later::Reply>());
    let met = |needs: Vec<u8>| meets("library", &BuiltAgainst::read(&needs), Some(&newer));
    assert_eq!(met(needs(true, Some("Title Title"))), None);
    let unmet = met(needs(false, Some("Loans Loans")));
    assert!(matches!(unmet, Some(Unmet::Newer(_))), "{unmet:?}");
}

#[test]
fn a_part_with_the_ops_sent_is_met_by_a_program_that_lacks_the_others() {
    let whole = interface::<library::Op, library::Query, library::Reply>();
    let older = runs(interface::<before::Op, before::Query, before::Reply>());
    let met = |op: &str| {
        let sends = Asked {
            ops: Some(BTreeSet::from([op.to_owned()])),
            ..asks(false, Some(""))
        };
        let part = asked(&whole, &sends).unwrap();
        let needs = BuiltAgainst::read(&borsh::to_vec(&part).unwrap());
        meets("library", &needs, Some(&older))
    };
    assert_eq!(met("Lend"), None);
    assert!(matches!(met("Return"), Some(Unmet::Older(_))));
}

#[test]
fn a_program_that_retired_what_is_asked_of_it_is_the_newer_one() {
    let newer = runs(interface::<library::Op, retired::Query, library::Reply>());
    let needs = BuiltAgainst::read(&needs(false, Some("Loans Loans")));
    let unmet = meets("library", &needs, Some(&newer));
    assert!(matches!(unmet, Some(Unmet::Newer(_))), "{unmet:?}");
}
