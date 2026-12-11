//! Public chat activity is a projection of the conversation's existing lifecycle.
use crate::state::{
    ACTIVITY_CALLS, ACTIVITY_CHANNELS, ACTIVITY_PLACES, ACTIVITY_TURNS, ARMED, CALL_POSITIONS,
    CALLS, FINAL_ERRORS, FRAMES, RETRIES, THREADS,
};
use crate::{
    Asking, Body, CallState, Forming, PageRequest, PageResponse, Partial, Place, Said, ThreadRow,
};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, ExecCtx, QueryCtx, corrupt};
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

/// How far a conversation's current turn has got: the tools it has called and the last one's name.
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

pub(crate) fn posted(
    ctx: &ExecCtx,
    conversation: u64,
    row: &conversations::MsgRow,
) -> Result<(), Error> {
    let place = Place::of(crate::rooms::address(row)?, row.thread);
    crate::state::ACTIVITY_POSTS.put(ctx, &(conversation, place.key()), &row.message_id);
    posting(ctx, conversation, &place);
    Ok(())
}

pub(crate) fn clear_posts(ctx: &ExecCtx, conversation: u64) -> Result<(), Error> {
    for (key, _) in crate::state::ACTIVITY_POSTS
        .scan(ctx, crate::state::ACTIVITY_POSTS.prefix_of(&conversation))?
    {
        crate::state::ACTIVITY_POSTS.remove(ctx, &key);
    }
    Ok(())
}

const PAGE_SIZE: u64 = 1;

fn page(page: &PageRequest) -> PageRequest {
    PageRequest::resume(page.after.clone(), page.limit.unwrap_or(PAGE_SIZE))
}

fn input_place(source: Option<&str>) -> Option<Place> {
    source.and_then(Place::of_key)
}

pub(crate) fn input(
    ctx: &ExecCtx,
    row: &ThreadRow,
    source: Option<&str>,
    continuation: bool,
) -> Result<(), Error> {
    let heard = match continuation {
        true => crate::state::ACTIVITY_ORIGINS.get(ctx, &row.id)?,
        false => input_place(source),
    };
    let place = match heard {
        Some(place) => Some(place),
        None => answered_where_bound(ctx, row)?,
    };
    let origin = crate::state::ACTIVITY_ORIGINS.get(ctx, &row.id)?;
    let changed = origin
        .as_ref()
        .is_some_and(|origin| Some(origin) != place.as_ref());
    if changed {
        crate::state::ACTIVITY_ORIGINS.remove(ctx, &row.id);
    }
    match &place {
        Some(place) => {
            crate::state::ACTIVITY_INPUTS.put(ctx, &row.id, &(row.frames + 1, place.clone()))
        }
        None => crate::state::ACTIVITY_INPUTS.remove(ctx, &row.id),
    }
    if let Some(place) = place {
        filed(ctx, row.id, &place);
    }
    Ok(())
}

fn answered_where_bound(ctx: &ExecCtx, row: &ThreadRow) -> Result<Option<Place>, Error> {
    let Some(bound) = crate::conversations::binding(ctx, row)? else {
        return Ok(None);
    };
    let answered = ACTIVITY_PLACES.get(ctx, &(bound.room(), row.id))?;
    Ok(Some(answered.unwrap_or(bound)))
}

pub(crate) fn begin(ctx: &ExecCtx, row: &ThreadRow) -> Result<(), Error> {
    let origin = crate::state::ACTIVITY_INPUTS
        .get(ctx, &row.id)?
        .filter(|(frame, _)| *frame == row.last_input)
        .map(|(_, place)| place);
    match origin {
        Some(place) => crate::state::ACTIVITY_ORIGINS.put(ctx, &row.id, &place),
        None => crate::state::ACTIVITY_ORIGINS.remove(ctx, &row.id),
    }
    for (_, room) in ACTIVITY_CHANNELS.scan(ctx, ACTIVITY_CHANNELS.prefix_of(&row.id))? {
        if let Some(place) = ACTIVITY_PLACES.get(ctx, &(room, row.id))? {
            filed(ctx, row.id, &place);
        }
    }
    Ok(())
}

