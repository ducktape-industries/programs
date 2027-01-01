//! How the two ends of a link come to know each other, over a stream any relay of one network opens to a
//! relay of the other. A network looked for by its address proves who it is; a link whose other end is
//! not known is confirmed by the one that stands there for it, or joins there; one whose join waits for
//! an answer looks for it again an epoch, and is told a no by the row that keeps it out.
use abi::prove::{Changes, Found};
use abi::{NetworkId, hex};
use crosspond::Genesis;
use crosspond::placed;
use crosspond::walk::Sought;
use crosspond_contract::connect::answers;
use crosspond_contract::{
    Asks, Beginning, Connecting, Header, LONGEST_WHY, Link, LinkId, Op, Relay, Stage, StateProof,
    asks_key, halos_key, opened_key, refused_key,
};
use program::awaiting::all;
use program::{Ctx, Error, code};

use crate::relay::{
    Proof, Run, Trusting, Went, catch_up, our_link, prove, reach, reach_one, seated,
};
use crate::wire::{Ask, Failed, KeptOut, Meta, Paired, Stream, Theirs, Told};
use crate::{hosted, letters};

/// How many blocks a network is looked for that gives no answer. A computer this one was just told of is
/// reached only once the two have met at a coordinator, and a network just founded proves itself a few
/// closes later.
const LOOKS_FOR: u64 = 60;

/// Why a look found no network: as it may still end otherwise, or for good.
enum Unfound {
    Yet(Error),
    AtAll(Error),
}

impl From<Failed> for Unfound {
    fn from(failed: Failed) -> Unfound {
        match failed {
            Failed::Away(error) => Unfound::AtAll(error),
            Failed::Ours(error) | Failed::Theirs(error) => Unfound::Yet(error),
        }
    }
}

impl From<Theirs> for Unfound {
    fn from(Theirs(error): Theirs) -> Unfound {
        Unfound::Yet(error)
    }
}

impl From<Error> for Unfound {
    fn from(error: Error) -> Unfound {
        Unfound::Yet(error)
    }
}

/// Looks for each network this one connects with by its address.
pub(crate) async fn find(ctx: &Ctx) -> Result<(), Error> {
    if !hosted::named(ctx).await? {
        return Ok(());
    }
    let connecting = placed::connecting(ctx, &hosted::crosspond(ctx)?)?;
    let sought = (connecting.into_iter()).filter(|(_, held)| held.stage == Stage::Finding);
    let looks = sought.map(|(network, held)| -> Run { Box::pin(look(ctx, network, held)) });
    all(looks.collect::<Vec<Run>>()).await.into_iter().collect()
}

async fn look(ctx: &Ctx, network: NetworkId, held: Connecting) -> Result<(), Error> {
    let name = format!("finding/{}", hex(&network));
    let looks = async {
        let Err(unfound) = found(ctx, network, &held).await else {
            return Ok(());
        };
        let now = placed::connecting_with(ctx, &hosted::crosspond(ctx)?, network)?;
        let is_this_try =
            now.is_some_and(|now| now.attempt == held.attempt && now.stage == Stage::Finding);
        if !is_this_try {
            return Ok(());
        }
        let goes_on = ctx.env().height < held.since.saturating_add(LOOKS_FOR);
        let mut why = match unfound {
            Unfound::Yet(error) if goes_on => return Err(hosted::not_yet(error.message)),
            Unfound::Yet(error) | Unfound::AtAll(error) => error.message,
        };
        why.truncate(why.floor_char_boundary(LONGEST_WHY));
        let unreached = Op::Unreached {
            network,
            attempt: held.attempt,
            why,
        };
        hosted::submit(ctx, &unreached).await
    };
    hosted::alone(ctx, &name, looks).await
}

