//! Rows harness no longer writes: the tables an upgrade clears a bounded page a run, and the body a
//! watch's opening code kept, which that watch sends once.
use ::program::{Error, ExecCtx, HashKind};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::Map;

use crate::state::{Requested, Streamed, Watching};
use crate::{PART, tools};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Heartbeat {
    pub height: u64,
    pub time: u64,
    pub body: Option<String>,
}

pub const HEARTBEATS: Map<u64, Heartbeat> = Map::new("watch-heartbeat/");

pub(crate) fn with_kept_body(
    ctx: &ExecCtx,
    watch: u64,
    mut row: Watching,
) -> Result<Watching, Error> {
    let kept = HEARTBEATS.get(ctx, &watch)?;
    HEARTBEATS.remove(ctx, &watch);
    let text = kept.and_then(|kept| kept.body);
    let held = tools::held_for(row.thread, &row.call);
    if let (Some(text), Streamed::Egress(Requested { body, .. })) = (text, &mut row.request) {
        *body = vec![ctx.blob_put_on(HashKind::Sha256, PART, text.into_bytes(), held)?];
    }
    Ok(row)
}

pub(crate) const OF_ROUTES: &[&str] = &[
    "preferred-services/",
    "passed-services/",
    "managed-service/",
    "shared-service/",
    "budget-facts/",
    "pace/",
];

pub(crate) const OF_WHOLE_TOOL_LISTS: &[&str] = &["tool-folder/", "brought-tools"];

pub(crate) const OF_SETTINGS_BEFORE_LIGHT: &[&str] = &["settings-read/"];

/// The queries each program was searched by, before one search asked them all.
pub(crate) const OF_SEARCHES_BY_PROGRAM: &[&str] = &["network-searches"];

pub(crate) const OF_SETTINGS_BEFORE_TOOLS: &[&str] = &["settings-kept/"];

pub(crate) const OF_THE_NOTICE_QUEUE: &[&str] = &[
    "queued/",
    "unanswered/",
    "unanswered-closed/",
    "unanswered-held/",
    "unanswered-unheard/",
];

/// The calls a whole turn went on without, before whoever does the turn said itself where it may stop.
pub(crate) const OF_CALLS_GONE_ON_WITHOUT: &[&str] = &["whole-turns-went-on/"];

/// The code that ran and its first block, before each code noted the block it landed in.
pub(crate) const OF_THE_CODE_THAT_RAN: &[&str] = &["running"];

/// What each conversation's calls open with, made before the program that keeps the rooms was among
/// what it is made of: a call makes it anew.
pub(crate) const OF_OPENINGS_BEFORE_ROOMS: &[&str] = &["prepared/"];

pub(crate) const OF_THE_CONTEXT_TOLD_APART: &[&str] = &["network-context-told-at/"];

/// The block each answer could be read from, before its words stood in a row of their own.
pub(crate) const OF_ANSWERS_READ_FROM: &[&str] = &["read-from/"];
