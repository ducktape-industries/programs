//! The rules: who may call each op, and what each op checks and writes.
pub(crate) mod again;
pub(crate) mod allowing;
pub(crate) mod asking;
pub(crate) mod carriage;
pub(crate) mod closing;
pub(crate) mod connecting;
pub(crate) mod deciding;
pub(crate) mod ends;
pub(crate) mod given;
pub(crate) mod holders;
pub(crate) mod later;
pub(crate) mod learning;
pub(crate) mod proven;
pub(crate) mod reaching;
pub(crate) mod standing;

use std::collections::BTreeSet;

use ::program::{
    Ctx, Error, ExecCtx, MessageId, Origin, Outcome, QueryCtx, Range, Reply as Wanted,
    already_exists, code, invalid, not_found, stale, unauthorized, wrong_state,
};
use abi::Refusal;
use abi::open::{Later, Open};
use abi::protocol;
use identity_role as identity;

use crosspond_contract::RELAY_LANE;
use crosspond_contract::lets::by_whoever_holds_links;

use crate::Holder;
use crate::admit::{
    Admitted, By, Held, Joining, Pairing, Stands, admitted, hex, named, paired_already, pinned,
};
use crate::hosts;
use crate::light::{self, Checked};
use crate::queries::{home, position};
use crate::state::{
    AWAITED, BEGINNING, CARDS, CHOSEN, GENESIS, GOES_ON, HALOS, HOLDER, HOME, KNOCKS, Knock, LATER,
    LETTERS, LINKED, LINKS, LOWS, LinkRow, NAMED, NEXT_LINK, OFFERED, OPEN_NOTED, OPEN_TO, OPENED,
    OUTBOX, PAIRED, PEOPLE, PERIODS, POSITION, PRUNED, Parked, READS, RECEIPTS, REFUSED, RELAYS,
    REPLIES, SENT, SETTLED, SETTLED_AT, SINCE, STATUSES, STOOD, Step, TAKEN, TO, TOLD, Trusted,
    UNTOLD, WRITTEN_AT, written_now,
};
use crate::{
    AccountNumber, Anchor, Answer, BORSH_LENGTH, Beginning, CertificateKind, Changed, Crossing,
    Delivery, Founding, Genesis, Greeting, Header, LinkId, MAX_PAGE, NetworkId, Opened, Packet,
    People, Picture, Position, READS_CHANGES, Relay, Settled, StateProof, Status, Taken, Welcome,
    cards_room, max_packet,
};

pub(crate) fn open_lanes(ctx: &ExecCtx) -> Result<(), Error> {
    halo_role::open_lane(ctx, RELAY_LANE, halo_role::Class::Client)
}

pub(crate) fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
    open_lanes(ctx)?;
    match ctx.env().height {
        0 => found(ctx, params),
        _ => published(ctx, params),
    }
}

fn found(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
    let env = ctx.env();
    let founding = match params.is_empty() {
        true => Founding::default(),
        false => abi::decode::<Founding>(params).map_err(|refusal| {
            invalid(format!(
                "crosspond's founding params are a Founding, the links it opens: {}",
                refusal.sentence
            ))
        })?,
    };
    let ours = founded(ctx)
        .ok_or_else(|| wrong_state("the validators role keeps no record of this founding"))?;
    HOME.put(ctx, &ours.genesis);
    keep_genesis(ctx, ours.genesis, env.time, Some(ours.epoch_length))?;
    if let Some(door) = founding.door.0 {
        POSITION.put(ctx, &door);
    }
    for anchor in founding.links {
        anchored(ctx, anchor)?;
    }
    for anchor in founding.offered {
        OFFERED.put(ctx, &anchor.network, &anchor);
    }
    Ok(())
}

fn published(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
    if params.is_empty() {
        return Err(invalid(
            "crosspond published after its network's founding takes the network's id as its \
             params: the 32-byte genesis digest `ducktape status` shows",
        ));
    }
    let home = abi::decode::<NetworkId>(params).map_err(|refusal| {
        invalid(format!(
            "crosspond's params are its network's 32-byte genesis digest: {}",
            refusal.sentence
        ))
    })?;
    HOME.put(ctx, &home);
    Ok(())
}

fn founded(ctx: &QueryCtx) -> Option<protocol::Founding> {
    match validators_role::settings(ctx, None).ok()?.start? {
        protocol::Start::Created(founding) => Some(founding),
        protocol::Start::Imported { .. } => None,
    }
}

fn named_here(ctx: &QueryCtx) -> Result<String, Error> {
    String::from_utf8(ctx.env().chain_id.clone()).map_err(|_| invalid("a network's name is UTF-8"))
}

fn began(ctx: &QueryCtx, founding: &protocol::Founding) -> Result<Beginning, Error> {
    let mut began = Beginning {
        version: founding.version,
        epoch_length: founding.epoch_length,
        validators: Vec::new(),
    };
    if began.names_validators() {
        began.validators = seated(ctx)?;
    }
    Ok(began)
}

fn keep_genesis(
    ctx: &ExecCtx,
    home: NetworkId,
    time: u64,
    epoch_length: Option<u64>,
) -> Result<(), Error> {
    let name = named_here(ctx)?;
    let began = founded(ctx)
        .map(|founding| began(ctx, &founding))
        .transpose()?;
    let derived = light::genesis(ctx, &name, time, began.as_ref());
    let unnamed = light::genesis(ctx, &name, time, None);
    if home == derived {
        if let Some(began) = began {
            BEGINNING.put(ctx, &began);
        }
    } else if home != unnamed {
        return Err(invalid(format!(
            "this network is {}, and {name} at time {time}, founded with what valset records and the \
             validators seated now, is {}",
            hex(&home),
            hex(&derived)
        )));
    }
    GENESIS.put(
        ctx,
        &Genesis {
            name,
            time,
            epoch_length,
        },
    );
    Ok(())
}

pub(crate) fn take_genesis(ctx: &ExecCtx, time: u64, epoch_length: u64) -> Result<(), Error> {
    steward(ctx)?;
    if epoch_length == 0 {
        return Err(invalid("an epoch is at least one block long"));
    }
    keep_genesis(ctx, home(ctx)?, time, Some(epoch_length))
}

