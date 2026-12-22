//! The `halo` program: the lanes halo carries, the nodes that list themselves, what each one's owner
//! lets it run and take, and the slots placed on them, each running its program's live code.
mod coordinators;
mod placements;
mod program;
mod rules;
#[cfg(test)]
mod tests;
mod tools;

pub use halo_contract::*;
pub use placements::slots_key;
pub use program::Halo;

fn policy_text(policy: &Option<u64>) -> describe::Value {
    describe::Value::text(match policy {
        Some(policy) => policy.to_string(),
        None => "none".to_owned(),
    })
}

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
        Op::PlaceOn { program, node, .. } => (
            format!("Place · {program}"),
            vec![field("node", Value::text(abi::hex(node)))],
        ),
        Op::Unplace { id } => (format!("Unplace · {id}"), vec![]),
        Op::Placers { policy } => (
            "Name the placement ACL (retired)".to_owned(),
            vec![field("policy", policy_text(policy))],
        ),
        Op::Terms { id, terms } => (
            format!("Terms · placement {id}"),
            vec![field(
                "labels",
                Value::text(match terms {
                    Some(terms) => terms.labels.join(", "),
                    None => "cleared".to_owned(),
                }),
            )],
        ),
        Op::Migrate { limit } => (
            "Clear what slots and the roster replaced".to_owned(),
            vec![field("limit", Value::count(u64::from(*limit)))],
        ),
        Op::Optional { program, grants } => (
            format!("Optional grants · {program}"),
            vec![field("grants", Value::text(format!("{grants:?}")))],
        ),
        Op::Grants { program, grants } => (
            format!("Grants · {program}"),
            vec![field(
                "grants",
                Value::text(match grants {
                    Some(row) => format!("{:?} reaching {:?}", row.grants, row.targets),
                    None => "none".to_owned(),
                }),
            )],
        ),
        Op::Allow { node, grants } => (
            "Allow grants on a node".to_owned(),
            vec![
                field("node", Value::text(abi::hex(node))),
                field("grants", Value::text(format!("{grants:?}"))),
            ],
        ),
        Op::Attach { node, attached } => (
            match attached {
                true => "Let the chain place on a node".to_owned(),
                false => "Stop the chain placing on a node".to_owned(),
            },
            vec![field("node", Value::text(abi::hex(node)))],
        ),
        Op::PlacersOf { program, policy } => (
            format!("Placers · {program}"),
            vec![field("policy", policy_text(policy))],
        ),
        Op::Unlist { node } => (
            "Take a node off the list".to_owned(),
            vec![field("node", Value::text(abi::hex(node)))],
        ),
        Op::Coordinators { list } => (
            "Name the network's coordinators".to_owned(),
            vec![field(
                "coordinators",
                Value::text(match list.is_empty() {
                    true => "none".to_owned(),
                    false => list
                        .iter()
                        .map(|coordinator| {
                            format!("{} at {}", abi::hex(&coordinator.key), coordinator.at)
                        })
                        .collect::<Vec<_>>()
                        .join(", "),
                }),
            )],
        ),
        Op::Hears { lost } => (
            "Name the op that tells a program a node stopped running it".to_owned(),
            vec![field("op", Value::count(u64::from(*lost)))],
        ),
        Op::Lacks { grants } => (
            "Say why this computer cannot take a grant".to_owned(),
            grants
                .iter()
                .map(|(grant, why)| field(grant.as_str(), Value::text(why.clone())))
                .collect(),
        ),
    };
    describe::Description { title, fields }
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Open",
            "Set",
            "Close",
            "Register",
            "Leave",
            "-",
            "Unplace",
            "-",
            "Claim",
            "PlaceOn",
            "Placers",
            "Terms",
            "Migrate",
            "Optional",
            "Grants",
            "Allow",
            "Attach",
            "PlacersOf",
            "Unlist",
            "Coordinators",
            "Hears",
            "Lacks"
        ]
    );
}