async fn found(ctx: &Ctx, network: NetworkId, held: &Connecting) -> Result<(), Unfound> {
    let nobody_yet = Meta::Pairing {
        network: placed::home(ctx, &hosted::crosspond(ctx)?)?,
        peer: LinkId::default(),
    };
    let meets_others = !held.meeting.list.is_empty();
    let mut there = reach_one(ctx, &nobody_yet, &held.relays, meets_others).await?;
    there.send(ctx, &Ask::Founded).await?;
    let founded = match there.next(ctx).await {
        Ok(Some(Told::Founded(Ok(founded)))) => *founded,
        Ok(Some(Told::Founded(Err(refused)))) => {
            return Err(Unfound::Yet(program::kernel::error_from(refused)));
        }
        Ok(_) | Err(Theirs(_)) => {
            return Err(Unfound::Yet(program::wrong_state(
                "its computer answered in no way this one reads: its Crosspond is most likely older and has to be updated first",
            )));
        }
    };
    let is_it = matches!(&founded, Op::Founded { network: told, .. } if *told == network);
    if !is_it {
        return Err(Unfound::AtAll(program::wrong_state(
            "the computer at that address speaks for another network",
        )));
    }
    hosted::land(ctx, &founded).await?;
    Ok(there.finish(ctx).await?)
}

/// This network as it proves itself to one that knows its address.
pub(crate) async fn founded(ctx: &Ctx) -> Result<Op, Error> {
    let network = placed::home(ctx, &hosted::crosspond(ctx)?)?;
    let introduced = introduced(ctx, Vec::new()).await?;
    let beginning = introduced.beginning();
    let Introduced {
        name,
        time,
        links,
        header,
        halos,
        halos_proof,
        ..
    } = introduced;
    Ok(Op::Founded {
        network,
        name,
        genesis: time,
        beginning,
        links,
        header,
        halos,
        halos_proof,
    })
}

/// The row that keeps a network out, proven to it; none where this network does not, or no close holds
/// it yet.
pub(crate) async fn kept_out(ctx: &Ctx, network: NetworkId) -> Result<Option<KeptOut>, Error> {
    let key = refused_key(&network);
    let Some(refused) = placed::row(ctx, &hosted::crosspond(ctx)?, key.clone())? else {
        return Ok(None);
    };
    let mut proof = prove(ctx, vec![Sought::holding(key, refused.clone())]).await?;
    Ok(match proof.found.pop() {
        Some(Found::Written { proof: written, .. }) => Some(KeptOut {
            header: proof.header,
            refused,
            proof: written,
        }),
        _ => None,
    })
}

pub(crate) async fn confirm(
    ctx: &Ctx,
    link: LinkId,
    ours: &Link,
    relays: &[Relay],
) -> Result<Went, Failed> {
    let crosspond = hosted::crosspond(ctx)?;
    let ended = ours.closed && !placed::untold(ctx, &crosspond, link)?;
    if ended {
        return Ok(Went::Ended);
    }
    let pairing = Meta::Pairing {
        network: placed::home(ctx, &crosspond)?,
        peer: link,
    };
    let mut there = reached(ctx, link, &pairing, relays).await?;
    let settled = match pairings(ctx, &mut there).await {
        Ok(paired) if paired.is_empty() && ours.closed => {
            let landed = hosted::land(ctx, &Op::Unpaired { link }).await;
            landed.map(|()| Went::Said).map_err(Failed::from)
        }
        Ok(paired) if paired.is_empty() => {
            joins(ctx, &mut there, link, ours.network, &pairing, relays).await
        }
        Ok(paired) => confirmed(ctx, &mut there, link, paired).await,
        Err(error) => Err(error.into()),
    };
    let finished = there.finish(ctx).await;
    let went = settled?;
    finished?;
    Ok(went)
}

async fn reached(
    ctx: &Ctx,
    link: LinkId,
    pairing: &Meta,
    relays: &[Relay],
) -> Result<Stream, Failed> {
    let unnamed = "the linked network names no relay, and pairing opens a stream to one";
    let there = reach(ctx, link, pairing, relays).await?;
    Ok(there.ok_or_else(|| program::wrong_state(unnamed))?)
}

