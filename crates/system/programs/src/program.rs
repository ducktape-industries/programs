//! The program: the schedule folded at each block, then every op and every
//! query, each handed to its rule.

use ::program::tools::Tools;
use ::program::{Error, ExecCtx, Program, QueryCtx, decoded};
use abi::kernel;

use crate::readers::Shown;
use crate::rules::{
    BY, NAMESPACES, Roster, at, cancel, fold, holder_of, hooks_at, init, landed_page, lands, own,
    own_namespace, renames_at, roles_at, roster, schedule_over, schedule_over_in, sections,
    sources, to_land, views_at,
};
use crate::{Genesis, Op, PROGRAM, PageResponse, Pending, Query, Reply};

pub struct Programs;

impl Program for Programs {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
        init(ctx, decoded::<Genesis>(PROGRAM, "Genesis", params)?);
        Ok(())
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        fold(ctx, ctx.env().height)?;
        match op {
            Op::Cancel { height, program } => cancel(ctx, height, program),
            Op::Own { program, holder } => own(ctx, program, holder),
            Op::ScheduleOver {
                scheduled,
                expected,
            } => schedule_over(ctx, scheduled, expected),
            Op::ScheduleOverIn {
                blocks,
                change,
                expected,
            } => schedule_over_in(ctx, blocks, change, expected),
            Op::Fold => Ok(()),
            Op::OwnNamespace { namespace, holder } => own_namespace(ctx, namespace, holder),
        }
    }

    fn kernel_read(ctx: &QueryCtx, read: kernel::Read) -> Result<Vec<u8>, Error> {
        let kernel::Read::Programs(read) = read else {
            return Err(::program::kernel_unasked(&read));
        };
        let reply = match read {
            kernel::programs::Read::At(height) => {
                let shown = Shown::to(ctx)?;
                kernel::programs::Reply::Programs(
                    shown.only(at(ctx, height)?, |entry| &entry.program),
                )
            }
            kernel::programs::Read::Roles => {
                kernel::programs::Reply::Roles(roles_at(ctx, ctx.env().height)?)
            }
            kernel::programs::Read::Hooks(height) => {
                kernel::programs::Reply::Hooks(hooks_at(ctx, height)?)
            }
            kernel::programs::Read::Renames(height) => {
                kernel::programs::Reply::Renames(renames_at(ctx, height)?)
            }
            kernel::programs::Read::Lands(height) => {
                kernel::programs::Reply::Lands(lands(ctx, height)?)
            }
            other => return Err(::program::kernel_unasked(&other)),
        };
        Ok(abi::encode(&reply))
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        let height = ctx.env().height;
        Ok(match query {
            Query::At(height) | Query::ProgramsAt { at_height: height } => {
                let shown = Shown::to(ctx)?;
                Reply::Programs(shown.only(at(ctx, height)?, |entry| &entry.program))
            }
            Query::ViewsAt { at_height: height } => {
                let shown = Shown::to(ctx)?;
                Reply::Views(shown.only(views_at(ctx, height)?, |view| &view.name))
            }
            Query::Scheduled { page } => {
                let PageResponse {
                    height,
                    items,
                    next,
                } = to_land(ctx, &page)?;
                let items = items
                    .into_iter()
                    .map(|(at, change)| {
                        let by = BY.get(ctx, &at)?;
                        Ok(Pending {
                            height: at.0,
                            change,
                            by,
                        })
                    })
                    .collect::<Result<_, Error>>()?;
                Reply::Scheduled(PageResponse {
                    height,
                    items,
                    next,
                })
            }
            Query::Program(asked) => {
                let renames = renames_at(ctx, height)?;
                let moved = renames.into_iter().rev().find(|(from, _)| *from == asked);
                let program = moved.map_or(asked, |(_, to)| to);
                let shown = Shown::to(ctx)?;
                Reply::Program {
                    height,
                    entry: shown
                        .only(at(ctx, height)?, |entry| &entry.program)
                        .into_iter()
                        .find(|entry| entry.program == program),
                }
            }
            Query::Roles => Reply::Roles(roles_at(ctx, height)?),
            Query::Hooks(height) | Query::HooksAt { at_height: height } => {
                Reply::Hooks(hooks_at(ctx, height)?)
            }
            Query::Roster => {
                let Roster {
                    programs, views, ..
                } = roster(ctx, height, &[])?;
                let shown = Shown::to(ctx)?;
                let programs = programs.into_values().collect();
                let views = views.into_values().collect();
                Reply::Roster {
                    height,
                    programs: shown.only(programs, |entry| &entry.program),
                    views: shown.only(views, |view| &view.name),
                }
            }
            Query::Sources => {
                let shown = Shown::to(ctx)?;
                Reply::Sources {
                    height,
                    programs: shown.only(sources(ctx, height)?, |built| &built.program),
                }
            }
            Query::Owner(program) => Reply::Owner {
                height,
                holder: holder_of(ctx, &program)?,
            },
            Query::Renames(height) => Reply::Renames(renames_at(ctx, height)?),
            Query::Sections { page } => Reply::Sections(sections(ctx, height, &page)?),
            Query::Landed { page } => Reply::Landed(landed_page(ctx, &page)?),
            Query::Namespace(namespace) => Reply::Namespace {
                height,
                holder: NAMESPACES.get(ctx, &namespace)?,
            },
            Query::Lands(height) => Reply::Lands(lands(ctx, height)?),
        })
    }
}