fn answering_place(ctx: &QueryCtx, row: &ThreadRow, at: Place) -> Result<Option<Place>, Error> {
    let bound = crate::conversations::binding(ctx, row)?;
    let also = crate::conversations::also(ctx, row.id)?;
    let here = bound
        .iter()
        .chain(&also)
        .find(|place| place.room() == at.room())
        .cloned();
    if let Some(here) = here {
        return Ok(Some(match here.root() {
            None => at,
            Some(_) => here,
        }));
    }
    Ok(crate::state::ACTIVITY_ORIGINS
        .get(ctx, &row.id)?
        .filter(|origin| origin.room() == at.room()))
}

pub(crate) fn clear_tools(ctx: &ExecCtx, conversation: u64) -> Result<(), Error> {
    clear_posts(ctx, conversation)?;
    for (_, call) in ACTIVITY_CALLS.scan(ctx, ACTIVITY_CALLS.prefix_of(&conversation))? {
        ACTIVITY_CALLS.remove(ctx, &(conversation, call));
    }
    ACTIVITY_TURNS.remove(ctx, &conversation);
    Ok(())
}

pub(crate) fn called(
    ctx: &ExecCtx,
    conversation: u64,
    call: &str,
    tool: &str,
) -> Result<(), Error> {
    let key = (conversation, call.to_owned());
    if ACTIVITY_CALLS.has(ctx, &key) {
        return Ok(());
    }
    ACTIVITY_CALLS.insert(ctx, &key);
    let before = ACTIVITY_TURNS
        .get(ctx, &conversation)?
        .map_or(0, |turn| turn.tools);
    let turn = TurnSoFar {
        tools: before + 1,
        latest: tool.to_owned(),
    };
    ACTIVITY_TURNS.put(ctx, &conversation, &turn);
    Ok(())
}

pub(crate) fn working_turns(
    ctx: &QueryCtx,
    conversations: &[u64],
) -> Result<Vec<WorkingTurn>, Error> {
    let asked: BTreeSet<u64> = conversations.iter().copied().collect();
    let mut turns = Vec::new();
    for conversation in asked {
        if let Some(turn) = ACTIVITY_TURNS.get(ctx, &conversation)? {
            turns.push(WorkingTurn {
                conversation,
                tools: turn.tools,
                latest: turn.latest,
            });
        }
    }
    Ok(turns)
}

pub(crate) fn wrote(ctx: &ExecCtx, conversation: u64, partial: &Partial) {
    if let Some((place, _, _)) = forming_post(partial) {
        posting(ctx, conversation, &place);
    }
}

pub(crate) fn posting(ctx: &ExecCtx, conversation: u64, place: &Place) {
    filed(ctx, conversation, place);
}

pub(crate) fn held(ctx: &ExecCtx, conversation: u64, place: &Place) -> Result<(), Error> {
    let room = place.room();
    crate::state::HELD_MARKS.put(ctx, &(room.clone(), conversation, place.key()), place);
    crate::state::HELD_ROOMS.insert(ctx, &(conversation, room.clone()));
    if let Some(whole) = part_of(place) {
        let key = (whole, room, conversation, place.key());
        crate::state::HELD_PARTS.put(ctx, &key, place);
    }
    Ok(())
}

pub(crate) fn read_held(ctx: &ExecCtx, conversation: u64) -> Result<(), Error> {
    let rooms =
        crate::state::HELD_ROOMS.scan(ctx, crate::state::HELD_ROOMS.prefix_of(&conversation))?;
    for (_, room) in rooms {
        let marks = held_marks(ctx, &room, conversation)?;
        for (key, place) in marks {
            if let Some(whole) = part_of(&place) {
                let part = (whole, room.clone(), conversation, key.clone());
                crate::state::HELD_PARTS.remove(ctx, &part);
            }
            crate::state::HELD_MARKS.remove(ctx, &(room.clone(), conversation, key));
        }
        crate::state::HELD_ROOMS.remove(ctx, &(conversation, room));
    }
    Ok(())
}

