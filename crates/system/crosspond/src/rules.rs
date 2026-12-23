//! The rules: who may call each op, and what each op checks and writes.
pub(crate) mod carriage;
pub(crate) mod closing;
pub(crate) mod introduction;
pub(crate) mod later;
pub(crate) mod learning;
pub(crate) mod standing;

use ::program::Principal;
use ::program::{
    Ctx, Error, ExecCtx, MessageId, Origin, Outcome, QueryCtx, Reply as Wanted, already_exists,
    code, invalid, not_found, stale, unauthorized, unexpected_reply, wrong_state,
};
use abi::Refusal;
use identity_contract as identity;
use valset_contract as validators;

use crosspond_contract::RELAY_LANE;

use crate::Holder;
use crate::admit::{Admitted, Held, Joining, admitted, hex, named, paired_already, pinned};
use crate::hosts;
use crate::light::{self, Checked};
use crate::queries::home;
use crate::state::{
    CARDS, DOOR, GENESIS, HALOS, HOLDER, HOME, JOINED, LATER, LINKED, LINKS, LOWS, LinkRow, NAMED,
    NEXT_LINK, OFFERED, OPENED, OUTBOX, PAIRED, PERIODS, PORTS, PRUNED, Parked, READS, RECEIPTS,
    RELAYS, REPEATED, REPLIES, REPORTED, SETTLED, SETTLED_AT, SINCE, STATUSES, STOOD, Step, TAKEN,
    TO, TOLD, Trusted, UNTOLD, WAITING, WRITTEN_AT, written_now,
};
use crate::{
    AccountNumber, Acked, Anchor, BORSH_LENGTH, Carded, Cards, CertificateKind, Changed, Delivery,
    Door, Founding, Genesis, Header, HomeCard, LinkId, NetworkId, Opened, Packet, Picture, Proven,
    ProvenLow, READS_CARDS, Relay, Settled, StateProof, Status, Taken, Welcome, cards_room,
    max_packet,
};

pub(crate) fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
    halo_contract::open_lane(ctx, RELAY_LANE, halo_contract::Class::Client)?;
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
    keep_genesis(ctx, env.time, founding.epoch_length)?;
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

fn keep_genesis(ctx: &ExecCtx, time: u64, epoch_length: Option<u64>) -> Result<(), Error> {
    let env = ctx.env();
    let name = String::from_utf8(env.chain_id.clone())
        .map_err(|_| invalid("a network's name is UTF-8"))?;
    let derived = light::genesis(ctx, &env.chain_id, time);
    let held = HOME.get(ctx)?;
    let another_network = held.is_some_and(|home| home != derived);
    if another_network {
        let home = held.unwrap_or(derived);
        return Err(invalid(format!(
            "this network is {}, and {name} at time {time} is {}: that is not its genesis time",
            hex(&home),
            hex(&derived)
        )));
    }
    HOME.put(ctx, &derived);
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
    keep_genesis(ctx, time, Some(epoch_length))
}

pub(crate) fn open_offered(ctx: &ExecCtx, network: NetworkId) -> Result<(), Error> {
    steward(ctx)?;
    let anchor = OFFERED.get(ctx, &network)?.ok_or_else(|| {
        not_found(format!(
            "this network's founding offered no link to {}",
            hex(&network)
        ))
    })?;
    if let Some(link) = open_to(ctx, network)? {
        return Err(already_exists(format!(
            "a link to {} is open already, as link {link}",
            hex(&network)
        )));
    }
    let id = anchored(ctx, anchor)?;
    ctx.set_return_data(abi::encode(&id));
    Ok(())
}

fn open_to(ctx: &QueryCtx, network: NetworkId) -> Result<Option<LinkId>, Error> {
    for (_, link) in TO.scan(ctx, TO.prefix_of(&network))? {
        if LINKS.get(ctx, &link)?.is_some_and(|row| !row.closed) {
            return Ok(Some(link));
        }
    }
    Ok(None)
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
    for role in ports {
        let before = PORTS.get(ctx, &role)?.unwrap_or_default();
        let mut from = before.clone();
        from.push(id);
        from.sort();
        from.dedup();
        carriage::ported(ctx, &role, &before, &from);
        PORTS.put(ctx, &role, &from);
    }
    Ok(id)
}

fn link(ctx: &QueryCtx, id: LinkId) -> Result<LinkRow, Error> {
    LINKS
        .get(ctx, &id)?
        .ok_or_else(|| not_found(format!("no link {id}")))
}