pub(crate) fn take_home(ctx: &ExecCtx) -> Result<(), Error> {
    let (Some(held), Some(founding)) = (HOME.get(ctx)?, founded(ctx)) else {
        return Ok(());
    };
    if held == founding.genesis {
        return Ok(());
    }
    HOME.put(ctx, &founding.genesis);
    let Some(kept) = GENESIS.get(ctx)? else {
        return Ok(());
    };
    let began = began(ctx, &founding)?;
    let derived = light::genesis(ctx, &kept.name, kept.time, Some(&began));
    if derived == founding.genesis {
        BEGINNING.put(ctx, &began);
    }
    Ok(())
}

pub(crate) fn open_offered(ctx: &ExecCtx, network: NetworkId) -> Result<(), Error> {
    steward(ctx)?;
    let id = anchored(ctx, unopened_offer(ctx, network)?)?;
    ctx.set_return_data(abi::encode(&id));
    Ok(())
}

fn unopened_offer(ctx: &QueryCtx, network: NetworkId) -> Result<Anchor, Error> {
    let anchor = OFFERED.get(ctx, &network)?.ok_or_else(|| {
        not_found(format!(
            "this network's founding offered no link to {}",
            hex(&network)
        ))
    })?;
    match open_to(ctx, network)? {
        Some(link) => Err(already_exists(format!(
            "a link to {} is open already, as link {link}",
            hex(&network)
        ))),
        None => Ok(anchor),
    }
}

pub(crate) fn note_open_links(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    OPEN_NOTED.page(ctx, &LINKS, limit, |id, row| {
        if !row.closed {
            OPEN_TO.insert(ctx, &(row.network, id));
        }
        Ok(())
    })
}

pub(crate) fn open_to(ctx: &QueryCtx, network: NetworkId) -> Result<Option<LinkId>, Error> {
    Ok(open_links(ctx, network)?.first().copied())
}

pub(crate) fn open_links(ctx: &QueryCtx, network: NetworkId) -> Result<Vec<LinkId>, Error> {
    if OPEN_NOTED.whole(ctx)? {
        let open = OPEN_TO.scan(ctx, OPEN_TO.prefix_of(&network))?;
        return Ok(open.into_iter().map(|(_, link)| link).collect());
    }
    let mut open = Vec::new();
    for (_, id) in TO.scan(ctx, TO.prefix_of(&network))? {
        if !link(ctx, id)?.closed {
            open.push(id);
        }
    }
    Ok(open)
}

fn anchored(ctx: &ExecCtx, anchor: Anchor) -> Result<LinkId, Error> {
    let (row, relays, ports) = offered_link(anchor)?;
    keep_anchored(ctx, row, relays, ports, ctx.env().time)
}

fn offered_link(anchor: Anchor) -> Result<(LinkRow, Vec<Relay>, Vec<String>), Error> {
    let opening = Opening {
        network: anchor.network,
        name: anchor.name,
        epoch_length: anchor.epoch_length,
        epoch: anchor.epoch,
        kind: anchor.kind,
        validators: anchor.validators,
        peer: None,
    };
    Ok((starting(opening)?, named(anchor.relays)?, anchor.ports))
}

fn keep_anchored(
    ctx: &ExecCtx,
    row: LinkRow,
    relays: Vec<Relay>,
    ports: Vec<String>,
    since: u64,
) -> Result<LinkId, Error> {
    let id = next_link(ctx)?;
    keep(ctx, id, &row, since)?;
    if !relays.is_empty() {
        RELAYS.put(ctx, &id, &relays);
    }
    let mut list = allowing::allows(ctx, &row.network)?;
    allowing::named(ctx, &row.network, &mut list, &ports);
    allowing::changed(ctx, row.network, list)?;
    CHOSEN.insert(ctx, &row.network);
    Ok(id)
}

/// Sends the program filling `role` the op it welcomes a network by, with the link to it. A refusal
/// there undoes nothing here.
fn welcome(ctx: &ExecCtx, id: LinkId, role: &str, op: &[u8]) {
    if let Some(program) = ctx.env().roles.get(role).cloned() {
        ctx.emit_raw(program, [op, &abi::encode(&id)].concat(), Wanted::Wanted);
    }
}

fn link(ctx: &QueryCtx, id: LinkId) -> Result<LinkRow, Error> {
    LINKS
        .get(ctx, &id)?
        .ok_or_else(|| not_found(format!("no link {id}")))
}

fn open_link(ctx: &QueryCtx, id: LinkId) -> Result<LinkRow, Error> {
    let row = link(ctx, id)?;
    if row.closed {
        return Err(wrong_state(format!(
            "link {id} to {} is closed for good: Links tells which are open, and Open makes a new one",
            row.name
        )));
    }
    Ok(row)
}

fn open_or_untold(ctx: &QueryCtx, id: LinkId) -> Result<LinkRow, Error> {
    match UNTOLD.has(ctx, &id) {
        true => link(ctx, id),
        false => open_link(ctx, id),
    }
}

pub(crate) fn peer_of(id: LinkId, row: &LinkRow) -> Result<LinkId, Error> {
    row.peer.ok_or_else(|| {
        not_yet(format!(
            "link {id} to {} is not confirmed yet: the other network has yet to link back, by its own Open or an open door, or the two do not reach each other, which Link's refused then says",
            row.name
        ))
    })
}

fn steward(ctx: &QueryCtx) -> Result<(), Error> {
    let holder = HOLDER.get(ctx)?.unwrap_or(Holder::Vote);
    by_whoever_holds_links(ctx, &holder, abi::role::CROSSPOND, "does this")
}

pub(crate) fn hold(ctx: &ExecCtx, holder: Holder) -> Result<(), Error> {
    ctx.env().authority()?;
    if holder == Holder::Accounts(Vec::new()) {
        return Err(invalid(
            "a list of no accounts holds nothing: hand links back to the validators' vote instead",
        ));
    }
    HOLDER.put(ctx, &holder);
    Ok(())
}

fn next_link(ctx: &ExecCtx) -> Result<LinkId, Error> {
    let id = NEXT_LINK.get(ctx)?.unwrap_or(1);
    let next = id
        .checked_add(1)
        .ok_or_else(|| Error::new(code::EXHAUSTED, "crosspond has opened its last link"))?;
    NEXT_LINK.put(ctx, &next);
    Ok(id)
}