async fn pairings(ctx: &Ctx, there: &mut Stream) -> Result<Vec<Paired>, Theirs> {
    let mut found = Vec::new();
    let mut after = None;
    loop {
        let Told::Opened { paired, next } = there.ask(ctx, &Ask::Opened { after }).await? else {
            let another = "the relay answered Opened with another";
            return Err(Theirs(program::wrong_state(another)));
        };
        found.extend(paired);
        match next {
            Some(next) => after = Some(next),
            None => return Ok(found),
        }
    }
}

/// Why a chain refused what passed between the ends as they pair: the other end's to put right, unless
/// a few blocks do. A network that just joined two links holds its own before a close of it proves it.
fn refused(why: Error) -> Failed {
    let passes = why.code == code::ALREADY_EXISTS || letters::may_pass(&why);
    match passes {
        true => Failed::Ours(why),
        false => Failed::Theirs(why),
    }
}

/// Confirms a link with each end that stands there for it. One that pinned validators this network has
/// replaced since is joined again under the ones it has now, and a later look confirms it.
async fn confirmed(
    ctx: &Ctx,
    there: &mut Stream,
    link: LinkId,
    paired: Vec<Paired>,
) -> Result<Went, Failed> {
    for Paired {
        link: peer,
        header,
        proof,
    } in paired
    {
        trusts(ctx, there, link, &header).await?;
        let confirm = Op::Confirm {
            link,
            peer,
            header,
            opened: proof,
        };
        let Err(why) = hosted::land(ctx, &confirm).await else {
            continue;
        };
        let refused = refused(why);
        let may_be_our_end = matches!(refused, Failed::Theirs(_));
        let joined_anew = may_be_our_end && matches!(join(ctx, there, link).await, Ok(Went::Said));
        if !joined_anew {
            return Err(refused);
        }
    }
    Ok(Went::Said)
}

/// Carries what this end trusts on to the validators the other end's header names.
async fn trusts(
    ctx: &Ctx,
    there: &mut Stream,
    link: LinkId,
    header: &Header,
) -> Result<(), Failed> {
    let ours = our_link(ctx, link)?;
    let mut trusting = Trusting {
        epoch: ours.trusted,
        validators: seated(&ours.validators),
    };
    if seated(&header.validators) == trusting.validators {
        return Ok(());
    }
    let page = async |there: &mut Stream, after: Option<u64>| match there
        .ask(ctx, &Ask::Changes { after })
        .await?
    {
        Told::Changes(changes) => Ok(changes),
        _ => Err(program::wrong_state(
            "the relay answered Changes with another",
        )),
    };
    let land = async |_: &mut Stream, header| {
        let header = Op::Header { link, header };
        hosted::land(ctx, &header).await
    };
    let caught_up = catch_up(there, &mut trusting, page, land).await;
    caught_up.map_err(Failed::Theirs)
}

/// What this network proves of itself to one that knows no more of it than its id, or the validators
/// its address or an earlier join named.
struct Introduced {
    name: String,
    time: u64,
    epoch_length: u64,
    beginning: Option<Beginning>,
    links: Vec<Header>,
    header: Header,
    halos: Vec<Relay>,
    halos_proof: StateProof,
    /// The proof of each row it was asked to prove beside, in their order.
    rows: Vec<StateProof>,
}

impl Introduced {
    /// A network whose id is older than a beginning names no validators in one.
    fn beginning(&self) -> Beginning {
        self.beginning.clone().unwrap_or(Beginning {
            version: 0,
            epoch_length: self.epoch_length,
            validators: Vec::new(),
        })
    }
}

