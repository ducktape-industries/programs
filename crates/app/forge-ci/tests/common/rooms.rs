//! conversations as forge-ci meets it: it keeps each notice forge-ci posts where that place takes
//! one, which for a change of forge's is forge's to say, and has no room named `closed`.
use conversations_contract::{Notice, Op, Posting, Resource};
use program::{ExecCtx, Program, QueryCtx, not_found, unauthorized};

use super::Error;

const TOLD: store::Item<Vec<Op>> = store::Item::new("told");

pub struct Rooms;

impl Program for Rooms {
    const NAME: &'static str = conversations_contract::PROGRAM;
    type Op = Op;
    type Query = ();
    type Reply = Vec<Op>;

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        let by_ci = ctx.env().sending_program()? == forge_ci::PROGRAM;
        let Op::Notify { at, .. } = &op else {
            return Ok(());
        };
        if at.resource.id == "closed" {
            return Err(not_found("no room closed"));
        }
        if at.resource.program == forge::PROGRAM {
            anyone_posts_in(ctx, &at.resource)?;
        }
        if by_ci {
            let mut told = TOLD.get(ctx)?.unwrap_or_default();
            told.push(op);
            TOLD.put(ctx, &told);
        }
        Ok(())
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Op>, Error> {
        Ok(TOLD.get(ctx)?.unwrap_or_default())
    }
}

fn anyone_posts_in(ctx: &QueryCtx, change: &Resource) -> Result<(), Error> {
    let asked = forge::Query::Discussable {
        kind: change.kind.clone(),
        id: change.id.clone(),
    };
    match ctx.query(forge::PROGRAM, &asked)? {
        forge::Reply::Discussable(Some(access)) if access.posting == Posting::Anyone => Ok(()),
        other => Err(unauthorized(format!("ci may not post there: {other:?}"))),
    }
}

/// One notice of a red check: where, what, and the line that tags someone.
pub struct Red {
    pub at: Resource,
    pub message_id: String,
    pub notice: Notice,
    pub text: Option<String>,
}

impl super::World {
    pub fn told(&self) -> Vec<Red> {
        let ops: Vec<Op> = self
            .chain
            .query(conversations_contract::PROGRAM, &())
            .unwrap();
        let notices = ops.into_iter().filter_map(|op| match op {
            Op::Notify {
                at,
                message_id,
                notice,
                text,
                ..
            } => Some(Red {
                at: at.resource,
                message_id,
                notice,
                text,
            }),
            _ => None,
        });
        notices.collect()
    }

    pub fn told_once(&self) -> Red {
        let mut told = self.told();
        assert_eq!(told.len(), 1, "one notice");
        told.remove(0)
    }
}
