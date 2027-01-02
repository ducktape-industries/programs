//! The far end of a link: each stream a linked relay opens, by its meta: letters (`letters`), the
//! formats a relay knows, an older relay's asks answered under the link's lock taken before the
//! first read, or a pairing stream from any relay, answered who this network is, its pairings, one Join
//! crosspond admits or why that is refused.
use abi::prove::Found;
use abi::role::halo::{Lock, StreamId};
use abi::{NetworkId, Refusal, reason};
use crosspond::placed;
use crosspond::walk::Sought;
use crosspond_contract::{LinkId, Op, meeting_key, opened_key, reads_key};
use program::log::Text;
use program::{Ctx, Error, log};

use crate::letters::Message;
use crate::relay::{due_acks, due_deliveries, due_pictures, prove, relays_of};
use crate::wire::{Ask, Meeting, Meta, Paired, Read, Stream, Told};
use crate::{carried, hosted, pairing};

pub(crate) async fn serve(
    ctx: &Ctx,
    stream: StreamId,
    from: &[u8],
    meta: &[u8],
) -> Result<(), Error> {
    let halo = abi::hex(from);
    log!(ctx, "a linked network's halo writes", halo = Text(&halo));
    match abi::decode::<Meta>(meta) {
        Ok(Meta::Link(link)) => served(ctx, stream, from, link).await,
        Ok(Meta::Pairing { network, peer }) => pairings(ctx, stream, from, network, peer).await,
        Ok(Meta::Reads(link)) => reads(ctx, stream, from, link).await,
        Ok(Meta::Message {
            link,
            collects,
            version,
        }) => {
            let message = Message {
                stream: Stream::new(stream),
                link,
                collects,
                version,
            };
            crate::letters::received(ctx, message, from).await
        }
        Ok(Meta::Letters {
            link,
            collects,
            version,
            first,
            more,
        }) => {
            let message = Message {
                stream: Stream::opened_with(stream, &first, more),
                link,
                collects,
                version,
            };
            crate::letters::received(ctx, message, from).await
        }
        Ok(Meta::Versions { link, known }) => {
            crate::letters::versions(ctx, stream, from, link, known).await
        }
        Err(_) => hosted::finish(ctx, stream).await,
    }
}

async fn served(ctx: &Ctx, stream: StreamId, from: &[u8], link: LinkId) -> Result<(), Error> {
    if !names(ctx, link, from)? {
        return hosted::finish(ctx, stream).await;
    }
    crate::letters::knows_none(ctx, link).await?;
    conversation(ctx, stream, link, from).await
}

pub(crate) async fn conversation(
    ctx: &Ctx,
    stream: StreamId,
    link: LinkId,
    from: &[u8],
) -> Result<(), Error> {
    let name = format!("served/{link}").into_bytes();
    if hosted::lock(ctx, name.clone()).await? == Lock::Busy {
        return hosted::finish(ctx, stream).await;
    }
    let mut stream = Stream::new(stream);
    let conversed = match stream.next::<Ask>(ctx).await {
        Ok(Some(first)) => conversed(ctx, &mut stream, link, from, first).await,
        Ok(None) => Ok(()),
        Err(error) => Err(error.into()),
    };
    hosted::unlock(ctx, name).await?;
    conversed?;
    hosted::finish(ctx, stream.id).await
}

async fn conversed(
    ctx: &Ctx,
    stream: &mut Stream,
    link: LinkId,
    from: &[u8],
    first: Ask,
) -> Result<(), Error> {
    let mut asked = first;
    loop {
        if let Ask::Carry { asking } = asked {
            return carried::serve(ctx, stream, link, from, *asking).await;
        }
        let told = answered(ctx, link, asked).await?;
        stream.send(ctx, &told).await?;
        let Some(next) = stream.next::<Ask>(ctx).await? else {
            return Ok(());
        };
        asked = next;
    }
}

