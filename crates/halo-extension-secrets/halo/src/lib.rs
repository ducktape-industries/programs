//! The vault a node places as secrets: values owners seal to it kept in its folder, admitted
//! deliveries sealed to their device, and what it holds handed to the newer vault once one is
//! placed.
mod hosted;
#[cfg(test)]
mod tests;

use abi::role::halo::{Arrived, Event, Heads};
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx, invalid, unauthorized};
use secrets::lane::{Handed, Hello, LANE, Stream, batches};
use secrets::{
    AccountNumber, AskRow, AskState, Op, PROGRAM, PageRequest, Query, Reply, SecretRef, StoredRow,
    To,
};
use sha2::{Digest, Sha256};

use hosted::{
    follow, holder, opened, ours, own, placement, put, recipient, remove, seal, submit, value,
};

pub struct Vault;

impl Program for Vault {
    const NAME: &'static str = PROGRAM;
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

const STORED_FOLLOWED: u32 = 0;
const ASKS_FOLLOWED: u32 = 1;
const SLOTS_FOLLOWED: u32 = 2;
const HELD_FOLLOWED: u32 = 3;

pub fn file_of(owner: AccountNumber, name: &str) -> String {
    let digest = Sha256::digest(abi::encode(&(owner, name.to_owned())));
    abi::hex(&digest)
}

pub fn deliverable(ask: &AskRow) -> Option<[u8; 32]> {
    let To::Device { recipient } = &ask.to;
    (ask.state == AskState::Admitted).then_some(*recipient)
}

pub fn written(event: &Event, id: u32) -> Vec<Vec<u8>> {
    match event {
        Event::Seeded {
            id: seeded,
            entries,
            ..
        } if *seeded == id => entries.iter().map(|(key, _)| key.clone()).collect(),
        Event::Changed {
            id: changed,
            writes,
            ..
        }
        | Event::Unanswered {
            id: changed,
            writes,
            ..
        } if *changed == id => (writes.iter())
            .filter(|(_, row)| row.is_some())
            .map(|(key, _)| key.clone())
            .collect(),
        _ => Vec::new(),
    }
}

pub fn gone(event: &Event, id: u32) -> Vec<Vec<u8>> {
    match event {
        Event::Changed {
            id: changed,
            writes,
            ..
        }
        | Event::Unanswered {
            id: changed,
            writes,
            ..
        } if *changed == id => (writes.iter())
            .filter(|(_, row)| row.is_none())
            .map(|(key, _)| key.clone())
            .collect(),
        _ => Vec::new(),
    }
}

async fn placed(ctx: &Ctx, me: &[u8]) -> Result<(), Error> {
    let program = own(ctx);
    follow(ctx, STORED_FOLLOWED, &program, secrets::stored_for_of(me)).await?;
    follow(ctx, ASKS_FOLLOWED, &program, secrets::asks_all()).await?;
    let slots = halo_contract::slots_key(&program);
    follow(ctx, SLOTS_FOLLOWED, halo_contract::PROGRAM, slots).await?;
    follow(ctx, HELD_FOLLOWED, &program, secrets::held_by_of(me)).await
}

async fn stored(ctx: &Ctx, me: &[u8]) -> Result<(), Error> {
    let mut after = None;
    loop {
        let asked = Query::Stored {
            node: me.to_vec(),
            page: PageRequest { after, limit: None },
        };
        let Reply::Stored(page) = ours(ctx, &asked).await? else {
            return Err(invalid("secrets answered Stored with another reply"));
        };
        let mut held = Vec::new();
        for StoredRow {
            owner,
            name,
            sealed,
            ..
        } in page.items
        {
            let Ok(kept) = opened(ctx, sealed).await else {
                continue;
            };
            put(ctx, &file_of(owner, &name), kept).await?;
            held.push(SecretRef { owner, name });
        }
        if !held.is_empty() {
            submit(
                ctx,
                &Op::Held {
                    secrets: held,
                    from: None,
                },
            )
            .await?;
        }
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(()),
        }
    }
}

async fn dropped(ctx: &Ctx, secrets: Vec<SecretRef>) -> Result<(), Error> {
    match secrets.is_empty() {
        true => Ok(()),
        false => submit(ctx, &Op::Dropped { secrets }).await,
    }
}

async fn taken_over(ctx: &Ctx, stream: &mut Stream, from: &[u8]) -> Result<(), Error> {
    if from.is_empty() {
        return Err(unauthorized(
            "values are handed by the vault that holds them, not over a relay",
        ));
    }
    while let Some(batch) = stream.read::<Vec<Handed>>(ctx).await? {
        let mut taken = Vec::new();
        for Handed {
            owner,
            name,
            sealed,
        } in batch
        {
            if holder(ctx, owner, &name).await?.as_deref() != Some(from) {
                continue;
            }
            let kept = opened(ctx, sealed).await?;
            put(ctx, &file_of(owner, &name), kept).await?;
            taken.push(SecretRef { owner, name });
        }
        if !taken.is_empty() {
            let held = Op::Held {
                secrets: taken,
                from: Some(from.to_vec()),
            };
            submit(ctx, &held).await?;
        }
    }
    stream.finish(ctx).await
}

async fn served(ctx: &Ctx, mut stream: Stream, from: Vec<u8>) -> Result<(), Error> {
    match stream.read::<Hello>(ctx).await? {
        Some(Hello::Hand) => taken_over(ctx, &mut stream, &from).await,
        None => stream.finish(ctx).await,
    }
}

