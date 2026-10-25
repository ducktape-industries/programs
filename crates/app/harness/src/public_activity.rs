//! Public chat activity is a projection of the conversation's existing lifecycle.
use crate::state::{
    ACTIVITY_CALLS, ACTIVITY_CHANNELS, ACTIVITY_PLACES, ARMED, CALLS, FINAL_ERRORS, RETRIES,
    THREADS,
};
use crate::{Asking, CallState, PageRequest, PageResponse, Place, ThreadRow};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, ExecCtx, QueryCtx, corrupt};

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
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ActivityTool {
    pub id: String,
    pub name: String,
    pub state: CallState,
}

const PAGE_SIZE: u64 = 1;

fn page(page: &PageRequest) -> PageRequest {
    PageRequest::resume(page.after.clone(), page.limit.unwrap_or(PAGE_SIZE))
}

pub(crate) fn input(ctx: &ExecCtx, row: &ThreadRow, place: &str) {
    let Some(path) = place.strip_prefix("chat/") else {
        return;
    };
    let place = match path.rsplit_once('/') {
        Some((channel, root)) => match root.parse() {
            Ok(root) => Place::Thread {
                channel: channel.into(),
                root,
            },
            Err(_) => Place::Channel {
                channel: path.into(),
            },
        },
        None => Place::Channel {
            channel: path.into(),
        },
    };
    ACTIVITY_CHANNELS.insert(ctx, &(row.id, place.channel().into()));
    ACTIVITY_PLACES.put(ctx, &(place.channel().into(), row.id), &place);
}

fn answering_place(ctx: &QueryCtx, row: &ThreadRow, at: Place) -> Result<Option<Place>, Error> {
    Ok(crate::conversations::binding(ctx, row)?.and_then(|bound| {
        if bound.channel() != at.channel() {
            return None;
        }
        Some(match bound {
            Place::Channel { .. } => at,
            Place::Thread { .. } => bound,
        })
    }))
}

pub(crate) fn clear_tools(ctx: &ExecCtx, conversation: u64) -> Result<(), Error> {
    for (_, call) in ACTIVITY_CALLS.scan(ctx, ACTIVITY_CALLS.prefix_of(&conversation))? {
        ACTIVITY_CALLS.remove(ctx, &(conversation, call));
    }
    Ok(())
}

pub(crate) fn called(ctx: &ExecCtx, conversation: u64, call: &str) {
    ACTIVITY_CALLS.insert(ctx, &(conversation, call.into()));
}

pub(crate) fn posting(ctx: &ExecCtx, conversation: u64, place: &Place) {
    ACTIVITY_CHANNELS.insert(ctx, &(conversation, place.channel().into()));
    ACTIVITY_PLACES.put(ctx, &(place.channel().into(), conversation), place);
}

pub(crate) fn settled(ctx: &ExecCtx, row: &ThreadRow) -> Result<(), Error> {
    let idle = row.asking == Asking::Idle && row.open_calls == 0 && !row.due();
    if idle {
        clear_tools(ctx, row.id)?;
    }
    let waiting = !ARMED
        .range_of(ctx, &row.id, &PageRequest::first(1))?
        .items
        .is_empty();
    let failed = FINAL_ERRORS.has(ctx, &(row.agent, row.id));
    let clear = row.closed || (idle && !waiting && !failed && !RETRIES.has(ctx, &row.id));
    if clear {
        for (_, channel) in ACTIVITY_CHANNELS.scan(ctx, ACTIVITY_CHANNELS.prefix_of(&row.id))? {
            ACTIVITY_PLACES.remove(ctx, &(channel.clone(), row.id));
            ACTIVITY_CHANNELS.remove(ctx, &(row.id, channel));
        }
        for (_, call) in ACTIVITY_CALLS.scan(ctx, ACTIVITY_CALLS.prefix_of(&row.id))? {
            ACTIVITY_CALLS.remove(ctx, &(row.id, call));
        }
    }
    Ok(())
}

