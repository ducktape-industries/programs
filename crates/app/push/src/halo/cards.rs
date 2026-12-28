//! The cards the sender moves: it follows when each carded thing last moved on, asks that thing's
//! program its progress as anyone may read it, and sends that to every card of it, its last word
//! where it is over or can no longer be read. A card nothing can be sent to is named to push, which drops it.
use abi::open::Open;
use abi::role::halo::{HOLD, SecretAsk};
use program::{Ctx, Error, all, wrong_state};
use push_contract::cards::{Card, ROOM, Shown, Turn};
use push_contract::{Class, EnrolledCard, Enrollment, Wake};
use store::PageRequest;
use store::progress::Progress;

use super::hosted::{asked_raw, keep, kept, land, offered, query};
use super::sender::{Addressed, Row, Sent, build, hand, opened, placed, sending};
use crate::cards::MOVED;
use crate::devices::Retired;
use crate::{Op, Query, Reply};

/// The time the last push of a card said, under this name in the node's store.
const LAST: &str = "cards";

/// What the sender makes of one card: the moves it is sent, or that nothing can be sent to it.
enum Served {
    Sent(Vec<Sent>),
    Never(Retired),
}

fn address_of((key, row): &Row) -> Option<String> {
    row.as_ref()?;
    MOVED.key_of(key).ok()
}

pub(super) async fn moved(ctx: &Ctx, writes: Vec<Row>) -> Result<(), Error> {
    ctx.call_raw(HOLD, []).await?;
    let mut place = placed(ctx).await?;
    let Some((route, grant)) = sending(ctx).await? else {
        return Ok(());
    };
    hand(ctx, &route, &grant, &mut place).await?;
    let now = ctx.env().time / 1000;
    for address in writes.iter().filter_map(address_of) {
        let last: u64 = kept(ctx, LAST).await?.unwrap_or_default();
        let time = now.max(last.saturating_add(1));
        let last = time.saturating_add(1);
        keep(ctx, LAST, &last).await?;
        let cards = cards_at(ctx, &address).await?;
        let served = all(cards
            .iter()
            .map(|card| served(ctx, card, [time, last], now)))
        .await;
        let mut turns = Vec::new();
        let mut never = Vec::new();
        for card in served {
            match card? {
                Served::Sent(sent) => turns.push(sent.into_iter()),
                Served::Never(card) => never.push(card),
            }
        }
        loop {
            let sent: Vec<Sent> = turns.iter_mut().filter_map(Iterator::next).collect();
            if sent.is_empty() {
                break;
            }
            let addressed = vec![Addressed {
                sent,
                ..Addressed::default()
            }];
            let through = place.through;
            build(ctx, &route, &grant, &mut place, through, addressed).await?;
            hand(ctx, &route, &grant, &mut place).await?;
        }
        if !never.is_empty() {
            let op = Op::DropCards { cards: never };
            land(ctx, &ctx.env().program, abi::encode(&op)).await?;
        }
    }
    Ok(())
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
    let holder = card.device().holder(&ctx.env().chain_id, card.account);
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

fn turns(progress: Option<&Progress>, now: u64) -> Vec<Turn> {
    let stays = match progress {
        Some(progress) => match &progress.over {
            Some(over) => over.stays / 1000,
            None => return vec![Turn::Moves],
        },
        None => 0,
    };
    let ends = Turn::Ends {
        down: now.saturating_add(stays),
    };
    match stays {
        0 => vec![ends],
        _ => vec![Turn::Tells, ends],
    }
}

fn filled(progress: &Progress, room: usize) -> Open<Progress> {
    let mut words = abi::encode(progress);
    words.resize(words.len().max(room), 0);
    Open::carried(words)
}

async fn served(ctx: &Ctx, card: &Card, times: [u64; 2], now: u64) -> Result<Served, Error> {
    let origin = card.device().retired(ctx, card.account);
    if !card.stands {
        return Ok(Served::Never(origin));
    }
    let Some(enrolled) = enrolled(ctx, card).await? else {
        return Ok(Served::Never(origin));
    };
    let Some(progress) = progress(ctx, card).await else {
        return Ok(Served::Sent(Vec::new()));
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
    let turns = turns(progress.as_ref(), now);
    let sent = turns.into_iter().zip(times).map(|(turn, time)| {
        let shown = Shown {
            time,
            at: progress.as_ref().map_or(0, |progress| progress.at),
            turn,
        };
        let wake = Wake {
            token: enrolled.token.bytes.clone(),
            class: Class::Card(shown),
            letter: letter.clone(),
        };
        (origin.clone(), wake)
    });
    Ok(Served::Sent(sent.collect()))
}
