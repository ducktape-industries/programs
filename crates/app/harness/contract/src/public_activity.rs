use crate::state::{ACTIVITY_CALLS, CALL_POSITIONS, POST_PLACES, RETRIES};
use crate::{CallState, PageResponse, Place};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use std::collections::BTreeSet;
use store::KeyCodec;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Activity {
    pub conversation: u64,
    pub agent: u64,
    pub place: Place,
    pub state: ActivityState,
    pub text: String,
    pub tools: PageResponse<ActivityTool>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum ActivityState {
    Preparing,
    Answering,
    Tools,
    Waiting,
    Retrying,
    Stopped,
    Held,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ActivityTool {
    pub id: String,
    pub name: String,
    pub state: CallState,
}

/// How far a conversation's current turn has got: the tools it has called and what the last one does, in its own words, or its name when it says none.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct TurnSoFar {
    pub tools: u64,
    pub latest: String,
}

/// One conversation's `TurnSoFar`, as `WorkingTurns` answers it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WorkingTurn {
    pub conversation: u64,
    pub tools: u64,
    pub latest: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PostedWork {
    pub activity: Activity,
    pub message: Option<String>,
    pub posting: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Working {
    pub conversation: u64,
    pub agent: u64,
    pub place: Place,
    pub state: ActivityState,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Mark {
    pub conversation: u64,
    pub agent: u64,
    pub place: Place,
    pub state: ActivityState,
}

impl From<Working> for Mark {
    fn from(working: Working) -> Mark {
        let Working {
            conversation,
            agent,
            place,
            state,
            text: _,
        } = working;
        Mark {
            conversation,
            agent,
            place,
            state,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PartsWritten {
    pub placed: Vec<(::conversations_contract::Address, u64)>,
    pub own: BTreeSet<u64>,
    pub bound: bool,
}

pub fn marks_in_parts_written<'a>(
    keys: impl IntoIterator<Item = &'a Vec<u8>>,
    resource: &::conversations_contract::Resource,
) -> PartsWritten {
    let whole = crate::rooms::of(&::conversations_contract::Address::of(resource.clone()));
    let placed = crate::state::ACTIVITY_PARTS.key(&whole);
    let held = crate::state::HELD_PARTS.key(&whole);
    let bound = crate::state::BOUND.key(&());
    let mut written = PartsWritten::default();
    for key in keys {
        let at_part =
            (key.strip_prefix(placed.as_slice())).or_else(|| key.strip_prefix(held.as_slice()));
        if let Some(mut rest) = at_part {
            let row = <(String, u64)>::decode_key(&mut rest);
            let at = row.and_then(|(part, conversation)| {
                Some((crate::rooms::address_of(&part).ok()?, conversation))
            });
            written.placed.extend(at);
        } else if let Some(conversation) = marked_row(key) {
            written.own.insert(conversation);
        } else if key.starts_with(&bound) {
            written.bound = true;
        }
    }
    written
}

pub fn marked_row(key: &[u8]) -> Option<u64> {
    let moved = crate::state::written(key).filter(|written| {
        !matches!(
            written,
            crate::state::Written::Partial(_)
                | crate::state::Written::Kept(_)
                | crate::state::Written::Frame { .. }
        )
    });
    if let Some(thread) = moved.and_then(|written| written.thread()) {
        return Some(thread);
    }
    let own = [
        crate::state::ACTIVITY_ORIGINS.key(&()),
        crate::state::HELD_ROOMS.key(&()),
        ACTIVITY_CALLS.key(&()),
        CALL_POSITIONS.key(&()),
        RETRIES.key(&()),
        crate::state::ALSO.key(&()),
        POST_PLACES.key(&()),
    ];
    let mut rest = (own.iter()).find_map(|table| key.strip_prefix(table.as_slice()))?;
    u64::decode_key(&mut rest)
}
