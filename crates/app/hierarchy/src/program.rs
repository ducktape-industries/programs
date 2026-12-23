//! The program: one match over every op and one over every query, each handed to its rule with
//! its addresses read under their programs' ids now, and a program's rename moving the entries
//! that name it and its keep hooks.
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};

use crate::keep::{keep, kept_for};
use crate::now::Now;
use crate::registered::{
    end, moved, personal, register, register_made, registers_all, sweep, ungrouped,
};
use crate::rules::{
    arrivals, create_folder, create_kept, delete_folder, describe_folder, file, file_by_path,
    folder, holding, level, migrate_order, move_folder, rename_folder, renamed, trails, unfile,
    where_filed,
};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Hierarchy;

impl Program for Hierarchy {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;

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

    fn upgraded(ctx: &ExecCtx, _from: ::program::BlobId) -> Result<(), Error> {
        crate::upgrade::carry_on(ctx)
    }

    fn reply(_ctx: &ExecCtx, _id: &MessageId, _outcome: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        renamed(ctx, from, to)?;
        crate::keep::renamed(ctx, from, to)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match Now::read(ctx)?.op(op)? {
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
            Op::Unfile { addresses } => unfile(ctx, &addresses),
            Op::FileByPath { address, folders } => file_by_path(ctx, &address, &folders),
            Op::MigrateOrder => migrate_order(),
            Op::Register { resources } => register(ctx, &resources),
            Op::RegisterMade {
                address,
                by,
                parent,
            } => register_made(ctx, address, by, parent),
            Op::End { addresses } => end(ctx, &addresses),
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
        Ok(match query {
            Query::Level { parent, page } => {
                let parent = Now::read(ctx)?.parent(parent)?;
                Reply::Level(level(ctx, &parent, &page)?)
            }
            Query::Where { addresses } => {
                let now = Now::read(ctx)?.asked(&addresses);
                Reply::Where(as_asked(addresses, where_filed(ctx, &now)?))
            }
            Query::Folder { folder: id } => Reply::Folder(folder(ctx, id)?),
            Query::Holds { addresses } => {
                let now = Now::read(ctx)?.asked(&addresses);
                Reply::Holds(as_asked(addresses, holding(ctx, &now)?))
            }
            Query::Arrivals { after, limit } => Reply::Arrivals(arrivals(ctx, after, limit)?),
            Query::Trails { addresses } => {
                let now = Now::read(ctx)?.asked(&addresses);
                Reply::Trails(as_asked(addresses, trails(ctx, &now)?))
            }
            Query::Ungrouped { program, page } => {
                let program = Now::read(ctx)?.program(program);
                Reply::Ungrouped(ungrouped(ctx, &program, &page)?)
            }
            Query::Personal { account, page } => Reply::Personal(personal(ctx, account, &page)?),
            Query::Kept { children } => {
                let now = Now::read(ctx)?.asked_children(&children);
                Reply::Kept(as_asked(children, kept_for(ctx, &now)?))
            }
        })
    }
}

fn as_asked<K, T>(asked: Vec<K>, answers: Vec<(K, T)>) -> Vec<(K, T)> {
    asked
        .into_iter()
        .zip(answers)
        .map(|(asked, (_, answer))| (asked, answer))
        .collect()
}
