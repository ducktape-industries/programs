//! A forge input a command fetches in: git tells the server what the checkout holds.
use super::times::{BUILD, Machine, crates};

#[test]
fn a_command_that_fetches_in_its_input_is_sent_only_what_the_input_lacks() {
    let machine = Machine::new();
    let placed = machine.commit();
    machine.writes("two/src/lib.rs", "pub const AT: u8 = 2;\n");
    machine.commit();
    let fetching = format!(
        "GIT_TRACE_PACKET=\"$OUT/told\" git fetch --quiet origin HEAD\n\
         grep --quiet 'fetch> have {placed}' \"$OUT/told\"\n{BUILD}"
    );
    assert_eq!(machine.built(&placed, &fetching), crates(&["one", "two"]));
}
