//! The rules: who may call each op, and what each op checks and writes.
pub(crate) mod introduction;

use ::program::Principal;
use ::program::{
    Ctx, Error, ExecCtx, MessageId, Origin, Outcome, QueryCtx, Reply as Wanted, already_exists,
    code, invalid, not_found, stale, unauthorized, unexpected_reply, wrong_state,
};
use abi::Refusal;
use identity_contract as identity;
use valset_contract as validators;

use crate::Holder;
use crate::admit::{Admitted, Held, Joining, admitted, hex, named, paired_already, pinned};
use crate::light::{self, Checked};
use crate::queries::home;
use crate::state::{
    DOOR, GENESIS, HALOS, HOLDER, HOME, JOINED, LINKED, LINKS, LOWS, LinkRow, NEXT_LINK, OFFERED,
    OPENED, OUTBOX, PAIRED, PORTS, PRUNED, Parked, RECEIPTS, RELAYS, REPLIES, SETTLED, STATUSES,
    Step, TO, TOLD, Trusted,
};
use crate::{
    AccountNumber, Acked, Anchor, CertificateKind, Changed, Delivery, Door, Founding, Genesis,
    Header, LinkId, MAX_PAGE, NetworkId, Opened, Packet, Proven, ProvenLow, Relay, Settled,
    StateProof, Status, Welcome, max_packet,
};

pub(crate) fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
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
    keep_anchored(ctx, row, relays, ports)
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
) -> Result<LinkId, Error> {
    let id = next_link(ctx)?;
    keep(ctx, id, &row)?;
    if !relays.is_empty() {
        RELAYS.put(ctx, &id, &relays);
    }
    for role in ports {
        let mut from = PORTS.get(ctx, &role)?.unwrap_or_default();
        from.push(id);
        from.sort();
        from.dedup();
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

fn pin(ctx: &ExecCtx, id: LinkId, row: &LinkRow) {
    let opened = Opened {
        network: row.network,
        peer: row.peer,
        validators: pinned(ctx, &row.trusted.validators),
    };
    OPENED.put(ctx, &id, &opened);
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

fn keep(ctx: &ExecCtx, id: LinkId, row: &LinkRow) -> Result<(), Error> {
    introduction::finish(ctx, row.network)?;
    LINKED.insert(ctx, &(row.name.clone(), id));
    TO.insert(ctx, &(row.network, id));
    LINKS.put(ctx, &id, row);
    pin(ctx, id, row);
    Ok(())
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
    keep(ctx, id, &row)?;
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
    } = admitted(ctx, joining, held, paired)?;
    let id = next_link(ctx)?;
    PAIRED.put(ctx, &pairing, &id);
    keep(ctx, id, &row)?;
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
    let Checked { trusted, header } = light::check(ctx, &row, &header)?;
    let expected = Opened {
        network: home(ctx)?,
        peer: Some(id),
        validators: ours(ctx)?,
    };
    light::opened(&header.root, peer, &expected, &opened)?;
    pair(ctx, row.network, peer, &trusted.validators, id)?;
    row.peer = Some(peer);
    let newer = row
        .header
        .as_ref()
        .is_none_or(|held| header.height > held.height);
    if newer {
        row.trusted = trusted;
        row.header = Some(header);
    }
    LINKS.put(ctx, &id, &row);
    pin(ctx, id, &row);
    Ok(())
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
    LINKS.put(ctx, &id, &row);
    pin(ctx, id, &row);
    Ok(())
}

pub(crate) fn close(ctx: &ExecCtx, id: LinkId) -> Result<(), Error> {
    steward(ctx)?;
    let mut row = link(ctx, id)?;
    let closing_now = !row.closed;
    if closing_now {
        row.closed = true;
        LINKS.put(ctx, &id, &row);
        OPENED.remove(ctx, &id);
    }
    let lowest_owed = OUTBOX.prefix_of(&id).limit(u64::from(MAX_PAGE));
    for (key, packet) in OUTBOX.scan(ctx, lowest_owed)? {
        OUTBOX.remove(ctx, &key);
        let closed = Refusal::new(
            code::WRONG_STATE,
            format!(
                "link {id} to {} closed before packet {}'s ack came back",
                row.name, packet.seq
            ),
        );
        tell(ctx, &packet, Err(closed))?;
        changed(ctx, id, packet.seq, Status::Closed);
    }
    Ok(())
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
    let halos = named(halos)?;
    HALOS.put(ctx, &halos);
    Ok(())
}

pub(crate) fn port(ctx: &ExecCtx, role: String, mut from: Vec<LinkId>) -> Result<(), Error> {
    steward(ctx)?;
    from.sort();
    from.dedup();
    match from.is_empty() {
        true => PORTS.remove(ctx, &role),
        false => PORTS.put(ctx, &role, &from),
    }
    Ok(())
}

fn name_of(ctx: &QueryCtx, account: AccountNumber) -> Result<String, Error> {
    use identity::{Query, Reply};
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    match ctx.query::<Query, Reply>(&identity, &Query::Profile { number: account })? {
        Reply::Profile(Some(profile)) => Ok(profile.name),
        Reply::Profile(None) => Err(not_found(format!("account {account} has no profile"))),
        other => Err(unexpected_reply(&identity, "Profile", &other)),
    }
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
    OUTBOX.put(ctx, &(to, seq), &packet);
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
    LINKS.put(ctx, &to, &row);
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
        let result = proven.settled.result;
        tell(ctx, &packet, result.clone())?;
        changed(ctx, id, seq, Status::Done(result));
    }
    LINKS.put(ctx, &id, &row);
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
    if row.closed {
        return Err(wrong_state(format!(
            "the link to {} is closed and takes no header",
            row.name
        )));
    }
    let Checked {
        trusted,
        header: carried,
    } = light::check(ctx, row, header)?;
    if carried.height != height {
        return Err(invalid(format!(
            "the frame is proven at height {height}, and its header proves height {}",
            carried.height
        )));
    }
    let newer = row
        .header
        .as_ref()
        .is_none_or(|held| carried.height > held.height);
    if newer {
        row.trusted = trusted;
        row.header = Some(carried.clone());
        pin(ctx, id, row);
    }
    Ok(carried.root)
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
    }
    if lowest > 1 {
        LOWS.insert(ctx, &(id, lowest));
    }
    Ok(())
}

