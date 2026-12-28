//! The requests an account has not answered, as the notifications role asks them for a phone's home
//! screen. Each opens itself and none is answered there: a signer reads the op first.
use ::program::{Error, ExecCtx, QueryCtx};
use abi::open::{Later, Open};
use notifications_contract::{
    Panel, PanelAbout, PanelMark, PanelRoom, PanelRow, PanelTongue, PanelsAsk, PanelsFor,
    for_the_seat,
};

use crate::state::{APPROVALS, MOVED, WAITING};
use crate::{Query, Reply, headline};

pub(crate) fn register(ctx: &ExecCtx) {
    let Some(seat) = notifications_contract::seated(ctx.env()) else {
        return;
    };
    let anyone = PanelsFor {
        account: 0,
        rows: 0,
    };
    let ask = PanelsAsk::of(&Query::Panels(anyone), &Reply::Panels(Vec::new()));
    let op = notifications_contract::Op::RegisterPanels { ask };
    ctx.emit(&seat, &op, ::program::Reply::Wanted);
}

pub(crate) fn panels(ctx: &QueryCtx, of: PanelsFor) -> Result<Vec<Open<Panel>>, Error> {
    for_the_seat(ctx)?;
    let waiting = WAITING.scan(ctx, WAITING.prefix_of(&of.account))?;
    if waiting.is_empty() {
        return Ok(Vec::new());
    }
    let mut rows = Vec::new();
    for (_, n) in waiting.iter().rev().take(of.rows.into()) {
        let Some(asked) = APPROVALS.get(ctx, n)? else {
            continue;
        };
        rows.push(Open::from(PanelRow {
            who: Some(asked.asker),
            text: headline(&asked.why).to_owned(),
            mark: PanelMark::Due,
            link: ducklink::path(&ctx.env().program, &[&n.to_string()]),
            line: Later(String::new()),
            at: Later(MOVED.get(ctx, n)?),
            more: Later(0),
            press: Later(None),
        }));
    }
    let panel = Panel {
        name: "waiting".into(),
        title: "Approvals".into(),
        room: PanelRoom::Square,
        count: Some(waiting.len().to_string()),
        rows,
        link: ducklink::path(&ctx.env().program, &[]),
        titles: Later(PanelTongue::korean("승인")),
        about: Later(Some(PanelAbout::Asks)),
        progress: Later(None),
        drawn: Later(Vec::new()),
    };
    Ok(vec![panel.into()])
}
