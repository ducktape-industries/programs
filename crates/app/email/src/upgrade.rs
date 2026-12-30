//! What an upgrade does with the rows earlier builds kept: a page a run, in the walks `moves` names.
use ::program::{Error, ExecCtx};
use moves::Move;
use store::Set;

use crate::later::PAGE;
use crate::mailboxes::{tell_ownership_page, tell_readers_page};
use crate::mails::{list, standing};
use crate::names::home;
use crate::notices::{Moved, count, told};
use crate::state::{LISTED, THREADS, UNSEEN};
use crate::{MailboxId, PageRequest, ThreadId};

/// Where a mailbox's threads were listed before an ending listed those of every address under it too.
const LISTED_BEFORE: &str = "l/";
/// The threads whose notice stood, before what each reader has still to see was counted.
const NOTED_BEFORE: &str = "n/";
/// The mailboxes somebody had left whose notices were still being told over.
const LEFT_BEFORE: &str = "f/";

pub(crate) const ASKS: &[&str] = &[encryption_contract::ROLE, notifications_trait::NAME];
pub(crate) const MOVES: &[Move] = &[
    Move::new("addresses told to ownership", tell_ownership_page),
    Move::new(
        "threads listed under their ending, and counted for whoever has them to see",
        list_page,
    )
    .refilling(&[LISTED.table(), UNSEEN.table()]),
    Move::new(
        "threads listed and noted before that let go",
        |ctx, after| {
            let before = [LISTED_BEFORE, NOTED_BEFORE, LEFT_BEFORE];
            Ok(moves::clear(ctx, &before, after, 100))
        },
    )
    .out_of(&[LISTED_BEFORE, NOTED_BEFORE, LEFT_BEFORE]),
    Move::new("addresses told to the role encryption", tell_readers_page),
];

/// A thread whose notice stood is told of anew: somebody who left before this walk came to it is on no
/// list of whom to take it back from.
fn list_page(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    let noted: Set<(MailboxId, ThreadId)> = Set::new(NOTED_BEFORE);
    let page = PageRequest {
        after: moves::row(after),
        limit: Some(PAGE),
    };
    let page = THREADS.range(ctx, &page)?;
    for (id, thread) in page.items {
        list(ctx, id)?;
        let stood = noted.has(ctx, &(home(ctx, thread.mailbox)?, id));
        match standing(ctx, id)?.is_some() {
            true if stood => told(ctx, id, Moved::Same)?,
            true => drop(count(ctx, id, &thread)?),
            false => {}
        }
    }
    Ok(page.next)
}
