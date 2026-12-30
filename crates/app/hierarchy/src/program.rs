//! The program: one match over every op and one over every query, each handed to its rule with
//! its addresses read under the ids the rows keep, and each answer's shown under the ids their
//! programs run as now.
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};

use crate::brought_back::bring_back;
use crate::emptying::emptying;
use crate::keep::{keep, kept_for};
use crate::names::{Kept, NAMES, shown, shown_parent, shown_placed, shown_steps};
use crate::registered::{
    are_ungrouped, end, moved, personal, register, register_made, registers_all, sweep, ungrouped,
};
use crate::rules::{
    create_folder, create_kept, delete_folder, describe_folder, file, file_by_path, file_kept,
    folder, holding, level, move_folder, rename_folder, trails, unfile, unfile_kept, where_filed,
    whole_level,
};
use crate::{Op, PROGRAM, Query, Reply, Sits};

pub struct Hierarchy;

impl Program for Hierarchy {
    const NAME: &'static str = PROGRAM;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Hierarchy: hierarchy_trait));
    const ASKS: ::program::implements::Traits = ::program::asks!();
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const LANDS_AFTER: &'static [&'static str] = &["programs"];
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.may_wait();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        moves::land(ctx, &[], &Op::CarryOn, crate::upgrade::carry_on)
    }

    fn reply(_ctx: &ExecCtx, _id: &MessageId, _outcome: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        NAMES.follow(ctx, from, to)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        match Kept::of(ctx).op(op)? {
            Op::CreateFolder {
                name,
                description,
                parent,
                spot,
            } => create_folder(ctx, &name, &description, parent, &spot).map(|_| ()),
            Op::RenameFolder { folder, name } => rename_folder(ctx, folder, &name),
            Op::DescribeFolder {
                folder,
                description,
            } => describe_folder(ctx, folder, &description),
            Op::MoveFolder {
                folder,
                parent,
                spot,
            } => move_folder(ctx, folder, parent, &spot),
            Op::DeleteFolder { folder } => delete_folder(ctx, folder),
            Op::File { filings } => file(ctx, &filings),
            Op::FileKept { filings } => file_kept(ctx, &filings),
            Op::Unfile { addresses } => unfile(ctx, &addresses),
            Op::UnfileKept { addresses } => unfile_kept(ctx, &addresses),
            Op::FileByPath { address, folders } => file_by_path(ctx, &address, &folders),
            #[allow(deprecated)]
            Op::Register { resources } => register(ctx, &resources),
            Op::RegisterMade {
                address,
                by,
                parent,
            } => register_made(ctx, address, by, parent),
            Op::End { addresses } => end(ctx, &addresses),
            Op::BringBack { address } => bring_back(ctx, &address),
            Op::RegistersAll => registers_all(ctx),
            Op::Sweep { program, page } => sweep(ctx, &program, &page),
            Op::Moved { moves } => moved(ctx, &moves),
            Op::CreateKept {
                name,
                description,
                spot,
            } => create_kept(ctx, &name, &description, &spot).map(|_| ()),
            Op::Keep { hooks } => keep(ctx, hooks),
            Op::CarryOn => crate::upgrade::carry_on(ctx),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        let kept = Kept::of(ctx);
        Ok(match query {
            Query::Level { parent, page } => {
                let level = level(ctx, &kept.parent(parent)?, &page)?;
                Reply::Level(level.try_map(|placed| shown_placed(ctx, placed))?)
            }
            Query::Where { addresses } => {
                let filed = where_filed(ctx, &kept.asked(&addresses)?)?.into_iter();
                let parents = filed.map(|(_, parent)| {
                    let parent = parent.map(|parent| shown_parent(ctx, parent));
                    parent.transpose()
                });
                Reply::Where(as_asked(addresses, parents.collect::<Result<_, _>>()?))
            }
            Query::Folder { folder: id } => Reply::Folder(folder(ctx, id)?),
            Query::Holds { addresses } => {
                let holds = holding(ctx, &kept.asked(&addresses)?)?;
                Reply::Holds(as_asked(addresses, answers(holds)))
            }
            Query::Trails { addresses } => {
                let trails = trails(ctx, &kept.asked(&addresses)?)?.into_iter();
                let trails = trails.map(|(_, steps)| {
                    let steps = steps.map(|steps| shown_steps(ctx, steps));
                    steps.transpose()
                });
                Reply::Trails(as_asked(addresses, trails.collect::<Result<_, _>>()?))
            }
            Query::Ungrouped { program, page } => {
                let ungrouped = ungrouped(ctx, &kept.program(program)?, &page)?;
                Reply::Ungrouped(ungrouped.try_map(|address| shown(ctx, address))?)
            }
            Query::Personal { account, page } => {
                let personal = personal(ctx, account, &page)?;
                Reply::Personal(personal.try_map(|address| shown(ctx, address))?)
            }
            Query::Kept { children } => {
                let owners = kept_for(ctx, &kept.asked_children(&children)?)?;
                Reply::Kept(as_asked(children, answers(owners)))
            }
            Query::IsUngrouped { addresses } => {
                let ungrouped = are_ungrouped(ctx, &kept.asked(&addresses)?);
                Reply::IsUngrouped(as_asked(addresses, ungrouped))
            }
            Query::LinksFound(ask) => {
                Reply::LinksFound(::store::found::answer(ctx, ask, |typed, page| {
                    crate::finding::links(ctx, typed, &page)
                })?)
            }
            Query::Emptying { folder, by, page } => {
                Reply::Emptying(emptying(ctx, folder, by, &page)?)
            }
            Query::WholeLevel { parent, page } => {
                let level = whole_level(ctx, &kept.parent(parent)?, &page)?;
                Reply::WholeLevel(level.try_map(|Sits { placed, is_over }| {
                    let placed = shown_placed(ctx, placed)?;
                    Ok(Sits { placed, is_over })
                })?)
            }
        })
    }
}

fn answers<K, T>(asked: Vec<(K, T)>) -> Vec<T> {
    asked.into_iter().map(|(_, answer)| answer).collect()
}

fn as_asked<K, T>(asked: Vec<K>, answers: Vec<T>) -> Vec<(K, T)> {
    asked.into_iter().zip(answers).collect()
}
