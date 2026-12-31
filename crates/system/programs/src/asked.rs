//! The questions of the role that say all there is of something at once: of a few names, of the
//! changes to them, of what their code carries.
use ::program::{Error, ProgramId, QueryCtx};
use abi::open::Later;
use store::{PageRequest, PageResponse, PageRows};

use crate::laid::Codes;
use crate::ran::brought;
use crate::readers::Shown;
use crate::rules::{
    ASKED, BEFORE, Untold, holder_of, hooks_at, landed_page, named_at, namespace_holder, pending,
    program_at, running, standing_under, to_land, unlanded_page,
};
use crate::turns::NEEDS;
use crate::{
    Came, CarriedSections, Course, Landed, Open, Pending, Running, Standing, UnderName, Unlanded,
    Which,
};

pub(crate) fn names(
    ctx: &QueryCtx,
    shown: &Shown,
    names: Vec<ProgramId>,
    at_height: Option<u64>,
) -> Result<Vec<Open<UnderName>>, Error> {
    let now = Untold::now(ctx)?;
    let then = at_height
        .map(|height| Untold::at(ctx, Some(height)))
        .transpose()?;
    let by_then = then.as_ref().unwrap_or(&now);
    let hooks = hooks_at(ctx, by_then.height())?;
    let name = |asked: ProgramId| -> Result<Open<UnderName>, Error> {
        let name = named_at(ctx, &now, asked.clone())?;
        let standing = standing_under(ctx, asked, by_then, &now)?;
        let hears = |name: &ProgramId| hooks.contains(name) && shown.reads(name);
        let hears_all = standing.names.first().is_some_and(hears);
        let holder = match shown.reads(&name) {
            true => holder_of(ctx, &name)?,
            false => None,
        };
        let before = BEFORE.get(ctx, &name)?;
        let brought = match shown.reads(&name) {
            true => brought(ctx, &name)?,
            false => None,
        };
        let makes_names = namespace_holder(ctx, &name)?;
        let Standing {
            names,
            program,
            view,
            waits,
        } = shown.standing(standing);
        Ok(Open::of(&UnderName {
            names,
            program,
            view,
            waits,
            holder,
            makes_names,
            before: before.filter(|before| shown.reads(&before.program)),
            hears_all,
            brought: Later(brought),
        }))
    };
    names.into_iter().map(name).collect()
}

pub(crate) fn changes(
    ctx: &QueryCtx,
    shown: &Shown,
    of: Which,
    page: &PageRequest,
) -> Result<PageRows<Open<Course>>, Error> {
    let courses = match of {
        Which::Waiting => waiting(ctx, page)?,
        Which::Landed => landed_page(ctx, page)?.map(landed),
        Which::Unlanded => unlanded_page(ctx, page)?.map(unlanded),
    };
    let read = |course: Course| {
        shown
            .reads_change(&course.change)
            .then(|| Open::of(&course))
    };
    Ok(courses.filter_map(read).into())
}

fn waiting(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Course>, Error> {
    to_land(ctx, page)?.try_map(|(at, change)| {
        let after = NEEDS.get(ctx, &at)?.unwrap_or_default();
        let asked = ASKED.get(ctx, &at)?;
        let Pending { height, change, by } = pending(ctx, (at, change))?;
        Ok(Course {
            height,
            change,
            by,
            asked,
            source: None,
            came: Came::Waits {
                after: after.into_keys().collect(),
            },
        })
    })
}

fn landed(landed: Landed) -> Course {
    Course {
        height: landed.height,
        change: landed.change,
        by: landed.by,
        asked: landed.asked,
        source: landed.source,
        came: Came::Landed {
            time: landed.time,
            before: landed.before,
        },
    }
}

fn unlanded(unlanded: Unlanded) -> Course {
    Course {
        height: unlanded.height,
        change: unlanded.change,
        by: unlanded.by,
        asked: unlanded.asked,
        source: unlanded.source,
        came: Came::Unlanded {
            ended: unlanded.ended,
            stays: unlanded.stays,
            why: unlanded.why,
        },
    }
}

pub(crate) fn carries(
    ctx: &QueryCtx,
    shown: &Shown,
    programs: &[ProgramId],
    sections: &[String],
    page: &PageRequest,
) -> Result<PageRows<CarriedSections>, Error> {
    let running = match programs.is_empty() {
        true => running(ctx, page)?,
        false => those_that_run(ctx, programs, page)?,
    };
    let codes = Codes::of(ctx);
    let read = running.filter_map(|running| shown.reads(&running.program).then_some(running));
    let carried = read.try_map(|Running { program, code }| {
        let read = sections.iter();
        let read = read.map(|name| codes.section(&program, code, name));
        Ok(CarriedSections {
            sections: read.collect::<Result<_, Error>>()?,
            program,
        })
    })?;
    Ok(carried.into())
}

fn those_that_run(
    ctx: &QueryCtx,
    programs: &[ProgramId],
    page: &PageRequest,
) -> Result<PageResponse<Running>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&programs))?;
    let runs = listing.slice(programs)?;
    let now = Untold::now(ctx)?;
    let runs = runs.try_map(|name| program_at(ctx, &now, name))?;
    Ok(runs.filter_map(|entry| {
        entry.map(|entry| Running {
            program: entry.program,
            code: entry.code,
        })
    }))
}
