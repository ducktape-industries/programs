//! An op that names no account sets something of its sender alone, and its answer says so while a
//! person who asked for it waits; one that has another agent listen says which of them is given what
//! nobody is tagged in.
use super::accounts::agent_on;
use super::schedule::{answered, schemed, turn};
use super::*;

fn listen() -> ::conversations::Op {
    ::conversations::Op::Listen {
        resource: chat::room("general"),
        listening: true,
    }
}

#[test]
fn an_op_that_sets_what_its_sender_hears_says_whose_that_is_and_who_is_given_the_messages() {
    let world = schemed();
    let chain = &world.chain;
    let kiki = agent_on(&world, "Kiki", MODEL, PROVIDER);
    let first = signed(&key_of(kiki));
    chain
        .submit(first, ::conversations::PROGRAM, &listen())
        .unwrap();
    let thread = world.opened_owing("m1", "answer what is said here", Some(WINDOW));
    let op = json!({ "listen": { "resource": chat::room("general"), "listening": true } });
    let call = json!({ "program": ::conversations::PROGRAM, "op": op });
    turn(&world, 3, &[("l1", "network_call", call)]);
    let answer = answered(chain, thread, "l1");
    let sent_by = answer["sent_by"].as_str().unwrap_or_default();
    let itself = format!(
        "you, account {}, not Ada (account {})",
        world.agent, world.ada
    );
    assert!(sent_by.starts_with(&itself), "{answer}");
    let heard_by = answer["heard_by"].as_str().unwrap_or_default();
    let one = "goes to one agent alone, and to no other";
    let both = format!(
        "now, the first first: Kiki (account {kiki}), Scout (account {})",
        world.agent
    );
    assert!(
        heard_by.contains(one) & heard_by.ends_with(&both),
        "{answer}"
    );
}
