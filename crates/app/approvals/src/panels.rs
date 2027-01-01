//! The requests an account has not answered, as the notifications role asks them: for a phone's home
//! screen as a panel, and among what waits on the account, each with the whole of why it is asked. Each
//! opens itself and none is approved there: a signer reads the op first. To decline takes no reading, so
//! one press does that, but for a choice, whose no is another program's op.
use ::program::{Error, QueryCtx};
use abi::open::{Later, Open};
use notifier_trait::{
    Panel, PanelAbout, PanelClear, PanelMark, PanelPress, PanelRoom, PanelRow, PanelTongue,
    PanelsFor, Unanswered,
};
use sentence::say;

use crate::sentences::PACK;
use crate::state::{APPROVALS, MOVED, WAITING};
use crate::{AccountNumber, DecisionAnswer, Op, Subject, headline, lines};

pub(crate) fn panels(ctx: &QueryCtx, of: PanelsFor) -> Result<Vec<Panel>, Error> {
    let waiting = WAITING.scan(ctx, WAITING.prefix_of(&of.account))?;
    if waiting.is_empty() {
        return Ok(Vec::new());
    }
    let rows = rows(ctx, &waiting, of)?.into_iter().map(|row| {
        Open::from(PanelRow {
            line: Later(String::new()),
            press: Later(None),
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
    Ok(vec![panel])
}

pub(crate) fn asks(ctx: &QueryCtx, of: PanelsFor) -> Result<Vec<PanelRow>, Error> {
    let waiting = WAITING.scan(ctx, WAITING.prefix_of(&of.account))?;
    rows(ctx, &waiting, of)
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
        let mut line = lines(&asked.why).skip(1).collect::<Vec<_>>().join("\n");
        let mut press = None;
        let declines = match &asked.target {
            Subject::Decision(d) => {
                let title = crate::decisions::title(ctx, *n).unwrap_or_default();
                line = format!("{title}\n\n{}", crate::decisions::words(d));
                let answer = |answer| abi::encode(&Op::AnswerDecision { n: *n, answer });
                press = d.quick().map(|p| PanelPress {
                    says: p.side(p.recommends_yes).says.clone(),
                    op: answer(DecisionAnswer::single(p.recommends_yes)),
                });
                Some(PanelClear {
                    leaves_it: Unanswered::Cleared,
                    op: answer(DecisionAnswer::Cleared),
                })
            }
            Subject::Op { .. } | Subject::Ops(_) | Subject::Vote { .. } => Some(PanelClear {
                leaves_it: Unanswered::Declined,
                op: abi::encode(&Op::Decline { n: *n }),
            }),
            Subject::Choice { .. } => None,
        };
        rows.push(PanelRow {
            who: Some(asked.asker),
            text: headline(&asked.why).to_owned(),
            mark: PanelMark::Due,
            link: ducklink::path(&ctx.env().program, &[&n.to_string()]),
            line: Later(line),
            at: Later(MOVED.get(ctx, n)?),
            more: Later(0),
            press: Later(press),
            clears: Later(declines),
        });
    }
    Ok(rows)
}