fn seated(ctx: &QueryCtx) -> Result<Vec<Vec<u8>>, Error> {
    light::seated(&validators_role::validators(ctx)?)
}

fn ours(ctx: &QueryCtx) -> Result<[u8; 32], Error> {
    Ok(pinned(ctx, &seated(ctx)?))
}

fn fresh(ctx: &QueryCtx, id: LinkId, row: &LinkRow) -> Result<(), Error> {
    let (period, since) = (PERIODS.get(ctx, &id)?, SINCE.get(ctx, &id)?);
    unlapsed(row, period, since, ctx.env().time)
}

pub(crate) fn unlapsed(
    row: &LinkRow,
    period: Option<u64>,
    since: Option<u64>,
    now: u64,
) -> Result<(), Error> {
    let (Some(period), Some(since)) = (period, since) else {
        return Ok(());
    };
    let lapsed = now.saturating_sub(since) > period;
    if lapsed {
        return Err(wrong_state(format!(
            "the link to {} trusts a set from {since}, past its trust period of {period} ms at {now}: repin it",
            row.name
        )));
    }
    Ok(())
}

fn verified(ctx: &ExecCtx, id: LinkId, row: &LinkRow, header: &Header) -> Result<Checked, Error> {
    fresh(ctx, id, row)?;
    light::check(ctx, row, header)
}

fn trust(ctx: &ExecCtx, id: LinkId, row: &mut LinkRow, checked: Checked) {
    let Checked {
        trusted,
        header,
        time,
    } = checked;
    row.trusted = trusted;
    row.header = Some(header);
    SINCE.put(ctx, &id, &time);
}

pub(crate) fn period(ctx: &ExecCtx, id: LinkId, period: Option<u64>) -> Result<(), Error> {
    steward(ctx)?;
    link(ctx, id)?;
    match period {
        Some(period) => {
            PERIODS.put(ctx, &id, &period);
            if SINCE.get(ctx, &id)?.is_none() {
                SINCE.put(ctx, &id, &ctx.env().time);
            }
        }
        None => PERIODS.remove(ctx, &id),
    }
    Ok(())
}

fn pin(ctx: &ExecCtx, id: LinkId, row: &LinkRow) -> Result<(), Error> {
    if row.closed {
        return Ok(());
    }
    let opened = Opened {
        network: row.network,
        peer: row.peer,
        validators: pinned(ctx, &row.trusted.validators),
    };
    if OPENED.get(ctx, &id)?.as_ref() == Some(&opened) {
        return Ok(());
    }
    OPENED.put(ctx, &id, &opened);
    written_now(ctx, OPENED.key(&id));
    Ok(())
}

fn pair(
    ctx: &ExecCtx,
    network: NetworkId,
    peer: LinkId,
    trusted: &[Vec<u8>],
    id: LinkId,
) -> Result<(), Error> {
    let key = (network, peer, pinned(ctx, trusted));
    if PAIRED.get(ctx, &key)?.is_some() {
        return Err(paired_already(&key));
    }
    PAIRED.put(ctx, &key, &id);
    Ok(())
}

fn keep(ctx: &ExecCtx, id: LinkId, row: &LinkRow, since: u64) -> Result<(), Error> {
    allowing::linking(ctx)?;
    reaching::reached(ctx, row.network)?;
    LINKED.insert(ctx, &(row.name.clone(), id));
    TO.insert(ctx, &(row.network, id));
    OPEN_TO.insert(ctx, &(row.network, id));
    crate::called::call(ctx, row)?;
    put_link(ctx, id, row)?;
    SINCE.put(ctx, &id, &since);
    pin(ctx, id, row)?;
    asking::waits_no_more(ctx, row.network)?;
    allowing::begins(ctx, id, row.network)
}

pub(crate) struct Opening {
    pub(crate) network: NetworkId,
    pub(crate) name: String,
    pub(crate) epoch_length: u64,
    pub(crate) epoch: u64,
    pub(crate) kind: CertificateKind,
    pub(crate) validators: Vec<Vec<u8>>,
    pub(crate) peer: Option<LinkId>,
}

pub(crate) fn open(ctx: &ExecCtx, opening: Opening) -> Result<(), Error> {
    steward(ctx)?;
    let id = opened(ctx, opening)?;
    ctx.set_return_data(abi::encode(&id));
    Ok(())
}

fn opened(ctx: &ExecCtx, opening: Opening) -> Result<LinkId, Error> {
    let row = starting(opening)?;
    let id = next_link(ctx)?;
    if let Some(peer) = row.peer {
        pair(ctx, row.network, peer, &row.trusted.validators, id)?;
    }
    REFUSED.remove(ctx, &row.network);
    WRITTEN_AT.remove(ctx, &REFUSED.key(&row.network));
    keep(ctx, id, &row, ctx.env().time)?;
    CHOSEN.insert(ctx, &row.network);
    if row.peer.is_some() {
        carriage::paired(ctx, id)?;
    }
    Ok(id)
}

fn starting(opening: Opening) -> Result<LinkRow, Error> {
    let Opening {
        network,
        name,
        epoch_length,
        epoch,
        kind,
        validators,
        peer,
    } = opening;
    if epoch_length == 0 {
        return Err(invalid("an epoch is at least one block long"));
    }
    let validators = light::seated(&validators)?;
    Ok(LinkRow {
        network,
        peer,
        name,
        epoch_length,
        kind,
        trusted: Trusted { epoch, validators },
        header: None,
        next_in: 1,
        next_out: 1,
        refused: None,
        closed: false,
        asked: None,
    })
}

/// The open links to a network, with what each one's trust counts from.
fn links_to(ctx: &QueryCtx, network: NetworkId) -> Result<Vec<Stands>, Error> {
    let stands = |id| {
        Ok(Stands {
            id,
            row: link(ctx, id)?,
            since: SINCE.get(ctx, &id)?,
            period: PERIODS.get(ctx, &id)?,
        })
    };
    open_links(ctx, network)?.into_iter().map(stands).collect()
}

