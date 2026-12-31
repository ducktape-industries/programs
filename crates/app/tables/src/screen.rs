//! Screens somebody made for a table: each stands as one of its saved views, and its text in a row of its
//! own, by the change that wrote it, so a view names which one it draws and an earlier one can come back.
use borsh_json::Interface;
use json_render_spec::judge;
use program::{Error, ExecCtx, QueryCtx, invalid};

use crate::shape::{land_view, name_of_view, view_over};
use crate::state::*;
use crate::turn::Turn;
use crate::{Drawn, Landed, View};

/// What a program takes and answers, by the schema its code carries.
fn interface_of(ctx: &QueryCtx, program: &str) -> Result<Interface, String> {
    let said = |refused: Error| refused.message;
    if ctx.code_of(program).map_err(said)?.is_none() {
        return Err(format!("no program named {program} runs on this network"));
    }
    let schema = ctx.schema_of(program).map_err(said)?;
    let schema = schema.ok_or_else(|| format!("the code of {program} says no schema"))?;
    Interface::read(&schema).map_err(|unread| format!("the schema of {program} {unread}"))
}

/// A screen that would draw blanks is refused to whoever writes it, who can still mend it.
fn reads(ctx: &QueryCtx, by: u64, screen: &str) -> Result<(), Error> {
    let issues = judge(screen, Some(by), |program| interface_of(ctx, program));
    let said = issues
        .into_iter()
        .map(|issue| match issue.element.as_str() {
            "" => issue.message,
            element => format!("element {element}: {}", issue.message),
        });
    let said: Vec<String> = said.collect();
    match said.is_empty() {
        true => Ok(()),
        false => Err(invalid(format!(
            "nothing was saved, since the screen does not read: {}",
            said.join("; ")
        ))),
    }
}

fn written(view: &View) -> Option<u64> {
    match view.drawn.read() {
        Some(Drawn::Screen { written }) => Some(written),
        _ => None,
    }
}

/// Refuses a view that would draw a screen no change of its table wrote.
pub(crate) fn is_there(ctx: &QueryCtx, table: u64, view: &View) -> Result<(), Error> {
    let Some(written) = written(view) else {
        return Ok(());
    };
    match SCREENS.has(ctx, &(table, written)) {
        true => Ok(()),
        false => Err(invalid(format!(
            "change {written} of table {table} wrote no screen: save_screen writes one"
        ))),
    }
}

pub(crate) fn save_screen(
    ctx: &ExecCtx,
    table: u64,
    view: Option<u64>,
    (name, screen): (String, String),
    from: Option<String>,
) -> Result<Landed, Error> {
    let turn = Turn::begin(ctx, table, from)?;
    reads(ctx, turn.by, &screen)?;
    let head = turn.head.clone();
    let was = view_over(&head, table, view)?;
    let view = view.unwrap_or(head.last_view + 1);
    let stands = was.and_then(written);
    let text = stands.map(|written| SCREENS.get(ctx, &(table, written)));
    let is_as_it_was = text.transpose()?.flatten().as_ref() == Some(&screen);
    let written = match stands {
        Some(written) if is_as_it_was => written,
        _ => {
            SCREENS.put(ctx, &(table, turn.change), &screen);
            turn.change
        }
    };
    let now = View {
        view,
        name: name_of_view(&name, view),
        by: was.map_or(turn.by, |was| was.by),
        drawn: Drawn::Screen { written }.into(),
        ..was.cloned().unwrap_or_default()
    };
    land_view(turn, &head, now)
}

pub(crate) fn screen(ctx: &QueryCtx, table: u64, view: u64) -> Result<Option<String>, Error> {
    let head = HEADS.get(ctx, &table)?.unwrap_or_default();
    let view = head.views.iter().find(|one| one.view == view);
    match view.and_then(written) {
        Some(written) => SCREENS.get(ctx, &(table, written)),
        None => Ok(None),
    }
}
