//! A link opened from the founding's offer with nobody copying a key or an address: the offered
//! network's public node is asked through egress who speaks for that network and where they meet, and
//! only what its own validators signed opens the link. An attempt that opened none keeps its reason, and
//! another begins as somebody asks for one.
use ::program::kernel::error_from;
use ::program::{Ctx, Error, ExecCtx, QueryCtx, not_found, wrong_state};
use abi::HashKind;
use abi::prove::{Asked, Found, Prove, Proved};
use abi::role::halo::http;
use awaits_role::WorkEnd;
use egress_trait::{Request, WEB};
use pending_trait::Delivery;
use scheduler_role::run_apart;

use super::ends::{Work, at_once, ends, starts};
use super::{keep_anchored, offered_link, open_to, proven, standing, steward, unopened_offer};
use crate::admit::{dialed, hex};
use crate::light;
use crate::state::{INTRODUCTION, LinkRow, REACHING};
use crate::walk::{Sought, Walked, walk};
use crate::{
    Coordinators, LinkId, NetworkId, Op, PROGRAM, Place, Reaching, Relay, Tried, halos_key,
    meeting_key,
};

const PART: &str = "part";
const PROOFS: &str = "proof/";

pub(crate) fn reach(ctx: &ExecCtx, network: NetworkId, origin: String) -> Result<(), Error> {
    steward(ctx)?;
    if open_to(ctx, network)?.is_some() {
        return at_once(ctx);
    }
    unopened_offer(ctx, network)?;
    asking(&origin).check().map_err(error_from)?;
    let newest = REACHING.get(ctx, &network)?.map_or(0, |held| held.attempt);
    let reaching = Reaching {
        origin,
        attempt: newest.saturating_add(1),
        why: None,
    };
    REACHING.put(ctx, &network, &reaching);
    let link = Work::Connection(network);
    let newer = "the link was asked for again";
    ends(ctx, &link, WorkEnd::withdrawn(newer))?;
    starts(ctx, &link)?;
    let first = Op::Seek { network };
    run_apart(ctx, ctx.env().program.clone(), abi::encode(&first));
    Ok(())
}

pub(crate) async fn seek(ctx: &Ctx, network: NetworkId) -> Result<(), Error> {
    let Some(held) = REACHING.get(ctx, &network)? else {
        return Err(not_found(format!(
            "no link to {} is being opened: Reach opens one this network's founding offered, ConnectWith one by that network's address, which LookAgain looks for once more, and To lists an open one",
            hex(&network)
        )));
    };
    let reaching = Reaching {
        attempt: held.attempt.saturating_add(1),
        why: None,
        ..held
    };
    REACHING.put(ctx, &network, &reaching);
    let answered = answered(ctx, network, &reaching).await;
    let newest = REACHING.get(ctx, &network)?.map(|held| held.attempt);
    if newest != Some(reaching.attempt) {
        return Err(wrong_state(
            "the link was opened or asked for again before this try was over",
        ));
    }
    let tried = match answered {
        Ok(answered) => Tried::Linked(opened(ctx, answered)?),
        Err(Error { message: why, .. }) => {
            opened_none(ctx, network, reaching, &why)?;
            Tried::Failed { why }
        }
    };
    ctx.set_return_data(abi::encode(&tried));
    Ok(())
}

fn opened_none(
    ctx: &ExecCtx,
    network: NetworkId,
    reaching: Reaching,
    why: &str,
) -> Result<(), Error> {
    let why = why.to_owned();
    let failed = WorkEnd::failed(why.clone());
    let reaching = Reaching {
        why: Some(why),
        ..reaching
    };
    REACHING.put(ctx, &network, &reaching);
    ends(ctx, &Work::Connection(network), failed)
}

/// An attempt waits in a frame, which new code cancels: nobody takes its answer any more.
pub(crate) fn cut_off(ctx: &ExecCtx) -> Result<(), Error> {
    ctx.blob_release_lines(PROOFS);
    for (network, reaching) in REACHING.scan(ctx, REACHING.prefix_of(&()))? {
        if reaching.why.is_none() {
            let why = "crosspond took new code before the node it asked had answered";
            opened_none(ctx, network, reaching, why)?;
        }
    }
    Ok(())
}

/// Gives up every link still being opened: an answer that comes later finds nothing to open, and
/// nobody can seek one again.
pub(super) fn forget(ctx: &ExecCtx, why: &str) -> Result<(), Error> {
    for (network, _) in REACHING.scan(ctx, REACHING.prefix_of(&()))? {
        give_up(ctx, network, why)?;
    }
    Ok(())
}