fn state(ctx: &QueryCtx, row: &ThreadRow) -> Result<ActivityState, Error> {
    if row.closed {
        return Ok(ActivityState::Stopped);
    }
    let asking = matches!(
        row.asking,
        Asking::Asked { .. } | Asking::Learning | Asking::Compacting { .. }
    );
    if asking {
        return Ok(ActivityState::Preparing);
    }
    if RETRIES.has(ctx, &row.id) {
        return Ok(ActivityState::Retrying);
    }
    if row.open_calls > 0 {
        return Ok(ActivityState::Tools);
    }
    if FINAL_ERRORS.has(ctx, &(row.agent, row.id)) {
        return Ok(ActivityState::Stopped);
    }
    Ok(ActivityState::Waiting)
}

pub(crate) fn in_channel(
    ctx: &QueryCtx,
    channel: &str,
    asked: &PageRequest,
    tool_limit: Option<u64>,
) -> Result<PageResponse<Activity>, Error> {
    let result = ACTIVITY_PLACES
        .range_of(ctx, &channel.to_owned(), &page(asked))?
        .try_map(|((_, conversation), place)| {
            let row = THREADS.get(ctx, &conversation)?.ok_or_else(|| {
                corrupt(
                    "activity",
                    &conversation.to_be_bytes(),
                    "conversation is gone",
                )
            })?;
            let Some(place) = answering_place(ctx, &row, place)? else {
                return Ok(None);
            };
            let running = row.asking != Asking::Idle || row.open_calls > 0 || row.due();
            let pending = RETRIES.has(ctx, &row.id) || FINAL_ERRORS.has(ctx, &(row.agent, row.id));
            let waiting = !ARMED
                .range_of(ctx, &row.id, &PageRequest::first(1))?
                .items
                .is_empty();
            let visible = !row.closed && (running || pending || waiting);
            if !visible {
                return Ok(None);
            }
            let mut state = state(ctx, &row)?;
            let mut text = String::new();
            let tools = tools(
                ctx,
                conversation,
                &PageRequest::first(tool_limit.unwrap_or(PAGE_SIZE)),
            )?;
            let mut posting = crate::replies::read(ctx, conversation)?
                .and_then(|partial| crate::drafts::posting(&partial));
            let posted_call = match &posting {
                Some((_, _, call)) => CALLS.get(ctx, &(conversation, call.clone()))?,
                None => None,
            };
            if let Some(call) = posted_call {
                let terminal = matches!(
                    call.state,
                    CallState::Done { .. } | CallState::Voided { .. }
                );
                if terminal {
                    posting = None;
                }
            }
            let draft_call = match crate::state::DRAFTING.get(ctx, &conversation)? {
                Some(draft) => CALLS
                    .get(ctx, &(conversation, draft.call.clone()))?
                    .map(|call| (draft, call)),
                None => None,
            };
            if let Some((draft, call)) = draft_call {
                let active = matches!(
                    call.state,
                    CallState::Showing | CallState::Relaying | CallState::Writing
                );
                if active {
                    posting = crate::tools::posting(&call.tool, &call.input)
                        .map(|(_, _, text)| (draft.place, text, draft.call));
                }
            }
            if let Some((_, answer, _)) = posting.filter(|(at, _, _)| *at == place) {
                text = answer;
                state = ActivityState::Answering;
            }
            Ok(Some(Activity {
                conversation,
                agent: row.agent,
                place,
                state,
                text,
                tools,
            }))
        })?;
    Ok(PageResponse {
        height: result.height,
        items: result.items.into_iter().flatten().collect(),
        next: result.next,
    })
}

pub(crate) fn tools(
    ctx: &QueryCtx,
    conversation: u64,
    asked: &PageRequest,
) -> Result<PageResponse<ActivityTool>, Error> {
    let row = THREADS.get(ctx, &conversation)?;
    let active = row.is_some_and(|row| {
        !row.closed && (row.asking != Asking::Idle || row.open_calls > 0 || row.due())
    });
    if !active {
        return Ok(PageResponse {
            height: ctx.env().height,
            items: Vec::new(),
            next: None,
        });
    }
    ACTIVITY_CALLS
        .range_of(ctx, &conversation, &page(asked))?
        .try_map(|(_, id)| {
            let row = CALLS
                .get(ctx, &(conversation, id.clone()))?
                .ok_or_else(|| corrupt("activity-call", id.as_bytes(), "call is gone"))?;
            Ok(ActivityTool {
                id,
                name: row.tool,
                state: row.state,
            })
        })
}
