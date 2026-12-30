//! What a notice says, for the letter that wakes a device of it: as the notifications role's program
//! answers it to push, and who said it. The route's sending key alone reads it here.
use abi::open::Open;
use identity_contract::{Kind, Query as Identity, Reply as Answer};
use notifications_contract::{Query as Notices, ROLE, Reply as Noticed};
use program::{
    AccountNumber, Error, Origin, QueryCtx, unauthorized, unexpected_reply, wrong_state,
};
use push_contract::{SaidBy, Says};

use crate::ROUTED;

fn for_the_sender(ctx: &QueryCtx) -> Result<(), Error> {
    let route = ROUTED.get(ctx)?;
    let is_the_sender = match &ctx.env().origin {
        Origin::Root => true,
        Origin::Signed(key) => route.is_some_and(|route| key[..] == route.key),
        Origin::Program(_) => false,
    };
    match is_the_sender {
        true => Ok(()),
        false => Err(unauthorized(
            "what a notice says is read here by the route's sending key: its recipient reads it at the notifications role",
        )),
    }
}

fn said_by(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<SaidBy>, Error> {
    let env = ctx.env();
    let target = env.role(abi::role::IDENTITY)?;
    let accounts = vec![number];
    let face = match ctx.query(target, &Identity::Faces { accounts })? {
        Answer::Faces(faces) => faces.into_iter().next().flatten(),
        other => return Err(unexpected_reply(target, "Faces", &other)),
    };
    Ok(face.and_then(|face| face.read()).map(|face| SaidBy {
        name: face.called(),
        face: face.avatar,
        agent: matches!(face.kind, Kind::Program { .. }),
    }))
}

pub(crate) fn says(ctx: &QueryCtx, change: u64) -> Result<Option<Open<Says>>, Error> {
    for_the_sender(ctx)?;
    let env = ctx.env();
    let record = env.role(ROLE)?;
    let told = match ctx.query(record, &Notices::Told { seq: change })? {
        Noticed::Told(None) => return Ok(None),
        Noticed::Told(Some(told)) => told
            .read()
            .ok_or_else(|| wrong_state("the notice is told in a shape push does not read"))?,
        other => return Err(unexpected_reply(record, "Told", &other)),
    };
    let Some(says) = Says::of(told) else {
        return Ok(None);
    };
    let said = says.said.as_ref().and_then(|(_, said)| said.read());
    let by = match said.and_then(|said| said.by) {
        Some(number) => said_by(ctx, number)?,
        None => None,
    };
    Ok(Some(Open::from(Says { by, ..says })))
}
