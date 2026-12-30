//! The cards the sender moves: it follows when each carded thing last moved on, asks that thing's
//! program its progress as anyone may read it, and sends that to every card of it, its last word
//! where it is over or can no longer be read. A card nothing can be sent to is named to push, which drops it.
use std::collections::BTreeMap;

use abi::open::Open;
use abi::role::halo::SecretAsk;
use program::{Ctx, Error, all, wrong_state};
use push_contract::cards::{Card, ROOM, Shown, Turn};
use push_contract::{Class, EnrolledCard, Enrollment, Wake};
use store::PageRequest;
use store::progress::Progress;

use super::hosted::{asked_raw, keep, kept, offered, query};
use super::sender::{Row, Sent, opened};
use crate::cards::MOVED;
use crate::devices::{Device, Retired};
use crate::{Query, Reply};

/// The time the last push of a card said, under this name in the node's store.
const LAST: &str = "cards";

/// The addresses whose cards are to move, and whether they were told already that it is over there: the
/// relay sends one batch's wakes all at once, so a card is told that in one batch and ends in the next.
pub(super) type Moving = BTreeMap<String, bool>;

/// What one batch takes of the cards that are to move, those nothing can be sent to, and what is to
/// move once it went.
#[derive(Default)]
pub(super) struct Moves {
    pub(super) sent: Vec<Sent>,
    pub(super) never: Vec<Retired>,
    pub(super) left: Moving,
}

/// What the sender makes of one card: the move it is sent, none where its program is silent, or that
/// nothing can be sent to it.
enum Served {
    Sent { sent: Sent, turn: Turn },
    Silent,
    Never(Retired),
}

fn address_of((key, row): &Row) -> Option<String> {
    row.as_ref()?;
    MOVED.key_of(key).ok()
}

pub(super) fn moving(writes: &[Row]) -> Moving {
    let addresses = writes.iter().filter_map(address_of);
    addresses.map(|address| (address, false)).collect()
}

/// As many addresses as it takes to fill the `room` a batch has left.
pub(super) async fn moves(ctx: &Ctx, moving: &Moving, room: usize) -> Result<Moves, Error> {
    let mut moves = Moves {
        left: moving.clone(),
        ..Moves::default()
    };
    if moving.is_empty() || room == 0 {
        return Ok(moves);
    }
    let now = ctx.env().time / 1000;
    let last: u64 = kept(ctx, LAST).await?.unwrap_or_default();
    let time = now.max(last.saturating_add(1));
    keep(ctx, LAST, &time).await?;
    for (address, was_told) in moving {
        if moves.sent.len() >= room {
            break;
        }
        moves.left.remove(address);
        let cards = cards_at(ctx, address).await?;
        let served = cards.iter().map(|card| served(ctx, card, *was_told, time));
        for card in all(served).await {
            match card? {
                Served::Sent { sent, turn } => {
                    if turn == Turn::Tells {
                        moves.left.insert(address.clone(), true);
                    }
                    moves.sent.push(sent);
                }
                Served::Silent => {}
                Served::Never(card) => moves.never.push(card),
            }
        }
    }
    Ok(moves)
}

async fn cards_at(ctx: &Ctx, address: &str) -> Result<Vec<Card>, Error> {
    let mut cards = Vec::new();
    let mut page = PageRequest::default();
    loop {
        let asked = Query::CardsAt {
            address: address.to_owned(),
            page: page.clone(),
        };
        let Reply::Cards(found) = query(ctx, asked).await? else {
            return Err(wrong_state("push answered CardsAt with another reply"));
        };
        cards.extend(found.items.into_iter().filter_map(|card| card.read()));
        page.after = found.next;
        if page.after.is_none() {
            return Ok(cards);
        }
    }
}

async fn enrolled(ctx: &Ctx, card: &Card) -> Result<Option<EnrolledCard>, Error> {
    let registration = &card.registration;
    let Some(opened) = opened(ctx, &registration.sealed).await? else {
        return Ok(None);
    };
    let holder = Device::from(card).holder(&ctx.env().chain_id, card.account);
    Ok(Enrollment::card(
        &opened,
        &holder,
        &card.address,
        &registration.sender,
    ))
}

async fn progress(ctx: &Ctx, card: &Card) -> Option<Option<Progress>> {
    let (program, path) = ducklink::parts(&card.address)?;
    let answer = asked_raw(ctx, &program, card.asks.asked(path)).await.ok()?;
    card.asks.read(&answer)
}

fn turn(progress: Option<&Progress>, was_told: bool, now: u64) -> Turn {
    let stays = match progress {
        Some(progress) => match &progress.over {
            Some(over) => over.stays / 1000,
            None => return Turn::Moves,
        },
        None => 0,
    };
    match stays > 0 && !was_told {
        true => Turn::Tells,
        false => Turn::Ends {
            down: now.saturating_add(stays),
        },
    }
}

fn filled(progress: &Progress, room: usize) -> Open<Progress> {
    let mut words = abi::encode(progress);
    words.resize(words.len().max(room), 0);
    Open::carried(words)
}

async fn served(ctx: &Ctx, card: &Card, was_told: bool, time: u64) -> Result<Served, Error> {
    let origin = Device::from(card).retired(ctx, card.account);
    if !card.stands {
        return Ok(Served::Never(origin));
    }
    let Some(enrolled) = enrolled(ctx, card).await? else {
        return Ok(Served::Never(origin));
    };
    let Some(progress) = progress(ctx, card).await else {
        return Ok(Served::Silent);
    };
    let room = ROOM.min(usize::try_from(enrolled.room).unwrap_or(ROOM));
    let progress = progress.map(|progress| progress.within(room, enrolled.draws.0));
    let letter: Option<Vec<u8>> = match &progress {
        Some(progress) => {
            let ask = SecretAsk::Seal {
                to: enrolled.words.key.to_vec(),
                plain: abi::encode(&filled(progress, room)),
            };
            offered(ctx, ask).await?
        }
        None => Some(Vec::new()),
    };
    let Some(letter) = letter else {
        return Ok(Served::Never(origin));
    };
    let turn = turn(progress.as_ref(), was_told, ctx.env().time / 1000);
    let shown = Shown {
        time,
        at: progress.as_ref().map_or(0, |progress| progress.at),
        turn,
    };
    let wake = Wake {
        token: enrolled.token.bytes,
        class: Class::Card(shown),
        letter,
    };
    let sent = (origin, wake);
    Ok(Served::Sent { sent, turn })
}
