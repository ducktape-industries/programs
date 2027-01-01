//! What a program of the network asks through the `approvals` trait: a choice of its own, kept as
//! the request the `ask` op opens, and how it ended; an op of another program for somebody to sign, kept
//! as the request `ask_from` opens; what an op of approvals' own puts before whom; and what approvals
//! hears of a vote a request waits on.
use ::program::implements::Called;
use ::program::{Error, ExecCtx, Origin, QueryCtx, unauthorized};
use approvals_trait::{Choice, Settled, Target as Asked, ToSign};
use deeds_trait::Deed;
use notifier_trait::{Change, Drawn, Panel, PanelRow, PanelsFor};
use subscriber_trait::Announcement;

use crate::program::Approvals;
use crate::rules;
use crate::{Op, ProgramId, ProgramOp, Target};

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
            target,
            why,
            signers,
            from,
        } = to_sign;
        rules::ask_from_anywhere(ctx, own(target), why, signers, from)
    }
}

fn own(target: Asked) -> Target {
    let sent = |(program, payload)| ProgramOp { program, payload };
    match target {
        Asked::Op { program, op } => Target::Op {
            program,
            payload: op,
        },
        Asked::Ops(ops) => Target::Ops(ops.into_iter().map(sent).collect()),
        Asked::Vote { role, op } => Target::Vote { role, op },
    }
}

/// The ops a request puts before its signers, each with the program it goes to: none of a vote's, which
/// no signer sends.
impl deeds_trait::Deeds for Approvals {
    fn deeds(_: &QueryCtx, op: Vec<u8>) -> Result<Vec<Deed>, Error> {
        let target = match abi::decode(&op) {
            Ok(Op::Ask { target, .. } | Op::AskFrom { target, .. }) => target,
            Ok(_) | Err(_) => return Ok(Vec::new()),
        };
        let ops = match target {
            Target::Op { program, payload } => vec![(program, payload)],
            Target::Ops(ops) => (ops.into_iter())
                .map(|op| (op.program, op.payload))
                .collect(),
            Target::Vote { .. } | Target::Choice { .. } => {
                return Ok(Vec::new());
            }
        };
        Ok(vec![Deed::AsksToSign { ops }])
    }

    fn in_its_own(_: &QueryCtx, op: Vec<u8>) -> Result<Option<Vec<u8>>, Error> {
        let asked = Called::opened::<approvals_trait::Op, approvals_trait::Op>(&op);
        let Some(approvals_trait::Op::AskToSign(to_sign)) = asked else {
            return Ok(None);
        };
        let ToSign {
            target,
            why,
            signers,
            from,
        } = to_sign;
        Ok(Some(abi::encode(&Op::AskFrom {
            target: own(target),
            why,
            signers,
            from,
        })))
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

impl ahead_trait::Ahead for Approvals {
    fn in_person(_: crate::AccountNumber, op: &Op) -> bool {
        matches!(
            op,
            Op::AnswerDecision { .. } | Op::AskDecision { .. } | Op::AnsweredAt { .. }
        )
    }
}