async fn reads(ctx: &Ctx, stream: StreamId, from: &[u8], link: LinkId) -> Result<(), Error> {
    if !names(ctx, link, from)? {
        return hosted::finish(ctx, stream).await;
    }
    let stream = Stream::new(stream);
    let read = proven_reads(ctx).await?;
    stream.send(ctx, &Told::Reads(read)).await?;
    hosted::finish(ctx, stream.id).await
}

async fn proven_reads(ctx: &Ctx) -> Result<Option<Read>, Error> {
    let Some(level) = placed::reads(ctx, &hosted::crosspond(ctx)?)? else {
        return Ok(None);
    };
    let row = Sought::holding(reads_key(), abi::encode(&level));
    let mut proof = prove(ctx, vec![row]).await?;
    match proof.found.pop() {
        Some(Found::Written { proof: written, .. }) => Ok(Some(Read {
            height: proof.height,
            header: proof.header,
            level,
            proof: written,
        })),
        _ => Ok(None),
    }
}

async fn proven_meeting(ctx: &Ctx, known: Option<u64>) -> Result<Option<Box<Meeting>>, Error> {
    let Some(meeting) = placed::meeting(ctx, &hosted::crosspond(ctx)?)? else {
        return Ok(None);
    };
    let held_already = known.is_some_and(|known| known >= meeting.sequence);
    if held_already {
        return Ok(None);
    }
    let row = Sought::holding(meeting_key(), abi::encode(&meeting));
    let mut proof = prove(ctx, vec![row]).await?;
    match proof.found.pop() {
        Some(Found::Written { proof: written, .. }) => Ok(Some(Box::new(Meeting {
            height: proof.height,
            header: proof.header,
            meeting,
            proof: written,
        }))),
        _ => Ok(None),
    }
}

pub(crate) fn names(ctx: &Ctx, link: LinkId, from: &[u8]) -> Result<bool, Error> {
    Ok(relays_of(ctx, link)?.iter().any(|relay| relay.key == from))
}

pub(crate) async fn pairings(
    ctx: &Ctx,
    stream: StreamId,
    from: &[u8],
    network: NetworkId,
    peer: LinkId,
) -> Result<(), Error> {
    let name = [b"pairing/".as_slice(), from].concat();
    if hosted::lock(ctx, name.clone()).await? == Lock::Busy {
        return hosted::finish(ctx, stream).await;
    }
    let paired = paired(ctx, Stream::new(stream), from, network, peer).await;
    hosted::unlock(ctx, name).await?;
    paired
}

async fn paired(
    ctx: &Ctx,
    mut stream: Stream,
    from: &[u8],
    network: NetworkId,
    peer: LinkId,
) -> Result<(), Error> {
    while let Some(ask) = stream.next::<Ask>(ctx).await? {
        match ask {
            Ask::Opened { after } => {
                let told = candidates(ctx, from, network, peer, after).await?;
                stream.send(ctx, &told).await?;
            }
            Ask::Join(op) => {
                let landed = joined(ctx, network, peer, *op).await;
                let is_over = landed.is_ok();
                stream.send(ctx, &Told::Landed(landed)).await?;
                if is_over {
                    break;
                }
            }
            Ask::Founded => {
                let founded = pairing::founded(ctx).await.map(Box::new);
                let told = Told::Founded(founded.map_err(program::kernel::refusal_from));
                stream.send(ctx, &told).await?;
            }
            Ask::KeptOut => {
                let kept = pairing::kept_out(ctx, network).await?;
                let told = Told::KeptOut(kept.map(Box::new));
                stream.send(ctx, &told).await?;
            }
            Ask::Changes { after } => {
                let told = Told::Changes(hosted::changes(ctx, after).await?);
                stream.send(ctx, &told).await?;
            }
            Ask::Meeting { known } => {
                let told = Told::Meeting(proven_meeting(ctx, known).await?);
                stream.send(ctx, &told).await?;
            }
            Ask::Link
            | Ask::Outbound
            | Ask::Land(_)
            | Ask::Deliveries { .. }
            | Ask::Acks { .. }
            | Ask::Waiting { .. }
            | Ask::Pictures { .. }
            | Ask::Spoken { .. }
            | Ask::Carry { .. } => break,
        }
    }
    hosted::finish(ctx, stream.id).await
}

