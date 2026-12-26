//! The logos of linked networks: this network's logo told to each one's profile and theirs taken,
//! over the `crosspond/profile` role, which this program takes from every link, each picture's bytes
//! asked for once and held here.
use ::program::{
    AccountNumber, Error, ExecCtx, ProgramId, QueryCtx, Reply as Wanted, invalid, not_found,
    unauthorized, unexpected_reply,
};
use crosspond_contract::Carrying;
use profile_protocol::{Answer, Entry as Shown, Value as Told};
use protocol::{Peer, Protocol};

use crate::state::{ENTRIES, LINKED, LOGO_REVISION, TOLD};
use crate::{
    BlobId, Bytes, Carried, Delivery, LARGEST_LOGO, LOGO, LinkId, LinkedLogo, Op, Picture, Value,
};

pub(crate) const PORT: &str = <profile_protocol::Op as Protocol>::ROLE;

/// A logo as it is told: its revision and the picture, none for none.
struct Logo {
    revision: u64,
    picture: Option<Picture>,
}

impl Logo {
    fn read(entry: Shown) -> Result<Logo, Error> {
        let picture = match entry.value {
            None => None,
            Some(Told::Blob(picture)) if picture.media.starts_with("image/") => {
                crosses(&picture.blob)?;
                fits(picture.len)?;
                Some(picture)
            }
            Some(Told::Blob(other)) => {
                return Err(invalid(format!(
                    "a logo is an image, not {:?}",
                    other.media
                )));
            }
            Some(Told::Text(_)) => return Err(invalid("a logo is an image, not a text")),
        };
        Ok(Logo {
            revision: entry.revision,
            picture,
        })
    }

    fn entry(&self) -> Shown {
        Shown {
            name: LOGO.to_owned(),
            revision: self.revision,
            value: self.picture.clone().map(Told::Blob),
        }
    }
}

pub(crate) fn logo_changed(ctx: &ExecCtx) -> Result<(), Error> {
    let revision = LOGO_REVISION.get(ctx)?.unwrap_or_default();
    LOGO_REVISION.put(ctx, &(revision + 1));
    exchange(ctx, None).map(drop)
}

pub(crate) fn exchange(ctx: &ExecCtx, after: Option<LinkId>) -> Result<Vec<LinkId>, Error> {
    let (links, next) = links(ctx, after)?;
    let mut unconfirmed = Vec::new();
    for link in links {
        if !exchange_with(ctx, link)? {
            unconfirmed.push(link);
        }
    }
    if next.is_some() {
        book(ctx, &Op::Exchange { after: next })?;
    }
    Ok(unconfirmed)
}

fn exchange_with(ctx: &ExecCtx, link: LinkId) -> Result<bool, Error> {
    let confirmed = tell(ctx, link)?;
    ask_again(ctx, link)?;
    Ok(confirmed)
}

pub(crate) fn linked(ctx: &ExecCtx, link: Option<LinkId>) -> Result<(), Error> {
    from_crosspond(ctx)?;
    match link {
        Some(link) => exchange_with(ctx, link).map(drop),
        None => exchange(ctx, None).map(drop),
    }
}

pub(crate) fn told(ctx: &ExecCtx, peer: &Peer, theirs: Shown) -> Result<Shown, Error> {
    if !peer.speaks_for_its_network {
        return Err(unauthorized(format!(
            "link {} tells its profile only through the program filling {PORT} there, not by a plain Send from its account {}",
            peer.link, peer.account
        )));
    }
    if theirs.name != LOGO {
        return Ok(Shown::untaken(theirs.name));
    }
    learn(ctx, peer.link, Logo::read(theirs)?)?;
    ask_again(ctx, peer.link)?;
    let ours = shown_here(ctx)?;
    offer(ctx, peer.link, &ours, true)?;
    Ok(ours.entry())
}

