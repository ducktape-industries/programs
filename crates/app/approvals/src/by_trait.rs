//! What a program of the network asks through the `approvals` trait: a choice of its own, kept as
//! the request the `ask` op opens, and how it ended; an op of another program for somebody to sign, kept
//! as the request `ask_from` opens; and what approvals hears of a vote a request waits on.
use ::program::{Error, ExecCtx, Origin, QueryCtx, unauthorized};
use approvals_trait::{Choice, Settled, ToSign};
use notifier_trait::{Change, Drawn, Panel, PanelRow, PanelsFor};
use subscriber_trait::Announcement;

use crate::program::Approvals;
use crate::rules;
use crate::{ProgramId, Target};

impl approvals_trait::Approvals for Approvals {
    fn ask(ctx: &ExecCtx, choice: Choice) -> Result<u64, Error> {
        let Choice {
            key,
            approve,
            decline,
            why,
            signers,
            from,
        } = choice;
        let target = Target::Choice {
            program: asking(ctx)?,
            key,
            approve,
            decline,
        };
        match from {
            Some(from) => rules::ask_from_anywhere(ctx, target, why, signers, from),
            None => rules::ask(ctx, target, why, signers),
        }
    }

    fn open(ctx: &QueryCtx, program: ProgramId, key: String) -> Result<Option<u64>, Error> {
        rules::choice(ctx, &program, key)
    }

    fn settle(ctx: &ExecCtx, key: String, settled: Settled) -> Result<(), Error> {
        match settled {
            Settled::Approved { by } => rules::settle(ctx, key, by, true),
            Settled::Declined { by } => rules::settle(ctx, key, by, false),
            Settled::TakenBack => rules::withdraw_choice(ctx, key),
        }
    }

    fn ask_to_sign(ctx: &ExecCtx, to_sign: ToSign) -> Result<u64, Error> {
        let ToSign {
            program,
            op: payload,
            why,
            signers,
            from,
        } = to_sign;
        let target = Target::Op { program, payload };
        rules::ask_from_anywhere(ctx, target, why, signers, from)
    }
}

fn asking(ctx: &ExecCtx) -> Result<ProgramId, Error> {
    match &ctx.env().origin {
        Origin::Program(program) => Ok(program.clone()),
        Origin::Signed(_) | Origin::Root => Err(unauthorized("only a program asks a choice")),
    }
}

impl notifier_trait::Notifier for Approvals {
    fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
        Ok(crate::rules::words(ctx, change)?.map(Drawn::from))
    }

    fn panels(ctx: &QueryCtx, of: PanelsFor) -> Result<Vec<Panel>, Error> {
        crate::panels::panels(ctx, of)
    }

    fn asks(ctx: &QueryCtx, of: PanelsFor) -> Result<Vec<PanelRow>, Error> {
        crate::panels::asks(ctx, of)
    }
}

impl subscriber_trait::Subscriber for Approvals {
    fn heard(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
        rules::heard(ctx, &activity)
    }
}