/// What a join of this network is judged by.
fn held_of(ctx: &QueryCtx, network: NetworkId) -> Result<Held, Error> {
    Ok(Held {
        position: position(ctx)?,
        home: home(ctx)?,
        ours: ours(ctx)?,
        kept_out: REFUSED.has(ctx, &network),
        allows: allowing::allows(ctx, &network)?,
        links: links_to(ctx, network)?,
        knock: KNOCKS.get(ctx, &network)?,
        waiting: asking::waiting(ctx)?,
    })
}

pub(crate) fn join(ctx: &ExecCtx, joining: Joining) -> Result<(), Error> {
    allowing::linking(ctx)?;
    let held = held_of(ctx, joining.proves.network)?;
    let paired = |pairing: &_| Ok(PAIRED.get(ctx, pairing)?.is_some());
    let admitted = admitted(ctx, joining, held, paired)?;
    match admitted.by {
        By::Link(id) => joined_over(ctx, id, admitted),
        By::Name => {
            let Admitted {
                row,
                relays,
                pairing,
                since,
                ..
            } = admitted;
            joined_by(ctx, &row, &relays, &pairing, since).map(drop)
        }
        By::Door => by_the_door(ctx, admitted),
        By::Asking => {
            let Admitted {
                row,
                relays,
                pairing,
                since,
                asks,
                ..
            } = admitted;
            let asks = asks.ok_or_else(|| invalid("a network that asks to join says for what"))?;
            let network = row.network;
            let knock = Knock {
                row,
                relays,
                pairing,
                since,
                asks,
            };
            asking::waits(ctx, network, &knock)
        }
    }
}

fn by_the_door(ctx: &ExecCtx, admitted: Admitted) -> Result<(), Error> {
    let Admitted {
        row,
        relays,
        pairing,
        since,
        ..
    } = admitted;
    let Position::Open { roles, greeting } = position(ctx)? else {
        return Err(wrong_state("this network's door is not open"));
    };
    let mut list = allowing::allows(ctx, &row.network)?;
    for role in roles {
        if list.answer(&role).is_none() {
            list.say(&role, Answer::Door);
        }
    }
    allowing::changed(ctx, row.network, list)?;
    let id = joined_by(ctx, &row, &relays, &pairing, since)?;
    if let Some(greeting) = greeting {
        let Welcome { role, op } = start_of(&greeting)?;
        welcome(ctx, id, &role, &op);
    }
    Ok(())
}

/// Opens the link of a network whose join was checked, its other end known.
fn joined_by(
    ctx: &ExecCtx,
    row: &LinkRow,
    relays: &[Relay],
    pairing: &Pairing,
    since: u64,
) -> Result<LinkId, Error> {
    if PAIRED.has(ctx, pairing) {
        return Err(paired_already(pairing));
    }
    let id = next_link(ctx)?;
    PAIRED.put(ctx, pairing, &id);
    keep(ctx, id, row, since)?;
    RELAYS.put(ctx, &id, &relays.to_vec());
    carriage::paired(ctx, id)?;
    ctx.set_return_data(abi::encode(&id));
    Ok(id)
}

/// The other end of a link that stands here joins: a half link gets it, and one whose other end asked
/// under validators since replaced trusts and pins the ones there are now.
fn joined_over(ctx: &ExecCtx, id: LinkId, admitted: Admitted) -> Result<(), Error> {
    let Admitted {
        row: joined,
        relays,
        pairing,
        since,
        ..
    } = admitted;
    let mut row = link(ctx, id)?;
    let was_half = row.peer.is_none();
    let (network, peer, _) = pairing;
    for (key, held) in PAIRED.scan(ctx, PAIRED.prefix_of(&(network, peer)))? {
        if held == id {
            PAIRED.remove(ctx, &key);
        }
    }
    PAIRED.put(ctx, &pairing, &id);
    row.peer = Some(peer);
    let height = |row: &LinkRow| row.header.as_ref().map(|header| header.height);
    if height(&joined) > height(&row) {
        row.trusted = joined.trusted;
        row.header = joined.header;
        SINCE.put(ctx, &id, &since);
    }
    put_link(ctx, id, &row)?;
    RELAYS.put(ctx, &id, &relays);
    pin(ctx, id, &row)?;
    ctx.set_return_data(abi::encode(&id));
    match was_half {
        true => carriage::paired(ctx, id),
        false => Ok(()),
    }
}

pub(crate) fn confirm(
    ctx: &ExecCtx,
    id: LinkId,
    peer: LinkId,
    header: Header,
    opened: StateProof,
) -> Result<(), Error> {
    let mut row = link(ctx, id)?;
    if let Some(held) = row.peer {
        return Err(already_exists(format!(
            "link {id} is confirmed already, with the other end's link {held}"
        )));
    }
    let checked = verified(ctx, id, &row, &header)?;
    let expected = Opened {
        network: home(ctx)?,
        peer: Some(id),
        validators: ours(ctx)?,
    };
    light::opened(&checked.header.root, peer, &expected, &opened)?;
    pair(ctx, row.network, peer, &checked.trusted.validators, id)?;
    row.peer = Some(peer);
    let newer = row
        .header
        .as_ref()
        .is_none_or(|held| checked.header.height > held.height);
    if newer {
        trust(ctx, id, &mut row, checked);
    }
    put_link(ctx, id, &row)?;
    if row.closed {
        return closing::end(ctx, id);
    }
    pin(ctx, id, &row)?;
    carriage::paired(ctx, id)
}

fn start_of(greeting: &Greeting) -> Result<Welcome, Error> {
    let Greeting { role, op } = greeting;
    let nobody_yet = abi::encode(&LinkId::default());
    let start = op.strip_suffix(nobody_yet.as_slice()).ok_or_else(|| {
        invalid(format!(
            "greeting.op is an op of {role} that ends with the link it greets, given as 0: each newcomer's own is put there"
        ))
    })?;
    Ok(Welcome {
        role: role.clone(),
        op: start.to_vec(),
    })
}

pub(crate) fn repin(
    ctx: &ExecCtx,
    id: LinkId,
    epoch: u64,
    kind: CertificateKind,
    validators: Vec<Vec<u8>>,
) -> Result<(), Error> {
    steward(ctx)?;
    let mut row = link(ctx, id)?;
    let validators = light::seated(&validators)?;
    row.kind = kind;
    row.trusted = Trusted { epoch, validators };
    put_link(ctx, id, &row)?;
    SINCE.put(ctx, &id, &ctx.env().time);
    pin(ctx, id, &row)
}

