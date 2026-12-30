//! What a list says of tasks: the one a link leads into, and those not finished, the newest first,
//! each by its status, number and title. One kept in a Personal Workspace is its keeper's alone.
use ::program::{Error, QueryCtx};
use store::things::{LISTED, Thing};
use task_contract::listed_title;

use crate::rules::{listed as row_of, open_newest};
use crate::state::{KEEPERS, TASKS};
use crate::{PageRequest, PageResponse, TaskId, TaskRow};

fn at(task: TaskId) -> Vec<String> {
    vec![task.to_string()]
}

fn called(task: &TaskRow) -> Thing {
    Thing::named(at(task.id), listed_title(task.status, task.id, &task.title)).found()
}

pub(crate) fn thing(ctx: &QueryCtx, path: &[String]) -> Result<Option<Thing>, Error> {
    let Some(task) = path.first().and_then(|id| id.parse::<TaskId>().ok()) else {
        return Ok(Some(Thing::default()));
    };
    let Some(row) = TASKS.get(ctx, &task)? else {
        return Ok(None);
    };
    Ok(Some(match crate::kept::shown(ctx, task)? {
        true => called(&row),
        false => Thing::named(at(task), "").leaves_lists(),
    }))
}

pub(crate) fn listed(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Thing>, Error> {
    let open = open_newest(ctx, &page.listing(ctx, PageRequest::scope_of(&LISTED))?)?;
    let shown = KEEPERS.only_shown(ctx, open, |task| (*task).into())?;
    shown.try_map(|task| Ok(called(&row_of(ctx, task)?)))
}
