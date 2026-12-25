use borsh::{BorshSchema, BorshSerialize};

use super::{Runs, breaks, callee, calls, meets, needs, since, stops};
use crate::answers;
use crate::requires::{self, Stated};
use crate::schema::{Callee, Calls};

#[test]
fn live_code_without_an_interface_is_named_as_what_stops_the_judgment() {
    let found = breaks(Ok(None), Ok(None), "the new code");
    assert_eq!(
        found.as_deref(),
        Some("the live code carries no ducktape.schema section")
    );
    let found = breaks(Ok(Some(vec![7, 7])), Ok(None), "the new code");
    assert_eq!(
        found.as_deref(),
        Some("the live code's ducktape.schema section is no interface")
    );
    let found = breaks(
        Err("the node holds no such blob".to_owned()),
        Ok(None),
        "the new code",
    );
    assert_eq!(
        found.as_deref(),
        Some("the live code could not be read: the node holds no such blob")
    );
}

#[allow(dead_code)]
mod was {
    #[derive(borsh::BorshSchema)]
    pub enum Asked {
        One(u32),
    }

    #[derive(borsh::BorshSchema)]
    pub enum Kind {
        Page,
    }

    #[derive(borsh::BorshSchema)]
    pub enum Said {
        Kinds(Vec<Kind>),
    }
}

#[allow(dead_code)]
mod grew {
    #[derive(borsh::BorshSchema)]
    pub enum Kind {
        Page,
        Board,
    }

    #[derive(borsh::BorshSchema)]
    pub enum Said {
        Kinds(Vec<Kind>),
    }

    #[derive(borsh::BorshSchema)]
    pub enum Retyped {
        One(u64),
    }
}

fn code<Asked: BorshSchema, Said: BorshSchema>() -> super::Read {
    let interface = abi::section::schema::interface::<Asked, Asked, Said>("fake", &[], &[]);
    Ok(Some(borsh::to_vec(&interface).unwrap()))
}

#[test]
fn an_answer_that_grew_past_earlier_readers_holds_no_new_code_and_a_retyped_op_does() {
    let live = code::<was::Asked, was::Said>;
    assert_eq!(breaks(live(), live(), "the new code"), None);
    let grew = code::<was::Asked, grew::Said>();
    assert_eq!(breaks(live(), grew, "the new code"), None);
    let retyped = code::<grew::Retyped, was::Said>();
    let found = breaks(live(), retyped, "the new code").unwrap();
    assert!(found.contains("! op::One"), "{found}");
}

#[test]
fn what_new_code_calls_is_read_from_its_calls_section_or_named_unknown() {
    let listed: Calls = vec![(Callee::Program("identity".to_owned()), vec![1, 2, 3])];
    let section = borsh::to_vec(&listed).unwrap();
    assert_eq!(calls(Ok(Some(section)), "the new code"), Ok(listed));
    assert_eq!(
        calls(Ok(None), "the new code"),
        Err(
            "the new code carries no ducktape.calls section, so what it calls is unknown"
                .to_owned()
        )
    );
    assert_eq!(
        calls(Err("gone".to_owned()), "the released code"),
        Err("the released code could not be read: gone".to_owned())
    );
    assert_eq!(
        calls(Ok(Some(vec![9])), "the new code"),
        Err("its ducktape.calls section names no programs and interfaces".to_owned())
    );
}

#[test]
fn a_called_role_is_the_program_that_fills_it_here() {
    let fills = |role: &str| (role == "egress").then(|| "ducktape-industries/egress".to_owned());
    let named = Callee::Program("files".to_owned());
    assert_eq!(callee(&named, fills), Ok("files".to_owned()));
    let filled = Callee::Role("egress".to_owned());
    assert_eq!(
        callee(&filled, fills),
        Ok("ducktape-industries/egress".to_owned())
    );
    let empty = Callee::Role("push".to_owned());
    assert_eq!(
        callee(&empty, fills),
        Err("it calls the role push, which no program fills here".to_owned())
    );
}

fn runs(interface: super::Read, answers: super::Read) -> Runs {
    Runs { interface, answers }
}

#[allow(dead_code)]
mod library {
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

    pub mod since_it_counts {
        #[derive(borsh::BorshSchema)]
        pub enum Query {
            Title,
            Count,
        }

