//! Each program whose op waits for a computer (halo-queue) takes it under a name, by the `pending` trait: harness and
//! connect send an agent's op on so that it may wait only where the program does. One that doesn't refuses that op
//! of every agent, and its own tests may not show it, for a program that asks for itself is let wait.
use std::fs;

use crate::tables::{folder, programs, sources};

const WAITS: [&str; 4] = [
    "halo_queue::request(",
    "halo_queue::queue(",
    "halo_queue::queue_to(",
    "halo_queue::queue_untimed(",
];

/// Those whose waiting op nobody but the program itself may send.
const ASKS_ITSELF: [&str; 1] = ["speech"];

fn implements_pending(text: &str) -> bool {
    let lists = text.split("implements!(").skip(1);
    lists
        .filter_map(|after| after.split(')').next())
        .any(|list| list.contains("pending_trait"))
}

#[test]
fn an_op_that_waits_for_a_computer_is_an_agents_to_send() {
    let mut waiting = Vec::new();
    let mut refused = Vec::new();
    for program in programs() {
        let mut files = Vec::new();
        sources(&folder(program).join("src"), &mut files);
        let texts: Vec<String> = (files.iter())
            .map(|file| fs::read_to_string(file).unwrap())
            .collect();
        let waits = (WAITS.iter()).any(|asks| texts.iter().any(|text| text.contains(asks)));
        if !waits {
            continue;
        }
        waiting.push(program);
        if !texts.iter().any(|text| implements_pending(text)) {
            refused.push(program);
        }
    }
    assert!(waiting.contains(&"egress"), "{waiting:?}");
    assert_eq!(
        refused, ASKS_ITSELF,
        "implement the `pending` trait in each of these (crates/app/egress/src/by_trait.rs does), or no agent can send its op that waits"
    );
}
