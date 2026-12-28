//! The requests an account has not answered, as the notifications role asks them: for a phone's home
//! screen as a panel, and among what waits on the account, each with the whole of why it is asked. Each
//! opens itself and none is approved there: a signer reads the op first. To decline takes no reading, so
//! one press does that, but for a choice, whose no is another program's op.
use ::program::{Error, ExecCtx, QueryCtx};
use abi::open::{Later, Open};
use notifications_contract::{
    Panel, PanelAbout, PanelClear, PanelMark, PanelRoom, PanelRow, PanelTongue, PanelsAsk,
    PanelsFor, Unanswered, for_the_seat,
};
use sentence::say;

use crate::sentences::PACK;
use crate::state::{APPROVALS, MOVED, WAITING};
use crate::{AccountNumber, Op, Query, Reply, Target, headline, lines};

pub(crate) fn register(ctx: &ExecCtx) {
    let Some(seat) = notifications_contract::seated(ctx.env()) else {
        return;
    };
    let anyone = PanelsFor {
        account: 0,
        rows: 0,
    };
    let panels = PanelsAsk::of(&Query::Panels(anyone), &Reply::Panels(Vec::new()));
    let asks = PanelsAsk::of(&Query::Asks(anyone), &Reply::Asks(Vec::new()));
    let registers = [
        notifications_contract::Op::RegisterPanels { ask: panels },
        notifications_contract::Op::RegisterAsks { ask: asks },
    ];
    for op in registers {
        ctx.emit(&seat, &op, ::program::Reply::Wanted);
    }
}

pub(crate) fn panels(ctx: &QueryCtx, of: PanelsFor) -> Result<Vec<Open<Panel>>, Error> {
    for_the_seat(ctx)?;
    let waiting = WAITING.scan(ctx, WAITING.prefix_of(&of.account))?;
    if waiting.is_empty() {
        return Ok(Vec::new());
    }
    let rows = rows(ctx, &waiting, of)?.into_iter().map(|row| {
        Open::from(PanelRow {
            line: Later(String::new()),
            ..row
        })
    });
    let rows = rows.collect();
    let (title, titles) = PanelTongue::each(&PACK, || say!(approvals));
    let panel = Panel {
        name: "waiting".into(),
        title,
        room: PanelRoom::Square,
        count: Some(waiting.len().to_string()),
        rows,
        link: ducklink::path(&ctx.env().program, &[]),
        titles: Later(titles),
        about: Later(Some(PanelAbout::Asks)),
        progress: Later(None),
        drawn: Later(Vec::new()),
    };
    Ok(vec![panel.into()])
}

pub(crate) fn asks(ctx: &QueryCtx, of: PanelsFor) -> Result<Vec<Open<PanelRow>>, Error> {
    for_the_seat(ctx)?;
    let waiting = WAITING.scan(ctx, WAITING.prefix_of(&of.account))?;
    let rows = rows(ctx, &waiting, of)?;
    Ok(rows.into_iter().map(Open::from).collect())
}

fn rows(
    ctx: &QueryCtx,
    waiting: &[(AccountNumber, u64)],
    of: PanelsFor,
) -> Result<Vec<PanelRow>, Error> {
    let mut rows = Vec::new();
    for (_, n) in waiting.iter().rev().take(of.rows.into()) {
        let Some(asked) = APPROVALS.get(ctx, n)? else {
            continue;
        };
        let why: Vec<&str> = lines(&asked.why).skip(1).collect();
        let declines = match asked.target {
            Target::Op { .. } | Target::Ops(_) | Target::Vote { .. } => Some(PanelClear {
                leaves_it: Unanswered::Declined,
                op: abi::encode(&Op::Decline { n: *n }),
            }),
            Target::Choice { .. } => None,
        };
        rows.push(PanelRow {
            who: Some(asked.asker),
            text: headline(&asked.why).to_owned(),
            mark: PanelMark::Due,
            link: ducklink::path(&ctx.env().program, &[&n.to_string()]),
            line: Later(why.join("\n")),
            at: Later(MOVED.get(ctx, n)?),
            more: Later(0),
            press: Later(None),
            clears: Later(declines),
        });
    }
    Ok(rows)
}