async fn hand(ctx: &Ctx, next: &[u8]) -> Result<Stream, Error> {
    let stream = Stream::open(ctx, next).await?;
    stream.send(ctx, &Hello::Hand).await?;
    Ok(stream)
}

async fn unheld(ctx: &Ctx, node: Vec<u8>) -> Result<(), Error> {
    let mut after = None;
    loop {
        let asked = Query::HeldBy {
            node: node.clone(),
            page: PageRequest { after, limit: None },
        };
        let Reply::HeldBy(page) = ours(ctx, &asked).await? else {
            return Err(invalid("secrets answered HeldBy with another reply"));
        };
        if !page.items.is_empty() {
            let lost = Op::Unplaced {
                node: node.clone(),
                secrets: page.items,
            };
            submit(ctx, &lost).await?;
        }
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(()),
        }
    }
}

async fn unplaced(ctx: &Ctx) -> Result<(), Error> {
    let mut after = None;
    loop {
        let asked = Query::Unplaced {
            page: PageRequest { after, limit: None },
        };
        let Reply::Unplaced(page) = ours(ctx, &asked).await? else {
            return Err(invalid("secrets answered Unplaced with another reply"));
        };
        for node in page.items {
            unheld(ctx, node).await?;
        }
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(()),
        }
    }
}

async fn handed(ctx: &Ctx, me: &[u8]) -> Result<(), Error> {
    let Reply::Vault(vault) = ours(ctx, &Query::Vault).await? else {
        return Err(invalid("secrets answered Vault with another reply"));
    };
    let next = match vault {
        Some(vault) if vault.as_slice() != me => vault,
        Some(_) => return unplaced(ctx).await,
        None => return Ok(()),
    };
    let to = recipient(&next)?;
    let mut stream: Option<Stream> = None;
    let mut after = None;
    loop {
        let asked = Query::HeldBy {
            node: me.to_vec(),
            page: PageRequest { after, limit: None },
        };
        let Reply::HeldBy(page) = ours(ctx, &asked).await? else {
            return Err(invalid("secrets answered HeldBy with another reply"));
        };
        let mut values = Vec::new();
        let mut lost = Vec::new();
        for SecretRef { owner, name } in page.items {
            let Some(kept) = value(ctx, &file_of(owner, &name)).await? else {
                lost.push(SecretRef { owner, name });
                continue;
            };
            let plain = abi::encode(&(own(ctx), kept));
            let sealed = seal(ctx, to, plain).await?;
            values.push(Handed {
                owner,
                name,
                sealed,
            });
        }
        dropped(ctx, lost).await?;
        for batch in batches(values) {
            let open = match stream.take() {
                Some(open) => open,
                None => hand(ctx, &next).await?,
            };
            open.send(ctx, &batch).await?;
            stream = Some(open);
        }
        match page.next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    match stream {
        Some(open) => open.finish(ctx).await,
        None => Ok(()),
    }
}

async fn delivered(ctx: &Ctx, me: &[u8], event: &Event) -> Result<(), Error> {
    let asks = written(event, ASKS_FOLLOWED);
    let ids = asks.iter().map(Vec::as_slice);
    for (key, id) in ids.filter_map(secrets::ask_written) {
        let Some(ask) = secrets::placed_ask(ctx, &key, id)? else {
            continue;
        };
        let Some(recipient) = deliverable(&ask) else {
            continue;
        };
        if holder(ctx, ask.owner, &ask.name).await?.as_deref() != Some(me) {
            continue;
        }
        let Some(kept) = value(ctx, &file_of(ask.owner, &ask.name)).await? else {
            let lost = SecretRef {
                owner: ask.owner,
                name: ask.name,
            };
            dropped(ctx, vec![lost]).await?;
            continue;
        };
        let sealed = seal(ctx, recipient, kept).await?;
        submit(ctx, &Op::Answer { id, sealed }).await?;
    }
    Ok(())
}

async fn removed(ctx: &Ctx, event: &Event) -> Result<(), Error> {
    let held = gone(event, HELD_FOLLOWED);
    let rows = held.iter().map(Vec::as_slice);
    for (owner, name) in rows.filter_map(secrets::held_written) {
        remove(ctx, &file_of(owner, &name)).await?;
    }
    Ok(())
}

impl Placed for Vault {
    const HEADS: Heads = Heads::None;
}

impl Awaiting for Vault {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        let me = placement(&ctx).await?.node;
        match &event {
            Event::Placed { .. } => {
                let opened = halo_contract::placed_opens(&ctx, &[LANE], &Op::Register).await;
                opened.and(placed(&ctx, &me).await)
            }
            Event::Unfinished { .. } => placed(&ctx, &me).await,
            Event::Lane {
                lane,
                arrived: Arrived::Opened { stream, from, .. },
            } if lane == LANE => served(&ctx, Stream::new(*stream), from.clone()).await,
            Event::Seeded { id, .. } | Event::Changed { id, .. } | Event::Unanswered { id, .. } => {
                match *id {
                    STORED_FOLLOWED => stored(&ctx, &me).await,
                    ASKS_FOLLOWED => delivered(&ctx, &me, &event).await,
                    SLOTS_FOLLOWED => handed(&ctx, &me).await,
                    HELD_FOLLOWED => removed(&ctx, &event).await,
                    _ => Ok(()),
                }
            }
            Event::Head { .. } | Event::Lane { .. } | Event::Cut { .. } => Ok(()),
        }
    }
}
