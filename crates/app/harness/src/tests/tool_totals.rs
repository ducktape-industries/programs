//! How often each tool ran and failed, counted as its calls end, so that a tool that fails every time shows.
use figures_trait::Figures as _;

use super::blob_put::{pods, ran};
use super::*;
use crate::{CallsOfATool, ToolTotal};

fn totals(chain: &MockChain) -> Vec<ToolTotal> {
    let page = PageRequest::default();
    let Reply::ToolTotals(totals) = chain.query(PROGRAM, &Query::ToolTotals { page }).unwrap()
    else {
        panic!("ToolTotals answers totals");
    };
    let read = |total: &abi::open::Open<ToolTotal>| total.read().unwrap();
    totals.items.iter().map(read).collect()
}

#[test]
fn a_tool_counts_each_call_that_ran_as_it_ends_and_those_that_failed() {
    let world = pods();
    let chain = &world.chain;
    world.opened("m1", "what do these bytes say?", Some(WINDOW));
    let of = |payload: &str| json!({ "program": egress::PROGRAM, "payload": payload });
    let bytes = abi::hex(&abi::encode(&egress::Op::Register {
        service: "quiet".into(),
    }));
    let calls = [
        ("e1", "network_encode", of("ff")),
        ("e2", "network_encode", of(&bytes)),
        ("e3", "network_encode", of("fe")),
    ];
    ran(chain, 3, &calls);
    let counted = ToolTotal {
        tool: "network_encode".into(),
        calls: CallsOfATool {
            ended: 3,
            failed: 2,
        },
    };
    assert_eq!(totals(chain), [counted]);
}

/// Both are read where `tool_totals` answers them, by the names an answer has as JSON, and are of the same
/// things, so that a trigger can lay one beside the other.
#[test]
fn the_figures_of_tools_read_what_tool_totals_answers() {
    let of_tools = |word: &str| {
        let mut every = Harness::figures().into_iter();
        every.find(|own| own.word == word).unwrap().figure
    };
    let read_at = [
        ("tool-calls", "/tool_totals/items/*/calls/ended"),
        ("tool-failures", "/tool_totals/items/*/calls/failed"),
    ];
    for (word, at) in read_at {
        let source = of_tools(word).source;
        let asked: Value = serde_json::from_str(&source.query).unwrap();
        assert_eq!(asked["tool_totals"]["page"]["limit"], 500);
        assert_eq!(source.at, at);
        assert_eq!(source.thing.as_deref(), Some("/tool_totals/items/*/tool"));
    }
    assert_eq!(of_tools("tool-calls").of, of_tools("tool-failures").of);
}
