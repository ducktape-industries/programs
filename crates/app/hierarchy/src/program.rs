//! The program: one match over every op and one over every query, each handed to its rule, and a
//! program's rename moving the entries that name it.
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};

use crate::rules::{
    arrivals, create_folder, delete_folder, describe_folder, file, file_by_path, folder, holding,
    level, migrate_order, move_folder, rename_folder, renamed, trails, unfile, where_filed,
};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Hierarchy;

impl Program for Hierarchy {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(_ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn reply(_ctx: &ExecCtx, _id: &MessageId, _outcome: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        renamed(ctx, from, to)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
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
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Level { parent, page } => Reply::Level(level(ctx, &parent, &page)?),
            Query::Where { addresses } => Reply::Where(where_filed(ctx, &addresses)?),
            Query::Folder { folder: id } => Reply::Folder(folder(ctx, id)?),
            Query::Holds { addresses } => Reply::Holds(holding(ctx, &addresses)?),
            Query::Arrivals { after, limit } => Reply::Arrivals(arrivals(ctx, after, limit)?),
            Query::Trails { addresses } => Reply::Trails(trails(ctx, &addresses)?),
        })
    }
}
