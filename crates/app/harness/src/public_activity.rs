//! Public chat activity is a projection of the conversation's existing lifecycle.
use crate::state::{
    ACTIVITY_CALLS, ACTIVITY_CHANNELS, ACTIVITY_PLACES, CALL_POSITIONS, CALLS, FINAL_ERRORS,
    POST_PLACES, RETRIES, THREADS,
};
pub(crate) use harness_contract::{
    Activity, ActivityState, ActivityTool, Draft, DraftHeld, Mark, PostedWork, ToolKind, TurnNow,
};

use crate::sight::Sight;
use crate::threads::{Turn, clear_turn, set_turn, turn};
use crate::unsettled::Stands;
use crate::{
    Asking, CallState, Forming, PageRequest, PageResponse, Partial, Place, Said, ThreadRow,
};
use harness_contract::post_input::{self, Destination, PostInput, message_id, posts};

use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use program::{Error, ExecCtx, QueryCtx, corrupt};

use std::collections::{BTreeMap, BTreeSet};

/// What one call does: its tool's words for it, the kind of act it is and the tool's icon.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Does {
    pub words: String,
    pub kind: Option<ToolKind>,
    pub icon: Option<String>,
}

impl Does {
    /// What a turn does while the computer its agent works on has not taken it.
    fn on_its_way() -> Does {
        Does {
            words: "reaching its computer".to_owned(),
            kind: None,
            icon: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Text {
    Read,
    Left,
}

pub(crate) fn posted(
    ctx: &ExecCtx,
    conversation: u64,
    said: &messaging_trait::Message,
) -> Result<(), Error> {
    let place = Place::of(crate::timelines::address(said), said.thread());
    crate::state::ACTIVITY_POSTS.put(ctx, &(conversation, place.key()), &said.message_id);
    filed(ctx, conversation, &place)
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
    let origin = crate::state::ACTIVITY_ORIGINS.get(ctx, &row.id)?;
    let heard = match continuation {
        true => crate::state::ACTIVITY_INPUTS
            .get(ctx, &row.id)?
            .filter(|(frame, _)| *frame > row.seen && *frame <= row.last_input)
            .map(|(_, place)| place)
            .or_else(|| origin.clone()),
        false => input_place(source),
    };
    let place = match heard {
        Some(place) => Some(place),
        None => answered_where_bound(ctx, row)?,
    };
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
        filed(ctx, row.id, &place)?;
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
    let writes_its_answer_there = post_place(ctx, row)?
        .is_some_and(|(place, call)| place == at && crate::light::is_answer(&call));
    if writes_its_answer_there {
        return Ok(Some(at));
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
    forget_posts(ctx, conversation, |_| true)?;
    clear_turn(ctx, conversation)
}

pub(crate) fn called(
    ctx: &ExecCtx,
    conversation: u64,
    call: &str,
    does: Does,
) -> Result<(), Error> {
    let key = (conversation, call.to_owned());
    if ACTIVITY_CALLS.has(ctx, &key) {
        return Ok(());
    }
    ACTIVITY_CALLS.insert(ctx, &key);
    let before = turn(ctx, conversation)?.map_or(0, |turn| turn.tools);
    let turn = Turn {
        tools: before + 1,
        latest: does,
    };
    set_turn(ctx, conversation, &turn)
}

pub(crate) fn turns_now(
    ctx: &QueryCtx,
    sight: &Sight,
    conversations: &[u64],
) -> Result<Vec<Open<TurnNow>>, Error> {
    let asked: BTreeSet<u64> = conversations.iter().copied().collect();
    let mut turns = Vec::new();
    for conversation in asked {
        let seen = sight.of_conversation(conversation);
        let on_its_way = crate::whole_turns::on_its_way(ctx, conversation)?;
        let is_on_its_way = on_its_way.is_some();
        let computer = match on_its_way {
            Some(turn) => crate::whole_turns::its_computer(ctx, turn)?,
            None => None,
        };
        let (tools, latest, is_seen) = match turn(ctx, conversation)? {
            Some(turn) => (turn.tools, turn.latest, seen.sees_now()?),
            None if is_on_its_way => (0, Does::on_its_way(), true),
            None => {
                let Some((call, does)) = streaming(ctx, conversation)? else {
                    continue;
                };
                (0, does, seen.sees_call(&call)?)
            }
        };
        turns.push(Open::of(&TurnNow {
            conversation,
            tools,
            latest: match is_seen {
                true => latest.words,
                false => crate::WORKS_PRIVATELY.to_owned(),
            },
            kind: latest.kind,
            icon: Later(latest.icon),
            is_on_its_way: Later(is_on_its_way),
            computer: Later(computer),
        }));
    }
    Ok(turns)
}

pub(crate) fn uncalled(ctx: &ExecCtx, call: &(u64, String)) {
    ACTIVITY_CALLS.remove(ctx, call);
}

/// The call whose stream is the newest a conversation hears, and what it does.
fn streaming(ctx: &QueryCtx, conversation: u64) -> Result<Option<(String, Does)>, Error> {
    let streams = crate::threads::streams(ctx, conversation)?.into_iter();
    let newest = streams.max_by_key(|stream| stream.watch);
    Ok(newest.and_then(|stream| Some((stream.call, stream.does?))))
}

pub(crate) fn wrote(
    ctx: &ExecCtx,
    conversation: u64,
    partial: &Partial,
    blocks: &[u64],
) -> Result<(), Error> {
    wrote_an_answer(ctx, conversation, &partial.said)?;
    let forming = matches!(partial.forming, Forming::Kept { .. })
        .then(|| partial.said.len().checked_sub(1))
        .flatten();
    for &block in blocks {
        let said = usize::try_from(block)
            .ok()
            .and_then(|at| partial.said.get(at));
        let Some(Said::ToolUse { id, name, .. }) = said else {
            continue;
        };
        let key = (conversation, id.clone());
        let is_settled = !posts(name) || POST_PLACES.has(ctx, &key);
        if is_settled {
            continue;
        }
        let input = crate::replies::block_text(ctx, conversation, block)?;
        let still_forming = forming.is_some_and(|at| at as u64 == block);
        match PostInput::of(&input).destination() {
            Destination::Unsaid if still_forming => {}
            Destination::Unsaid | Destination::Nowhere => POST_PLACES.put(ctx, &key, &None),
            Destination::At(at) => {
                let place = crate::place_names::place_named(ctx, at)?;
                if crate::errands::is_anothers(ctx, conversation, &place)? {
                    POST_PLACES.put(ctx, &key, &None);
                    continue;
                }
                POST_PLACES.put(ctx, &key, &Some(place.clone()));
                filed(ctx, conversation, &place)?;
                crate::unsettled::posts_behind(ctx, conversation, block, &place)?;
            }
        }
    }
    Ok(())
}

// the words of an answer are a post being written for as long as the turn may end on them
fn wrote_an_answer(ctx: &ExecCtx, conversation: u64, said: &[Said]) -> Result<(), Error> {
    let Some(ask) = crate::light::ASKED.get(ctx, &conversation)? else {
        return Ok(());
    };
    let Some(words) = crate::unsettled::wrote(ctx, conversation, &ask, said)? else {
        return Ok(());
    };
    forget_posts(ctx, conversation, |call| {
        let is_posted = CALLS.has(ctx, &(conversation, call.to_owned()));
        crate::light::is_answer(call) && !is_posted
    })?;
    let place = words.place.filter(|_| words.stands == Stands::Last);
    if let Some(place) = place {
        let shown = !crate::errands::is_anothers(ctx, conversation, &place)?;
        if shown {
            filed(ctx, conversation, &place)?;
        }
        let place = shown.then_some(place);
        POST_PLACES.put(ctx, &(conversation, words.call), &place);
    }
    Ok(())
}

pub(crate) fn unformed(ctx: &ExecCtx, conversation: u64) -> Result<(), Error> {
    crate::unsettled::begins_anew(ctx, conversation)?;
    forget_posts(ctx, conversation, |call| {
        !CALLS.has(ctx, &(conversation, call.to_owned()))
    })
}

fn forget_posts(
    ctx: &ExecCtx,
    conversation: u64,
    is_forgotten: impl Fn(&str) -> bool,
) -> Result<(), Error> {
    for ((_, call), _) in POST_PLACES.scan(ctx, POST_PLACES.prefix_of(&conversation))? {
        if is_forgotten(&call) {
            POST_PLACES.remove(ctx, &(conversation, call));
        }
    }
    Ok(())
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

/// An input held at `place` is heard: nothing shows held there any more.
pub(crate) fn heard(ctx: &ExecCtx, conversation: u64, place: &Place) -> Result<(), Error> {
    let room = place.room();
    if let Some(whole) = part_of(place) {
        let part = (whole, room.clone(), conversation, place.key());
        crate::state::HELD_PARTS.remove(ctx, &part);
    }
    let marks = crate::state::HELD_MARKS;
    marks.remove(ctx, &(room.clone(), conversation, place.key()));
    let others = marks.prefix_of(&(room.clone(), conversation)).limit(1);
    if marks.scan(ctx, others)?.is_empty() {
        crate::state::HELD_ROOMS.remove(ctx, &(conversation, room));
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
) -> Result<Option<Mark>, Error> {
    let row = THREADS.get(ctx, &conversation)?;
    let Some(row) = row.filter(|row| !row.closed) else {
        return Ok(None);
    };
    let is_marked_there = match ACTIVITY_PLACES.get(ctx, &(room.to_owned(), conversation))? {
        Some(at) => projected(ctx, conversation, at, Text::Left)?
            .is_some_and(|(work, _)| is_marked(&work) && work.place == place),
        None => false,
    };
    Ok((!is_marked_there).then_some(Mark {
        conversation,
        agent: row.agent,
        place,
        state: ActivityState::Held,
    }))
}

fn held_rows(
    ctx: &QueryCtx,
    room: &str,
    cursor: Option<store::Cursor>,
    want: u64,
) -> Result<Vec<(Vec<u8>, Mark)>, Error> {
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
) -> Result<Vec<(Vec<u8>, Mark)>, Error> {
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

fn filed(ctx: &ExecCtx, conversation: u64, place: &Place) -> Result<(), Error> {
    let key = (place.room(), conversation);
    let stands_there = ACTIVITY_PLACES.get(ctx, &key)?.as_ref() == Some(place);
    if stands_there {
        return Ok(());
    }
    ACTIVITY_CHANNELS.insert(ctx, &(conversation, place.room()));
    ACTIVITY_PLACES.put(ctx, &key, place);
    if let Some(whole) = part_of(place) {
        crate::state::ACTIVITY_PARTS.insert(ctx, &(whole, place.room(), conversation));
    }
    Ok(())
}

fn part_of(place: &Place) -> Option<String> {
    let Place::Part { at, .. } = place else {
        return None;
    };
    Some(crate::timelines::of(&::messaging_trait::Address::of(
        at.resource.clone(),
    )))
}

fn waiting(ctx: &QueryCtx, conversation: u64) -> Result<bool, Error> {
    let first = PageRequest::first(1);
    let on_work_under_way = !crate::under_way::UNDER_WAY_IN
        .range_of(ctx, &conversation, &first)?
        .items
        .is_empty();
    let on_a_stream = !crate::threads::streams(ctx, conversation)?.is_empty();
    Ok(on_work_under_way || on_a_stream)
}

pub(crate) fn settled(ctx: &ExecCtx, row: &ThreadRow) -> Result<(), Error> {
    let idle = crate::resting::rests(ctx, row)?;
    if row.closed {
        clear_posts(ctx, row.id)?;
    }
    if idle {
        clear_tools(ctx, row.id)?;
        crate::unsettled::let_go(ctx, row.id);
    }
    let waiting = waiting(ctx, row.id)?;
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
        forget_posts(ctx, row.id, |_| true)?;
        clear_turn(ctx, row.id)?;
    }
    Ok(())
}

pub(crate) fn activity_state(ctx: &QueryCtx, row: &ThreadRow) -> Result<ActivityState, Error> {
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
    if !crate::gather::no_call_runs(ctx, row)? {
        return Ok(ActivityState::Tools);
    }
    let left_unanswered = row.last_stop.is_none();
    if left_unanswered && FINAL_ERRORS.has(ctx, &(row.agent, row.id)) {
        return Ok(ActivityState::Stopped);
    }
    Ok(ActivityState::Waiting)
}

fn in_place(
    ctx: &QueryCtx,
    channel: &str,
    thread: Option<u64>,
    asked: &PageRequest,
) -> Result<PageResponse<(Activity, Option<String>)>, Error> {
    let scope = PageRequest::scope_of(&("current-work", channel, thread));
    let place = Place::at(channel, thread)?;
    let works_there = |work: &Activity| mid_turn(work) && work.place == place;
    current(ctx, channel, scope, works_there, asked, Text::Read)
}

fn current(
    ctx: &QueryCtx,
    room: &str,
    scope: Vec<u8>,
    shows: impl Fn(&Activity) -> bool,
    asked: &PageRequest,
    read: Text,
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
            let Some((activity, posting)) = projected(ctx, conversation, at, read)? else {
                continue;
            };
            if shows(&activity) {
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

fn mid_turn(activity: &Activity) -> bool {
    match activity.state {
        ActivityState::Preparing | ActivityState::Retrying | ActivityState::Answering => true,
        ActivityState::Tools => !activity.tools.items.is_empty(),
        ActivityState::Waiting
        | ActivityState::Stopped
        | ActivityState::Held
        | ActivityState::Other(_) => false,
    }
}

/// Whether the place it answers says how it stands: in the middle of a turn, or stopped with what it
/// was asked unanswered, which whoever asked would not know otherwise.
fn is_marked(activity: &Activity) -> bool {
    mid_turn(activity) || activity.state == ActivityState::Stopped
}

pub(crate) fn posted_work(
    ctx: &QueryCtx,
    sight: &Sight,
    channel: &str,
    thread: Option<u64>,
    page: &PageRequest,
) -> Result<PageResponse<PostedWork>, Error> {
    in_place(ctx, channel, thread, page)?.try_map(|(mut activity, posting)| {
        let seen = sight.of_conversation(activity.conversation);
        if !seen.sees(&activity.place.address().resource) {
            activity.text.clear();
        }
        let message = crate::state::ACTIVITY_POSTS
            .get(ctx, &(activity.conversation, activity.place.key()))?;
        Ok(PostedWork {
            activity,
            message,
            posting,
        })
    })
}

fn mark(activity: Activity) -> Mark {
    let Activity {
        conversation,
        agent,
        place,
        state,
        text: _,
        tools: _,
    } = activity;
    Mark {
        conversation,
        agent,
        place,
        state,
    }
}

fn working_room(at: &::messaging_trait::Address) -> String {
    let timeline = ::messaging_trait::Address::at(at.resource.clone(), at.timeline().to_vec());
    crate::timelines::of(&timeline)
}

pub(crate) fn marks(
    ctx: &QueryCtx,
    at: &::messaging_trait::Address,
    asked: &PageRequest,
) -> Result<PageResponse<Mark>, Error> {
    let room = working_room(at);
    let scope = PageRequest::scope_of(&("working", &room));
    let cursor = asked.open(&scope)?;
    let held_from = crate::state::HELD_MARKS.key(&room);
    let resumes_held = (cursor.as_ref()).is_some_and(|cursor| cursor.after.starts_with(&held_from));
    let listing = page(asked).listing(ctx, scope.clone())?;
    let mut rows = Vec::new();
    if !resumes_held {
        let working = current(ctx, &room, scope, is_marked, asked, Text::Left)?;
        if working.next.is_some() {
            return working.try_map(|(activity, _)| Ok(mark(activity)));
        }
        for (activity, _) in working.items {
            let key = ACTIVITY_PLACES.key(&(room.clone(), activity.conversation));
            rows.push((key, mark(activity)));
        }
    }
    let want = listing.limit().saturating_add(1) - rows.len() as u64;
    let held_cursor = cursor.filter(|_| resumes_held);
    rows.extend(held_rows(ctx, &room, held_cursor, want)?);
    Ok(listing.reply(rows))
}

pub(crate) fn marks_in_parts(
    ctx: &QueryCtx,
    resource: &::messaging_trait::Resource,
    asked: &PageRequest,
) -> Result<PageResponse<Mark>, Error> {
    let whole = crate::timelines::of(&::messaging_trait::Address::of(resource.clone()));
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
            let Some((activity, _)) = projected(ctx, conversation, at, Text::Left)? else {
                continue;
            };
            if !is_marked(&activity) {
                continue;
            }
            let key = parts.key(&(whole.clone(), part, conversation));
            rows.push((key, mark(activity)));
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
    read: Text,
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
    let running = !crate::resting::rests(ctx, &row)?;
    let pending = RETRIES.has(ctx, &row.id) || FINAL_ERRORS.has(ctx, &(row.agent, row.id));
    let waiting = waiting(ctx, row.id)?;
    let visible = !row.closed && (running || pending || waiting);
    if !visible {
        return Ok(None);
    }
    let mut state = activity_state(ctx, &row)?;
    let mut text = String::new();
    let tools = running_tools(ctx, conversation, &PageRequest::first(1))?;
    let mut answering = None;
    if let Some((at, call)) = post_place(ctx, &row)?
        && at == place
    {
        if read == Text::Read {
            text = posted_text(ctx, conversation, &call)?;
        }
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

pub(crate) fn post_place(
    ctx: &QueryCtx,
    row: &ThreadRow,
) -> Result<Option<(Place, String)>, Error> {
    let mut newest = None;
    for ((_, call), place) in POST_PLACES.scan(ctx, POST_PLACES.prefix_of(&row.id))? {
        let (position, active) = match CALLS.get(ctx, &(row.id, call.clone()))? {
            Some(ran) => (
                CALL_POSITIONS.get(ctx, &(row.id, call.clone()))?,
                matches!(
                    ran.state,
                    CallState::Showing | CallState::Relaying | CallState::Writing
                ),
            ),
            None => (Some((u64::MAX, u64::MAX)), row.asking != Asking::Idle),
        };
        let newer = (newest.as_ref()).is_none_or(|(before, _)| position > *before);
        if newer {
            let live = place.filter(|_| active).map(|place| (place, call));
            newest = Some((position, live));
        }
    }
    Ok(newest.and_then(|(_, live)| live))
}

fn posted_text(ctx: &QueryCtx, conversation: u64, call: &str) -> Result<String, Error> {
    let input = match CALLS.get(ctx, &(conversation, call.to_owned()))? {
        Some(ran) => Some((ran.tool, ran.input)),
        None => {
            let said = crate::replies::read(ctx, conversation)?.map(|partial| partial.said);
            let said = said.unwrap_or_default();
            if crate::light::is_answer(call) {
                let words = crate::light::last_words(ctx, conversation, &said);
                return Ok(words.unwrap_or_default());
            }
            said.into_iter().find_map(|said| match said {
                Said::ToolUse { id, name, input } if id == call => Some((name, input)),
                _ => None,
            })
        }
    };
    let posted = input.and_then(|(tool, input)| post_input::posting(&tool, &input));
    Ok(posted.map(|(_, text)| text).unwrap_or_default())
}

pub(crate) fn drafts(
    ctx: &QueryCtx,
    sight: &Sight,
    held: Vec<DraftHeld>,
) -> Result<Vec<Open<Draft>>, Error> {
    let mut asked: BTreeMap<u64, Vec<DraftHeld>> = BTreeMap::new();
    for held in held {
        asked.entry(held.conversation).or_default().push(held);
    }
    let mut drafts = Vec::new();
    for (conversation, held) in asked {
        let written = match forming(ctx, conversation)? {
            Some(written) => Some(written),
            None => crate::unsettled::passed(ctx, conversation)?,
        };
        let Some((place, call, whole)) = written else {
            continue;
        };
        let seen = sight.of_conversation(conversation);
        if !seen.sees(&place.address().resource) {
            continue;
        }
        let message = message_id(conversation, &call);
        let is_called = CALLS.has(ctx, &(conversation, call.clone()));
        let held = held
            .into_iter()
            .rfind(|held| held.message.as_ref() == Some(&message));
        let held = held.unwrap_or(DraftHeld {
            conversation,
            message: None,
            bytes: 0,
        });
        let draft = Draft {
            may_give_way: Later(crate::light::is_answer(&call) && !is_called),
            ..Draft::past(&held, place, message, &whole)
        };
        drafts.push(Open::of(&draft));
    }
    Ok(drafts)
}

fn forming(ctx: &QueryCtx, conversation: u64) -> Result<Option<(Place, String, String)>, Error> {
    let Some(row) = THREADS.get(ctx, &conversation)? else {
        return Ok(None);
    };
    let Some((place, _)) = post_place(ctx, &row)? else {
        return Ok(None);
    };
    let Some(at) = ACTIVITY_PLACES.get(ctx, &(place.room(), conversation))? else {
        return Ok(None);
    };
    let now = projected(ctx, conversation, at, Text::Read)?;
    Ok(now.and_then(|(activity, call)| Some((activity.place, call?, activity.text))))
}