pub(crate) fn answered(
    ctx: &ExecCtx,
    link: LinkId,
    revision: u64,
    delivery: Delivery,
) -> Result<(), Error> {
    from_crosspond(ctx)?;
    let Some(told) = TOLD
        .get(ctx, &link)?
        .filter(|told| told.revision == revision)
    else {
        return learn_answer(ctx, link, delivery);
    };
    let refused_and_never_taken = delivery.result.is_err() && !told.taken;
    if refused_and_never_taken {
        withdraw(ctx, link, told.offered)?;
        TOLD.remove(ctx, &link);
        return Ok(());
    }
    TOLD.put(
        ctx,
        &link,
        &crate::state::Told {
            taken: true,
            ..told
        },
    );
    learn_answer(ctx, link, delivery)
}

pub(crate) fn carried(
    ctx: &ExecCtx,
    link: LinkId,
    revision: u64,
    carried: Carried,
) -> Result<(), Error> {
    from_crosspond(ctx)?;
    let Some(mut logo) = LINKED.get(ctx, &link)? else {
        return Ok(());
    };
    let awaited = logo.revision == revision && logo.bytes == Bytes::Asked;
    if !awaited {
        return Ok(());
    }
    match carried.state {
        Carrying::Received => {
            ctx.blob_hold_on(carried.blob, picture_line(link))?;
            logo.shown = logo.told.clone();
            logo.bytes = Bytes::Here;
        }
        Carrying::Failed { why } => logo.bytes = Bytes::Failed { why },
        Carrying::Open | Carrying::Claimed { .. } | Carrying::Cancelled => return Ok(()),
    }
    LINKED.put(ctx, &link, &logo);
    Ok(())
}

pub(crate) fn logos(
    ctx: &QueryCtx,
    links: Vec<LinkId>,
) -> Result<Vec<(LinkId, Option<LinkedLogo>)>, Error> {
    links
        .into_iter()
        .map(|link| Ok((link, LINKED.get(ctx, &link)?)))
        .collect()
}

pub(crate) fn crosses(blob: &BlobId) -> Result<(), Error> {
    match blob {
        BlobId::Sha256(_) => Ok(()),
        BlobId::Sha1(_) => Err(invalid(format!(
            "{blob:?} is a sha1 id: a linked network asks for a picture by its sha256 id, so a profile holds none by another"
        ))),
    }
}

pub(crate) fn fits(len: u64) -> Result<(), Error> {
    if len <= LARGEST_LOGO {
        return Ok(());
    }
    Err(invalid(format!(
        "a logo holds at most {LARGEST_LOGO} bytes, since every linked network keeps a copy, and this one holds {len}"
    )))
}

pub(crate) fn picture_line(link: LinkId) -> Vec<u8> {
    [format!("linked/{link}").as_bytes(), &[0]].concat()
}

fn links(ctx: &QueryCtx, after: Option<LinkId>) -> Result<(Vec<LinkId>, Option<LinkId>), Error> {
    use crosspond_contract::{Query, Reply};
    let roles = &ctx.env().roles;
    let speaks_here = roles.get(PORT) == Some(&ctx.env().program);
    let Some(crosspond) = roles.get(abi::role::CROSSPOND).filter(|_| speaks_here) else {
        return Ok((Vec::new(), None));
    };
    let takes = Query::Takes {
        role: PORT.to_owned(),
        after,
        limit: None,
    };
    match ctx.query::<Query, Reply>(crosspond, &takes)? {
        Reply::Linked { links, next } => Ok((links, next)),
        other => Err(unexpected_reply(crosspond, "Takes", &other)),
    }
}

fn link_of(ctx: &QueryCtx, link: LinkId) -> Result<Option<crosspond_contract::Link>, Error> {
    use crosspond_contract::{Query, Reply};
    let crosspond = crosspond(ctx)?;
    match ctx.query::<Query, Reply>(&crosspond, &Query::Link { link })? {
        Reply::Link(row) => Ok(row),
        other => Err(unexpected_reply(&crosspond, "Link", &other)),
    }
}