async fn joined(ctx: &Ctx, network: NetworkId, peer: LinkId, op: Op) -> Result<(), Refusal> {
    if op.joins() != Some((network, peer)) {
        return Err(Refusal::new(
            reason::UNAUTHORIZED,
            "a pairing stream lands only the Join of the network and link it names",
        ));
    }
    admits(ctx, &op)
        .await
        .map_err(program::kernel::refusal_from)?;
    hosted::land(ctx, &op)
        .await
        .map_err(program::kernel::refusal_from)
}

async fn admits(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let ours = prove(ctx, Vec::new()).await?.header.validators;
    placed::admits(ctx, &crosspond, op.clone(), &ours).map(drop)
}

async fn candidates(
    ctx: &Ctx,
    from: &[u8],
    network: NetworkId,
    peer: LinkId,
    after: Option<[u8; 32]>,
) -> Result<Told, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let (links, next) = placed::paired(ctx, &crosspond, network, peer, after)?;
    let mut paired = Vec::new();
    for link in links {
        if !names(ctx, link, from)? {
            continue;
        }
        if let Some(each) = opened(ctx, link).await? {
            paired.push(each);
        }
    }
    Ok(Told::Opened { paired, next })
}

async fn answered(ctx: &Ctx, link: LinkId, ask: Ask) -> Result<Told, Error> {
    match ask {
        Ask::Link => linked(ctx, link).map(Told::Link),
        Ask::Outbound => owed(ctx, link).map(Told::Outbound),
        Ask::Land(op) => Ok(Told::Landed(landed(ctx, link, *op).await)),
        Ask::Opened { .. } => Ok(Told::Opened {
            paired: Vec::new(),
            next: None,
        }),
        Ask::Join(_) => Ok(Told::Landed(Err(Refusal::new(
            reason::UNAUTHORIZED,
            "a Join lands only on a pairing stream",
        )))),
        Ask::Deliveries { theirs } => {
            let due = due_deliveries(ctx, link, &theirs).await?;
            Ok(Told::Due(due.map(Box::new)))
        }
        Ask::Acks { theirs, still } => {
            let due = due_acks(ctx, link, &theirs, still).await?;
            Ok(Told::Due(due.map(Box::new)))
        }
        Ask::Waiting { after } => {
            let (waiting, next) = placed::waiting(ctx, &hosted::crosspond(ctx)?, link, after)?;
            Ok(Told::Waiting { waiting, next })
        }
        Ask::Pictures { wanted } => {
            let due = due_pictures(ctx, link, wanted).await?;
            Ok(Told::Due(due.map(Box::new)))
        }
        Ask::Spoken { role } => carried::spoken(ctx, &role).await,
        Ask::Carry { .. } => Ok(Told::Carrying(Err(Refusal::new(
            reason::UNAUTHORIZED,
            "a request is served as the first ask of its stream that is a Carry",
        )))),
        Ask::Changes { after } => hosted::changes(ctx, after).await.map(Told::Changes),
        Ask::Meeting { known } => proven_meeting(ctx, known).await.map(Told::Meeting),
        Ask::Founded => {
            let founded = pairing::founded(ctx).await.map(Box::new);
            Ok(Told::Founded(
                founded.map_err(program::kernel::refusal_from),
            ))
        }
        Ask::KeptOut => Ok(Told::KeptOut(None)),
    }
}

fn linked(ctx: &Ctx, link: LinkId) -> Result<Option<crosspond_contract::Link>, Error> {
    placed::link(ctx, &hosted::crosspond(ctx)?, link)
}

fn owed(ctx: &Ctx, link: LinkId) -> Result<Vec<u64>, Error> {
    let (packets, _) = placed::outbound(ctx, &hosted::crosspond(ctx)?, link, 0, None)?;
    Ok(packets.iter().map(|packet| packet.seq).collect())
}

