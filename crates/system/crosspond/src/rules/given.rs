//! Which accounts of this network each link was given a card of: noted as a packet carries it, with
//! when the newest one the other end took changed here once that packet's ack says it was taken; and
//! the packets to crosspond itself that bring a link the cards that changed since.
use std::collections::BTreeSet;

use ::program::{Ctx, Error, ExecCtx, QueryCtx, Reply as Wanted};
use abi::{AccountNumber, role};

use super::ends::own_account;
use super::{Sending, commit, crossing, pictured};
use crate::state::{GIVEN, GIVEN_TO, LINKS, PEER_READS};
use crate::{LinkId, MAX_PAGE, Op, People, READS_CARDS, READS_CHANGES};

pub(super) fn giving(ctx: &ExecCtx, to: LinkId, people: &People) {
    for (account, _) in people {
        let key = (to, *account);
        if !GIVEN.has(ctx, &key) {
            GIVEN.put(ctx, &key, &0);
            GIVEN_TO.insert(ctx, &(*account, to));
        }
    }
}

pub(super) fn took(ctx: &ExecCtx, id: LinkId, seq: u64) -> Result<(), Error> {
    if !reads(ctx, id, READS_CARDS)? {
        return Ok(());
    }
    for (account, card) in crate::queries::cards(ctx, id, seq)?.unwrap_or_default() {
        let key = (id, account);
        let newer = GIVEN
            .get(ctx, &key)?
            .is_none_or(|taken| card.updated_at > taken);
        if newer {
            GIVEN.put(ctx, &key, &card.updated_at);
            GIVEN_TO.insert(ctx, &(account, id));
        }
    }
    Ok(())
}

pub(super) fn forget(ctx: &ExecCtx, id: LinkId, page: u64) -> Result<usize, Error> {
    let given = GIVEN.scan(ctx, GIVEN.prefix_of(&id).limit(page))?;
    for ((_, account), _) in &given {
        GIVEN.remove(ctx, &(id, *account));
        GIVEN_TO.remove(ctx, &(*account, id));
    }
    Ok(given.len())
}

pub(crate) async fn bring_card(
    ctx: &Ctx,
    account: AccountNumber,
    after: Option<LinkId>,
) -> Result<(), Error> {
    let mut scan = GIVEN_TO.prefix_of(&account);
    if let Some(after) = after {
        scan = scan.after(GIVEN_TO.key(&(account, after)));
    }
    let links: Vec<LinkId> = GIVEN_TO
        .scan(ctx, scan.limit(PAGE + 1))?
        .into_iter()
        .map(|(_, link)| link)
        .collect();
    let (links, next) = paged(links);
    for link in links {
        bring(ctx, link, vec![account]).await?;
    }
    match next {
        Some(_) => book(
            ctx,
            &Op::BringCard {
                account,
                after: next,
            },
        ),
        None => Ok(()),
    }
}

pub(crate) async fn bring_cards(
    ctx: &Ctx,
    link: LinkId,
    after: Option<AccountNumber>,
) -> Result<(), Error> {
    let mut scan = GIVEN.prefix_of(&link);
    if let Some(after) = after {
        scan = scan.after(GIVEN.key(&(link, after)));
    }
    let accounts: Vec<AccountNumber> = GIVEN
        .scan(ctx, scan.limit(PAGE + 1))?
        .into_iter()
        .map(|((_, account), _)| account)
        .collect();
    let (accounts, next) = paged(accounts);
    bring(ctx, link, accounts).await?;
    match next {
        Some(_) => book(ctx, &Op::BringCards { link, after: next }),
        None => Ok(()),
    }
}

pub(super) fn takes_changes_now(ctx: &ExecCtx, link: LinkId) -> Result<(), Error> {
    book(ctx, &Op::BringCards { link, after: None })
}

/// `came` are those whom earlier packets of the same letter bring: identity makes their accounts after this run.
pub(super) fn refresh(
    ctx: &ExecCtx,
    link: LinkId,
    people: People,
    came: &BTreeSet<AccountNumber>,
) -> Result<(), Error> {
    for (account, card) in people {
        let pictured = pictured(ctx, link, account, &card)?;
        let is_known = came.contains(&account) || super::came_over(ctx, link, account)?;
        if is_known {
            super::show_again(ctx, link, account, card, pictured, Wanted::Wanted)?;
        }
    }
    Ok(())
}

const PAGE: u64 = MAX_PAGE as u64;

fn paged<T: Copy>(mut rows: Vec<T>) -> (Vec<T>, Option<T>) {
    let more = rows.len() as u64 > PAGE;
    rows.truncate(MAX_PAGE as usize);
    let next = rows.last().copied().filter(|_| more);
    (rows, next)
}

fn reads(ctx: &QueryCtx, link: LinkId, level: u8) -> Result<bool, Error> {
    Ok(PEER_READS
        .get(ctx, &link)?
        .is_some_and(|reads| reads >= level))
}

async fn bring(ctx: &Ctx, link: LinkId, accounts: Vec<AccountNumber>) -> Result<(), Error> {
    let open = LINKS.get(ctx, &link)?.is_some_and(|row| !row.closed);
    let takes_them = open && reads(ctx, link, READS_CHANGES)?;
    if !takes_them {
        return Ok(());
    }
    let about = behind(ctx, link, accounts)?;
    if about.is_empty() {
        return Ok(());
    }
    let itself = own_account(ctx)?;
    let to_itself_there = Sending {
        to: link,
        port: role::CROSSPOND.to_owned(),
        op: Vec::new(),
        deadline: None,
        told: None,
        about,
    };
    commit(ctx, to_itself_there, itself, None).await.map(drop)
}

fn behind(
    ctx: &QueryCtx,
    link: LinkId,
    accounts: Vec<AccountNumber>,
) -> Result<Vec<AccountNumber>, Error> {
    let mut behind = Vec::new();
    for account in accounts {
        let Some(taken) = GIVEN.get(ctx, &(link, account))? else {
            continue;
        };
        let now = crossing(ctx, account)?.and_then(|card| card.read());
        if now.is_some_and(|card| card.updated_at > taken) {
            behind.push(account);
        }
    }
    Ok(behind)
}

pub(super) fn book(ctx: &ExecCtx, op: &Op) -> Result<(), Error> {
    scheduler_role::again_next_block(ctx, op)
}

pub(super) fn book_at(ctx: &ExecCtx, height: u64, op: &Op) -> Result<(), Error> {
    let env = ctx.env();
    let booked = scheduler_role::Op::Book {
        when: scheduler_role::When::Height(height),
        target: env.program.clone(),
        payload: abi::encode(op),
        told: None,
    };
    ctx.emit(env.role(role::SCHEDULER)?.clone(), &booked, Wanted::None);
    Ok(())
}