fn held_marks(
    ctx: &QueryCtx,
    room: &str,
    conversation: u64,
) -> Result<Vec<(String, Place)>, Error> {
    let marks = crate::state::HELD_MARKS;
    let prefix = marks.prefix_of(&(room.to_owned(), conversation));
    Ok((marks.scan(ctx, prefix)?.into_iter())
        .map(|((_, _, key), place)| (key, place))
        .collect())
}

fn held_shown(
    ctx: &QueryCtx,
    room: &str,
    conversation: u64,
    place: Place,
) -> Result<Option<Working>, Error> {
    let row = THREADS.get(ctx, &conversation)?;
    let Some(row) = row.filter(|row| !row.closed) else {
        return Ok(None);
    };
    let works_there = match ACTIVITY_PLACES.get(ctx, &(room.to_owned(), conversation))? {
        Some(at) => {
            working_now(ctx, conversation, at)?.is_some_and(|(work, _)| work.place == place)
        }
        None => false,
    };
    Ok((!works_there).then(|| Working {
        conversation,
        agent: row.agent,
        place,
        state: ActivityState::Held,
        text: String::new(),
    }))
}

fn held_rows(
    ctx: &QueryCtx,
    room: &str,
    cursor: Option<store::Cursor>,
    want: u64,
) -> Result<Vec<(Vec<u8>, Working)>, Error> {
    let marks = crate::state::HELD_MARKS;
    let room = room.to_owned();
    let scope = marks.key(&room);
    let mut after = cursor.map(|cursor| program::abi::encode(&store::Cursor { scope, ..cursor }));
    let mut rows = Vec::new();
    loop {
        let slice = marks.range_of(ctx, &room, &PageRequest::resume(after, want))?;
        for ((_, conversation, key), place) in slice.items {
            if let Some(work) = held_shown(ctx, &room, conversation, place)? {
                rows.push((marks.key(&(room.clone(), conversation, key)), work));
                if rows.len() as u64 >= want {
                    return Ok(rows);
                }
            }
        }
        after = slice.next;
        if after.is_none() {
            return Ok(rows);
        }
    }
}

fn held_part_rows(
    ctx: &QueryCtx,
    whole: &str,
    cursor: Option<store::Cursor>,
    want: u64,
) -> Result<Vec<(Vec<u8>, Working)>, Error> {
    let parts = crate::state::HELD_PARTS;
    let whole = whole.to_owned();
    let scope = parts.key(&whole);
    let mut after = cursor.map(|cursor| program::abi::encode(&store::Cursor { scope, ..cursor }));
    let mut rows = Vec::new();
    loop {
        let slice = parts.range_of(ctx, &whole, &PageRequest::resume(after, want))?;
        for ((_, room, conversation, key), place) in slice.items {
            if let Some(work) = held_shown(ctx, &room, conversation, place)? {
                rows.push((parts.key(&(whole.clone(), room, conversation, key)), work));
                if rows.len() as u64 >= want {
                    return Ok(rows);
                }
            }
        }
        after = slice.next;
        if after.is_none() {
            return Ok(rows);
        }
    }
}

fn filed(ctx: &ExecCtx, conversation: u64, place: &Place) {
    ACTIVITY_CHANNELS.insert(ctx, &(conversation, place.room()));
    ACTIVITY_PLACES.put(ctx, &(place.room(), conversation), place);
    if let Some(whole) = part_of(place) {
        crate::state::ACTIVITY_PARTS.insert(ctx, &(whole, place.room(), conversation));
    }
}

fn part_of(place: &Place) -> Option<String> {
    let Place::Part { at, .. } = place else {
        return None;
    };
    Some(crate::rooms::of(&::conversations::Address::of(
        at.resource.clone(),
    )))
}

