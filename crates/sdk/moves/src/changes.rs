//! What the programs role says of the changes to this network's code: those that wait to land, and those
//! that did. A program runs its walks as updates land, so whatever fills the role may still be older than
//! what is asked of it here.
use program::{BlobId, ExecCtx};
use programs_role::{Came, Change, Open, PageRequest, Which, ask};

/// A page of the changes still to land, soonest first.
pub(crate) struct Waiting {
    /// Whether those that need each other land in one block. A program that can't say lands none so.
    pub(crate) as_one: bool,
    changes: Vec<(u64, Change)>,
    next: Option<Vec<u8>>,
}

/// None where the role gives no answer: beside a program that lists no changes there is nothing to meet.
pub(crate) fn waiting(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Option<Waiting> {
    let page = PageRequest { after, limit: None };
    let of = Which::Waiting;
    let asked = ask::Changes {
        of,
        page: page.clone(),
    };
    let Ok((as_one, courses)) = ctx.ask_role(asked) else {
        return as_older_programs_say(ctx, page);
    };
    let changes = courses.items.iter().filter_map(Open::read);
    Some(Waiting {
        as_one,
        changes: changes
            .map(|course| (course.height, course.change))
            .collect(),
        next: courses.next,
    })
}

fn as_older_programs_say(ctx: &ExecCtx, page: PageRequest) -> Option<Waiting> {
    let listed = ctx.ask_role(ask::Scheduled { page }).ok()?;
    let changes = listed.items.into_iter();
    Some(Waiting {
        as_one: false,
        changes: changes.map(|waits| (waits.height, waits.change)).collect(),
        next: listed.next,
    })
}

pub(crate) fn a_due_one(ctx: &ExecCtx, is_one: impl Fn(&Change) -> bool) -> bool {
    let mut after = None;
    while let Some(page) = waiting(ctx, after) {
        for (height, change) in &page.changes {
            if *height > ctx.env().height {
                return false;
            }
            if is_one(change) {
                return true;
            }
        }
        if page.next.is_none() {
            return false;
        }
        after = page.next;
    }
    false
}

/// The time of the newest landing of any program, and the code each landing of this one replaced.
#[derive(Default)]
pub(crate) struct Since {
    pub(crate) newest: Option<u64>,
    pub(crate) ran_before: Vec<BlobId>,
}

/// What landed after `considered`. A program that never asked before takes its own newest landing alone.
pub(crate) fn landed_since(ctx: &ExecCtx, considered: Option<u64>) -> Since {
    let mut since = Since::default();
    let mut after = None;
    loop {
        let page = PageRequest { after, limit: None };
        let of = Which::Landed;
        let Ok((_, landed)) = ctx.ask_role(ask::Changes { of, page }) else {
            return since;
        };
        for course in landed.items.iter().filter_map(Open::read) {
            let Came::Landed { time, before } = course.came else {
                continue;
            };
            let was_considered = considered.is_some_and(|considered| time <= considered);
            if was_considered {
                return since;
            }
            since.newest = since.newest.max(Some(time));
            if !brings(&course.change, &ctx.env().program) {
                continue;
            }
            since.ran_before.extend(before);
            if considered.is_none() {
                return since;
            }
        }
        match landed.next {
            Some(next) => after = Some(next),
            None => return since,
        }
    }
}

fn brings(change: &Change, program: &str) -> bool {
    match change {
        Change::Set(entry) | Change::Publish { entry, .. } => entry.program == program,
        _ => false,
    }
}
