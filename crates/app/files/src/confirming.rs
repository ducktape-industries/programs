//! What a card says of an op of this program before it goes (the `confirming` trait): which files change
//! and how, by their paths.
use ::program::{Error, QueryCtx};
use confirming_trait::{Confirming, Fact, Said, Sending, Words, in_each};

use crate::by_trait::sent_by_trait;
use crate::guards::{self, named};
use crate::program::Files;
use crate::sentences::PACK;
use crate::{Change, Op, queries};

impl Confirming for Files {
    fn words(ctx: &QueryCtx, sending: Sending) -> Result<Vec<Said>, Error> {
        let by_trait = sent_by_trait(&sending.op);
        let (op, guarded) = match by_trait {
            Some((op, guarded)) => (Some(op), guarded),
            None => (abi::decode::<Op>(&sending.op).ok(), Vec::new()),
        };
        Ok(match op {
            Some(Op::Commit {
                message, changes, ..
            }) => {
                let done = changes.iter().map(|change| Done::of(ctx, change));
                let done = done.chain(guarded.into_iter().map(|path| Ok(Done::Guards(path))));
                let done = done.collect::<Result<Vec<_>, Error>>()?;
                in_each(&PACK, || {
                    let words = match done.as_slice() {
                        [one] => Words::of(one.alone()),
                        several => Words::of(say!(n_changes_to_files, n = several.len()))
                            .facts(several.iter().map(Done::row)),
                    };
                    let words = match done.iter().all(|done| done.is_whole()) {
                        true => words,
                        false => words.in_part(),
                    };
                    match message.trim() {
                        "" => words,
                        message => words.fact(say!(note), message),
                    }
                })
            }
            Some(Op::Guard { path }) => match guards::guarded(ctx, &path)? == Some(named(&path)?) {
                true => in_each(&PACK, || {
                    Words::of(say!(who_can_change_path_stays, path))
                        .follows(say!(it_has_a_list_already))
                }),
                false => in_each(&PACK, || {
                    Words::of(say!(you_decide_who_can_change_path, path))
                        .follows(say!(only_you_at_first))
                        .follows(say!(everyone_can_still_read_it))
                }),
            },
            Some(Op::Unguard { path }) => {
                let above = guards::guards_above(ctx, &path)?;
                in_each(&PACK, || {
                    Words::of(match &above {
                        Some(above) => say!(path_goes_by_a_folder_above, path, above),
                        None => say!(anyone_can_change_path, path),
                    })
                })
            }
            _ => Vec::new(),
        })
    }
}

/// One change to one path, against what stands there.
enum Done {
    Makes(String),
    Writes(String),
    Deletes(String),
    Moves {
        from: String,
        to: String,
    },
    LeadsTo {
        path: String,
        target: String,
    },
    OtherWriters(String),
    /// A guard of the sender's goes on it.
    Guards(String),
}

impl Done {
    fn of(ctx: &QueryCtx, change: &Change) -> Result<Done, Error> {
        Ok(match change {
            Change::Symlink { path, target } => Done::LeadsTo {
                path: path.clone(),
                target: target.clone(),
            },
            Change::Put { path, .. } | Change::Mkdir { path } => {
                let (_, stands) = queries::stat(ctx, path, None)?;
                match stands {
                    Some(_) => Done::Writes(path.clone()),
                    None => Done::Makes(path.clone()),
                }
            }
            Change::Remove { path } => Done::Deletes(path.clone()),
            Change::Move { from, to } => Done::Moves {
                from: from.clone(),
                to: to.clone(),
            },
            Change::SetOwnership { path, .. } => Done::OtherWriters(path.clone()),
        })
    }

    fn is_whole(&self) -> bool {
        !matches!(self, Done::OtherWriters(_))
    }

    fn alone(&self) -> String {
        match self {
            Done::Makes(path) => say!(makes_path, path),
            Done::Writes(path) => say!(changes_path, path),
            Done::Deletes(path) => say!(deletes_path, path),
            Done::Moves { from, to } => say!(moves_from_to, from, to),
            Done::LeadsTo { path, target } => say!(path_leads_to_target, path, target),
            Done::OtherWriters(path) => say!(who_can_change_path_changes, path),
            Done::Guards(path) => say!(you_decide_who_can_change_path, path),
        }
    }

    fn row(&self) -> Fact {
        let (path, does) = match self {
            Done::Makes(path) => (path, say!(is_new).to_owned()),
            Done::Writes(path) => (path, say!(changes).to_owned()),
            Done::Deletes(path) => (path, say!(is_deleted).to_owned()),
            Done::Moves { from, to } => (from, say!(moves_to, to)),
            Done::LeadsTo { path, target } => (path, say!(leads_to_target, target)),
            Done::OtherWriters(path) => (path, say!(who_can_change_it_changes).to_owned()),
            Done::Guards(path) => (path, say!(you_decide_who_can_change_it).to_owned()),
        };
        Fact::new(path, does)
    }
}