pub(crate) fn settled(ctx: &ExecCtx, row: &ThreadRow) -> Result<(), Error> {
    let idle = row.asking == Asking::Idle && row.open_calls == 0 && !row.due();
    if row.closed {
        clear_posts(ctx, row.id)?;
    }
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
        crate::state::ACTIVITY_INPUTS.remove(ctx, &row.id);
        crate::state::ACTIVITY_ORIGINS.remove(ctx, &row.id);
        read_held(ctx, row.id)?;
        for (_, channel) in ACTIVITY_CHANNELS.scan(ctx, ACTIVITY_CHANNELS.prefix_of(&row.id))? {
            let filed = ACTIVITY_PLACES.get(ctx, &(channel.clone(), row.id))?;
            if let Some(whole) = filed.as_ref().and_then(part_of) {
                crate::state::ACTIVITY_PARTS.remove(ctx, &(whole, channel.clone(), row.id));
            }
            ACTIVITY_PLACES.remove(ctx, &(channel.clone(), row.id));
            ACTIVITY_CHANNELS.remove(ctx, &(row.id, channel));
        }
        for (_, call) in ACTIVITY_CALLS.scan(ctx, ACTIVITY_CALLS.prefix_of(&row.id))? {
            ACTIVITY_CALLS.remove(ctx, &(row.id, call));
        }
        ACTIVITY_TURNS.remove(ctx, &row.id);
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
            let projected = projected(ctx, conversation, place, tool_limit, false)?;
            Ok(projected.map(|(activity, _)| activity))
        })?;
    Ok(PageResponse {
        height: result.height,
        items: result.items.into_iter().flatten().collect(),
        next: result.next,
    })
}

pub(crate) fn current_work(
    ctx: &QueryCtx,
    channel: &str,
    thread: Option<u64>,
    asked: &PageRequest,
) -> Result<PageResponse<Activity>, Error> {
    in_place(ctx, channel, thread, asked)?.try_map(|(activity, _)| Ok(activity))
}

fn in_place(
    ctx: &QueryCtx,
    channel: &str,
    thread: Option<u64>,
    asked: &PageRequest,
) -> Result<PageResponse<(Activity, Option<String>)>, Error> {
    let scope = PageRequest::scope_of(&("current-work", channel, thread));
    let place = Place::at(channel, thread)?;
    current(ctx, channel, scope, |at| *at == place, asked)
}

fn current(
    ctx: &QueryCtx,
    room: &str,
    scope: Vec<u8>,
    within: impl Fn(&Place) -> bool,
    asked: &PageRequest,
) -> Result<PageResponse<(Activity, Option<String>)>, Error> {
    let channel = room.to_owned();
    let cursor = asked.open(&scope)?;
    let listing = page(asked).listing(ctx, scope)?;
    let mut rows = Vec::new();
    let storage_scope = ACTIVITY_PLACES.key(&channel);
    let mut after = cursor.map(|cursor| {
        program::abi::encode(&store::Cursor {
            scope: storage_scope,
            ..cursor
        })
    });
    loop {
        let slice = ACTIVITY_PLACES.range_of(
            ctx,
            &channel,
            &PageRequest::resume(after, listing.limit().saturating_add(1)),
        )?;
        for ((_, conversation), at) in slice.items {
            let Some((activity, posting)) = working_now(ctx, conversation, at)? else {
                continue;
            };
            if within(&activity.place) {
                rows.push((
                    ACTIVITY_PLACES.key(&(channel.clone(), conversation)),
                    (activity, posting),
                ));
                if rows.len() as u64 > listing.limit() {
                    return Ok(listing.reply(rows));
                }
            }
        }
        after = slice.next;
        if after.is_none() {
            break;
        }
    }
    Ok(listing.reply(rows))
}

fn at_work(activity: &Activity) -> bool {
    matches!(
        activity.state,
        ActivityState::Preparing | ActivityState::Answering
    ) || activity.state == ActivityState::Tools && !activity.tools.items.is_empty()
}

fn forming_post(partial: &Partial) -> Option<(Place, String, String)> {
    let Forming::Kept { .. } = partial.forming else {
        return None;
    };
    partial_post(partial)
}

fn partial_post(partial: &Partial) -> Option<(Place, String, String)> {
    partial.said.iter().rev().find_map(|said| {
        let Said::ToolUse { id, name, input } = said else {
            return None;
        };
        let (place, text) = crate::tools::posting(name, input)?;
        Some((place, text, id.clone()))
    })
}

