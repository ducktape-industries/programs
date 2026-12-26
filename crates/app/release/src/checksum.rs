//! The checksum of a release: issued as this network publishes one, sent with it to each network that
//! reads one, and worked out again for one that arrives (README).
use ::program::{Error, ExecCtx, QueryCtx, invalid, unexpected_reply};
use crosspond_contract::LinkId;
use release_protocol::{Arrival, Checksum, Op as Told, Released};

use crate::BlobId;
use crate::rules::{PAGE, of_valset};
use crate::state::{CHECKSUMS, ISSUED_CHECKSUMS};

pub(crate) fn issue(ctx: &ExecCtx, released: &Released) -> Result<(), Error> {
    let Some(network) = this_network(ctx)? else {
        return Ok(());
    };
    let validators = of_valset(ctx, valset_contract::ask::Validators)?;
    let checksum = Checksum::of(released, &network, validators);
    ISSUED_CHECKSUMS.put(ctx, &(released.channel.clone(), released.n), &checksum);
    keep_as_this_networks(ctx, &checksum);
    Ok(())
}

pub(crate) fn told(ctx: &QueryCtx, link: LinkId, released: &Released) -> Result<Told, Error> {
    let plain = Told::Released(released.clone());
    let Some(issued) = ISSUED_CHECKSUMS.get(ctx, &(released.channel.clone(), released.n))? else {
        return Ok(plain);
    };
    let with_checksum = Told::ReleasedWithChecksum {
        released: released.clone(),
        validators: issued.validators,
        checksum: issued.sum,
    };
    Ok(match protocol::can_say(ctx, link, &with_checksum)? {
        true => with_checksum,
        false => plain,
    })
}

pub(crate) fn matching(
    ctx: &QueryCtx,
    link: LinkId,
    released: &Released,
    validators: Vec<Vec<u8>>,
    sent: [u8; 32],
) -> Result<Checksum, Error> {
    let network = linked_network(ctx, link)?;
    let worked_out = Checksum::of(released, &network, validators);
    if worked_out.sum == sent {
        return Ok(worked_out);
    }
    Err(invalid(format!(
        "release {} of {} is discarded: it came with checksum {}, and what arrived from {network} makes {}",
        released.n,
        released.channel,
        abi::hex(&sent),
        abi::hex(&worked_out.sum)
    )))
}

pub(crate) fn keep_if_taken(ctx: &ExecCtx, checksum: &Checksum, taken: Arrival) {
    match taken {
        Arrival::Announced | Arrival::AlreadyHave => keep_where_none_is(ctx, checksum),
        Arrival::NotSource | Arrival::NotRunning => {}
    }
}

fn keep_as_this_networks(ctx: &ExecCtx, issued: &Checksum) {
    for file in &issued.files {
        CHECKSUMS.put(ctx, &abi::encode(file), issued);
    }
}

fn keep_where_none_is(ctx: &ExecCtx, arrived: &Checksum) {
    let keys = arrived.files.iter().map(abi::encode);
    for key in keys.filter(|key| !CHECKSUMS.has(ctx, key)) {
        CHECKSUMS.put(ctx, &key, arrived);
    }
}

pub(crate) fn texts(ctx: &QueryCtx, codes: Vec<BlobId>) -> Result<Vec<Option<String>>, Error> {
    if codes.len() as u64 > PAGE {
        return Err(invalid(format!(
            "ask for at most {PAGE} codes at once, not {}",
            codes.len()
        )));
    }
    codes
        .iter()
        .map(|code| {
            let kept = CHECKSUMS.get(ctx, &abi::encode(code))?;
            Ok(kept.map(|checksum| checksum.text()))
        })
        .collect()
}

fn this_network(ctx: &QueryCtx) -> Result<Option<String>, Error> {
    use crosspond_contract::{Query, Reply};
    let crosspond = ctx.env().role(abi::role::CROSSPOND)?.clone();
    let genesis = match ctx.query::<Query, Reply>(&crosspond, &Query::Genesis)? {
        Reply::Genesis(genesis) => genesis,
        other => return Err(unexpected_reply(&crosspond, "Genesis", &other)),
    };
    let home = match ctx.query::<Query, Reply>(&crosspond, &Query::Home)? {
        Reply::Home(home) => home,
        other => return Err(unexpected_reply(&crosspond, "Home", &other)),
    };
    Ok(genesis.and_then(|genesis| label(&genesis.name, &home)))
}

fn linked_network(ctx: &QueryCtx, link: LinkId) -> Result<String, Error> {
    use crosspond_contract::{Query, Reply};
    let crosspond = ctx.env().role(abi::role::CROSSPOND)?.clone();
    let row = match ctx.query::<Query, Reply>(&crosspond, &Query::Link { link })? {
        Reply::Link(row) => row,
        other => return Err(unexpected_reply(&crosspond, "Link", &other)),
    };
    row.and_then(|row| label(&row.name, &row.network))
        .ok_or_else(|| {
            invalid(format!(
                "link {link} names no network a checksum could be of"
            ))
        })
}

fn label(name: &str, network: &[u8]) -> Option<String> {
    Some(ducklink::ChainId::of(name, network)?.authority())
}