fn open_link(ctx: &QueryCtx, id: LinkId) -> Result<LinkRow, Error> {
    let row = link(ctx, id)?;
    if row.closed {
        return Err(wrong_state(format!("link {id} to {} is closed", row.name)));
    }
    Ok(row)
}

fn open_or_untold(ctx: &QueryCtx, id: LinkId) -> Result<LinkRow, Error> {
    match UNTOLD.has(ctx, &id) {
        true => link(ctx, id),
        false => open_link(ctx, id),
    }
}

fn peer_of(id: LinkId, row: &LinkRow) -> Result<LinkId, Error> {
    row.peer.ok_or_else(|| {
        not_yet(format!(
            "link {id} to {} is not confirmed yet: its Confirm names the other end's link",
            row.name
        ))
    })
}

fn steward(ctx: &QueryCtx) -> Result<(), Error> {
    let env = ctx.env();
    if env.authority().is_ok() {
        return Ok(());
    }
    let holder = HOLDER.get(ctx)?.unwrap_or(Holder::Vote);
    let account = env.sender.as_ref().and_then(Principal::account);
    let holds = account.is_some_and(|account| holder.lists(account));
    match holds {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "only the validators' vote or the holder it named ({holder:?}) may do this"
        ))),
    }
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

fn ours(ctx: &QueryCtx) -> Result<[u8; 32], Error> {
    use validators::{Query, Reply};
    let valset = ctx.env().role(abi::role::VALIDATORS)?.clone();
    match ctx.query::<Query, Reply>(&valset, &Query::Validators)? {
        Reply::Validators(keys) => Ok(pinned(ctx, &light::seated(&keys)?)),
        other => Err(unexpected_reply(&valset, "Validators", &other)),
    }
}

