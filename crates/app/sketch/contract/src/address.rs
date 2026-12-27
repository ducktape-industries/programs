//! What a link into sketch names, by its path under the program: a board, one change of it, or some
//! of its objects as a change left them, which is how a question says what it is about.
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Address {
    Board(u64),
    Change {
        board: u64,
        change: u64,
    },
    Objects {
        board: u64,
        change: u64,
        objects: BTreeSet<u64>,
    },
}

impl Address {
    pub fn parse<S: AsRef<str>>(path: &[S]) -> Option<Self> {
        let path: Vec<&str> = path.iter().map(AsRef::as_ref).collect();
        let number = |segment: &str| segment.parse::<u64>().ok();
        match path.as_slice() {
            [board] => Some(Self::Board(number(board)?)),
            [board, "change", change] => Some(Self::Change {
                board: number(board)?,
                change: number(change)?,
            }),
            [board, "change", change, "objects", first, others @ ..] => Some(Self::Objects {
                board: number(board)?,
                change: number(change)?,
                objects: std::iter::once(first)
                    .chain(others)
                    .map(|object| number(object))
                    .collect::<Option<_>>()?,
            }),
            _ => None,
        }
    }

    pub fn path(&self) -> Vec<String> {
        let at = |board: &u64, change: &u64| {
            vec![board.to_string(), "change".into(), change.to_string()]
        };
        match self {
            Self::Board(board) => vec![board.to_string()],
            Self::Change { board, change } => at(board, change),
            Self::Objects {
                board,
                change,
                objects,
            } => {
                let objects = objects.iter().map(u64::to_string);
                let named = std::iter::once("objects".to_owned()).chain(objects);
                at(board, change).into_iter().chain(named).collect()
            }
        }
    }

    pub fn board(&self) -> u64 {
        match self {
            Self::Board(board) | Self::Change { board, .. } | Self::Objects { board, .. } => *board,
        }
    }

    pub fn change(&self) -> Option<u64> {
        match self {
            Self::Board(_) => None,
            Self::Change { change, .. } | Self::Objects { change, .. } => Some(*change),
        }
    }
}
