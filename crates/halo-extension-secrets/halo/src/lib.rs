//! The vault a node places as secrets: values owners seal to it kept in its folder, admitted
//! deliveries sealed to their device, and what it holds handed on once another node is the
//! vault. What it cannot take or answer it says, each value and ask by itself.
mod hosted;
#[cfg(test)]
mod tests;

use abi::role::halo::{Arrived, Bound, Event, Heads};
use borsh::BorshDeserialize as _;
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx, invalid, unauthorized};
use secrets::lane::{Handed, Hello, LANE, Stream, batches};
use secrets::{
    AskRow, AskState, NodeValue, Op, PROGRAM, PageRequest, Query, Reply, SecretRef, To, UNNUMBERED,
    Untaken, ValueRef, WaitingValue, bound_to,
};
use sha2::{Digest, Sha256};

use hosted::{
    follow, held_at, land, opened, ours, own, placement, put, recipient, remove, seal, trouble,
    value,
};

const NOT_FOR_IT: &str = "it was not sealed for this secret";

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
const DELETING_FOLLOWED: u32 = 3;
const HELD_FOLLOWED: u32 = 4;

pub fn file_of(value: &ValueRef) -> String {
    let named = (value.owner, value.name.clone());
    let kept = match value.value {
        UNNUMBERED => abi::encode(&named),
        number => abi::encode(&(named, number)),
    };
    abi::hex(&Sha256::digest(kept))
}

pub fn deliverable(ask: &AskRow) -> Option<[u8; 32]> {
    let To::Device { recipient } = &ask.to;
    (ask.state == AskState::Admitted).then_some(*recipient)
}

pub fn written(event: &Event) -> Vec<Vec<u8>> {
    match event {
        Event::Seeded { entries, .. } => entries.iter().map(|(key, _)| key.clone()).collect(),
        Event::Changed { writes, .. } | Event::Unanswered { writes, .. } => (writes.iter())
            .filter(|(_, row)| row.is_some())
            .map(|(key, _)| key.clone())
            .collect(),
        _ => Vec::new(),
    }
}

fn slots_values_are_kept_in(program: &str) -> Vec<Vec<u8>> {
    let the_vault = halo_contract::open_slots_key(program);
    let all_for_one_taken_away = halo_contract::slots_key(program);
    vec![the_vault, all_for_one_taken_away]
}

async fn placed(ctx: &Ctx, me: &[u8]) -> Result<(), Error> {
    let program = own(ctx);
    let stored = vec![secrets::stored_for_of(me)];
    follow(ctx, STORED_FOLLOWED, &program, stored).await?;
    follow(ctx, ASKS_FOLLOWED, &program, vec![secrets::asks_all()]).await?;
    let slots = slots_values_are_kept_in(&program);
    follow(ctx, SLOTS_FOLLOWED, halo_contract::PROGRAM, slots).await?;
    let deleting = vec![secrets::deleting_of(me)];
    follow(ctx, DELETING_FOLLOWED, &program, deleting).await?;
    let held = vec![secrets::held_by_of(me)];
    follow(ctx, HELD_FOLLOWED, &program, held).await
}

async fn waiting(
    ctx: &Ctx,
    node: &[u8],
    after: Option<Vec<u8>>,
) -> Result<(Vec<WaitingValue>, Option<Vec<u8>>), Error> {
    let page = PageRequest { after, limit: None };
    let node = node.to_vec();
    match ours(ctx, &Query::Sealed { node, page }).await? {
        Reply::Waiting(page) => Ok((page.items, page.next)),
        _ => Err(invalid("secrets answered Sealed with another reply")),
    }
}

async fn values(ctx: &Ctx, asked: Query) -> Result<(Vec<ValueRef>, Option<Vec<u8>>), Error> {
    match ours(ctx, &asked).await? {
        Reply::Values(page) => Ok((page.items, page.next)),
        _ => Err(invalid(
            "secrets answered a page of values with another reply",
        )),
    }
}

fn held_page(node: &[u8], after: Option<Vec<u8>>) -> Query {
    Query::Values {
        node: node.to_vec(),
        page: PageRequest { after, limit: None },
    }
}

fn deleting_page(node: &[u8], after: Option<Vec<u8>>) -> Query {
    Query::Deleting {
        node: node.to_vec(),
        page: PageRequest { after, limit: None },
    }
}

enum Took {
    Kept(ValueRef),
    Unopened(Untaken),
    Trouble(Error),
}

