//! What a conversation holds now: what it has still to answer, what it started that goes on, and what
//! will wake it.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_role::AccountNumber;

use crate::{Owed, Place, ToolKind};

/// One thing a conversation holds, as `Holds` answers it. A time is in ms, and none where harness kept
/// none.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Holding {
    /// It owes this message an answer, whose author is called name.
    Owes { owed: Owed, name: String },
    /// A command or a run it started, in its tool's words, that has not ended.
    Runs {
        call: String,
        doing: String,
        kind: Option<ToolKind>,
        since: Option<u64>,
    },
    /// Work a call of it started which goes on after its answer, such as a merge in line: the program
    /// that owes the end, and the work's own duck:// address where that program named one.
    Awaits {
        program: String,
        about: Option<String>,
        since: Option<u64>,
    },
    /// An agent it tagged at this place, whose answer it hears.
    Handed { taker: AccountNumber, place: Place },
    /// A run it booked for this block, or this time, and the words it left itself there.
    Booked {
        entry: u64,
        height: u64,
        time: Option<u64>,
        note: Option<String>,
    },
    /// Its model is asked again at this block, since an ask of it failed.
    AsksAgain { height: u64 },
}