        #[derive(borsh::BorshSchema)]
        pub enum Reply {
            Title(String),
            Count(u64),
        }
    }
}

#[test]
fn a_reply_is_met_where_it_answers_a_query_the_caller_knows_or_code_does_not_say_what_does() {
    use library::since_it_counts;
    let interface = |interface| borsh::to_vec(&interface).unwrap();
    let built_against = interface(abi::section::schema::interface::<
        library::Op,
        library::Query,
        library::Reply,
    >("library", &[], &[]));
    let counts = interface(abi::section::schema::interface::<
        library::Op,
        since_it_counts::Query,
        since_it_counts::Reply,
    >("library", &[], &[]));
    let met = |answers| {
        meets(
            "library",
            &built_against,
            Some(runs(Ok(Some(counts.clone())), answers)),
        )
    };
    let said = |routes: &str| Ok(Some(routes.as_bytes().to_vec()));
    assert_eq!(met(said("Title Title\nCount Count\n")), None);
    for answers in [said("Title Title Count\nCount Count\n"), Ok(None)] {
        let why = met(answers).unwrap();
        let named = "otherwise than it was built against: query Title: ";
        assert!(why.contains(named), "{why}");
    }
    let why = met(said("Title Title\nTitle Count\n")).unwrap();
    assert!(why.contains(answers::SECTION), "{why}");
    let why = met(Err("gone".to_owned()));
    assert_eq!(
        why.as_deref(),
        Some("the code library runs could not be read: gone")
    );
}

#[test]
fn a_callee_that_does_not_run_or_an_unreadable_built_against_interface_is_a_finding() {
    assert_eq!(
        meets("identity", &[], None).as_deref(),
        Some("it calls identity, which does not run here")
    );
    let mut garbage = Vec::new();
    7u8.serialize(&mut garbage).unwrap();
    assert_eq!(
        meets("identity", &garbage, Some(runs(Ok(None), Ok(None)))).as_deref(),
        Some("the interface of identity it was built against is no interface")
    );
}

#[test]
fn what_code_needs_is_read_from_its_requires_section_and_none_where_it_carries_none() {
    let stated = Stated {
        programs: vec!["ducktape-industries/files".to_owned()],
        roles: vec!["scheduler".to_owned()],
        ..Stated::default()
    };
    let read = |stated: &Stated| needs(Ok(Some(requires::write(stated))), "the new code");
    assert_eq!(read(&stated), Ok(Some(stated.clone())));
    assert_eq!(read(&Stated::default()), Ok(Some(Stated::default())));
    assert_eq!(needs(Ok(None), "the new code"), Ok(None));
    assert_eq!(
        needs(Err("gone".to_owned()), "the new code"),
        Err("the new code could not be read: gone".to_owned())
    );
}

#[test]
fn the_version_code_runs_since_is_read_from_its_section_and_none_where_every_version_runs_it() {
    let read = |section| since(section, "the new code");
    assert_eq!(read(Ok(Some(abi::encode(&8u64)))), Ok(Some(8)));
    assert_eq!(read(Ok(None)), Ok(None));
    assert!(read(Ok(Some(vec![8]))).is_err());
}

#[test]
fn an_absent_callee_stops_code_that_needs_it_or_states_no_needs() {
    let files = "ducktape-industries/files".to_owned();
    let rank = Callee::Program("ducktape-industries/rank".to_owned());
    let named = Callee::Program(files.clone());
    let role = Callee::Role("push".to_owned());
    let states = |programs: &[&String], roles: &[&str]| Stated {
        programs: programs.iter().map(|id| (*id).clone()).collect(),
        roles: roles.iter().map(|role| (*role).to_owned()).collect(),
        ..Stated::default()
    };
    let by_id = states(&[&files], &[]);
    let needs = Some(&by_id);
    for callee in [&rank, &named, &role] {
        assert!(stops(callee, None, false));
    }
    assert!(stops(&named, needs, true));
    assert!(!stops(&rank, needs, true));
    assert!(stops(&role, needs, true));
    assert!(!stops(&role, needs, false));
    let by_role = states(&[], &["push"]);
    assert!(stops(&role, Some(&by_role), false));
    let another = states(&[], &["scheduler"]);
    assert!(!stops(&role, Some(&another), false));
}
