//! The system prompt a conversation keeps from its first call after each summary: an edit to what
//! it is built from rewrites none of its cached context, and reaches it as a post of the changes.
use ::program::{Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::agents::CONVERSATION;
use crate::payloads::Payloads;
use crate::{Body, HarnessNotice, PromptHunk, ThreadRow};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeptSystem {
    pub summary: Option<u64>,
    pub sent: Vec<String>,
    pub told: Option<Vec<String>>,
}

pub(crate) const KEPT: Payloads<u64, KeptSystem> =
    Payloads::new("kept-system-blob/", "kept-system/");

pub(crate) struct Planned {
    pub sent: Vec<String>,
    kept: KeptSystem,
    to_store: bool,
    notice: Option<HarnessNotice>,
}

pub(crate) fn planned(
    ctx: &QueryCtx,
    thread: &ThreadRow,
    fresh: Vec<String>,
) -> Result<Planned, Error> {
    let stored = KEPT.get(ctx, &thread.id)?;
    let since_the_last_summary = stored.filter(|kept| kept.summary == thread.summary);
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
        });
    };
    let told = kept.told.as_ref().unwrap_or(&kept.sent);
    if *told == fresh {
        return Ok(Planned {
            sent: kept.sent.clone(),
            kept,
            to_store: false,
            notice: None,
        });
    }
    let restored = fresh == kept.sent;
    let notice = match restored {
        true => Some(HarnessNotice::SystemRestored),
        false => changes(told, &fresh),
    };
    let told = (!restored).then_some(fresh);
    let kept = KeptSystem { told, ..kept };
    Ok(Planned {
        sent: kept.sent.clone(),
        kept,
        to_store: true,
        notice,
    })
}

pub(crate) fn delivered(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    planned: &Planned,
) -> Result<bool, Error> {
    if let Some(notice) = &planned.notice {
        if !crate::turns::ends_with_an_input(ctx, thread)? {
            return Ok(false);
        }
        let notice = notice.clone();
        crate::turns::append(ctx, thread, Body::Harness { notice })?;
    }
    if planned.to_store {
        KEPT.put(ctx, &thread.id, &planned.kept)?;
    }
    Ok(true)
}

pub(crate) fn let_go(ctx: &ExecCtx, thread: u64) {
    KEPT.remove(ctx, &thread);
}

pub(crate) fn was_told(ctx: &ExecCtx, thread: u64, block: String) -> Result<(), Error> {
    let Some(kept) = KEPT.get(ctx, &thread)? else {
        return Ok(());
    };
    let mut told = kept.told.unwrap_or_else(|| kept.sent.clone());
    let own_words_last = (told.last()).is_some_and(|last| last.starts_with(CONVERSATION));
    told.insert(told.len() - usize::from(own_words_last), block);
    let told = Some(told);
    KEPT.put(ctx, &thread, &KeptSystem { told, ..kept })
}

pub(crate) fn changes(told: &[String], fresh: &[String]) -> Option<HarnessNotice> {
    let told = lines_of(told);
    let fresh = lines_of(fresh);
    let lead = told.iter().zip(&fresh).take_while(|(a, b)| a == b).count();
    let tail = told[lead..]
        .iter()
        .rev()
        .zip(fresh[lead..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let middle_told = &told[lead..told.len() - tail];
    let middle_fresh = &fresh[lead..fresh.len() - tail];
    let hunks: Vec<PromptHunk> = hunks(middle_told, middle_fresh)
        .into_iter()
        .map(|hunk| Hunk {
            gone: (hunk.gone.0 + lead, hunk.gone.1 + lead),
            added: (hunk.added.0 + lead, hunk.added.1 + lead),
        })
        .map(|hunk| said(&told, &fresh, &hunk))
        .collect();
    (!hunks.is_empty()).then_some(HarnessNotice::SystemChanged { hunks })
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

const SHOWN_AROUND: usize = 120;
const BEGINS_AS_BEFORE: &str = "(the line begins as before) … ";
const ENDS_AS_BEFORE: &str = " … (and ends as before)";

fn narrowed(gone: &str, added: &str) -> (String, String) {
    let same = |(old, new): &(char, char)| old == new;
    let width = |(old, _): (char, char)| old.len_utf8();
    let both = gone.chars().zip(added.chars());
    let lead: usize = both.take_while(same).map(width).sum();
    let both = (gone[lead..].chars().rev()).zip(added[lead..].chars().rev());
    let tail: usize = both.take_while(same).map(width).sum();
    (around(gone, lead, tail), around(added, lead, tail))
}

fn around(line: &str, lead: usize, tail: usize) -> String {
    let mut before = line[..lead].char_indices().rev();
    let from = before.nth(SHOWN_AROUND - 1).map_or(0, |(at, _)| at);
    let changed_to = line.len() - tail;
    let mut after = line[changed_to..].char_indices();
    let to = (after.nth(SHOWN_AROUND)).map_or(line.len(), |(at, _)| changed_to + at);
    let (begins, from) = match from > BEGINS_AS_BEFORE.len() {
        true => (BEGINS_AS_BEFORE, from),
        false => ("", 0),
    };
    let (ends, to) = match line.len() - to > ENDS_AS_BEFORE.len() {
        true => (ENDS_AS_BEFORE, to),
        false => ("", line.len()),
    };
    format!("{begins}{}{ends}", &line[from..to])
}

fn said(sent: &[&str], fresh: &[&str], hunk: &Hunk) -> PromptHunk {
    let gone = &sent[hunk.gone.0..hunk.gone.1];
    let added = &fresh[hunk.added.0..hunk.added.1];
    let (gone, added): (Vec<String>, Vec<String>) = match gone.len() == added.len() {
        true => (gone.iter().zip(added))
            .map(|(gone, added)| narrowed(gone, added))
            .unzip(),
        false => {
            let whole = |lines: &[&str]| lines.iter().map(|line| (*line).to_owned()).collect();
            (whole(gone), whole(added))
        }
    };
    let after = match gone.is_empty() {
        true => (hunk.gone.0.checked_sub(1)).map(|before| sent[before].to_owned()),
        false => None,
    };
    PromptHunk { gone, added, after }
}