fn open(ctx: &QueryCtx, link: LinkId) -> Result<bool, Error> {
    Ok(link_of(ctx, link)?.is_some_and(|row| !row.closed))
}

fn shown_here(ctx: &QueryCtx) -> Result<Logo, Error> {
    let revision = LOGO_REVISION.get(ctx)?.unwrap_or_default();
    let none = Logo {
        revision,
        picture: None,
    };
    let Some(entry) = ENTRIES.get(ctx, &LOGO.to_owned())? else {
        return Ok(none);
    };
    let Value::Blob { id: blob, media } = entry.value else {
        return Err(invalid("the logo entry holds no picture"));
    };
    if crosses(&blob).is_err() {
        return Ok(none);
    }
    let held = ctx
        .blob_stat(blob)
        .ok_or_else(|| not_found(format!("{blob:?}, this network's logo, is not held here")))?;
    if fits(held.len).is_err() {
        return Ok(none);
    }
    let picture = Picture {
        blob,
        len: held.len,
        media,
    };
    Ok(Logo {
        revision,
        picture: Some(picture),
    })
}

fn tell(ctx: &ExecCtx, link: LinkId) -> Result<bool, Error> {
    let ours = shown_here(ctx)?;
    let has_it = TOLD
        .get(ctx, &link)?
        .is_some_and(|told| told.revision == ours.revision);
    if has_it {
        return Ok(true);
    }
    let confirmed = link_of(ctx, link)?.is_some_and(|row| row.peer.is_some());
    if !confirmed {
        return Ok(false);
    }
    offer(ctx, link, &ours, false)?;
    let op = profile_protocol::Op::Entry(ours.entry());
    let account = own_account(ctx)?;
    let answered = answered_told(link, ours.revision);
    profile_protocol::send(ctx, link, &op, account, Some(answered))?;
    Ok(true)
}

fn offer(ctx: &ExecCtx, link: LinkId, ours: &Logo, taken: bool) -> Result<(), Error> {
    let offered = ours.picture.as_ref().map(|picture| picture.blob);
    let before = TOLD.get(ctx, &link)?.and_then(|told| told.offered);
    if before != offered {
        withdraw(ctx, link, before)?;
    }
    if let Some(picture) = &ours.picture {
        let offer = crosspond_contract::Op::Offer {
            link,
            port: PORT.to_owned(),
            blobs: vec![(picture.blob, picture.len)],
        };
        ctx.emit(crosspond(ctx)?, &offer, Wanted::None);
    }
    let told = crate::state::Told {
        revision: ours.revision,
        offered,
        taken,
    };
    TOLD.put(ctx, &link, &told);
    Ok(())
}

fn withdraw(ctx: &ExecCtx, link: LinkId, offered: Option<BlobId>) -> Result<(), Error> {
    let Some(blob) = offered else {
        return Ok(());
    };
    let withdraw = crosspond_contract::Op::Withdraw {
        link,
        port: PORT.to_owned(),
        blobs: vec![blob],
    };
    ctx.emit(crosspond(ctx)?, &withdraw, Wanted::None);
    Ok(())
}

fn learn_answer(ctx: &ExecCtx, link: LinkId, delivery: Delivery) -> Result<(), Error> {
    let answered = delivery.result.ok();
    let answer = answered.and_then(|bytes| abi::decode::<Answer>(&bytes).ok());
    match answer {
        Some(Answer::Entry(theirs)) if theirs.name == LOGO => match Logo::read(theirs) {
            Ok(theirs) => learn(ctx, link, theirs),
            Err(_) => Ok(()),
        },
        _ => Ok(()),
    }
}

fn learn(ctx: &ExecCtx, link: LinkId, theirs: Logo) -> Result<(), Error> {
    let kept = LINKED.get(ctx, &link)?;
    let known = kept
        .as_ref()
        .is_some_and(|kept| kept.revision >= theirs.revision);
    if known {
        return Ok(());
    }
    let logo = LinkedLogo {
        revision: theirs.revision,
        told: theirs.picture,
        bytes: Bytes::Here,
        shown: kept.and_then(|kept| kept.shown),
    };
    bring(ctx, link, logo)
}