pub(crate) fn take_header(ctx: &ExecCtx, id: LinkId, header: Header) -> Result<(), Error> {
    let mut row = open_link(ctx, id)?;
    let Checked { trusted, header } = light::check(ctx, &row, &header)?;
    let held = row.header.as_ref().map(|held| held.height);
    if let Some(held) = held.filter(|held| header.height < *held) {
        return Err(stale(format!(
            "the link to {} holds a header proving height {held}, and this one proves height {}: send a later one",
            row.name, header.height
        )));
    }
    if held != Some(header.height) {
        row.trusted = trusted;
        row.header = Some(header);
        LINKS.put(ctx, &id, &row);
        pin(ctx, id, &row);
    }
    Ok(())
}

fn not_yet(message: impl Into<String>) -> Error {
    Error::new(code::NOT_YET, message)
}

pub(crate) fn deliver(
    ctx: &ExecCtx,
    id: LinkId,
    height: u64,
    header: Option<Header>,
    low: Option<ProvenLow>,
    packets: Vec<Proven>,
) -> Result<(), Error> {
    let mut row = open_link(ctx, id)?;
    let peer = peer_of(id, &row)?;
    if row.header.is_none() && header.is_none() {
        return Err(not_yet(format!(
            "this network holds no header from {} yet: deliver with one, or after a Header lands",
            row.name
        )));
    }
    let root = proving_root(ctx, id, &mut row, height, header.as_ref())?;
    let mut last = None;
    for each in &packets {
        light::proven(id, peer, &root, each)?;
        let seq = each.packet.seq;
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
    for Proven { packet, .. } in packets {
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
                taken.push(packet);
            }
        }
    }
    let name = row.name.clone();
    LINKS.put(ctx, &id, &row);
    for packet in taken {
        take(ctx, id, peer, &name, packet)?;
    }
    Ok(())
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

fn take(ctx: &ExecCtx, id: LinkId, peer: LinkId, name: &str, packet: Packet) -> Result<(), Error> {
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
    let issue = identity::Op::Foreign {
        link: id,
        account: packet.from,
        name: packet.name,
    };
    let asked = ctx.emit_raw(identity, abi::encode(&issue), Wanted::Wanted);
    let parked = Parked {
        key,
        packet: digest,
        step: Step::Issuing {
            port: packet.port,
            op: packet.op,
        },
    };
    REPLIES.put(ctx, &(asked.program, asked.seq), &parked);
    Ok(())
}

pub(crate) fn replied(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    let message = (id.program.clone(), id.seq);
    let Some(Parked { key, packet, step }) = REPLIES.get(ctx, &message)? else {
        return Ok(());
    };
    REPLIES.remove(ctx, &message);
    if !RECEIPTS.has(ctx, &key) {
        return Ok(());
    }
    let peer = peer_of(key.0, &link(ctx, key.0)?)?;
    let settled = |result| settle(ctx, &key, peer, packet, result);
    let output = match outcome {
        Outcome::Applied { output } => output,
        Outcome::Rejected(error) => {
            return settled(Err(::program::kernel::refusal_from(error.clone())));
        }
    };
    let Step::Issuing { port, op } = step else {
        return settled(Ok(output.clone()));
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
        step: Step::Running,
    };
    REPLIES.put(ctx, &(ran.program, ran.seq), &parked);
    Ok(())
}