fn fresh(ctx: &QueryCtx, id: LinkId, row: &LinkRow) -> Result<(), Error> {
    let (Some(period), Some(since)) = (PERIODS.get(ctx, &id)?, SINCE.get(ctx, &id)?) else {
        return Ok(());
    };
    let now = ctx.env().time;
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
    introduction::finish(ctx, row.network)?;
    LINKED.insert(ctx, &(row.name.clone(), id));
    TO.insert(ctx, &(row.network, id));
    put_link(ctx, id, row)?;
    SINCE.put(ctx, &id, &since);
    pin(ctx, id, row)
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
    keep(ctx, id, &row, ctx.env().time)?;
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

pub(crate) fn join(ctx: &ExecCtx, joining: Joining) -> Result<(), Error> {
    let held = Held {
        door: DOOR.get(ctx)?.flatten(),
        home: home(ctx)?,
        ours: ours(ctx)?,
    };
    let paired = |pairing: &_| Ok(PAIRED.get(ctx, pairing)?.is_some());
    let Admitted {
        door,
        row,
        relays,
        pairing,
        since,
    } = admitted(ctx, joining, held, paired)?;
    let id = next_link(ctx)?;
    PAIRED.put(ctx, &pairing, &id);
    keep(ctx, id, &row, since)?;
    JOINED.put(ctx, &id, &door.roles);
    RELAYS.put(ctx, &id, &relays);
    let welcomed = door.welcome.and_then(|Welcome { role, op }| {
        let program = ctx.env().roles.get(&role)?.clone();
        Some((program, op))
    });
    if let Some((program, op)) = welcomed {
        let welcome = [op, abi::encode(&id)].concat();
        ctx.emit_raw(program, welcome, Wanted::Wanted);
    }
    ctx.set_return_data(abi::encode(&id));
    Ok(())
}

pub(crate) fn confirm(
    ctx: &ExecCtx,
    id: LinkId,
    peer: LinkId,
    header: Header,
    opened: StateProof,
) -> Result<(), Error> {
    let mut row = open_link(ctx, id)?;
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
    pin(ctx, id, &row)
}

pub(crate) fn door(ctx: &ExecCtx, door: Option<Door>) -> Result<(), Error> {
    steward(ctx)?;
    let door = door.map(|Door { mut roles, welcome }| {
        roles.sort();
        roles.dedup();
        Door { roles, welcome }
    });
    DOOR.put(ctx, &door);
    Ok(())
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

pub(crate) fn relays(ctx: &ExecCtx, id: LinkId, relays: Vec<Relay>) -> Result<(), Error> {
    steward(ctx)?;
    link(ctx, id)?;
    let relays = named(relays)?;
    match relays.is_empty() {
        true => RELAYS.remove(ctx, &id),
        false => RELAYS.put(ctx, &id, &relays),
    }
    Ok(())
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
    Ok(())
}

pub(crate) fn port(ctx: &ExecCtx, role: String, mut from: Vec<LinkId>) -> Result<(), Error> {
    steward(ctx)?;
    from.sort();
    from.dedup();
    for id in &from {
        let closed = LINKS.get(ctx, id)?.is_some_and(|row| row.closed);
        if closed {
            return Err(wrong_state(format!(
                "link {id} is closed: a port takes packets from open links"
            )));
        }
    }
    let before = PORTS.get(ctx, &role)?.unwrap_or_default();
    carriage::ported(ctx, &role, &before, &from);
    match from.is_empty() {
        true => PORTS.remove(ctx, &role),
        false => PORTS.put(ctx, &role, &from),
    }
    Ok(())
}

fn name_of(ctx: &QueryCtx, account: AccountNumber) -> Result<String, Error> {
    use identity_contract::{Query, Reply};
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    match ctx.query::<Query, Reply>(&identity, &Query::Profile { number: account })? {
        Reply::Profile(Some(profile)) => Ok(profile.name),
        Reply::Profile(None) => Err(not_found(format!("account {account} has no profile"))),
        other => Err(unexpected_reply(&identity, "Profile", &other)),
    }
}

fn home_card(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<HomeCard>, Error> {
    use identity_contract::{Query, Reply};
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    match ctx.query::<Query, Reply>(&identity, &Query::HomeCard { number: account })? {
        Reply::HomeCard(card) => Ok(card),
        other => Err(unexpected_reply(&identity, "HomeCard", &other)),
    }
}

fn cards_of(
    ctx: &QueryCtx,
    from: AccountNumber,
    about: &[AccountNumber],
    room: usize,
) -> Result<Cards, Error> {
    let mut cards = Cards::new();
    let mut used = BORSH_LENGTH;
    for account in std::iter::once(from).chain(about.iter().copied()) {
        let of_another_network = account & identity::FOREIGN != 0;
        let carried_already = cards.iter().any(|(carried, _)| *carried == account);
        let skipped = of_another_network || carried_already;
        if skipped {
            continue;
        }
        let Some(card) = home_card(ctx, account)? else {
            continue;
        };
        let size = abi::encode(&(account, &card)).len();
        let fits = used.saturating_add(size) <= room;
        if !fits {
            break;
        }
        used = used.saturating_add(size);
        cards.push((account, card));
    }
    Ok(cards)
}

fn advertise(ctx: &ExecCtx) -> Result<(), Error> {
    let read = READS.get(ctx)?.unwrap_or(0);
    if read < READS_CARDS {
        READS.put(ctx, &READS_CARDS);
        standing::moved(ctx);
    }
    Ok(())
}

fn changed(ctx: &ExecCtx, to: LinkId, seq: u64, status: Status) {
    STATUSES.put(ctx, &(to, seq), &status);
    let changed = Changed { to, seq, status };
    ctx.event(abi::encode(&changed));
}

pub(crate) struct Sending {
    pub(crate) to: LinkId,
    pub(crate) port: String,
    pub(crate) op: Vec<u8>,
    pub(crate) deadline: Option<u64>,
    pub(crate) told: Option<Vec<u8>>,
    pub(crate) about: Vec<AccountNumber>,
}

pub(crate) async fn send(ctx: &Ctx, sending: Sending) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    commit(ctx, sending, account, None).await
}

pub(crate) async fn send_for(
    ctx: &Ctx,
    sending: Sending,
    account: AccountNumber,
) -> Result<(), Error> {
    let env = ctx.env();
    let bound = env.roles.get(&sending.port);
    let by_port = matches!(&env.origin, Origin::Program(sender) if Some(sender) == bound);
    if !by_port {
        return Err(unauthorized(format!(
            "only the program bound to the {} role sends for an account through it, not {:?}",
            sending.port, env.origin
        )));
    }
    let via = Some(sending.port.clone());
    commit(ctx, sending, account, via).await
}

async fn commit(
    ctx: &Ctx,
    sending: Sending,
    from: AccountNumber,
    via: Option<String>,
) -> Result<(), Error> {
    let Sending {
        to,
        port,
        op,
        deadline,
        told,
        about,
    } = sending;
    if from & identity_contract::FOREIGN != 0 {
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
            "the packet is {encoded} bytes, past the {room} one relay frame to {} carries",
            row.name
        )));
    }
    let cards = cards_of(ctx, from, &about, cards_room(&row.name, encoded))?;
    CARDS.put(ctx, &(to, seq), &cards);
    advertise(ctx)?;
    OUTBOX.put(ctx, &(to, seq), &packet);
    written_now(ctx, OUTBOX.key(&(to, seq)));
    if let Some(told) = told {
        TOLD.put(ctx, &(to, seq), &told);
    }
    changed(ctx, to, seq, Status::Pending);
    row.next_out = seq.checked_add(1).ok_or_else(|| {
        Error::new(
            code::EXHAUSTED,
            "the link has sent its last sequence number",
        )
    })?;
    put_link(ctx, to, &row)?;
    ctx.set_return_data(abi::encode(&seq));
    Ok(())
}