fn unowed(ctx: &ExecCtx, key: &(LinkId, u64)) {
    OUTBOX.remove(ctx, key);
    WRITTEN_AT.remove(ctx, &OUTBOX.key(key));
    CARDS.remove(ctx, key);
    PEOPLE.remove(ctx, key);
}

pub(crate) fn relays(ctx: &ExecCtx, id: LinkId, relays: Vec<Relay>) -> Result<(), Error> {
    steward(ctx)?;
    let closed = link(ctx, id)?.closed;
    let relays = named(relays)?;
    if !relays.is_empty() {
        RELAYS.put(ctx, &id, &relays);
        return Ok(());
    }
    RELAYS.remove(ctx, &id);
    match closed {
        true => closing::tells_no_more(ctx, id),
        false => Ok(()),
    }
}

pub(crate) fn halos(ctx: &ExecCtx, halos: Vec<Relay>) -> Result<(), Error> {
    steward(ctx)?;
    NAMED.put(ctx, &named(halos)?);
    hosted(ctx)
}

fn hosted(ctx: &ExecCtx) -> Result<(), Error> {
    let named = hosts::named(ctx)?;
    let before = HALOS.get(ctx)?.unwrap_or_default();
    let mut speaking = Vec::new();
    for relay in &named {
        if hosts::runs(ctx, &relay.key)? {
            speaking.push(relay.clone());
        }
    }
    if before == speaking {
        return Ok(());
    }
    NAMED.put(ctx, &named);
    carriage::left(ctx, &before, &speaking)?;
    HALOS.put(ctx, &speaking);
    standing::moved(ctx);
    carriage::say_each_away(ctx)
}

fn name_of(ctx: &QueryCtx, account: AccountNumber) -> Result<String, Error> {
    let profile = ctx.ask_role(identity::ask::Profile { number: account })?;
    profile
        .map(|profile| profile.name)
        .ok_or_else(|| not_found(format!("account {account} has no profile")))
}

