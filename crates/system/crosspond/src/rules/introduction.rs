//! A founding's invitation becomes a request only on the signer's answer and the enacted vote.
//! Only a proof against the offered trust can turn that request into a link.
use ::program::{
    Error, ExecCtx, QueryCtx, already_exists, invalid, not_found, unauthorized, wrong_state,
};
use approvals_contract::{Answered, Target};
use halo_contract as halo;

use awaits_contract::WorkEnd;

use super::ends::{Work, ends, starts};
use crate::admit::named;
use crate::light;
use crate::state::{INTRODUCTION, OFFERED, TO};
use crate::{Attempt, Discovery, Header, Introduction, Invitation, NetworkId, Relay, StateProof};

pub(crate) fn prepare(ctx: &ExecCtx, invitation: Invitation) -> Result<(), Error> {
    ctx.env().authority()?;
    let network = invitation.network;
    let existing = TO.scan(ctx, TO.prefix_of(&network).limit(1))?;
    let taken = INTRODUCTION.get(ctx)?.is_some() || !existing.is_empty();
    if taken {
        return Err(already_exists("already introduced or linked"));
    }
    let anchor = OFFERED
        .get(ctx, &network)?
        .ok_or_else(|| not_found("no such founding offer"))?;
    if !anchor.relays.is_empty() {
        return Err(invalid(
            "an introduction takes an offer without copied relays",
        ));
    }
    if invitation.origin.is_empty() {
        return Err(invalid("an introduction names a public node"));
    }
    INTRODUCTION.put(
        ctx,
        &Introduction {
            invitation,
            since: ctx.env().height,
            discovery: Discovery::Offered,
        },
    );
    Ok(())
}

fn pending(ctx: &QueryCtx) -> Result<Introduction, Error> {
    INTRODUCTION
        .get(ctx)?
        .ok_or_else(|| not_found("no outstanding introduction"))
}

fn granted(ctx: &QueryCtx) -> Result<halo::Grants, Error> {
    let name = ctx.env().role(abi::role::HALO)?.clone();
    let query = halo::Query::Grants {
        program: ctx.env().program.clone(),
    };
    let answer: halo::Reply = ctx.query(&name, &query)?;
    let halo::Reply::Grants(Some(grants)) = answer else {
        return Err(wrong_state("the relay has no grant"));
    };
    if !grants.grants.contains(&halo::Capability::Http) {
        return Err(wrong_state("the relay's HTTP grant has not taken effect"));
    }
    Ok(grants)
}

fn consent(ctx: &QueryCtx, intro: &Introduction, n: u64) -> Result<(), Error> {
    let asked = approvals_contract::Query::Approval { n };
    let answer: approvals_contract::Reply = ctx.query(approvals_contract::PROGRAM, &asked)?;
    let approvals_contract::Reply::Approval(Some(request)) = answer else {
        return Err(not_found("no such approval"));
    };
    let invitation = &intro.invitation;
    let ran = request
        .answers
        .iter()
        .any(|answer| answer.by == invitation.signer && answer.answered == Answered::Ran);
    let matches = request.asker == invitation.asker
        && request.signers == [invitation.signer]
        && request.height >= intro.since
        && ran;
    if !matches {
        return Err(unauthorized(
            "the chosen signer must run the asker's request",
        ));
    }
    let Target::Vote { role, op } = request.target else {
        return Err(invalid("the request must be a vote"));
    };
    if role != abi::role::HALO {
        return Err(invalid("the vote must be for halo"));
    }
    let halo::Op::Grants {
        program,
        grants: Some(mut proposed),
    } = abi::decode(&op).map_err(::program::kernel::error_from)?
    else {
        return Err(invalid("the vote must name the relay's grants"));
    };
    proposed.grants.sort();
    proposed.grants.dedup();
    proposed.targets.sort();
    proposed.targets.dedup();
    let applied = program == ctx.env().program && proposed == granted(ctx)?;
    if !applied {
        return Err(wrong_state(
            "the request does not match the relay's enacted grant",
        ));
    }
    Ok(())
}

pub(crate) fn connect(ctx: &ExecCtx, approval: u64) -> Result<(), Error> {
    let mut intro = pending(ctx)?;
    if ctx.sender_account()? != intro.invitation.asker {
        return Err(unauthorized(
            "the introduction's asker initiates the connection",
        ));
    }
    consent(ctx, &intro, approval)?;
    let number = match intro.discovery {
        Discovery::Offered => 1,
        Discovery::Requested(previous)
        | Discovery::Failed {
            attempt: previous, ..
        } => previous
            .number
            .checked_add(1)
            .ok_or_else(|| wrong_state("discovery attempt numbers exhausted"))?,
    };
    let link = Work::Connection(intro.invitation.network);
    let newer = "the introduction was asked for again";
    ends(ctx, &link, WorkEnd::withdrawn(newer))?;
    starts(ctx, &link)?;
    intro.discovery = Discovery::Requested(Attempt { approval, number });
    INTRODUCTION.put(ctx, &intro);
    Ok(())
}

fn answering(ctx: &QueryCtx, attempt: Attempt) -> Result<Introduction, Error> {
    let intro = pending(ctx)?;
    if intro.discovery != Discovery::Requested(attempt) {
        return Err(wrong_state("no relay proof requested for this attempt"));
    }
    match crate::hosts::runs(ctx, &ctx.env().signer()?)? {
        true => Ok(intro),
        false => Err(unauthorized(
            "only a node running this relay can answer its request",
        )),
    }
}

pub(crate) fn failed(ctx: &ExecCtx, attempt: Attempt, why: String) -> Result<(), Error> {
    let mut intro = answering(ctx, attempt)?;
    let link = Work::Connection(intro.invitation.network);
    ends(ctx, &link, WorkEnd::failed(why.clone()))?;
    intro.discovery = Discovery::Failed { attempt, why };
    INTRODUCTION.put(ctx, &intro);
    Ok(())
}

pub(crate) fn discovered(
    ctx: &ExecCtx,
    attempt: Attempt,
    header: Header,
    halos: Vec<Relay>,
    proof: StateProof,
) -> Result<(), Error> {
    let intro = answering(ctx, attempt)?;
    consent(ctx, &intro, attempt.approval)?;
    let anchor = OFFERED
        .get(ctx, &intro.invitation.network)?
        .ok_or_else(|| not_found("no such founding offer"))?;
    let (mut row, _, ports) = super::offered_link(anchor)?;
    let checked = light::check(ctx, &row, &header)?;
    light::named_halos(&checked.header.root, &halos, &proof)?;
    let relays = named(halos)?;
    row.header = Some(checked.header);
    row.trusted = checked.trusted;
    let id = super::keep_anchored(ctx, row, relays, ports, checked.time)?;
    ctx.set_return_data(abi::encode(&id));
    Ok(())
}

pub(super) fn finish(ctx: &ExecCtx, network: NetworkId) -> Result<(), Error> {
    if INTRODUCTION
        .get(ctx)?
        .is_some_and(|intro| intro.invitation.network == network)
    {
        ctx.delete(INTRODUCTION.key());
    }
    let linked = WorkEnd::done("this network is linked with the one it was introduced to");
    ends(ctx, &Work::Connection(network), linked)
}
