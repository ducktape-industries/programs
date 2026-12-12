//! The responses each account owes: a line for every message that gives an account its turn, kept
//! until the account answers it (Responded), ends it unanswered, the message is deleted or its
//! place closes. Where an answer answers a line is decided here and nowhere else.
use ::program::{Error, ExecCtx, QueryCtx, Range, invalid};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};
use store::{PageRequest, PageResponse};

use crate::address::MESSAGE;
use crate::message::Status;
use crate::state::{MESSAGE_IDS, OWED, OWED_AT, OWED_NEXT, rooted, seq_key};
use crate::{AccountNumber, Address, MsgRow, Notice, Part, Principal};

pub const ENDED_UNANSWERED: &str = "ended-unanswered";

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
pub struct OwedResponse {
    pub id: u64,
    pub at: Address,
    pub seq: u64,
    pub message_id: String,
    pub author: Principal,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Owed {
    root_key: String,
    seq: u64,
    discussion: Option<u64>,
    in_room: bool,
    at: Address,
    message_id: String,
    author: Principal,
}

impl Owed {
    fn answered_at(&self, root_key: &str, thread: Option<u64>) -> bool {
        let same_place = self.root_key == root_key;
        let in_its_discussion = thread == self.discussion;
        let at_the_rooms_top_level = self.in_room && thread.is_none();
        same_place && (in_its_discussion || at_the_rooms_top_level)
    }

    fn key(&self, account: AccountNumber) -> (String, String, u64, AccountNumber) {
        let room = seq_key(&self.root_key);
        (room, self.root_key.clone(), self.seq, account)
    }

    fn response(self, id: u64) -> OwedResponse {
        OwedResponse {
            id,
            at: self.at,
            seq: self.seq,
            message_id: self.message_id,
            author: self.author,
        }
    }
}

fn said_at(place: Address, thread: Option<u64>) -> Address {
    let Some(root) = thread else {
        return place;
    };
    let mut anchor = place.anchor;
    anchor.push(Part::new(MESSAGE, &root.to_string()));
    Address::at(place.resource, anchor)
}

pub(crate) fn owe(ctx: &ExecCtx, row: &MsgRow, takers: &[AccountNumber]) -> Result<(), Error> {
    let notice = row.notice().is_some();
    let sealed = crate::sealed::is_sealed(ctx, &seq_key(&row.root_key));
    let owes_nothing = notice || sealed || takers.is_empty();
    if owes_nothing {
        return Ok(());
    }
    let Some(place) = Address::of_root_key(&row.root_key) else {
        return Ok(());
    };
    let discussion = crate::discussion::of(ctx, row)?;
    let in_room = crate::discussion::in_room(ctx, row)?;
    for &taker in takers {
        let account = Principal::Account(taker);
        let theirs = row.author == account;
        let may_answer = crate::opened::admits(ctx, &row.root_key, &account).is_ok();
        let owes = !theirs && may_answer;
        if !owes {
            continue;
        }
        let id = OWED_NEXT.update(ctx, |next| *next += 1)?;
        let line = Owed {
            root_key: row.root_key.clone(),
            seq: row.seq,
            discussion: discussion.thread,
            in_room,
            at: said_at(place.clone(), row.thread),
            message_id: row.message_id.clone(),
            author: row.author.clone(),
        };
        OWED_AT.put(ctx, &line.key(taker), &id);
        OWED.put(ctx, &(taker, id), &line);
    }
    Ok(())
}

pub(crate) fn owed_responses(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<OwedResponse>, Error> {
    let page = OWED.range_of(ctx, &account, page)?;
    Ok(page.map(|((_, id), line)| line.response(id)))
}

pub(crate) fn misplaced(
    ctx: &QueryCtx,
    account: AccountNumber,
    owed: &[u64],
    at: &Address,
) -> Result<Vec<u64>, Error> {
    at.check()?;
    let root_key = at.root_key();
    let thread = rooted(ctx, &root_key, at.thread())?;
    let mut misplaced = Vec::new();
    for &id in owed {
        let Some(line) = OWED.get(ctx, &(account, id))? else {
            continue;
        };
        if !line.answered_at(&root_key, thread) {
            misplaced.push(id);
        }
    }
    Ok(misplaced)
}

pub(crate) fn responded(
    ctx: &ExecCtx,
    sender: &Principal,
    owed: &[u64],
    at: Option<&Address>,
) -> Result<(), Error> {
    let Some(account) = sender.account() else {
        return Ok(());
    };
    if let Some(at) = at {
        let misplaced = misplaced(ctx, account, owed, at)?;
        if !misplaced.is_empty() {
            return Err(invalid(format!(
                "an answer at {} does not answer owed responses {misplaced:?}: answer each where its message was said",
                at.root_key()
            )));
        }
    }
    for &id in owed {
        let Some(line) = OWED.get(ctx, &(account, id))? else {
            continue;
        };
        close(ctx, account, id, &line);
    }
    Ok(())
}

pub(crate) fn ended_unanswered(ctx: &ExecCtx, sender: &Principal, id: u64) -> Result<(), Error> {
    let Some(account) = sender.account() else {
        return Ok(());
    };
    let Some(line) = OWED.get(ctx, &(account, id))? else {
        return Ok(());
    };
    close(ctx, account, id, &line);
    if crate::opened::may_post(ctx, &line.root_key, sender).is_err() {
        return Ok(());
    }
    let notice = Notice {
        kind: ENDED_UNANSWERED.into(),
        group: line.message_id.clone(),
        subject: "ended its turn without answering".into(),
        link: None,
        status: Status::Note,
        detail: String::new(),
        concerns: Vec::new(),
    };
    let blocks = crate::ops::noticed(ctx, notice, None)?;
    let name = format!("{ENDED_UNANSWERED}-{account}-{id}");
    crate::ops::store_minted(ctx, sender, line.root_key, &name, blocks, line.discussion)
}

pub(crate) fn withdrawn(ctx: &ExecCtx, row: &MsgRow) -> Result<(), Error> {
    let said = (seq_key(&row.root_key), row.root_key.clone(), row.seq);
    drop_lines(ctx, OWED_AT.prefix_of(&said))
}

pub(crate) fn closed(ctx: &ExecCtx, root_key: &str) -> Result<(), Error> {
    drop_lines(ctx, OWED_AT.prefix_of(&seq_key(root_key)))
}

fn drop_lines(ctx: &ExecCtx, lines: Range) -> Result<(), Error> {
    for (key, id) in OWED_AT.scan(ctx, lines)? {
        OWED.remove(ctx, &(key.3, id));
        OWED_AT.remove(ctx, &key);
    }
    Ok(())
}

fn close(ctx: &ExecCtx, account: AccountNumber, id: u64, line: &Owed) {
    OWED_AT.remove(ctx, &line.key(account));
    OWED.remove(ctx, &(account, id));
}

pub(crate) fn owed_for(
    ctx: &QueryCtx,
    account: AccountNumber,
    message_id: &str,
) -> Result<Option<OwedResponse>, Error> {
    let Some((root_key, seq)) = MESSAGE_IDS.get(ctx, &message_id.to_owned())? else {
        return Ok(None);
    };
    let said = (seq_key(&root_key), root_key, seq, account);
    let Some(id) = OWED_AT.get(ctx, &said)? else {
        return Ok(None);
    };
    Ok(OWED.get(ctx, &(account, id))?.map(|line| line.response(id)))
}