async fn took(ctx: &Ctx, waits: WaitingValue) -> Took {
    let value = ValueRef {
        owner: waits.owner,
        name: waits.name,
        value: waits.value,
    };
    let opened = match opened(ctx, waits.sealed).await {
        Ok(opened) => opened,
        Err(error) if trouble(&error) => return Took::Trouble(error),
        Err(error) => {
            let why = error.message;
            return Took::Unopened(Untaken { value, why });
        }
    };
    let its_own = bound_to(value.owner, &value.name);
    let bound = Bound::try_from_slice(&opened).ok();
    let Some(kept) = bound.and_then(|bound| bound.value_for(&its_own)) else {
        let why = NOT_FOR_IT.to_owned();
        return Took::Unopened(Untaken { value, why });
    };
    match put(ctx, &file_of(&value), kept).await {
        Ok(()) => Took::Kept(value),
        Err(error) => Took::Trouble(error),
    }
}

async fn stored(ctx: &Ctx, me: &[u8]) -> Result<(), Error> {
    let mut after = None;
    let mut ended = Ok(());
    loop {
        let (waits, next) = waiting(ctx, me, after).await?;
        let mut kept = Vec::new();
        let mut untaken = Vec::new();
        for waits in waits {
            match took(ctx, waits).await {
                Took::Kept(value) => kept.push(value),
                Took::Unopened(value) => untaken.push(value),
                Took::Trouble(error) => ended = Err(error),
            }
        }
        if !kept.is_empty() {
            let from = None;
            land(ctx, &Op::HeldValues { values: kept, from }).await?;
        }
        if !untaken.is_empty() {
            land(ctx, &Op::UntakenValues { values: untaken }).await?;
        }
        match next {
            Some(next) => after = Some(next),
            None => return ended,
        }
    }
}

async fn lost(ctx: &Ctx, values: Vec<ValueRef>) -> Result<(), Error> {
    match values.is_empty() {
        true => Ok(()),
        false => land(ctx, &Op::LostValues { values }).await,
    }
}

async fn deleted(ctx: &Ctx, me: &[u8]) -> Result<(), Error> {
    let mut after = None;
    loop {
        let (values, next) = values(ctx, deleting_page(me, after)).await?;
        for value in &values {
            remove(ctx, &file_of(value)).await?;
        }
        forgotten(ctx, me, values).await?;
        match next {
            Some(next) => after = Some(next),
            None => return Ok(()),
        }
    }
}