async fn introduced(ctx: &Ctx, rows: Vec<Sought>) -> Result<Introduced, Error> {
    let crosspond = hosted::crosspond(ctx)?;
    let Some(Genesis {
        name,
        time,
        epoch_length,
    }) = placed::genesis(ctx, &crosspond)?
    else {
        return Err(program::wrong_state(
            "crosspond holds no Genesis: its steward sends Genesis { time, epoch_length } once",
        ));
    };
    let Some(epoch_length) = epoch_length else {
        return Err(program::wrong_state(
            "Genesis holds no epoch length: its steward sends Genesis { time, epoch_length }",
        ));
    };
    let halos = placed::halos(ctx, &crosspond)?;
    if halos.is_empty() {
        return Err(program::wrong_state(
            "this network names no Halos, and a network connects naming the halos that relay it",
        ));
    }
    let named = Sought::holding(halos_key(), abi::encode(&halos));
    let named = match rows.is_empty() {
        true => named,
        false => named.beside(),
    };
    let rows = rows.into_iter().chain([named]).collect();
    let Proof { header, found, .. } = prove(ctx, rows).await?;
    let proofs = found.into_iter().map(|found| match found {
        Found::Written { proof, .. } => Some(proof),
        Found::Absent | Found::Before(_) | Found::Unheld => None,
    });
    let mut proofs: Vec<StateProof> = proofs.collect::<Option<_>>().unwrap_or_default();
    let Some(halos_proof) = proofs.pop() else {
        return Err(program::wrong_state(
            "the newest close holds not yet what this network proves of itself; the next head tries again",
        ));
    };
    let beginning = placed::beginning(ctx, &crosspond)?;
    let links = match &beginning {
        Some(beginning) => led(ctx, &name, beginning, &header).await?,
        None => Vec::new(),
    };
    Ok(Introduced {
        name,
        time,
        epoch_length,
        beginning,
        links,
        header,
        halos,
        halos_proof,
        rows: proofs,
    })
}

async fn led(
    ctx: &Ctx,
    name: &str,
    beginning: &Beginning,
    header: &Header,
) -> Result<Vec<Header>, Error> {
    let mut links = Vec::new();
    if placed::leads(ctx, name, beginning, header) {
        return Ok(links);
    }
    let mut trusting = Trusting {
        epoch: 0,
        validators: seated(&beginning.validators),
    };
    let page = async |_: &mut Vec<Header>, after: Option<u64>| -> Result<Changes, Error> {
        hosted::changes(ctx, after).await
    };
    let land = async |links: &mut Vec<Header>, header| {
        links.push(header);
        Ok(())
    };
    catch_up(&mut links, &mut trusting, page, land).await?;
    Ok(links)
}

fn opened(ctx: &Ctx, link: LinkId) -> Result<Sought, Error> {
    let opened = placed::opened(ctx, &hosted::crosspond(ctx)?, link)?;
    let Some(opened) = opened else {
        let unheld = format!("link {link} holds no Opened row");
        return Err(program::wrong_state(unheld));
    };
    Ok(Sought::holding(opened_key(link), abi::encode(&opened)))
}

/// Joins on the stream the other end is answering on, since its relay serves one such stream of a halo at a
/// time and finishes another unread. A second is opened only where that end let go of the first as it read
/// a join that asks, which one built before those does.
async fn joins(
    ctx: &Ctx,
    there: &mut Stream,
    link: LinkId,
    network: NetworkId,
    pairing: &Meta,
    relays: &[Relay],
) -> Result<Went, Failed> {
    let Some(asks) = placed::asks(ctx, &hosted::crosspond(ctx)?, network)? else {
        return join(ctx, there, link).await;
    };
    if let Some(went) = asked(ctx, there, link, network, asks).await? {
        return Ok(went);
    }
    *there = reached(ctx, link, pairing, relays).await?;
    join(ctx, there, link).await
}

/// Joins as a network that says what it asks for, as one does that connects by an address. None where the
/// other end reads no such join.
async fn asked(
    ctx: &Ctx,
    there: &mut Stream,
    link: LinkId,
    network: NetworkId,
    asks: Asks,
) -> Result<Option<Went>, Failed> {
    let crosspond = hosted::crosspond(ctx)?;
    let row = Sought::holding(asks_key(&network), abi::encode(&asks));
    let mut introduced = introduced(ctx, vec![opened(ctx, link)?, row]).await?;
    let beginning = introduced.beginning();
    let (Some(asks_proof), Some(opened)) = (introduced.rows.pop(), introduced.rows.pop()) else {
        return Err(
            program::wrong_state("the proof answers other rows than the ones asked").into(),
        );
    };
    let join = Op::AskToJoin {
        network: placed::home(ctx, &crosspond)?,
        name: introduced.name,
        genesis: introduced.time,
        beginning,
        links: introduced.links,
        header: introduced.header,
        peer: link,
        opened,
        halos: introduced.halos,
        halos_proof: introduced.halos_proof,
        asks,
        asks_proof,
    };
    match said(ctx, there, join).await {
        Ok(Some(landed)) => answered(ctx, there, link, landed).await.map(Some),
        Ok(None) | Err(Theirs(_)) => Ok(None),
    }
}

