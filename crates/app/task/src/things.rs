//! What a list says of tasks: the one a link leads into, and those not finished, the newest first,
//! each by its status, number and title. One kept in a Personal Workspace is its keeper's alone.
use ::program::{Error, QueryCtx};
use store::KeyCodec as _;
use store::things::{LISTED, Thing};
use task_contract::{Status, listed_title};

use crate::rules::{listed as row_of, newest_first};
use crate::state::{KEEPERS, NEWEST_BY_STATUS, TASKS};
use crate::{PageRequest, PageResponse, TaskId, TaskRow};

const OPEN: [Status; 3] = [Status::Active, Status::Waiting, Status::Todo];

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
    let listing = page.listing(ctx, PageRequest::scope_of(&LISTED))?;
    let one_more = listing.limit().saturating_add(1);
    let mut open = Vec::new();
    for status in OPEN {
        let of_status = NEWEST_BY_STATUS.prefix_of(&status.tag());
        let left = match listing.after() {
            Some(after) => {
                of_status.after([NEWEST_BY_STATUS.key(&status.tag()), after.to_vec()].concat())
            }
            None => of_status,
        };
        let tasks = NEWEST_BY_STATUS.scan(ctx, left.limit(one_more))?;
        open.extend(
            tasks
                .into_iter()
                .map(|(_, inverted)| (inverted.key_bytes(), newest_first(inverted))),
        );
    }
    open.sort();
    let shown = KEEPERS.only_shown(ctx, listing.reply(open), |task| (*task).into())?;
    shown.try_map(|task| Ok(called(&row_of(ctx, task)?)))
}
