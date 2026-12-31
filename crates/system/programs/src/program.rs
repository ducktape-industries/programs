//! The program: what the kernel tells of each landing, every op and every query, each handed to
//! its rule.

use ::program::tools::Tools;
use ::program::{Error, ExecCtx, MessageId, Need, Outcome, Program, QueryCtx, decoded};
use abi::{carrier, kernel};

use crate::asked::{carries, changes, names};
use crate::keys::settle;
use crate::laid::Codes;
use crate::ran::upkeep;
use crate::readers::Shown;
use crate::rules::{
    Listed, Untold, as_one, at, before, cancel, carried, filled, fold, held_namespace, holder_of,
    hooks_at, init, landed_page, lands, let_update, lets_update, listed_views, name_label, needs,
    offices, own, own_namespace, preparations, prepared, program_at, renames_at, running, schedule,
    schedule_after, schedule_over, schedule_over_in, schedule_together, schedule_told,
    scheduled_page, sections, signers, sources, standing, told, unlanded_page, upgraded,
    version_at, views_at, waiting, written,
};
use crate::turns::land_as_one;
use crate::{Entry, Genesis, Op, Open, PROGRAM, Query, Reply};

pub struct Programs;

impl Program for Programs {
    const NAME: &'static str = PROGRAM;
    const FILLS: &'static [&'static str] = &[::program::abi::role::PROGRAMS];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [::program::schema::Table] = crate::kept::TABLES;

    const ASKS: ::program::implements::Traits = ::program::asks!();
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Programs: confirming_trait, followed_trait));

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
        init(ctx, decoded::<Genesis>(PROGRAM, "Genesis", params)?)
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        upgraded(upgrade.may_wait(), upgrade.from)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        if programs_contract::counts(&op) {
            identity_role::by_guard(ctx)?;
        }
        settle(ctx)?;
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
            Op::Fold => upkeep(ctx),
            Op::OwnNamespace { namespace, holder } => own_namespace(ctx, namespace, holder),
            #[allow(deprecated)]
            Op::ScheduleTold {
                blocks,
                change,
                expected,
                told,
            } => schedule_told(ctx, blocks, change, expected, told),
            Op::LetUpdate { account, may } => let_update(ctx, account, may),
            Op::ScheduleAfter {
                scheduled,
                expected,
                after,
            } => schedule_after(ctx, scheduled, expected, after),
            Op::ScheduleTogether { blocks, changes } => schedule_together(ctx, blocks, changes),
            Op::Schedule { blocks, changes } => schedule(ctx, blocks, changes),
        }
    }

    fn kernel(ctx: &ExecCtx, ask: kernel::Ask) -> Result<(), Error> {
        match ask {
            kernel::Ask::Programs(landing) => {
                settle(ctx)?;
                told(ctx, landing)
            }
            other => Err(::program::kernel_unasked(&other)),
        }
    }

    fn carrier(ctx: &ExecCtx, act: carrier::Act) -> Result<(), Error> {
        match act {
            carrier::Act::Programs(carrier::programs::Act::Prepared { code }) => {
                prepared(ctx, code)
            }
            other => Err(::program::carrier_unasked(&other)),
        }
    }

    fn carrier_access(_ctx: &QueryCtx, act: &carrier::Act) -> Result<Vec<Need>, Error> {
        match act {
            carrier::Act::Programs(_) => Ok(Vec::new()),
            other => Err(::program::carrier_unasked(other)),
        }
    }

    // How a change ended stands whoever refuses to hear it, and nothing waits on the run a `Fold` is
    // booked for.
    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn kernel_read(ctx: &QueryCtx, read: kernel::Read) -> Result<Vec<u8>, Error> {
        let kernel::Read::Programs(read) = read else {
            return Err(::program::kernel_unasked(&read));
        };
        let reply = match read {
            kernel::programs::Read::At(height) => {
                let wanted = Listed::wanted(ctx, height)?.programs(ctx)?;
                kernel::programs::Reply::Programs(Shown::to(ctx)?.programs(wanted))
            }
            kernel::programs::Read::Roles => {
                let wanted = Listed::wanted(ctx, ctx.env().height)?;
                kernel::programs::Reply::Roles(wanted.roles(ctx)?)
            }
            kernel::programs::Read::Hooks(height) => {
                kernel::programs::Reply::Hooks(hooks_at(ctx, height)?)
            }
            kernel::programs::Read::Renames(height) => {
                let wanted = Listed::wanted(ctx, height)?;
                kernel::programs::Reply::Renames(wanted.renames(ctx, height)?)
            }
            kernel::programs::Read::Lands(height) => {
                kernel::programs::Reply::Lands(lands(ctx, height)?)
            }
            kernel::programs::Read::Prepared(codes) => {
                let signed = codes.iter().map(|code| signers(ctx, code));
                kernel::programs::Reply::Prepared(signed.collect::<Result<_, Error>>()?)
            }
            kernel::programs::Read::Waiting(after) => {
                kernel::programs::Reply::Waiting(waiting(ctx, after)?)
            }
            kernel::programs::Read::AsOne(height) => {
                kernel::programs::Reply::AsOne(as_one(ctx, height)?)
            }
            other => return Err(::program::kernel_unasked(&other)),
        };
        Ok(abi::encode(&reply))
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        let height = ctx.env().height;
        let shown = Shown::to(ctx)?;
        let reply = match query {
            Query::At(height) => Reply::Programs(at(ctx, height)?),
            Query::ViewsAt { at_height: height } => Reply::Views(views_at(ctx, height)?),
            Query::Scheduled { page } => Reply::Scheduled(scheduled_page(ctx, &page)?),
            Query::Program(asked) => {
                let now = Untold::now(ctx)?;
                Reply::Program {
                    height: now.height(),
                    entry: program_at(ctx, &now, asked)?,
                }
            }
            Query::Roles => Reply::Roles(offices(ctx)?),
            Query::Filled => Reply::Filled(filled(ctx)?),
            Query::Hooks(height) => Reply::Hooks(hooks_at(ctx, height)?),
            Query::Roster => {
                let (height, listed) = Listed::now(ctx)?;
                Reply::Roster {
                    height,
                    programs: listed.programs(ctx)?,
                    views: listed.views(ctx)?,
                }
            }
            Query::Sources => {
                let (height, listed) = Listed::now(ctx)?;
                Reply::Sources {
                    height,
                    programs: sources(ctx, listed)?,
                }
            }
            Query::Owner(program) => Reply::Owner {
                height,
                holder: match shown.reads(&program) {
                    true => holder_of(ctx, &program)?,
                    false => None,
                },
            },
            Query::Renames(height) => Reply::Renames(renames_at(ctx, height)?),
            Query::Sections { page } => Reply::Sections(sections(ctx, &page)?),
            Query::Landed { page } => Reply::Landed(landed_page(ctx, &page)?),
            Query::Namespace(namespace) => Reply::Namespace {
                height,
                holder: held_namespace(ctx, &namespace)?,
            },
            Query::Lands(height) => Reply::Lands(lands(ctx, height)?),
            Query::Unlanded { page } => Reply::Unlanded(unlanded_page(ctx, &page)?),
            Query::MayUpdate { account } => Reply::MayUpdate(lets_update(ctx, account)?),
            Query::Preparations { page } => {
                let (needed, page) = preparations(ctx, &page)?;
                Reply::Preparations { needed, page }
            }
            Query::Needs { page } => Reply::Needs(needs(ctx, &page)?),
            Query::Before { names } => Reply::Before(before(ctx, &names)?),
            Query::LandAsOne => Reply::LandAsOne(land_as_one(version_at(ctx, ctx.env().height)?)),
            Query::Standing { names, at_height } => {
                Reply::Standing(standing(ctx, names, at_height)?)
            }
            Query::Programs { page } => Reply::Running(running(ctx, &page)?.into()),
            Query::Views { page } => Reply::ListedViews(listed_views(ctx, &page)?.into()),
            Query::Carried { section, page } => {
                Reply::Carried(carried(ctx, &section, &page)?.into())
            }
            Query::CarriedBy { program, sections } => {
                let entry = program_at(ctx, &Untold::now(ctx)?, program)?;
                let entry = entry.filter(|entry| shown.reads(&entry.program));
                let codes = Codes::of(ctx);
                let read = entry.map(|Entry { program, code, .. }| {
                    let named = sections.iter();
                    let read = named.map(|name| codes.section(&program, code, name));
                    read.collect::<Result<_, Error>>()
                });
                Reply::CarriedBy(read.transpose()?)
            }
            Query::Names {
                names: asked,
                at_height,
            } => Reply::Names(names(ctx, &shown, asked, at_height)?),
            Query::Changes { of, page } => Reply::Changes {
                as_one: land_as_one(version_at(ctx, height)?),
                page: changes(ctx, &shown, of, &page)?,
            },
            Query::Carries {
                programs,
                sections,
                page,
            } => Reply::Carries(carries(ctx, &shown, &programs, &sections, &page)?),
            Query::LinkPreviews(ask) => {
                let now = Untold::now(ctx)?;
                Reply::LinkPreviews(::store::labels::answer(ctx, ask, |path| {
                    name_label(ctx, &shown, &now, path)
                })?)
            }
            Query::Written { code } => Reply::Written(Open::of(&written(ctx, code)?)),
            Query::LinkEnds(ask) => Reply::LinkEnds(::store::ends::answer(ctx, ask, |path| {
                Ok(crate::announced::end(path))
            })?),
        };
        Ok(shown.only(reply))
    }
}
