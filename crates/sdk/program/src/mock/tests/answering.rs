//! Who may be asked while a program answers a query: nobody already answering on that stack.
use super::*;

/// Asks the first program for the rest of the route; the last one for a key's owner where it says so.
struct Relay;

type Route = (Vec<ProgramId>, bool);

fn relayed(ctx: &QueryCtx, (mut through, ends_at_an_owner): Route) -> Result<(), Error> {
    if through.is_empty() {
        return Ok(());
    }
    let next = through.remove(0);
    let asks_for_the_owner = ends_at_an_owner && through.is_empty();
    match asks_for_the_owner {
        true => ctx.resource(next, "key").map(drop),
        false => ctx.query(next, &(through, ends_at_an_owner)),
    }
}

impl Program for Relay {
    const NAME: &'static str = "relay";
    type Op = Route;
    type Query = Route;
    type Reply = ();

    fn execute(ctx: &ExecCtx, route: Route) -> Result<(), Error> {
        relayed(ctx, route)
    }

    fn query(ctx: &QueryCtx, route: Route) -> Result<(), Error> {
        relayed(ctx, route)
    }
}

fn through(programs: &[&str], ends_at_an_owner: bool) -> Route {
    let programs = programs.iter().map(|program| (*program).to_owned());
    (programs.collect(), ends_at_an_owner)
}

fn a_beside_b() -> MockHost {
    let (a, b) = (MockHost::default(), MockHost::default());
    a.sibling::<Relay>("b", &b);
    b.sibling::<Relay>("a", &a);
    a
}

#[test]
fn a_program_answering_a_query_is_asked_neither_a_query_nor_a_keys_owner() {
    let a = a_beside_b();
    let asked = a.query(MockHost::env("a"));
    for ends_at_an_owner in [false, true] {
        let round = through(&["b", "a"], ends_at_an_owner);
        let refused = Relay::query(&asked, round).unwrap_err();
        assert_eq!(refused.code, code::PROTOCOL);
        assert_eq!(
            refused.message,
            "a is already answering a query on this stack"
        );
        Relay::query(&asked, through(&["b"], ends_at_an_owner)).unwrap();
    }
}

#[test]
fn an_ops_program_is_asked_since_each_of_its_queries_starts_a_stack_of_its_own() {
    let a = a_beside_b();
    let op = a.exec(MockHost::env("a"));
    for ends_at_an_owner in [false, true] {
        Relay::execute(&op, through(&["b", "a"], ends_at_an_owner)).unwrap();
        let round = through(&["b", "a", "b"], ends_at_an_owner);
        let refused = Relay::execute(&op, round).unwrap_err();
        assert_eq!(
            refused.message,
            "b is already answering a query on this stack"
        );
    }
}
