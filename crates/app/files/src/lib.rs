//! The `files` program: duckfs, the network's versioned filesystem. `program.rs` dispatches its
//! wire types to `commit.rs`, which writes, and `queries.rs`, which reads. Who writes a
//! path is the policy of its nearest guard at or above it (`guards.rs`), else anyone.
mod adopt;
mod budget;
mod commit;
mod cursor;
mod extensions;
mod file_limit;
mod folder;
mod gate;
mod guards;
mod hold;
mod homes;
mod kept;
mod lines;
mod lost;
mod objects;
pub mod paths;
mod previews;
mod program;
mod queries;
pub mod sealed;
mod sight;
mod state;
#[cfg(test)]
mod tests;
mod tree;
mod upgrade;
mod watchers;
mod workspace;

pub use files_contract::*;
pub use program::Files;

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let hash = |id: &BlobId| Value::Hash(id.digest().to_vec());
    let (title, fields) = match op {
        Op::Commit {
            base,
            message,
            changes,
        } => {
            let paths = changes
                .iter()
                .flat_map(Change::paths)
                .map(Value::text)
                .collect();
            let mut fields = vec![
                field("message", Value::text(message)),
                field("paths", Value::List(paths)),
            ];
            fields.extend(changes.iter().filter_map(write_list));
            if let Some(base) = base {
                fields.push(field("base", hash(base)));
            }
            (format!("Commit {} changes", changes.len()), fields)
        }
        Op::Watch { .. } | Op::DropWatch => {
            ("Drop a watch kept from before".to_owned(), Vec::new())
        }
        Op::SetFileLimit { bytes } => match bytes {
            Some(bytes) => (format!("Limit each new file to {bytes} bytes"), Vec::new()),
            None => ("Lift the limit on a new file's size".to_owned(), Vec::new()),
        },
        Op::Guard { path } => (format!("Guard {path}"), Vec::new()),
        Op::Unguard { path } => (format!("Unguard {path}"), Vec::new()),
        Op::AdoptOwners { kind, .. } => (format!("Record owners · {kind}"), Vec::new()),
        Op::HoldHead { .. } => (
            "Hold a folder of the head on its lines".to_owned(),
            Vec::new(),
        ),
        Op::Vacate { paths } => (
            "Drop moved guards".to_owned(),
            vec![field(
                "paths",
                Value::List(paths.iter().map(Value::text).collect()),
            )],
        ),
        Op::Migrate {
            height,
            first,
            last,
        } => {
            let bound = |bound: &Option<::program::ProgramId>, open: &str| {
                Value::text(bound.clone().unwrap_or_else(|| open.to_owned()))
            };
            (
                "Migrate".to_owned(),
                vec![
                    field("height", Value::text(height.to_string())),
                    field("first", bound(first, "the first")),
                    field("last", bound(last, "the last")),
                ],
            )
        }
        Op::SealFolder { path, layout, .. } => (
            format!("Seal {path}"),
            vec![field("layout", Value::text(format!("{layout:?}")))],
        ),
        Op::PublishKeyPackages {
            key_packages,
            last_resort,
        } => (
            format!(
                "Publish {} KeyPackages",
                key_packages.len() + usize::from(last_resort.is_some())
            ),
            Vec::new(),
        ),
        Op::PublishPersonal { path, changes, .. } => (
            format!("Publish {} sealed files to {path}", changes.len()),
            Vec::new(),
        ),
        Op::SealPersonal { path, .. } | Op::SealProgramPersonal { path, .. } => {
            (format!("Seal {path} for your devices"), Vec::new())
        }
        Op::RequestFolderKey { path, .. } => (format!("Request the key of {path}"), Vec::new()),
        Op::DeliverFolderKeys { path, answers, .. } => (
            format!("Deliver the key of {path} to {} devices", answers.len()),
            Vec::new(),
        ),
        Op::RotateFolderKey { path, .. } => (format!("Replace the key of {path}"), Vec::new()),
        Op::SealFolderBeside { path, to, .. } | Op::SealPersonalBeside { path, to, .. } => {
            (format!("Start {to} and keep {path} locked"), Vec::new())
        }
        Op::CloseSealed { path, .. } => (
            format!("Close the sealed folder {path} and everything in it"),
            Vec::new(),
        ),
        Op::CommitFolder { path, .. } => (format!("Commit the group of {path}"), Vec::new()),
        Op::Sweep { .. } => ("Sweep (nothing is swept)".to_owned(), Vec::new()),
        Op::SweepRemoved => (
            "Let go of what commits took out of the tree".to_owned(),
            Vec::new(),
        ),
        Op::OpenLanes => ("Open files' search lane".to_owned(), Vec::new()),
        Op::CarryOn => ("Move files' older rows on by a page".to_owned(), Vec::new()),
        Op::Rejoin { path } => (format!("Rejoin {path}"), Vec::new()),
        Op::IndexExtensions { .. } => ("Index the head's file extensions".to_owned(), Vec::new()),
        Op::SealedCommit {
            folder,
            epoch,
            message,
            changes,
            ..
        } => (
            format!("Commit {} sealed changes", changes.len()),
            vec![
                field("folder", Value::text(folder)),
                field("epoch", Value::text(epoch.to_string())),
                field("message", Value::text(message)),
            ],
        ),
    };
    describe::Description { title, fields }
}

fn write_list(change: &Change) -> Option<describe::Field> {
    use describe::{Value, field};
    let Change::SetOwnership { path, write } = change else {
        return None;
    };
    let creator = || Value::text("its creator");
    let who = match write {
        None => Value::text("no list"),
        Some(Ownership::Owner) => creator(),
        Some(Ownership::Listed(listed)) => Value::List(
            std::iter::once(creator())
                .chain(listed.iter().map(party))
                .collect(),
        ),
        Some(Ownership::Anyone) => Value::text("anyone"),
    };
    Some(field(
        "write list",
        Value::List(vec![Value::text(path), who]),
    ))
}

fn party(party: &Party) -> describe::Value {
    match party {
        Party::Account(number) => describe::Value::Account(*number),
        Party::Program(program) => describe::Value::Program(program.clone()),
    }
}