pub(crate) fn posted_work(
    ctx: &QueryCtx,
    channel: &str,
    thread: Option<u64>,
    page: &PageRequest,
) -> Result<PageResponse<PostedWork>, Error> {
    in_place(ctx, channel, thread, page)?.try_map(|(activity, posting)| {
        let message = crate::state::ACTIVITY_POSTS
            .get(ctx, &(activity.conversation, activity.place.key()))?;
        Ok(PostedWork {
            activity,
            message,
            posting,
        })
    })
}

fn working_now(
    ctx: &QueryCtx,
    conversation: u64,
    at: Place,
) -> Result<Option<(Activity, Option<String>)>, Error> {
    let Some((activity, posting)) = projected(ctx, conversation, at, Some(1), true)? else {
        return Ok(None);
    };
    Ok(at_work(&activity).then_some((activity, posting)))
}

fn shown(activity: Activity) -> Working {
    let Activity {
        conversation,
        agent,
        place,
        state,
        text,
        tools: _,
    } = activity;
    Working {
        conversation,
        agent,
        place,
        state,
        text,
    }
}

fn working_room(at: &::conversations::Address) -> String {
    let timeline = ::conversations::Address::at(at.resource.clone(), at.timeline().to_vec());
    crate::rooms::of(&timeline)
}

pub(crate) fn working(
    ctx: &QueryCtx,
    at: &::conversations::Address,
    asked: &PageRequest,
) -> Result<PageResponse<Working>, Error> {
    let room = working_room(at);
    let scope = PageRequest::scope_of(&("working", &room));
    let cursor = asked.open(&scope)?;
    let held_from = crate::state::HELD_MARKS.key(&room);
    let resumes_held = (cursor.as_ref()).is_some_and(|cursor| cursor.after.starts_with(&held_from));
    let listing = page(asked).listing(ctx, scope.clone())?;
    let mut rows = Vec::new();
    if !resumes_held {
        let working = current(ctx, &room, scope, |_| true, asked)?;
        if working.next.is_some() {
            return working.try_map(|(activity, _)| Ok(shown(activity)));
        }
        for (activity, _) in working.items {
            let key = ACTIVITY_PLACES.key(&(room.clone(), activity.conversation));
            rows.push((key, shown(activity)));
        }
    }
    let want = listing.limit().saturating_add(1) - rows.len() as u64;
    let held_cursor = cursor.filter(|_| resumes_held);
    rows.extend(held_rows(ctx, &room, held_cursor, want)?);
    Ok(listing.reply(rows))
}

pub(crate) fn working_of(
    ctx: &QueryCtx,
    at: &::conversations::Address,
    conversations: &[u64],
) -> Result<Vec<Working>, Error> {
    let room = working_room(at);
    let asked: BTreeSet<u64> = conversations.iter().copied().collect();
    let mut rows = Vec::new();
    for conversation in asked {
        if let Some(place) = ACTIVITY_PLACES.get(ctx, &(room.clone(), conversation))?
            && let Some((activity, _)) = working_now(ctx, conversation, place)?
        {
            rows.push(shown(activity));
        }
        for (_, place) in held_marks(ctx, &room, conversation)? {
            rows.extend(held_shown(ctx, &room, conversation, place)?);
        }
    }
    Ok(rows)
}

/// What a block's keys may have moved of `Working` at one place: the conversations a turn placed
/// there, those whose own rows it wrote (a reader asks `WorkingOf` for these where it holds them),
/// and whether it wrote a binding, which moves where any conversation answers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkingWritten {
    pub placed: BTreeSet<u64>,
    pub own: BTreeSet<u64>,
    pub bound: bool,
}