pub(crate) fn acked(ctx: &ExecCtx, id: LinkId, answer: Acked) -> Result<(), Error> {
    let mut row = link(ctx, id)?;
    let peer = peer_of(id, &row)?;
    let root = proving_root(ctx, id, &mut row, answer.height, answer.header.as_ref())?;
    for proven in answer.acks {
        let seq = proven.settled.seq;
        let key = (id, seq);
        let Some(packet) = OUTBOX.get(ctx, &key)? else {
            continue;
        };
        light::acked(ctx, id, peer, &root, &packet, &proven)?;
        OUTBOX.remove(ctx, &key);
        WRITTEN_AT.remove(ctx, &OUTBOX.key(&key));
        CARDS.remove(ctx, &key);
        let result = proven.settled.result;
        tell(ctx, &packet, result.clone())?;
        changed(ctx, id, seq, Status::Done(result));
    }
    put_link(ctx, id, &row)?;
    lowered(ctx, id, row.next_out)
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
        .scan(ctx, OUTBOX.prefix_of(&id))?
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
    match LINKS.get(ctx, &id)? {
        Some(row) => stand(ctx, id, &row),
        None => Ok(()),
    }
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

pub(crate) fn reported(
    ctx: &ExecCtx,
    id: LinkId,
    height: u64,
    header: Option<Header>,
    taken: Taken,
    proof: StateProof,
) -> Result<(), Error> {
    let mut row = open_link(ctx, id)?;
    let peer = peer_of(id, &row)?;
    let root = proving_root(ctx, id, &mut row, height, header.as_ref())?;
    light::taken(&root, peer, &taken, &proof)?;
    LINKS.put(ctx, &id, &row);
    let held = TAKEN.get(ctx, &id)?.and_then(|held| held.reported);
    let before = REPORTED.get(ctx, &id)?;
    let newer = before.as_ref().is_none_or(|(kept, _)| height > *kept);
    if !newer {
        return stand_as(ctx, id, &row, held);
    }
    let at = taken.at;
    let says_nothing_new = before.is_some_and(|(_, before)| {
        let of_now = Taken {
            epoch: taken.epoch,
            header: taken.header,
            ..before
        };
        of_now == taken
    });
    if says_nothing_new {
        REPEATED.insert(ctx, &id);
    }
    REPORTED.put(ctx, &id, &(height, taken));
    stand_as(ctx, id, &row, Some(at))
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

pub(crate) struct Proving {
    pub(crate) height: u64,
    pub(crate) header: Option<Header>,
    pub(crate) low: Option<ProvenLow>,
}

type Carrying = (Proven, Option<(Cards, StateProof)>);

pub(crate) fn deliver(
    ctx: &ExecCtx,
    id: LinkId,
    proving: Proving,
    packets: Vec<Proven>,
) -> Result<(), Error> {
    let carrying = packets.into_iter().map(|proven| (proven, None)).collect();
    delivered(ctx, id, proving, carrying)
}

pub(crate) fn deliver_carded(
    ctx: &ExecCtx,
    id: LinkId,
    proving: Proving,
    packets: Vec<Carded>,
) -> Result<(), Error> {
    let carrying = packets
        .into_iter()
        .map(
            |Carded {
                 proven,
                 cards,
                 proof,
             }| (proven, Some((cards, proof))),
        )
        .collect();
    delivered(ctx, id, proving, carrying)
}

fn delivered(
    ctx: &ExecCtx,
    id: LinkId,
    proving: Proving,
    packets: Vec<Carrying>,
) -> Result<(), Error> {
    let Proving {
        height,
        header,
        low,
    } = proving;
    let mut row = open_link(ctx, id)?;
    let peer = peer_of(id, &row)?;
    let holds_no_header = row.header.is_none() && header.is_none();
    if holds_no_header {
        return Err(not_yet(format!(
            "this network holds no header from {} yet: deliver with one, or after a Header lands",
            row.name
        )));
    }
    let root = proving_root(ctx, id, &mut row, height, header.as_ref())?;
    let mut last = None;
    for (each, carried) in &packets {
        light::proven(id, peer, &root, each)?;
        let seq = each.packet.seq;
        if let Some((cards, proof)) = carried {
            light::carded(peer, &root, seq, cards, proof)?;
        }
        if last.is_some_and(|before| seq <= before) {
            return Err(invalid(format!("packet {seq} is out of sequence order")));
        }
        last = Some(seq);
    }
    if let Some(low) = &low {
        light::low(peer, &root, low)?;
        prune(ctx, id, low.n)?;
    }
    let mut taken = Vec::new();
    for (Proven { packet, .. }, carried) in packets {
        let seq = packet.seq;
        match seq.cmp(&row.next_in) {
            std::cmp::Ordering::Less => {
                if !RECEIPTS.has(ctx, &(id, seq)) {
                    return Err(Error::new(
                        code::DUPLICATE,
                        format!(
                            "packet {seq} from {} was taken, and {} holds its ack",
                            row.name, row.name
                        ),
                    ));
                }
            }
            std::cmp::Ordering::Greater => {
                return Err(not_yet(format!(
                    "packet {seq} from {} is ahead of packet {}: deliver that one first",
                    row.name, row.next_in
                )));
            }
            std::cmp::Ordering::Equal => {
                row.next_in = seq.checked_add(1).ok_or_else(|| {
                    Error::new(
                        code::EXHAUSTED,
                        "the link has taken its last sequence number",
                    )
                })?;
                taken.push((packet, carried.map(|(cards, _)| cards)));
            }
        }
    }
    let name = row.name.clone();
    put_link(ctx, id, &row)?;
    advertise(ctx)?;
    for (packet, cards) in taken {
        take(ctx, id, peer, &name, packet, cards)?;
    }
    Ok(())
}

fn picture_line(link: LinkId, account: AccountNumber) -> Vec<u8> {
    [
        b"picture/".as_slice(),
        &link.to_be_bytes(),
        &account.to_be_bytes(),
    ]
    .concat()
}

fn shown(
    ctx: &ExecCtx,
    id: LinkId,
    account: AccountNumber,
    card: HomeCard,
) -> Result<HomeCard, Error> {
    let key = (id, account);
    let a_newer_card_waits = WAITING
        .get(ctx, &key)?
        .is_some_and(|waiting| waiting.updated_at > card.updated_at);
    if a_newer_card_waits {
        return Ok(card);
    }
    let held = card
        .avatar
        .is_none_or(|avatar| ctx.blob_stat(avatar).is_some());
    if held {
        WAITING.remove(ctx, &key);
        return Ok(card);
    }
    WAITING.put(ctx, &key, &card);
    Ok(HomeCard {
        avatar: None,
        ..card
    })
}

pub(crate) fn deliver_pictures(
    ctx: &ExecCtx,
    id: LinkId,
    pictures: Vec<Picture>,
) -> Result<(), Error> {
    let row = open_link(ctx, id)?;
    peer_of(id, &row)?;
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    for Picture {
        account,
        kind,
        body,
    } in pictures
    {
        let key = (id, account);
        let waits_for = WAITING
            .get(ctx, &key)?
            .and_then(|card| card.avatar.map(|avatar| (avatar, card)));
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
        WAITING.remove(ctx, &key);
        let whole = identity::Op::ForeignCard {
            link: id,
            account,
            card,
        };
        ctx.emit_raw(identity.clone(), abi::encode(&whole), Wanted::None);
    }
    Ok(())
}

pub(crate) fn peer_reads(
    ctx: &ExecCtx,
    id: LinkId,
    height: u64,
    header: Option<Header>,
    level: u8,
    proof: StateProof,
) -> Result<(), Error> {
    let mut row = open_link(ctx, id)?;
    peer_of(id, &row)?;
    let root = proving_root(ctx, id, &mut row, height, header.as_ref())?;
    light::reads(&root, level, &proof)?;
    put_link(ctx, id, &row)?;
    advertise(ctx)?;
    standing::reads(ctx, id, level)
}

pub(crate) fn meet(ctx: &ExecCtx) -> Result<(), Error> {
    use halo_contract::{Query, Reply};
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let named = match ctx.query::<Query, Reply>(&halo, &Query::Coordinators)? {
        Reply::Coordinators(coordinators) => coordinators,
        other => return Err(unexpected_reply(&halo, "Coordinators", &other)),
    };
    let kept = crate::state::MEETING.get(ctx)?.unwrap_or_default();
    if kept != named {
        crate::state::MEETING.put(ctx, &named);
        standing::moved(ctx);
    }
    hosted(ctx)
}

pub(crate) fn meets(
    ctx: &ExecCtx,
    id: LinkId,
    height: u64,
    header: Option<Header>,
    meeting: crate::Coordinators,
    proof: StateProof,
) -> Result<(), Error> {
    let mut row = open_link(ctx, id)?;
    let root = proving_root(ctx, id, &mut row, height, header.as_ref())?;
    light::meeting(&root, &meeting, &proof)?;
    put_link(ctx, id, &row)?;
    standing::met(ctx, id, meeting)
}

fn prune(ctx: &ExecCtx, id: LinkId, n: u64) -> Result<(), Error> {
    let mark = PRUNED.get(ctx, &id)?.unwrap_or(0);
    if n <= mark {
        return Ok(());
    }
    for (key, taken) in RECEIPTS.scan(ctx, RECEIPTS.prefix_of(&id))? {
        if key.1 >= n {
            break;
        }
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

fn take(
    ctx: &ExecCtx,
    id: LinkId,
    peer: LinkId,
    name: &str,
    packet: Packet,
    cards: Option<Cards>,
) -> Result<(), Error> {
    let env = ctx.env();
    let seq = packet.seq;
    let key = (id, seq);
    let digest = ctx.sha256(abi::encode(&packet));
    let settled = |result| settle(ctx, &key, peer, digest, result);
    RECEIPTS.put(ctx, &key, &None);
    if packet.deadline.is_some_and(|deadline| env.time > deadline) {
        return settled(Err(Refusal::new(
            code::STALE,
            "the packet's deadline passed before it arrived",
        )));
    }
    let ported = PORTS
        .get(ctx, &packet.port)?
        .is_some_and(|from_links| from_links.contains(&id));
    let joined = JOINED
        .get(ctx, &id)?
        .is_some_and(|roles| roles.contains(&packet.port));
    if !(ported || joined) {
        return settled(Err(Refusal::new(
            code::UNAUTHORIZED,
            format!(
                "this network takes no packets for {} from {name}",
                packet.port
            ),
        )));
    }
    if env.roles.get(&packet.port).is_none() {
        return settled(Err(Refusal::new(
            code::UNSUPPORTED,
            format!("no program fills the {} role on this network", packet.port),
        )));
    }
    let identity = env.role(abi::role::IDENTITY)?.clone();
    let mut sender_card = None;
    for (account, card) in cards.unwrap_or_default() {
        let card = shown(ctx, id, account, card)?;
        if account == packet.from {
            sender_card = Some(card);
            continue;
        }
        let carried = identity::Op::ForeignCard {
            link: id,
            account,
            card,
        };
        ctx.emit_raw(identity.clone(), abi::encode(&carried), Wanted::None);
    }
    let issue = match sender_card {
        Some(card) => identity::Op::ForeignCard {
            link: id,
            account: packet.from,
            card,
        },
        None => identity::Op::Foreign {
            link: id,
            account: packet.from,
            name: packet.name,
        },
    };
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
        return Ok(());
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
        Step::Issuing { port, op } => (port.clone(), op, Step::RunningAt { port }),
        Step::IssuingFor { port, op } => (port.clone(), op, Step::RunningFor { port }),
        Step::Running | Step::RunningFor { .. } | Step::RunningAt { .. } => {
            return settled(Ok(output.clone()));
        }
    };
    let account = match abi::decode::<AccountNumber>(output) {
        Ok(account) => account,
        Err(refusal) => return settled(Err(refusal)),
    };
    let Some(target) = ctx.env().roles.get(&port).cloned() else {
        return settled(Err(Refusal::new(
            code::UNSUPPORTED,
            format!("no program fills the {port} role on this network"),
        )));
    };
    let ran = ctx.emit_raw_as(account, target, op, Wanted::Wanted);
    let parked = Parked {
        key,
        packet,
        step: running,
    };
    REPLIES.put(ctx, &(ran.program, ran.seq), &parked);
    Ok(())
}
