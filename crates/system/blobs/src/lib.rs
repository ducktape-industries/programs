//! The `blobs` program: an account puts a bundle of blobs by id, length and kind, a quorum of
//! validators' receipts marks it held, and the putter ends that custody with Taken once a program
//! holds a blob, or with Release over a range. Types, rules and [`Blobs`] always build.
mod program;
mod rules;
#[cfg(test)]
mod tests;
mod tools;

pub use blob::contract::{Bundle, Custody, Entry, Holding, Op, Query, Released, Reply, quorum};
pub use program::Blobs;

pub const PROGRAM: &str = "blobs";

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Put { blobs } => (
            format!("Put · {} blobs", blobs.len()),
            blobs
                .iter()
                .map(|entry| field(&entry.kind, Value::Hash(entry.id.digest().to_vec())))
                .collect(),
        ),
        Op::Receipt { bundle } => (
            format!("Receipt · bundle {bundle}"),
            vec![field("bundle", Value::Text(bundle.to_string()))],
        ),
        Op::Taken { blobs } => (
            format!("Taken · {} blobs", blobs.len()),
            blobs
                .iter()
                .map(|id| field("blob", Value::Hash(id.digest().to_vec())))
                .collect(),
        ),
        Op::Release { from, to, kind } => (
            format!("Release · {kind} · bundles {from} to {to}"),
            vec![
                field("from", Value::Text(from.to_string())),
                field("to", Value::Text(to.to_string())),
                field("kind", Value::Text(kind.clone())),
            ],
        ),
        Op::Index { limit } => (
            format!("Index · {limit} bundles"),
            vec![field("limit", Value::Text(limit.to_string()))],
        ),
    };
    describe::Description { title, fields }
}

describe::export!(Op, describe);

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        ["Put", "Receipt", "Taken", "Release", "Index"]
    );
}