pub fn working_written<'a>(
    keys: impl IntoIterator<Item = &'a Vec<u8>>,
    at: &::conversations::Address,
) -> WorkingWritten {
    let placed = ACTIVITY_PLACES.key(&working_room(at));
    let held = crate::state::HELD_MARKS.key(&working_room(at));
    let bound = crate::state::BOUND.key(&());
    let mut written = WorkingWritten::default();
    for key in keys {
        let at_place =
            (key.strip_prefix(placed.as_slice())).or_else(|| key.strip_prefix(held.as_slice()));
        if let Some(mut rest) = at_place {
            written.placed.extend(u64::decode_key(&mut rest));
        } else if let Some(conversation) = own_row(key) {
            written.own.insert(conversation);
        } else if key.starts_with(&bound) {
            written.bound = true;
        }
    }
    written
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PartsWritten {
    pub placed: Vec<(::conversations::Address, u64)>,
    pub own: BTreeSet<u64>,
    pub bound: bool,
}

pub fn working_in_parts_written<'a>(
    keys: impl IntoIterator<Item = &'a Vec<u8>>,
    resource: &::conversations::Resource,
) -> PartsWritten {
    let whole = crate::rooms::of(&::conversations::Address::of(resource.clone()));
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
        } else if let Some(conversation) = own_row(key) {
            written.own.insert(conversation);
        } else if key.starts_with(&bound) {
            written.bound = true;
        }
    }
    written
}

fn own_row(key: &[u8]) -> Option<u64> {
    if let Some(thread) = crate::state::written(key).and_then(|w| w.thread()) {
        return Some(thread);
    }
    let own = [
        crate::state::ACTIVITY_ORIGINS.key(&()),
        crate::state::HELD_ROOMS.key(&()),
        ACTIVITY_CALLS.key(&()),
        ACTIVITY_TURNS.key(&()),
        CALL_POSITIONS.key(&()),
        RETRIES.key(&()),
        crate::state::PIECES.key(&()),
        crate::state::ALSO.key(&()),
    ];
    let mut rest = (own.iter()).find_map(|table| key.strip_prefix(table.as_slice()))?;
    u64::decode_key(&mut rest)
}

pub(crate) fn working_in_parts(
    ctx: &QueryCtx,
    resource: &::conversations::Resource,
    asked: &PageRequest,
) -> Result<PageResponse<Working>, Error> {
    let whole = crate::rooms::of(&::conversations::Address::of(resource.clone()));
    let scope = PageRequest::scope_of(&("working-in-parts", &whole));
    let cursor = asked.open(&scope)?;
    let listing = page(asked).listing(ctx, scope)?;
    let held_from = crate::state::HELD_PARTS.key(&whole);
    let resumes_held = (cursor.as_ref()).is_some_and(|cursor| cursor.after.starts_with(&held_from));
    let held_cursor = cursor.clone().filter(|_| resumes_held);
    let parts = crate::state::ACTIVITY_PARTS;
    let storage_scope = parts.key(&whole);
    let mut after = cursor.map(|cursor| {
        program::abi::encode(&store::Cursor {
            scope: storage_scope,
            ..cursor
        })
    });
    let mut rows = Vec::new();
    let mut done = resumes_held;
    while !done {
        let slice = parts.range_of(
            ctx,
            &whole,
            &PageRequest::resume(after, listing.limit().saturating_add(1)),
        )?;
        for (_, part, conversation) in slice.items {
            let Some(at) = ACTIVITY_PLACES.get(ctx, &(part.clone(), conversation))? else {
                continue;
            };
            let Some((activity, _)) = projected(ctx, conversation, at, Some(1), true)? else {
                continue;
            };
            if !at_work(&activity) {
                continue;
            }
            let key = parts.key(&(whole.clone(), part, conversation));
            rows.push((key, shown(activity)));
            if rows.len() as u64 > listing.limit() {
                return Ok(listing.reply(rows));
            }
        }
        after = slice.next;
        done = after.is_none();
    }
    let want = listing.limit().saturating_add(1) - rows.len() as u64;
    rows.extend(held_part_rows(ctx, &whole, held_cursor, want)?);
    Ok(listing.reply(rows))
}