fn ask_again(ctx: &ExecCtx, link: LinkId) -> Result<(), Error> {
    match LINKED.get(ctx, &link)? {
        Some(logo) if matches!(logo.bytes, Bytes::Failed { .. }) => bring(ctx, link, logo),
        _ => Ok(()),
    }
}

fn bring(ctx: &ExecCtx, link: LinkId, mut logo: LinkedLogo) -> Result<(), Error> {
    let Some(picture) = logo.told.clone() else {
        ctx.blob_release_lines(picture_line(link));
        logo.shown = None;
        logo.bytes = Bytes::Here;
        LINKED.put(ctx, &link, &logo);
        return Ok(());
    };
    let held_here = ctx
        .blob_stat(picture.blob)
        .is_some_and(|held| held.len == picture.len);
    logo.bytes = match (held_here, open(ctx, link)?) {
        (true, _) => {
            ctx.blob_hold_on(picture.blob, picture_line(link))?;
            logo.shown = Some(picture);
            Bytes::Here
        }
        (false, true) => {
            let request = crosspond_contract::Op::Request {
                link,
                port: PORT.to_owned(),
                blob: picture.blob,
                len: picture.len,
                told: Some(carried_told(link, logo.revision)),
            };
            ctx.emit(crosspond(ctx)?, &request, Wanted::None);
            Bytes::Asked
        }
        (false, false) => Bytes::Failed {
            why: format!("link {link} is closed"),
        },
    };
    LINKED.put(ctx, &link, &logo);
    Ok(())
}

fn crosspond(ctx: &QueryCtx) -> Result<ProgramId, Error> {
    Ok(ctx.env().role(abi::role::CROSSPOND)?.clone())
}

fn from_crosspond(ctx: &QueryCtx) -> Result<(), Error> {
    let crosspond = crosspond(ctx)?;
    ctx.sent_by(&crosspond)
}

fn own_account(ctx: &QueryCtx) -> Result<AccountNumber, Error> {
    use identity_contract::{Query, Reply};
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = Query::OfProgram {
        program: ctx.env().program.clone(),
    };
    match ctx.query::<Query, Reply>(&identity, &asked)? {
        Reply::Number(Some(account)) => Ok(account),
        Reply::Number(None) => Err(not_found("the profile holds no account of its own")),
        other => Err(unexpected_reply(&identity, "OfProgram", &other)),
    }
}

fn book(ctx: &ExecCtx, op: &Op) -> Result<(), Error> {
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    let booked = scheduler_contract::Op::Schedule {
        height: ctx.env().height + 1,
        target: ctx.env().program.clone(),
        payload: abi::encode(op),
    };
    ctx.emit(scheduler, &booked, Wanted::None);
    Ok(())
}

fn prefix(whole: &Op, tail: usize) -> Vec<u8> {
    let whole = abi::encode(whole);
    whole[..whole.len() - tail].to_vec()
}

fn answered_told(link: LinkId, revision: u64) -> Vec<u8> {
    let delivery = Delivery {
        to: 0,
        seq: 0,
        result: Ok(Vec::new()),
    };
    let tail = abi::encode(&delivery).len();
    let whole = Op::Answered {
        link,
        revision,
        delivery,
    };
    prefix(&whole, tail)
}

pub(crate) fn told_of_links() -> Vec<u8> {
    let link: Option<LinkId> = None;
    prefix(&Op::Linked { link }, abi::encode(&link).len())
}

fn carried_told(link: LinkId, revision: u64) -> Vec<u8> {
    let carried = Carried {
        request: 0,
        blob: BlobId::Sha256([0; 32]),
        state: Carrying::Open,
    };
    let tail = abi::encode(&carried).len();
    let whole = Op::Carried {
        link,
        revision,
        carried,
    };
    prefix(&whole, tail)
}