async fn forgotten(ctx: &Ctx, node: &[u8], values: Vec<ValueRef>) -> Result<(), Error> {
    let node = node.to_vec();
    match values.is_empty() {
        true => Ok(()),
        false => land(ctx, &Op::Deleted { node, values }).await,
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
            value,
            sealed,
        } in batch
        {
            let there = NodeValue {
                node: from.to_vec(),
                value,
            };
            if held_at(ctx, owner, &name).await? != Some(there) {
                continue;
            }
            let value = ValueRef { owner, name, value };
            let kept = opened(ctx, sealed).await?;
            put(ctx, &file_of(&value), kept).await?;
            taken.push(value);
        }
        if !taken.is_empty() {
            let held = Op::HeldValues {
                values: taken,
                from: Some(from.to_vec()),
            };
            land(ctx, &held).await?;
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

async fn gone(ctx: &Ctx, node: &[u8], secrets: Vec<SecretRef>) -> Result<(), Error> {
    let node = node.to_vec();
    match secrets.is_empty() {
        true => Ok(()),
        false => land(ctx, &Op::Unplaced { node, secrets }).await,
    }
}

async fn unheld(ctx: &Ctx, node: Vec<u8>) -> Result<(), Error> {
    let mut after = None;
    loop {
        let (held, next) = values(ctx, held_page(&node, after)).await?;
        let named = |ValueRef { owner, name, .. }| SecretRef { owner, name };
        gone(ctx, &node, held.into_iter().map(named).collect()).await?;
        match next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    let mut after = None;
    loop {
        let (waits, next) = waiting(ctx, &node, after).await?;
        let named = |WaitingValue { owner, name, .. }| SecretRef { owner, name };
        gone(ctx, &node, waits.into_iter().map(named).collect()).await?;
        match next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    let mut after = None;
    loop {
        let (deleting, next) = values(ctx, deleting_page(&node, after)).await?;
        forgotten(ctx, &node, deleting).await?;
        match next {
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

async fn vault(ctx: &Ctx) -> Result<Option<Vec<u8>>, Error> {
    match ours(ctx, &Query::Vault).await? {
        Reply::Vault(vault) => Ok(vault),
        _ => Err(invalid("secrets answered Vault with another reply")),
    }
}

async fn slots_changed(ctx: &Ctx, me: &[u8]) -> Result<(), Error> {
    match vault(ctx).await?.as_deref() == Some(me) {
        true => unplaced(ctx).await,
        false => passed_on(ctx, me).await,
    }
}

async fn passed_on(ctx: &Ctx, me: &[u8]) -> Result<(), Error> {
    let Some(next) = vault(ctx).await?.filter(|vault| vault != me) else {
        return Ok(());
    };
    let to = recipient(&next)?;
    let mut stream: Option<Stream> = None;
    let mut after = None;
    loop {
        let (held, following) = values(ctx, held_page(me, after)).await?;
        let mut handing = Vec::new();
        let mut missing = Vec::new();
        for held in held {
            let Some(kept) = value(ctx, &file_of(&held)).await? else {
                missing.push(held);
                continue;
            };
            let plain = abi::encode(&(own(ctx), kept));
            let sealed = seal(ctx, to, plain).await?;
            handing.push(Handed {
                owner: held.owner,
                name: held.name,
                value: held.value,
                sealed,
            });
        }
        lost(ctx, missing).await?;
        for batch in batches(handing) {
            let open = match stream.take() {
                Some(open) => open,
                None => hand(ctx, &next).await?,
            };
            open.send(ctx, &batch).await?;
            stream = Some(open);
        }
        match following {
            Some(following) => after = Some(following),
            None => break,
        }
    }
    match stream {
        Some(open) => open.finish(ctx).await,
        None => Ok(()),
    }
}

async fn asked(ctx: &Ctx, id: u64) -> Result<Option<AskRow>, Error> {
    match ours(ctx, &Query::Ask { id }).await? {
        Reply::Ask(ask) => Ok(ask),
        _ => Err(invalid("secrets answered Ask with another reply")),
    }
}

async fn asker_may_read(ctx: &Ctx, ask: &AskRow) -> Result<bool, Error> {
    let Some(account) = ask.by else {
        return Ok(false);
    };
    let asked = Query::MayRead {
        owner: ask.owner,
        name: ask.name.clone(),
        account,
    };
    match ours(ctx, &asked).await? {
        Reply::MayRead(may) => Ok(may),
        _ => Err(invalid("secrets answered MayRead with another reply")),
    }
}

async fn answered(ctx: &Ctx, me: &[u8], id: u64) -> Result<(), Error> {
    let Some(ask) = asked(ctx, id).await? else {
        return Ok(());
    };
    let Some(recipient) = deliverable(&ask) else {
        return Ok(());
    };
    let Some(held) = held_at(ctx, ask.owner, &ask.name).await? else {
        return Ok(());
    };
    if held.node != me {
        return Ok(());
    }
    if !asker_may_read(ctx, &ask).await? {
        let why = "its asker may no longer read this secret".to_owned();
        return cannot(ctx, id, why).await;
    }
    let held = ValueRef {
        owner: ask.owner,
        name: ask.name,
        value: held.value,
    };
    let Some(kept) = value(ctx, &file_of(&held)).await? else {
        return lost(ctx, vec![held]).await;
    };
    let refused = match seal(ctx, recipient, kept).await {
        Ok(sealed) => match land(ctx, &Op::Answer { id, sealed }).await {
            Ok(()) => return Ok(()),
            Err(refused) => refused,
        },
        Err(refused) => refused,
    };
    if trouble(&refused) {
        return Err(refused);
    }
    cannot(ctx, id, refused.message).await
}

async fn cannot(ctx: &Ctx, id: u64, why: String) -> Result<(), Error> {
    match land(ctx, &Op::Unanswerable { id, why }).await {
        Err(error) if trouble(&error) => Err(error),
        _ => Ok(()),
    }
}

async fn delivered(ctx: &Ctx, me: &[u8], event: &Event) -> Result<(), Error> {
    let rows = written(event);
    let mut ended = Ok(());
    for id in (rows.iter()).filter_map(|row| secrets::ask_written(row)) {
        ended = ended.and(answered(ctx, me, id).await);
    }
    ended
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
            Event::Seeded {
                id: HELD_FOLLOWED, ..
            } => Ok(()),
            Event::Seeded { id, .. } | Event::Changed { id, .. } | Event::Unanswered { id, .. } => {
                match *id {
                    STORED_FOLLOWED => stored(&ctx, &me).await,
                    ASKS_FOLLOWED => delivered(&ctx, &me, &event).await,
                    SLOTS_FOLLOWED => slots_changed(&ctx, &me).await,
                    DELETING_FOLLOWED => deleted(&ctx, &me).await,
                    HELD_FOLLOWED if !written(&event).is_empty() => passed_on(&ctx, &me).await,
                    _ => Ok(()),
                }
            }
            Event::Head { .. } | Event::Lane { .. } | Event::Cut { .. } => Ok(()),
        }
    }
}
