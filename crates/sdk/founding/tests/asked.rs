//! What core's command, node and halo ask by name of whoever fills a role, held to each program here that they ask,
//! and to a second one in the roles of the system that shares nothing with ours but the role.
//! They stay on computers as they were built, so an ask in that list is one a program here goes on taking.
use std::collections::BTreeSet;

use borsh::BorshSchema;
use borsh::schema::BorshSchemaContainer;
use borsh_json::{Interface, spelled};
use program::Program;
use program_client::asks::{self, Ask, Side, Without};

use crate::tools::every;

#[test]
fn a_program_takes_what_the_command_asks_of_it_and_answers_what_is_read() {
    let asks = asks::all();
    let mut asked = BTreeSet::new();
    let mut unmet = Vec::new();
    for program in every() {
        let name = founding::name(program).unwrap();
        let fills = founding::requires(program).unwrap().fills;
        let of_it = |ask: &&Ask| (ask.of == name) | fills.iter().any(|role| role == ask.of);
        let of_it: Vec<&Ask> = asks.iter().filter(of_it).collect();
        asked.extend(of_it.iter().map(|ask| ask.of));
        unmet.extend(untaken(program, &founding::schema(program).unwrap(), of_it));
    }
    assert!(
        unmet.is_empty(),
        "an installed command, node or halo asks this still, whatever a newer one does \
         (core's crates/program-client/src/asks.rs): {unmet:#?}"
    );
    let every: BTreeSet<&str> = asks.iter().map(|ask| ask.of).collect();
    assert_eq!(asked, every, "no program here is the one that is asked");
}

#[test]
fn a_program_of_its_own_kind_in_a_role_takes_what_the_command_cannot_do_without() {
    let unmet = [
        lacks::<other_identity::Roll>(),
        lacks::<other_halo::Yard>(),
        lacks::<other_blobs::Cellar>(),
        lacks::<other_programs::Register>(),
        lacks::<other_validators::Council>(),
    ];
    let unmet = unmet.concat();
    assert!(
        unmet.is_empty(),
        "a network whose program in the role is another one is asked this by every command, \
         and the role (crates/roles) does not say so: {unmet:#?}"
    );
}

/// What an installed command, node or halo fails without that `P` does not take, but for what is of a
/// feature it says it leaves out of its role.
fn lacks<P: Program>() -> Vec<String>
where
    P::Op: BorshSchema,
    P::Query: BorshSchema,
    P::Reply: BorshSchema,
{
    let is_left_out = |ask: &Ask| {
        let side = match ask.side {
            Side::Op => "op ",
            Side::Query => "query ",
        };
        let left_out = P::LEAVES_OUT.iter();
        let mut left_out = left_out.flat_map(|left_out| left_out.feature.asked);
        left_out.any(|asked| {
            let name = asked.strip_prefix(side);
            name.is_some_and(|name| spelled(name) == ask.name())
        })
    };
    let mut of_it = asks::all();
    of_it.retain(|ask| P::FILLS.contains(&ask.of));
    assert!(!of_it.is_empty(), "nothing is asked of {} by name", P::NAME);
    of_it.retain(|ask| ask.without == Without::Fails);
    of_it.retain(|ask| !is_left_out(ask));
    untaken(P::NAME, &program::schema::interface::<P>(), &of_it)
}

fn untaken<'a>(
    program: &str,
    schema: &BorshSchemaContainer,
    asks: impl IntoIterator<Item = &'a Ask>,
) -> Vec<String> {
    let interface = Interface::read(&borsh::to_vec(schema).unwrap()).unwrap();
    let why = |ask: &Ask| {
        let why = ask.taken_by(&interface).err()?;
        Some(format!("{program}, {:?} {}: {why}", ask.side, ask.name()))
    };
    asks.into_iter().filter_map(why).collect()
}