fn crossing(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<Open<Crossing>>, Error> {
    ctx.ask_role(identity::ask::Crossing { number: account })
}

fn people_of(
    ctx: &QueryCtx,
    from: AccountNumber,
    about: &[AccountNumber],
    room: usize,
) -> Result<People, Error> {
    let mut people = People::new();
    let mut used = BORSH_LENGTH;
    for account in std::iter::once(from).chain(about.iter().copied()) {
        let of_another_network = account & identity::FOREIGN != 0;
        let carried_already = people.iter().any(|(carried, _)| *carried == account);
        let skipped = of_another_network || carried_already;
        if skipped {
            continue;
        }
        let Some(card) = crossing(ctx, account)? else {
            continue;
        };
        let person = (account, card);
        used = used.saturating_add(abi::encode(&person).len());
        if used > room {
            break;
        }
        people.push(person);
    }
    Ok(people)
}

fn advertise(ctx: &ExecCtx) -> Result<(), Error> {
    let read = READS.get(ctx)?.unwrap_or(0);
    if read < READS_CHANGES {
        READS.put(ctx, &READS_CHANGES);
        standing::moved(ctx);
    }
    Ok(())
}

fn changed(ctx: &ExecCtx, to: LinkId, name: &str, seq: u64, status: Status) {
    STATUSES.put(ctx, &(to, seq), &status);
    crate::announced::moved(ctx, to, name, seq, &status);
    let changed = Changed { to, seq, status };
    ctx.event(abi::encode(&changed));
}

fn over(ctx: &ExecCtx, to: LinkId, packet: &Packet, status: Status) -> Result<(), Error> {
    let seq = packet.seq;
    changed(ctx, to, &link(ctx, to)?.name, seq, status.clone());
    ends::over(ctx, to, packet, &status)?;
    let sender = (to, packet.from);
    SENT.insert(ctx, &(to, packet.from, seq));
    let ended = SENT.scan(ctx, SENT.prefix_of(&sender))?;
    let past_the_page = ended.len().saturating_sub(MAX_PAGE as usize);
    let past_the_page = ended.into_iter().take(past_the_page);
    for key in past_the_page.filter(|key| !GOES_ON.has(ctx, &(to, key.2))) {
        SENT.remove(ctx, &key);
        STATUSES.remove(ctx, &(to, key.2));
    }
    Ok(())
}

pub(crate) struct Sending {
    pub(crate) to: LinkId,
    pub(crate) port: String,
    pub(crate) op: Vec<u8>,
    pub(crate) deadline: Option<u64>,
    pub(crate) told: Option<Vec<u8>>,
    pub(crate) about: Vec<AccountNumber>,
}

pub(crate) async fn send(ctx: &Ctx, sending: Sending) -> Result<u64, Error> {
    let account = ctx.sender_account()?;
    sent(ctx, sending, account, None).await
}

async fn sent(
    ctx: &Ctx,
    sending: Sending,
    account: AccountNumber,
    via: Option<String>,
) -> Result<u64, Error> {
    let to = sending.to;
    let seq = commit(ctx, sending, account, via).await?;
    ends::starts(ctx, &ends::Work::Packet(to, seq))?;
    Ok(seq)
}

pub(crate) async fn send_for(
    ctx: &Ctx,
    sending: Sending,
    account: AccountNumber,
) -> Result<u64, Error> {
    let env = ctx.env();
    let bound = env.roles.get(&sending.port);
    let by_port = matches!(&env.origin, Origin::Program(sender) if Some(sender) == bound);
    if !by_port {
        return Err(unauthorized(format!(
            "only the program bound to the {} role sends for an account through it, not {:?}: an account sends for itself with Send",
            sending.port, env.origin
        )));
    }
    let (to, via) = (sending.to, sending.port.clone());
    let seq = sent(ctx, sending, account, Some(via.clone())).await?;
    carriage::waits_for_the_first_sent(ctx, to, &via)?;
    Ok(seq)
}

async fn commit(
    ctx: &Ctx,
    sending: Sending,
    from: AccountNumber,
    via: Option<String>,
) -> Result<u64, Error> {
    let Sending {
        to,
        port,
        op,
        deadline,
        told,
        about,
    } = sending;
    if from & identity::FOREIGN != 0 {
        return Err(unauthorized(format!(
            "account {from} belongs to another network: it sends over no link from here"
        )));
    }
    let mut row = open_link(ctx, to)?;
    let peer = peer_of(to, &row)?;
    let env = ctx.env();
    let seq = row.next_out;
    let packet = Packet {
        source: to,
        destination: peer,
        seq,
        from,
        name: name_of(ctx, from)?,
        via,
        port,
        op,
        sent: env.time,
        deadline,
    };
    let encoded = abi::encode(&packet).len();
    let room = max_packet(&row.name);
    if encoded > room {
        return Err(::program::capacity(format!(
            "the packet is {encoded} bytes, past the {room} one relay frame to {} carries: send less in one op",
            row.name
        )));
    }
    let people = people_of(ctx, from, &about, cards_room(&row.name, encoded))?;
    given::giving(ctx, to, &people);
    let letters = LETTERS.get(ctx, &to)?;
    match letters.is_some_and(|letters| letters.carries_rows()) {
        true => PEOPLE.put(ctx, &(to, seq), &people),
        false => CARDS.put(ctx, &(to, seq), &crate::rows::cards(people)),
    }
    advertise(ctx)?;
    OUTBOX.put(ctx, &(to, seq), &packet);
    written_now(ctx, OUTBOX.key(&(to, seq)));
    if let Some(told) = told {
        TOLD.put(ctx, &(to, seq), &told);
    }
    changed(ctx, to, &row.name, seq, Status::Pending);
    row.next_out = seq.checked_add(1).ok_or_else(|| {
        Error::new(
            code::EXHAUSTED,
            "the link has sent its last sequence number",
        )
    })?;
    put_link(ctx, to, &row)?;
    carriage::say_away(ctx, to)?;
    Ok(seq)
}

fn tell(ctx: &ExecCtx, packet: &Packet, result: Result<Vec<u8>, Refusal>) -> Result<(), Error> {
    let key = (packet.source, packet.seq);
    let Some(told) = TOLD.get(ctx, &key)? else {
        return Ok(());
    };
    TOLD.remove(ctx, &key);
    let env = ctx.env();
    let Some(program) = packet.via.as_ref().and_then(|via| env.roles.get(via)) else {
        return Ok(());
    };
    let delivery = Delivery {
        to: packet.source,
        seq: packet.seq,
        result,
    };
    let op = [told, abi::encode(&delivery)].concat();
    ctx.emit_raw(program.clone(), op, Wanted::Wanted);
    Ok(())
}

fn proving_root(
    ctx: &ExecCtx,
    id: LinkId,
    row: &mut LinkRow,
    height: u64,
    header: Option<&Header>,
) -> Result<[u8; 32], Error> {
    let held = row.header.as_ref().filter(|held| held.height == height);
    if let Some(held) = held {
        return Ok(held.root);
    }
    let holds_no_header = row.header.is_none() && header.is_none();
    if holds_no_header {
        return Err(not_yet(format!(
            "this network holds no header from {} yet: send one with the frame, or after a Header lands",
            row.name
        )));
    }
    let Some(header) = header else {
        return Err(stale(format!(
            "the frame is proven at height {height} of {}, the link holds no header of it, and the frame carries none",
            row.name
        )));
    };
    let ended = row.closed && !UNTOLD.has(ctx, &id);
    if ended {
        return Err(wrong_state(format!(
            "the link to {} is closed at both ends and takes no header",
            row.name
        )));
    }
    let checked = verified(ctx, id, row, header)?;
    let carried = checked.header.height;
    if carried != height {
        return Err(invalid(format!(
            "the frame is proven at height {height}, and its header proves height {carried}"
        )));
    }
    let root = checked.header.root;
    let newer = row.header.as_ref().is_none_or(|held| carried > held.height);
    if newer {
        trust(ctx, id, row, checked);
        pin(ctx, id, row)?;
    }
    Ok(root)
}

fn lowered(ctx: &ExecCtx, id: LinkId, next_out: u64) -> Result<(), Error> {
    let lowest = OUTBOX
        .scan(ctx, OUTBOX.prefix_of(&id).limit(1))?
        .first()
        .map_or(next_out, |((_, seq), _)| *seq);
    let kept = LOWS.scan(ctx, LOWS.prefix_of(&id))?;
    let risen = kept.iter().all(|(_, n)| *n < lowest);
    if !risen {
        return Ok(());
    }
    for key in kept {
        LOWS.remove(ctx, &key);
        WRITTEN_AT.remove(ctx, &LOWS.key(&key));
    }
    if lowest > 1 {
        LOWS.insert(ctx, &(id, lowest));
        written_now(ctx, LOWS.key(&(id, lowest)));
    }
    Ok(())
}

pub(crate) fn put_link(ctx: &ExecCtx, id: LinkId, row: &LinkRow) -> Result<(), Error> {
    LINKS.put(ctx, &id, row);
    stand(ctx, id, row)
}

fn stand(ctx: &ExecCtx, id: LinkId, row: &LinkRow) -> Result<(), Error> {
    let reported = TAKEN.get(ctx, &id)?.and_then(|held| held.reported);
    stand_as(ctx, id, row, reported)
}

fn since(ctx: &QueryCtx, id: LinkId, taken: &Taken) -> Result<u64, Error> {
    Ok(STOOD.get(ctx, &id)?.unwrap_or(taken.at))
}

fn put_taken(ctx: &ExecCtx, id: LinkId, taken: &Taken, since: u64) {
    match since == taken.at {
        true => STOOD.remove(ctx, &id),
        false => STOOD.put(ctx, &id, &since),
    }
    TAKEN.put(ctx, &id, taken);
}

fn stand_as(ctx: &ExecCtx, id: LinkId, row: &LinkRow, reported: Option<u64>) -> Result<(), Error> {
    let low_out = LOWS
        .scan(ctx, LOWS.prefix_of(&id).reverse().limit(1))?
        .first()
        .map_or(1, |(_, n)| *n);
    let held = TAKEN.get(ctx, &id)?;
    let mut taken = Taken {
        next_in: row.next_in,
        epoch: row.trusted.epoch,
        validators: row.trusted.validators.clone(),
        header: row.header.as_ref().map(|header| header.height),
        low_out,
        at: ctx.env().height,
        reported,
    };
    let mut stood = taken.at;
    if let Some(held) = held {
        let told_anew = held.at < standing::told_from(ctx, id)?;
        let unmoved = !told_anew
            && Taken {
                at: held.at,
                epoch: held.epoch,
                header: held.header,
                reported: held.reported,
                ..taken.clone()
            } == held;
        if unmoved {
            taken.at = held.at;
            stood = since(ctx, id, &held)?;
        }
        if taken == held {
            return Ok(());
        }
    }
    put_taken(ctx, id, &taken, stood);
    Ok(())
}

pub(crate) fn take_header(ctx: &ExecCtx, id: LinkId, header: Header) -> Result<(), Error> {
    let mut row = open_or_untold(ctx, id)?;
    let checked = verified(ctx, id, &row, &header)?;
    let height = checked.header.height;
    let held = row.header.as_ref().map(|held| held.height);
    if let Some(held) = held.filter(|held| height < *held) {
        return Err(stale(format!(
            "the link to {} holds a header proving height {held}, and this one proves height {height}: send a later one",
            row.name
        )));
    }
    if held != Some(height) {
        trust(ctx, id, &mut row, checked);
        put_link(ctx, id, &row)?;
        pin(ctx, id, &row)?;
    }
    Ok(())
}

fn not_yet(message: impl Into<String>) -> Error {
    Error::new(code::NOT_YET, message)
}

fn picture_line(link: LinkId, account: AccountNumber) -> Vec<u8> {
    [
        b"picture/".as_slice(),
        &link.to_be_bytes(),
        &account.to_be_bytes(),
    ]
    .concat()
}

fn pictured(
    ctx: &ExecCtx,
    id: LinkId,
    account: AccountNumber,
    card: &Open<Crossing>,
) -> Result<bool, Error> {
    let Some(crossing) = card.read() else {
        return Ok(false);
    };
    let key = (id, account);
    let waiting = AWAITED.get(ctx, &key)?.and_then(|waiting| waiting.read());
    let a_newer_card_waits =
        waiting.is_some_and(|waiting| waiting.updated_at > crossing.updated_at);
    if a_newer_card_waits {
        return Ok(false);
    }
    let held = crossing
        .avatar
        .is_none_or(|avatar| ctx.blob_stat(avatar).is_some());
    match held {
        true => AWAITED.remove(ctx, &key),
        false => AWAITED.put(ctx, &key, card),
    }
    Ok(held)
}

pub(crate) fn deliver_pictures(
    ctx: &ExecCtx,
    id: LinkId,
    pictures: Vec<Picture>,
) -> Result<(), Error> {
    let row = open_link(ctx, id)?;
    peer_of(id, &row)?;
    for Picture {
        account,
        kind,
        body,
    } in pictures
    {
        let key = (id, account);
        let waits_for = AWAITED.get(ctx, &key)?.and_then(|card| {
            let avatar = card.read()?.avatar?;
            Some((avatar, card))
        });
        let Some((avatar, card)) = waits_for else {
            return Err(invalid(format!(
                "no card from link {id} waits for account {account}'s picture"
            )));
        };
        let line = picture_line(id, account);
        ctx.blob_release_lines(line.clone());
        let kept = ctx.blob_put_on(avatar.kind(), kind, body, line)?;
        if kept != avatar {
            return Err(invalid(format!(
                "the picture brought for account {account} is not the one its card names"
            )));
        }
        AWAITED.remove(ctx, &key);
        if came_over(ctx, id, account)? {
            show_again(ctx, id, account, card, true, Wanted::None)?;
        }
    }
    Ok(())
}

fn came_over(ctx: &QueryCtx, link: LinkId, account: AccountNumber) -> Result<bool, Error> {
    let asked = identity::ask::OfForeign { link, account };
    Ok(ctx.ask_role(asked)?.is_some())
}

/// The card of somebody who came over already: identity would make whoever never did an account by it.
fn show_again(
    ctx: &ExecCtx,
    link: LinkId,
    account: AccountNumber,
    card: Open<Crossing>,
    pictured: bool,
    wanted: Wanted,
) -> Result<(), Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let again = identity::Op::Crossed {
        link,
        account,
        card,
        pictured,
    };
    ctx.emit_raw(identity, abi::encode(&again), wanted);
    Ok(())
}