pub(super) fn give_up(ctx: &ExecCtx, network: NetworkId, why: &str) -> Result<(), Error> {
    if !REACHING.has(ctx, &network) {
        return Ok(());
    }
    REACHING.remove(ctx, &network);
    ends(ctx, &Work::Connection(network), WorkEnd::failed(why))
}

/// What the offered network's validators signed of it, as its public node answered.
struct Answered {
    row: LinkRow,
    relays: Vec<Relay>,
    ports: Vec<String>,
    meeting: Option<Coordinators>,
    since: u64,
}

async fn answered(ctx: &Ctx, network: NetworkId, reaching: &Reaching) -> Result<Answered, Error> {
    let bodies = format!("{PROOFS}{}/{}/", hex(&network), reaching.attempt);
    let page = async |rows| {
        let told = proved(ctx, &reaching.origin, rows, &bodies).await?;
        Ok((light::proven_height(&told.header)?, told))
    };
    let rows = [halos_key(), meeting_key()].map(Sought::newest).into();
    let Walked { header, found, .. } = walk(rows, page).await?;
    checked(ctx, network, &header, found)
}

fn checked(
    ctx: &QueryCtx,
    network: NetworkId,
    header: &crate::Header,
    found: Vec<Found>,
) -> Result<Answered, Error> {
    let (mut row, _, ports) = offered_link(unopened_offer(ctx, network)?)?;
    let checked = light::check(ctx, &row, header)?;
    let mut relays: Vec<Relay> = Vec::new();
    let mut meeting = None;
    for ((key, place), found) in [(halos_key(), Place::Halos), (meeting_key(), Place::Meeting)]
        .into_iter()
        .zip(found)
    {
        let Found::Written { value, proof } = found else {
            continue;
        };
        light::held(&checked.header.root, &key, &value, &proof, &place)?;
        match place {
            Place::Halos => relays = dialed(proven::read(&place, &value)?)?,
            _ => meeting = Some(proven::read(&place, &value)?),
        }
    }
    if relays.is_empty() {
        return Err(wrong_state(format!(
            "{} names no halo that speaks for it, so there is nobody to link with",
            row.name
        )));
    }
    row.header = Some(checked.header);
    row.trusted = checked.trusted;
    Ok(Answered {
        row,
        relays,
        ports,
        meeting,
        since: checked.time,
    })
}

fn opened(ctx: &ExecCtx, answered: Answered) -> Result<LinkId, Error> {
    let Answered {
        row,
        relays,
        ports,
        meeting,
        since,
    } = answered;
    let link = keep_anchored(ctx, row, relays, ports, since)?;
    if let Some(meeting) = meeting {
        standing::met(ctx, link, meeting)?;
    }
    Ok(link)
}

fn asking(origin: &str) -> http::Head {
    http::Head {
        method: http::Method::Post,
        target: format!("{}/v1/prove", origin.trim_end_matches('/')),
        headers: vec![("content-type".into(), "application/octet-stream".into())],
    }
}

async fn proved(ctx: &Ctx, origin: &str, rows: Vec<Asked>, bodies: &str) -> Result<Proved, Error> {
    let asked = Prove {
        program: PROGRAM.to_owned(),
        rows,
    };
    let body = ctx.blob_put_on(HashKind::Sha256, PART, abi::encode(&asked), bodies)?;
    let request = Request {
        service: WEB.to_owned(),
        head: asking(origin),
        body: vec![body],
        delivery: Delivery::Whole,
    };
    let answer = egress_trait::request(ctx, request).await;
    ctx.blob_release_lines(bodies);
    let http::Response { status, body, .. } = answer?;
    if status != 200 {
        return Err(wrong_state(format!(
            "{origin} refused the proof: HTTP {status}"
        )));
    }
    abi::decode(&body).map_err(error_from)
}

pub(super) fn reached(ctx: &ExecCtx, network: NetworkId) -> Result<(), Error> {
    REACHING.remove(ctx, &network);
    let introduced = INTRODUCTION.get(ctx)?;
    if introduced.is_some_and(|introduced| introduced.invitation.network == network) {
        ctx.delete(INTRODUCTION.key());
    }
    let linked = WorkEnd::done("this network is linked with the one it was to reach");
    ends(ctx, &Work::Connection(network), linked)
}
