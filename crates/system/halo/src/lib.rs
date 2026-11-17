//! The `halo` program: the lanes halo carries, the nodes that list themselves, and the program
//! code placed on each node, which is all a halo runs. `program` adds the wasm exports.
mod placements;
mod program;
mod rules;
#[cfg(test)]
mod tests;
mod tools;

pub use abi::role::halo::{
    Capability, Class, Code, Founded, Genesis, Lane, LaneId, MAX_NAME, MAX_PAGE, Node, Op,
    Placement, PlacementId, Port, Proto, Query, Reply,
};
pub use placements::NODES;
pub use program::Halo;

pub const PROGRAM: &str = "halo";

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let cap = |cap: &Class| field("cap", Value::text(format!("{cap:?}")));
    let (title, fields) = match op {
        Op::Open { name, cap: capped } => (format!("Open lane · {name}"), vec![cap(capped)]),
        Op::Set {
            name,
            cap: capped,
            enabled,
        } => (
            format!("Set lane · {name}"),
            vec![
                cap(capped),
                field("served", Value::text(if *enabled { "yes" } else { "no" })),
            ],
        ),
        Op::Close { name } => (format!("Close lane · {name}"), vec![]),
        Op::Register { owner } => (
            "Register node".to_owned(),
            vec![field("asks", Value::text(owner.to_string()))],
        ),
        Op::Claim { node } => (
            "Claim node".to_owned(),
            vec![field("node", Value::text(abi::hex(node)))],
        ),
        Op::Leave => ("Leave as a node".to_owned(), vec![]),
        Op::Place {
            program, grants, ..
        } => (
            format!("Place · {program}"),
            vec![field(
                "grants",
                Value::text(
                    grants
                        .iter()
                        .map(|grant| grant.as_str())
                        .collect::<Vec<_>>()
                        .join(", "),
                ),
            )],
        ),
        Op::Unplace { id } => (format!("Unplace · {id}"), vec![]),
        Op::Code { program, code } => (
            format!("Halo code · {program}"),
            vec![field(
                "code",
                Value::text(match code {
                    Some(code) => abi::hex(code.code.digest()),
                    None => "none".to_owned(),
                }),
            )],
        ),
    };
    describe::Description { title, fields }
}

describe::export!(Op, describe);

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Open", "Set", "Close", "Register", "Leave", "Place", "Unplace", "Code", "Claim"
        ]
    );
}
