//! The system prompt a conversation keeps from its first call after each summary: an edit to what
//! it is built from rewrites none of its cached context, and reaches it as a post of the changes.
use ::program::{Error, ExecCtx, Principal, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::Map;

use crate::{Body, ThreadRow};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeptSystem {
    pub summary: Option<u64>,
    pub sent: Vec<String>,
    pub told: Option<Vec<String>>,
}

pub(crate) const KEPT: Map<u64, KeptSystem> = Map::new("kept-system/");

pub(crate) const CHANGED: &str = "The system prompt changed after this conversation's context was cached. Until its next summary the conversation keeps the system prompt it was sent, so these changes apply in its place, and they replace any earlier list of changes like this one:";
pub(crate) const UNCHANGED: &str = "The system prompt reads again as the one this conversation was sent: any earlier list of changes to it no longer applies.";

pub(crate) struct Planned {
    pub sent: Vec<String>,
    kept: KeptSystem,
    to_store: bool,
    notice: Option<String>,
    refreshed: Option<u64>,
}

pub(crate) fn planned(
    ctx: &QueryCtx,
    thread: &ThreadRow,
    fresh: Vec<String>,
) -> Result<Planned, Error> {
    let refresh = crate::prompts::system_refresh(ctx, thread.id, thread.agent)?;
    let stored = KEPT.get(ctx, &thread.id)?;
    let since_the_last_summary = stored
        .filter(|kept| kept.summary == thread.summary)
        .filter(|_| refresh.is_none());
    let Some(kept) = since_the_last_summary else {
        let kept = KeptSystem {
            summary: thread.summary,
            sent: fresh.clone(),
            told: None,
        };
        return Ok(Planned {
            sent: fresh,
            kept,
            to_store: true,
            notice: None,
            refreshed: refresh,
        });
    };
    let told = kept.told.as_ref().unwrap_or(&kept.sent);
    if *told == fresh {
        return Ok(Planned {
            sent: kept.sent.clone(),
            kept,
            to_store: false,
            notice: None,
            refreshed: None,
        });
    }
    let notice = Some(changes(&kept.sent, &fresh));
    let told = (fresh != kept.sent).then_some(fresh);
    let kept = KeptSystem { told, ..kept };
    Ok(Planned {
        sent: kept.sent.clone(),
        kept,
        to_store: true,
        notice,
        refreshed: None,
    })
}

pub(crate) fn delivered(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    planned: &Planned,
) -> Result<(), Error> {
    if let Some(text) = &planned.notice {
        let author = Principal::Root;
        let text = text.clone();
        crate::turns::append(ctx, thread, Body::Post { author, text })?;
    }
    if planned.to_store {
        KEPT.put(ctx, &thread.id, &planned.kept);
    }
    if let Some(revision) = planned.refreshed {
        crate::prompts::system_refreshed(ctx, thread.id, revision);
    }
    Ok(())
}

pub(crate) fn let_go(ctx: &ExecCtx, thread: u64) {
    KEPT.remove(ctx, &thread);
}

pub(crate) fn changes(sent: &[String], fresh: &[String]) -> String {
    let sent = lines_of(sent);
    let fresh = lines_of(fresh);
    let lead = sent.iter().zip(&fresh).take_while(|(a, b)| a == b).count();
    let tail = sent[lead..]
        .iter()
        .rev()
        .zip(fresh[lead..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let middle_sent = &sent[lead..sent.len() - tail];
    let middle_fresh = &fresh[lead..fresh.len() - tail];
    let hunks: Vec<Hunk> = hunks(middle_sent, middle_fresh)
        .into_iter()
        .map(|hunk| Hunk {
            gone: (hunk.gone.0 + lead, hunk.gone.1 + lead),
            added: (hunk.added.0 + lead, hunk.added.1 + lead),
        })
        .collect();
    if hunks.is_empty() {
        return UNCHANGED.to_owned();
    }
    let mut text = CHANGED.to_owned();
    for hunk in &hunks {
        text.push_str("\n\n");
        text.push_str(&said(&sent, &fresh, hunk));
    }
    text
}

fn lines_of(blocks: &[String]) -> Vec<&str> {
    blocks
        .iter()
        .flat_map(|block| block.lines())
        .filter(|line| !line.trim().is_empty())
        .collect()
}

struct Hunk {
    gone: (usize, usize),
    added: (usize, usize),
}

fn hunks(sent: &[&str], fresh: &[&str]) -> Vec<Hunk> {
    let (sent_len, fresh_len) = (sent.len(), fresh.len());
    let width = fresh_len + 1;
    let mut longest = vec![0u32; (sent_len + 1) * width];
    for i in (0..sent_len).rev() {
        for j in (0..fresh_len).rev() {
            longest[i * width + j] = match sent[i] == fresh[j] {
                true => longest[(i + 1) * width + j + 1] + 1,
                false => longest[(i + 1) * width + j].max(longest[i * width + j + 1]),
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut hunks = Vec::new();
    let mut open: Option<Hunk> = None;
    while i < sent_len || j < fresh_len {
        let both_left = i < sent_len && j < fresh_len;
        let same = both_left && sent[i] == fresh[j];
        if same {
            hunks.extend(open.take());
            i += 1;
            j += 1;
            continue;
        }
        let hunk = open.get_or_insert(Hunk {
            gone: (i, i),
            added: (j, j),
        });
        let fresh_read = j == fresh_len;
        let dropping_keeps_more =
            both_left && longest[(i + 1) * width + j] >= longest[i * width + j + 1];
        match fresh_read || dropping_keeps_more {
            true => {
                i += 1;
                hunk.gone.1 = i;
            }
            false => {
                j += 1;
                hunk.added.1 = j;
            }
        }
    }
    hunks.extend(open);
    hunks
}

fn said(sent: &[&str], fresh: &[&str], hunk: &Hunk) -> String {
    let gone = sent[hunk.gone.0..hunk.gone.1].join("\n");
    let added = fresh[hunk.added.0..hunk.added.1].join("\n");
    let nothing_gone = hunk.gone.0 == hunk.gone.1;
    let nothing_added = hunk.added.0 == hunk.added.1;
    match (nothing_gone, nothing_added) {
        (false, false) => format!("Where it said:\n{gone}\nit now says:\n{added}"),
        (false, true) => format!("It no longer says:\n{gone}"),
        (true, _) => match hunk.gone.0.checked_sub(1) {
            Some(before) => format!(
                "After the line:\n{}\nit now also says:\n{added}",
                sent[before]
            ),
            None => format!("At its start it now also says:\n{added}"),
        },
    }
}
