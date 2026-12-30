//! What a test of code on a computer answers in place of the programs that code asks here, and the event it
//! hears of an answer.
use abi::Roles;
use abi::open::Open;
use abi::role::halo::Event;
use program::Error;
use program::implements::Called;
use program::kernel::{error_from, refusal_from};
use programs_role::{Filled, Query as Programs, Reply as Told};

use crate::{Answered, Op, Query, Reply, Rows, placed};

/// What `program` answers to a question asked with the rows of its answer, where `plainly` says what it
/// answers to the plain one, and nothing for a query that is none. The one row it names is called by the
/// question, so that a follow of it shows what was asked.
pub fn answered(
    program: &str,
    query: &[u8],
    plainly: impl FnOnce(&[u8]) -> Result<Vec<u8>, Error>,
) -> Option<Vec<u8>> {
    let Query::Ask { of } = Called::opened::<Op, Query>(query)?;
    let answered = Answered {
        answer: plainly(&of).map_err(refusal_from),
        from: Ok(vec![Rows {
            program: program.to_owned(),
            under: vec![of],
        }]),
    };
    Some(abi::encode(&Reply::Answer(Open::of(&answered))))
}

/// The same of the program that keeps the roster, which every question here asks who fills the role it goes
/// to and which code runs.
pub fn roster(program: &str, query: &[u8], roles: &Roles) -> Option<Vec<u8>> {
    answered(program, query, |of| {
        let told = match abi::decode(of).map_err(error_from)? {
            Programs::Filled => Told::Filled(filled(roles)),
            Programs::Roster => Told::Roster {
                height: 1,
                programs: Vec::new(),
                views: Vec::new(),
            },
            other => panic!("a question that is followed asks the roster for no {other:?}"),
        };
        Ok(abi::encode(&told))
    })
}

fn filled(roles: &Roles) -> Vec<Filled> {
    let filled = roles.iter().map(|(role, program)| Filled {
        role: role.to_owned(),
        program: program.clone(),
        office: true,
    });
    filled.collect()
}

/// The event that says the answer to the question followed as `id` may be another.
pub fn moved(id: u32) -> Event {
    Event::Changed {
        id: placed::first(id),
        since: 10,
        height: 11,
        writes: Vec::new(),
    }
}