pub(crate) fn meet(ctx: &ExecCtx) -> Result<(), Error> {
    let named = ctx.ask_role(halo_role::ask::Coordinators)?;
    let kept = crate::state::MEETING.get(ctx)?.unwrap_or_default();
    if kept != named {
        crate::state::MEETING.put(ctx, &named);
        standing::moved(ctx);
    }
    hosted(ctx)
}

fn prune(ctx: &ExecCtx, id: LinkId, n: u64) -> Result<(), Error> {
    let mark = PRUNED.get(ctx, &id)?.unwrap_or(0);
    if n <= mark {
        return Ok(());
    }
    let below = Range::new(RECEIPTS.key(&(id, 0_u64)), Some(RECEIPTS.key(&(id, n))));
    for (key, taken) in RECEIPTS.scan(ctx, below)? {
        if taken.is_none() {
            continue;
        }
        RECEIPTS.remove(ctx, &key);
        SETTLED.remove(ctx, &key);
        SETTLED_AT.remove(ctx, &key);
    }
    PRUNED.put(ctx, &id, &n);
    Ok(())
}

pub(crate) fn settle(
    ctx: &ExecCtx,
    key: &(LinkId, u64),
    source: LinkId,
    packet: [u8; 32],
    result: Result<Vec<u8>, Refusal>,
) -> Result<(), Error> {
    let (destination, seq) = *key;
    if SETTLED.has(ctx, key) {
        return Err(wrong_state(format!(
            "packet {seq} over link {destination} is settled already"
        )));
    }
    RECEIPTS.put(ctx, key, &Some(result.clone()));
    SETTLED_AT.put(ctx, key, &ctx.env().height);
    let settled = Settled {
        source,
        destination,
        seq,
        packet,
        result,
    };
    SETTLED.put(ctx, key, &settled);
    Ok(())
}

