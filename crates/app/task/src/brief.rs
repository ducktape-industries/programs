//! A task's brief, with who wrote it last and when. One written over a brief its writer read is
//! refused where someone else wrote since, so neither loses their words; a cleared brief keeps its
//! stamp, to say who cleared it.
use ::program::{Error, ExecCtx, QueryCtx, stale};

use crate::rules::{kept, stamp, step, stored};
use crate::state::BRIEFS;
use crate::{BriefRow, TaskId, What};

pub(crate) fn brief(ctx: &QueryCtx, id: TaskId) -> Result<Option<BriefRow>, Error> {
    let row = BRIEFS.get(ctx, &id)?;
    Ok(row.filter(|row| !row.text.is_empty()))
}

pub(crate) fn set_brief(ctx: &ExecCtx, id: TaskId, text: String) -> Result<(), Error> {
    let mut task = stored(ctx, id)?;
    let text = text.trim().to_owned();
    if says(brief(ctx, id)?.as_ref(), &text) {
        return Ok(());
    }
    let at = stamp(ctx)?;
    let row = BriefRow {
        text: text.clone(),
        at,
    };
    BRIEFS.put(ctx, &id, &row);
    let what = What::Brief(text);
    step(ctx, &mut task, at, what.clone());
    kept(ctx, &task, at, &what)
}

pub(crate) fn write_brief(
    ctx: &ExecCtx,
    id: TaskId,
    text: String,
    over: Option<u64>,
) -> Result<(), Error> {
    stored(ctx, id)?;
    let stands = brief(ctx, id)?;
    let says_so_already = says(stands.as_ref(), text.trim());
    let was_read = stands.map(|row| row.at.height) == over;
    match says_so_already || was_read {
        true => set_brief(ctx, id, text),
        false => Err(changed_since(id, BRIEFS.get(ctx, &id)?)),
    }
}

fn says(stands: Option<&BriefRow>, text: &str) -> bool {
    stands.map_or("", |row| row.text.as_str()) == text
}

fn changed_since(id: TaskId, row: Option<BriefRow>) -> Error {
    let Some(BriefRow { text, at }) = row else {
        return stale(format!(
            "task {id} has no brief now: if it still needs yours, send it with over null"
        ));
    };
    let (by, height) = (at.by, at.height);
    stale(match text.is_empty() {
        true => format!(
            "account {by} cleared task {id}'s brief at block {height}, after the one you wrote over: if it still needs yours, send it with over null"
        ),
        false => format!(
            "account {by} wrote task {id}'s brief at block {height}, after the one you wrote over: read it again (Brief), put your change into what it says now and send that with over {height}"
        ),
    })
}
