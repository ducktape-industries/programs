//! The `blobs` program: an account puts a bundle of blobs by id, length and kind, a quorum of
//! validators' receipts marks it held, and the putter ends that custody with Taken once a program
//! holds a blob, or with Release over a range. It lists the storages that keep the bodies no block
//! reads.
mod program;
mod rules;
mod storages;
#[cfg(test)]
mod tests;
mod tools;
mod upgrade;

pub use blobs_contract::*;
pub use program::Blobs;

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
        Op::List { storage } => (
            format!("List storage · {}", storage.name),
            vec![
                field("name", Value::Text(storage.name.clone())),
                field("run by", Value::Text(storage.program.clone())),
                field("on node", Value::Hash(storage.node.clone())),
                field("label", Value::Hash(storage.label.to_vec())),
            ],
        ),
        Op::Unlist { name } => (
            format!("Take storage off the list · {name}"),
            vec![field("name", Value::Text(name.clone()))],
        ),
        Op::Copies { copies } => (
            match copies {
                0 => "Validators keep every file".to_owned(),
                1 => "Validators delete a file once 1 storage has it".to_owned(),
                more => format!("Validators delete a file once {more} storages have it"),
            },
            vec![field("storages", Value::Text(copies.to_string()))],
        ),
        Op::Stow { page } => (
            format!(
                "Stow what was held before the first storage · {} blobs",
                page.blobs.len()
            ),
            page.after
                .map(|id| field("past", Value::Hash(id.digest().to_vec())))
                .into_iter()
                .collect(),
        ),
        Op::Stand { label, stopped } => (
            match stopped {
                Some(_) => "Storage stopped".to_owned(),
                None => "Storage works".to_owned(),
            },
            vec![
                field("label", Value::Hash(label.to_vec())),
                field("why", Value::Text(stopped.clone().unwrap_or_default())),
            ],
        ),
        Op::Offer { title } => (
            match title {
                Some(title) => format!("Offer storages · {title}"),
                None => "Offer no storages".to_owned(),
            },
            Vec::new(),
        ),
    };
    describe::Description { title, fields }
}