pub(crate) fn settle_after(
    ctx: &ExecCtx,
    key: &(LinkId, u64),
    source: LinkId,
    packet: [u8; 32],
    result: Result<Vec<u8>, Refusal>,
) -> Result<(), Error> {
    settle(ctx, key, source, packet, result)?;
    if let Some(held) = TAKEN.get(ctx, &key.0)? {
        let at = ctx.env().height;
        put_taken(ctx, key.0, &Taken { at, ..held }, at);
    }
    Ok(())
}

pub(crate) fn handed(port: &str, via: Option<String>, op: Vec<u8>) -> Vec<u8> {
    if crate::is_protocol_role(port) {
        return abi::encode(&::program::crosspond::Delivered { via, op });
    }
    op
}

fn crossed(
    ctx: &ExecCtx,
    link: LinkId,
    account: AccountNumber,
    card: Open<Crossing>,
) -> Result<identity::Op, Error> {
    Ok(identity::Op::Crossed {
        link,
        account,
        pictured: pictured(ctx, link, account, &card)?,
        card,
    })
}

/// What a packet that brings no card of its sender says of them, older than any card.
fn name_alone(link: LinkId, account: AccountNumber, name: String) -> identity::Op {
    let card = Crossing {
        name,
        avatar: None,
        updated_at: 0,
        nature: Open::carried(Vec::new()),
        keys: Later::default(),
    };
    identity::Op::Crossed {
        link,
        account,
        card: Open::of(&card),
        pictured: false,
    }
}

fn unfilled(port: &str) -> Refusal {
    Refusal::new(
        code::UNSUPPORTED,
        format!(
            "no program fills the {port} role on this network: port names a role, as programs' Filled lists them, never a program"
        ),
    )
}

fn take(
    ctx: &ExecCtx,
    id: LinkId,
    peer: LinkId,
    name: &str,
    taking: proven::Taking,
    came: &mut BTreeSet<AccountNumber>,
) -> Result<(), Error> {
    let proven::Taking {
        packet,
        digest,
        people,
    } = taking;
    let env = ctx.env();
    let seq = packet.seq;
    let key = (id, seq);
    let settled = |result| settle(ctx, &key, peer, digest, result);
    RECEIPTS.put(ctx, &key, &None);
    if packet.deadline.is_some_and(|deadline| env.time > deadline) {
        return settled(Err(Refusal::new(
            code::STALE,
            "the packet's deadline passed before it arrived",
        )));
    }
    let to_crosspond_itself = packet.port == abi::role::CROSSPOND;
    if to_crosspond_itself {
        given::refresh(ctx, id, people, came)?;
        ends::heard(ctx, id, &packet)?;
        return settled(Ok(Vec::new()));
    }
    if env.roles.get(&packet.port).is_none() {
        return settled(Err(unfilled(&packet.port)));
    }
    if !carriage::open_to(ctx, id, &packet.port)? {
        return settled(Err(Refusal::new(
            code::UNAUTHORIZED,
            format!(
                "this network takes no packets for {} from {name}: its people open that role to {name} with crosspond's Decide",
                packet.port
            ),
        )));
    }
    let identity = env.role(abi::role::IDENTITY)?.clone();
    let mut issue = name_alone(id, packet.from, packet.name);
    came.insert(packet.from);
    for (account, card) in people {
        came.insert(account);
        let crossed = crossed(ctx, id, account, card)?;
        if account == packet.from {
            issue = crossed;
            continue;
        }
        ctx.emit_raw(identity.clone(), abi::encode(&crossed), Wanted::None);
    }
    let asked = ctx.emit_raw(identity, abi::encode(&issue), Wanted::Wanted);
    let port = packet.port;
    let op = handed(&port, packet.via.clone(), packet.op);
    let step = match packet.via {
        Some(role) if role == port => Step::IssuingFor { port, op },
        _ => Step::Issuing { port, op },
    };
    let parked = Parked {
        key,
        packet: digest,
        step,
    };
    REPLIES.put(ctx, &(asked.program, asked.seq), &parked);
    Ok(())
}

pub(crate) fn replied(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    let message = (id.program.clone(), id.seq);
    let Some(Parked { key, packet, step }) = REPLIES.get(ctx, &message)? else {
        return carriage::answered(ctx, &message, outcome);
    };
    let answered_later = LATER.has(ctx, &id.seq);
    if answered_later && matches!(outcome, Outcome::Applied { .. }) {
        return Ok(());
    }
    LATER.remove(ctx, &id.seq);
    REPLIES.remove(ctx, &message);
    if !RECEIPTS.has(ctx, &key) {
        return Ok(());
    }
    let peer = peer_of(key.0, &link(ctx, key.0)?)?;
    let settled = |result| settle_after(ctx, &key, peer, packet, result);
    let output = match outcome {
        Outcome::Applied { output } => output,
        Outcome::Rejected(error) => {
            return settled(Err(::program::kernel::refusal_from(error.clone())));
        }
    };
    let (port, op, running) = match step {
        Step::Issuing { port, op } => match ends::come_later(ctx, &port) {
            true => (port, op, Step::Called),
            false => (port.clone(), op, Step::RunningAt { port }),
        },
        Step::IssuingFor { port, op } => (port.clone(), op, Step::RunningFor { port }),
        Step::Called => return Ok(()),
        Step::Running | Step::RunningFor { .. } | Step::RunningAt { .. } => {
            return settled(Ok(output.clone()));
        }
    };
    let account = match abi::decode::<AccountNumber>(output) {
        Ok(account) => account,
        Err(refusal) => return settled(Err(refusal)),
    };
    let Some(target) = ctx.env().roles.get(&port).cloned() else {
        return settled(Err(unfilled(&port)));
    };
    let ran = match running {
        Step::Called => {
            let run = crate::Op::Run {
                link: key.0,
                seq: key.1,
                packet,
                account,
                port,
                op,
            };
            ctx.emit(ctx.env().program.clone(), &run, Wanted::Wanted)
        }
        _ => ctx.emit_raw_as(account, target, op, Wanted::Wanted),
    };
    let parked = Parked {
        key,
        packet,
        step: running,
    };
    REPLIES.put(ctx, &(ran.program, ran.seq), &parked);
    Ok(())
}