async fn opened(ctx: &Ctx, link: LinkId) -> Result<Option<Paired>, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    if let Some(written) = placed::written_at(ctx, &crosspond, &opened_key(link))? {
        let _ = hosted::proves_from(ctx, written).await;
    }
    let Some(row) = placed::opened(ctx, &crosspond, link)? else {
        return Ok(None);
    };
    let opened = Sought::holding(opened_key(link), abi::encode(&row));
    let mut proof = prove(ctx, vec![opened]).await?;
    match proof.found.pop() {
        Some(Found::Written { proof: written, .. }) => Ok(Some(Paired {
            link,
            header: proof.header,
            proof: written,
        })),
        _ => Ok(None),
    }
}

pub(crate) const UNLANDABLE: &str = "a linked network lands only its own headers, rows, deliveries, pictures, acks, standing, reads, meetings, halos and closing, what it speaks and the records asked of it, and nothing else";

pub fn landable(op: &Op, link: LinkId) -> bool {
    match op {
        Op::Rows { link: to, .. }
        | Op::Header { link: to, .. }
        | Op::DeliverPictures { link: to, .. }
        | Op::DeliverProven { link: to, .. }
        | Op::DeliverCarded { link: to, .. }
        | Op::Acked { link: to, .. }
        | Op::PeerReads { link: to, .. }
        | Op::Heard { link: to, .. }
        | Op::Meets { link: to, .. }
        | Op::Recorded { link: to, .. }
        | Op::Reported { link: to, .. }
        | Op::Stands { link: to, .. }
        | Op::Closed { link: to, .. } => *to == link,
        Op::Open { .. }
        | Op::OpenLike { .. }
        | Op::ServeRows { .. }
        | Op::Repin { .. }
        | Op::Close { .. }
        | Op::CloseAll
        | Op::Decide { .. }
        | Op::Port { .. }
        | Op::Hold { .. }
        | Op::Send { .. }
        | Op::SendFor { .. }
        | Op::Relays { .. }
        | Op::Join { .. }
        | Op::JoinFounded { .. }
        | Op::Door { .. }
        | Op::OpenDoor { .. }
        | Op::Confirm { .. }
        | Op::Halos { .. }
        | Op::Genesis { .. }
        | Op::Link { .. }
        | Op::Reach { .. }
        | Op::Seek { .. }
        | Op::Introduce { .. }
        | Op::Connect { .. }
        | Op::DiscoveryFailed { .. }
        | Op::Discovered { .. }
        | Op::SendAbout { .. }
        | Op::Run { .. }
        | Op::Ended { .. }
        | Op::Spoken { .. }
        | Op::Offer { .. }
        | Op::Withdraw { .. }
        | Op::Request { .. }
        | Op::Claim { .. }
        | Op::Serve { .. }
        | Op::Received { .. }
        | Op::Failed { .. }
        | Op::Cancel { .. }
        | Op::Said { .. }
        | Op::Unspoken { .. }
        | Op::Period { .. }
        | Op::Meet
        | Op::CarryOn
        | Op::Letters { .. }
        | Op::Written { .. }
        | Op::Learn { .. }
        | Op::Unrecorded { .. }
        | Op::Stand { .. }
        | Op::Stuck { .. }
        | Op::End { .. }
        | Op::Unpaired { .. }
        | Op::BringCard { .. }
        | Op::BringCards { .. }
        | Op::Later { .. }
        | Op::Settle { .. }
        | Op::Watch { .. }
        | Op::Wrote { .. }
        | Op::Told { .. }
        | Op::SetDoor { .. }
        | Op::ConnectWith { .. }
        | Op::Accept { .. }
        | Op::Refuse { .. }
        | Op::AskToJoin { .. }
        | Op::Founded { .. }
        | Op::Declined { .. }
        | Op::Unreached { .. }
        | Op::Decline { .. }
        | Op::AskOwners { .. }
        | Op::Voted { .. }
        | Op::LookAgain { .. } => false,
    }
}

async fn landed(ctx: &Ctx, link: LinkId, op: Op) -> Result<(), Refusal> {
    if !landable(&op, link) {
        return Err(Refusal::new(reason::UNAUTHORIZED, UNLANDABLE));
    }
    hosted::submit(ctx, &op)
        .await
        .map_err(program::kernel::refusal_from)
}