fn projected(
    ctx: &QueryCtx,
    conversation: u64,
    place: Place,
    tool_limit: Option<u64>,
    current: bool,
) -> Result<Option<(Activity, Option<String>)>, Error> {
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
    let asked = PageRequest::first(tool_limit.unwrap_or(PAGE_SIZE));
    let tools = if current {
        running_tools(ctx, conversation, &asked)?
    } else {
        tools(ctx, conversation, &asked)?
    };
    let mut posting =
        crate::replies::read(ctx, conversation)?.and_then(|partial| partial_post(&partial));
    let has_partial_post = posting.is_some();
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
    if !has_partial_post {
        let mut candidates = std::collections::BTreeMap::new();
        for (_, id) in ACTIVITY_CALLS.scan(ctx, ACTIVITY_CALLS.prefix_of(&conversation))? {
            let Some(call) = CALLS.get(ctx, &(conversation, id.clone()))? else {
                continue;
            };
            if crate::tools::posts(&call.tool) {
                candidates.insert(id, call.state);
            }
        }
        let mut newest = None;
        for id in candidates.keys() {
            let position = CALL_POSITIONS.get(ctx, &(conversation, id.clone()))?;
            let newer = position
                .filter(|position| newest.as_ref().is_none_or(|(before, _)| position > before));
            if let Some(position) = newer {
                newest = Some((position, id.clone()));
            }
        }
        if let Some((_, id)) = newest {
            let call = CALLS.get(ctx, &(conversation, id.clone()))?;
            let active = call.filter(|call| {
                matches!(
                    call.state,
                    CallState::Showing | CallState::Relaying | CallState::Writing
                )
            });
            let answer = active.and_then(|call| crate::tools::posting(&call.tool, &call.input));
            if let Some((at, text)) = answer {
                posting = Some((at, text, id));
            }
            candidates.clear();
        }
        let mut range = FRAMES.prefix_of(&conversation).reverse().limit(1);
        while !candidates.is_empty() {
            let Some(((_, seq), frame)) = FRAMES.scan(ctx, range.clone())?.pop() else {
                break;
            };
            range.end = Some(FRAMES.key(&(conversation, seq)));
            let Body::Turn { said, .. } = frame.body else {
                continue;
            };
            for said in said.into_iter().rev() {
                let Said::ToolUse { id, name, input } = said else {
                    continue;
                };
                let Some(state) = candidates.remove(&id) else {
                    continue;
                };
                let active = matches!(
                    state,
                    CallState::Showing | CallState::Relaying | CallState::Writing
                );
                let answer = active
                    .then(|| crate::tools::posting(&name, &input))
                    .flatten();
                if let Some((at, text)) = answer {
                    posting = Some((at, text, id));
                }
                candidates.clear();
                break;
            }
        }
    }
    let mut answering = None;
    if let Some((_, answer, call)) = posting.filter(|(at, _, _)| *at == place) {
        text = answer;
        state = ActivityState::Answering;
        answering = Some(call);
    }
    let activity = Activity {
        conversation,
        agent: row.agent,
        place,
        state,
        text,
        tools,
    };
    Ok(Some((activity, answering)))
}

fn running_tools(
    ctx: &QueryCtx,
    conversation: u64,
    asked: &PageRequest,
) -> Result<PageResponse<ActivityTool>, Error> {
    let prefix = ACTIVITY_CALLS.key(&conversation);
    let listing = page(asked).listing(ctx, prefix)?;
    let mut running = Vec::new();
    let mut after = asked.after.clone();
    loop {
        let slice = ACTIVITY_CALLS.range_of(
            ctx,
            &conversation,
            &PageRequest::resume(after, listing.limit().saturating_add(1)),
        )?;
        for (_, id) in slice.items {
            let row = CALLS
                .get(ctx, &(conversation, id.clone()))?
                .ok_or_else(|| corrupt("activity-call", id.as_bytes(), "call is gone"))?;
            if matches!(
                row.state,
                CallState::Showing | CallState::Relaying | CallState::Writing
            ) {
                running.push((
                    ACTIVITY_CALLS.key(&(conversation, id.clone())),
                    ActivityTool {
                        id,
                        name: row.tool,
                        state: row.state,
                    },
                ));
                if running.len() as u64 > listing.limit() {
                    return Ok(listing.reply(running));
                }
            }
        }
        after = slice.next;
        if after.is_none() {
            break;
        }
    }
    Ok(listing.reply(running))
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