async fn join(ctx: &Ctx, there: &mut Stream, link: LinkId) -> Result<Went, Failed> {
    let network = placed::home(ctx, &hosted::crosspond(ctx)?)?;
    let Introduced {
        name,
        time,
        epoch_length,
        beginning,
        links,
        header,
        halos,
        halos_proof,
        mut rows,
    } = introduced(ctx, vec![opened(ctx, link)?]).await?;
    let Some(opened) = rows.pop() else {
        return Err(
            program::wrong_state("the proof answers other rows than the ones asked").into(),
        );
    };
    let join = match beginning {
        None => Op::Join {
            network,
            name,
            genesis: time,
            epoch_length,
            header,
            peer: link,
            opened,
            halos,
            halos_proof,
        },
        Some(beginning) => Op::JoinFounded {
            links,
            network,
            name,
            genesis: time,
            beginning,
            header,
            peer: link,
            opened,
            halos,
            halos_proof,
        },
    };
    let unanswered = unanswered(&join);
    match said(ctx, there, join).await? {
        Some(landed) => answered(ctx, there, link, landed).await,
        None => Err(Failed::Theirs(program::wrong_state(unanswered))),
    }
}

/// What came of a join, none where the relay there ended the stream without a word.
async fn said(
    ctx: &Ctx,
    there: &mut Stream,
    join: Op,
) -> Result<Option<Result<(), Error>>, Theirs> {
    there.send(ctx, &Ask::Join(Box::new(join))).await?;
    match there.next(ctx).await? {
        Some(Told::Landed(landed)) => Ok(Some(landed.map_err(program::kernel::error_from))),
        Some(_) => Err(Theirs(program::wrong_state(
            "the relay answered Join with another",
        ))),
        None => Ok(None),
    }
}

async fn answered(
    ctx: &Ctx,
    there: &mut Stream,
    link: LinkId,
    landed: Result<(), Error>,
) -> Result<Went, Failed> {
    let Err(why) = landed else {
        return Ok(Went::Said);
    };
    match why.code.as_str() {
        answers::WAITS => Ok(Went::Waits(answers::IS_ASKED.to_owned())),
        answers::SHUT => Ok(Went::Waits(answers::IS_SHUT.to_owned())),
        answers::REFUSED => told_no(ctx, there, link, why.message).await,
        _ => Err(refused(why)),
    }
}

/// The other network keeps this one out: the row that does ends the link here.
async fn told_no(ctx: &Ctx, there: &mut Stream, link: LinkId, why: String) -> Result<Went, Failed> {
    let Told::KeptOut(Some(kept)) = there.ask(ctx, &Ask::KeptOut).await? else {
        return Ok(Went::Waits(why));
    };
    let KeptOut {
        header,
        refused,
        proof,
    } = *kept;
    trusts(ctx, there, link, &header).await?;
    let declined = Op::Declined {
        link,
        header,
        refused,
        proof,
    };
    let landed = hosted::land(ctx, &declined).await;
    landed.map(|()| Went::Ended).map_err(Failed::Theirs)
}

/// A relay answers every join it can read, so one that ends the stream without a word most likely
/// runs a build from before that way of joining.
pub fn unanswered(join: &Op) -> &'static str {
    match join {
        Op::JoinFounded { .. } => {
            "the other network's relay closed the stream as it read how this network joins. Where every try ends so, that network's crosspond is older than this one's, and the two link by themselves once it has updated"
        }
        _ => "the other network's relay closed the stream",
    }
}
