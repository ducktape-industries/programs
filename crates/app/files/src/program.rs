//! The program: every op acts as the account the host resolved, and every op and
//! query is handed to its function in `ops.rs`, `commit.rs` or `queries.rs`.
use ::program::requires::{Halo, OnAComputer, Requires, WorksFor};
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};
use abi::role::halo::Capability;

use crate::commit::{ReadBy, commit};
use crate::queries;
use crate::{GuardKey, Op, Query, Reply, guard_key};

const RECORDED_AS_MADE: &str = "this recorded the owners of guarded paths from before ownership kept any, and nothing is sent in its place: a guarded path has its owner on record as it is made";

pub struct Files;

fn open_lanes(ctx: &ExecCtx) -> Result<(), Error> {
    halo_role::open_lane(ctx, crate::SEARCH_LANE, halo_role::Class::Client)
}

impl Program for Files {
    const NAME: &'static str = crate::PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const OWNS: &'static [::program::owns::Owns] =
        &[crate::state::GUARDED.owned(sentence::in_each!(crate::sentences::files_and_folders))];
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [::program::schema::Table] = crate::kept::TABLES;
    const TOOL_FILES: ::program::tools::ToolFiles = &crate::tool_answer::FILES;
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);

    const IMPLEMENTS: Option<::program::implements::Implements> = Some(
        ::program::implements!(Files: confirming_trait, files_trait, resource_trait, shareable_trait),
    );
    const ASKS: ::program::implements::Traits = ::program::asks!();

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[
            ::program::abi::role::SCHEDULER,
            ::program::abi::role::OWNERSHIP,
        ],
        halo: Some(Halo {
            grants: &[Capability::Lane, Capability::Secrets, Capability::Submit],
            targets: &["identity"],
            optional: &[],
        }),
    };

    const ON_A_COMPUTER: Option<OnAComputer> = Some(OnAComputer {
        title: "Files",
        says: "Searches inside sealed folders for those who can open them.",
        works_for: WorksFor::Unasked,
    });

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        open_lanes(ctx)
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.may_wait();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        open_lanes(ctx)?;
        moves::land(ctx, &[], &Op::CarryOn, crate::upgrade::carry_on)
    }

    #[allow(deprecated)]
    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        halo_role::signed_by_an_account_or_node(ctx)?;
        if let Op::DropWatch = op {
            return crate::watchers::drop_kept(ctx);
        }
        if let Op::OpenLanes = op {
            return open_lanes(ctx);
        }
        if let Op::SweepRemoved = op {
            return crate::lines::sweep_removed(ctx);
        }
        if let Op::CarryOn = op {
            return crate::upgrade::carry_on(ctx);
        }
        let writer = ctx.sender()?;
        match op {
            Op::Commit {
                base,
                message,
                changes,
            } => {
                crate::sealed::plain(ctx, &changes)?;
                commit(ctx, writer, base, message, changes, ReadBy::Anyone).map(drop)
            }
            Op::DropWatch => Ok(()),
            Op::SetFileLimit { bytes } => crate::file_limit::set(ctx, bytes),
            Op::Guard { path } => crate::guards::guard(ctx, path),
            Op::Unguard { path } => {
                crate::sealed::unguarded(ctx, &path)?;
                crate::guards::unguard(ctx, path)
            }
            Op::AdoptOwners { .. } => Err(::program::invalid(RECORDED_AS_MADE)),
            Op::Vacate { paths } => crate::guards::vacate(ctx, paths),
            Op::OpenLanes => Ok(()),
            Op::SweepRemoved => Ok(()),
            Op::CarryOn => Ok(()),
            Op::PublishPersonal {
                path,
                epoch,
                sequence,
                mode,
                changes,
            } => crate::sealed::updates::publish(ctx, path, epoch, sequence, mode, changes),
            Op::SealPersonal { path, key } => {
                crate::sealed::personal::create(ctx, path, crate::OWN_FOLDER.into(), key)
            }
            Op::SealProgramPersonal { path, program, key } => {
                crate::sealed::personal::create(ctx, path, program, key)
            }
            Op::CloseSealed { path, key } => crate::sealed::close(ctx, writer, path, key),
            Op::SealFolderBeside { path, key, to } => {
                crate::sealed::seal_beside(ctx, path, key, to)
            }
            Op::SealPersonalBeside {
                path,
                key,
                to,
                first,
            } => crate::sealed::personal::beside(ctx, path, key, to, first),
            Op::RequestFolderKey {
                path,
                epoch,
                recipient,
            } => crate::sealed::personal::request(ctx, path, epoch, recipient),
            Op::DeliverFolderKeys {
                path,
                epoch,
                answers,
            } => crate::sealed::personal::deliver(ctx, path, epoch, answers),
            Op::RotateFolderKey { path, change } => {
                crate::sealed::personal::rotate(ctx, path, change)
            }
            Op::SealFolder {
                path,
                read,
                recover,
                audit,
                layout,
            } => crate::sealed::seal_folder(ctx, path, read, recover, audit, layout),
            Op::PublishKeyPackages {
                key_packages,
                last_resort,
            } => crate::sealed::publish_key_packages::<mls_groups::Asked>(
                ctx,
                &ctx.env().program,
                key_packages,
                last_resort,
                crate::sealed::ANY_FOLDER,
            ),
            Op::CommitFolder {
                path,
                commit,
                welcome,
                chain,
            } => crate::sealed::commit_folder(ctx, path, commit, welcome, chain),
            Op::Rejoin { path } => crate::sealed::rejoin(ctx, path),
            Op::SealedCommit {
                folder,
                epoch,
                base,
                message,
                changes,
            } => crate::sealed::sealed_commit(ctx, writer, folder, epoch, base, message, changes),
            Op::Tool(tool) => {
                let json = crate::tool_answer::run(ctx, tool)?.to_string();
                ctx.set_return_data(::program::abi::encode(&crate::tool::ToolSaid { json }));
                Ok(())
            }
        }
    }

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    // the only messages files wants answered are its watchers': a refusal there keeps the commit
    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn access(ctx: &QueryCtx, op: &Op) -> Result<Vec<::program::Need>, Error> {
        crate::gate::needs(ctx, op)
    }

    fn access_by_trait(
        _: &QueryCtx,
        called: &::program::implements::Called,
    ) -> Result<Vec<::program::Need>, Error> {
        crate::by_trait::needs(called)
    }

    fn resource(ctx: &QueryCtx, key: &str) -> Result<::program::Resource, Error> {
        crate::gate::resource(ctx, key)
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        crate::watchers::renamed(ctx, from, to)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::LinkEnds(ask) => Ok(Reply::LinkEnds(::store::ends::answer(ctx, ask, |path| {
                crate::watchers::end(ctx, path)
            })?)),
            Query::LinkContents(ask) => {
                Ok(Reply::LinkContents(crate::previews::contents(ctx, ask)?))
            }
            Query::LinkPreviews(ask) => Ok(Reply::LinkPreviews(::store::labels::answer(
                ctx,
                ask,
                |path| crate::previews::label(ctx, path),
            )?)),
            Query::LinkThings(ask) => {
                let starts = crate::things::starts(ctx)?;
                let things = ::store::things::answer(ctx, ask, |path| {
                    crate::things::thing(ctx, &starts, path)
                })?;
                Ok(Reply::LinkThings(things))
            }
            Query::LinksListed(ask) => {
                let listed =
                    ::store::things::listing(ask, |page| crate::things::listed(ctx, &page));
                Ok(Reply::LinksListed(listed?))
            }
            Query::LinkPreview { path, lines } => Ok(Reply::LinkPreview(crate::previews::preview(
                ctx, &path, lines,
            )?)),
            Query::Head => Ok(Reply::Head(queries::head(ctx)?)),
            Query::Snapshot { id } => Ok(Reply::Snapshot(queries::snapshot(ctx, &id)?)),
            Query::History { page } => Ok(Reply::History(queries::history(ctx, &page)?)),
            Query::Commits { page } => Ok(Reply::History(crate::commits::page(ctx, &page)?)),
            Query::Stat { path, at } => {
                let (snapshot, entry) = queries::stat(ctx, &path, at.as_ref())?;
                Ok(Reply::Stat { snapshot, entry })
            }
            Query::List { path, at, page } => {
                let (snapshot, entries) = queries::list(ctx, &path, at.as_ref(), &page)?;
                Ok(Reply::Listing { snapshot, entries })
            }
            Query::Read {
                path,
                at,
                offset,
                len,
            } => Ok(Reply::Contents(queries::read(
                ctx,
                &path,
                at.as_ref(),
                offset,
                len,
            )?)),
            Query::Find { prefix, at, page } => {
                let (snapshot, entries) = queries::find(ctx, &prefix, at.as_ref(), &page)?;
                Ok(Reply::Listing { snapshot, entries })
            }
            Query::Grep {
                pattern,
                prefix,
                at,
                page,
            } => {
                let (snapshot, hits) = queries::grep(ctx, &pattern, &prefix, at.as_ref(), &page)?;
                Ok(Reply::Hits { snapshot, hits })
            }
            Query::Diff { from, to, prefix } => {
                Ok(Reply::Diff(queries::diff(ctx, &from, &to, &prefix)?))
            }
            Query::Changes {
                from,
                to,
                prefix,
                page,
            } => Ok(Reply::Changes(queries::changes(
                ctx, &from, &to, &prefix, &page,
            )?)),
            Query::Entries { paths } => Ok(Reply::Entries(queries::entries(ctx, &paths)?)),
            Query::Folder { path, page } => Ok(Reply::Rows(queries::folder(ctx, &path, &page)?)),
            Query::WithExtension { extension, page } => {
                let found = crate::extensions::find(ctx, &extension, &page)?;
                Ok(Reply::Rows(queries::rows(found)))
            }
            Query::Spans { file, offset, len } => Ok(Reply::Spans(crate::objects::spans(
                ctx, &file, offset, len,
            )?)),
            Query::LastChange { path } => Ok(Reply::LastChange(queries::last_change(ctx, &path)?)),
            Query::Listing { path, page } => Ok(Reply::Rows(queries::listing(ctx, &path, &page)?)),
            Query::LastChanges { paths } => {
                Ok(Reply::LastChanges(queries::last_changes(ctx, &paths)?))
            }
            Query::ChangedSince { path, snapshot } => Ok(Reply::ChangedSince(
                queries::changed_since(ctx, &path, &snapshot)?,
            )),
            Query::Guarded { path } => {
                Ok(Reply::Guarded(match crate::sight::hidden(ctx, &path)? {
                    true => None,
                    false => crate::guards::guarded(ctx, &path)?,
                }))
            }
            Query::GuardKey { path } => {
                Ok(Reply::GuardKey(match crate::sight::hidden(ctx, &path)? {
                    true => None,
                    false => crate::guards::guarded(ctx, &path)?.map(|guarded| GuardKey {
                        key: guard_key(&guarded),
                        guarded,
                    }),
                }))
            }
            Query::GuardedBeneath { path, page } => {
                Ok(Reply::Paths(crate::guards::beneath(ctx, &path, &page)?))
            }
            Query::Homes { accounts } => Ok(Reply::Homes(crate::homes::homes(ctx, accounts)?)),
            Query::Owner { path } => Ok(Reply::Owner(match crate::sight::hidden(ctx, &path)? {
                true => None,
                false => crate::guards::owner(ctx, &path)?,
            })),
            Query::GrepAny {
                patterns,
                fold,
                prefix,
                at,
                page,
            } => {
                let (snapshot, hits) =
                    queries::grep_any(ctx, &patterns, fold, &prefix, at.as_ref(), &page)?;
                Ok(Reply::Found { snapshot, hits })
            }
            Query::GrepFiles {
                patterns,
                fold,
                prefix,
                at,
                count,
                page,
            } => {
                let (snapshot, files) =
                    queries::grep_files(ctx, &patterns, fold, &prefix, at.as_ref(), count, &page)?;
                Ok(Reply::Matched { snapshot, files })
            }
            Query::PersonalUpdates { path, since, page } => Ok(Reply::PersonalUpdates(
                crate::sealed::updates::since(ctx, &path, since, page)?,
            )),
            Query::PersonalContents { path, since, page } => Ok(Reply::PersonalContents(
                crate::sealed::updates::contents(ctx, &path, since, page)?,
            )),
            Query::PersonalApplied { path, device } => Ok(Reply::PersonalApplied(
                crate::sealed::updates::applied(ctx, &path, device)?,
            )),
            Query::PersonalFolder { path } => Ok(Reply::PersonalFolder(
                crate::sealed::personal_state(ctx, &path)?,
            )),
            Query::PersonalOf { account } => Ok(Reply::PersonalFolder(
                crate::sealed::personal::of(ctx, account, crate::OWN_FOLDER.into())?,
            )),
            Query::ProgramPersonalOf { account, program } => Ok(Reply::PersonalFolder(
                crate::sealed::personal::of(ctx, account, program)?,
            )),
            Query::FolderHolders { path, page } => Ok(Reply::FolderHolders(
                crate::sealed::personal::holders(ctx, &path, &page)?,
            )),
            Query::FolderStart { path } => {
                let folder = crate::sealed::folder_of(&path)?;
                Ok(Reply::FolderStart(crate::sealed::generation(ctx, &folder)?))
            }
            Query::FolderBeside { path } => {
                Ok(Reply::FolderBeside(crate::sealed::beside(ctx, &path)?))
            }
            Query::PersonalBefore {
                account,
                program,
                page,
            } => Ok(Reply::PersonalFolders(crate::sealed::personal::before(
                ctx, account, program, &page,
            )?)),
            Query::FolderRequest {
                path,
                epoch,
                signer,
            } => {
                let folder = crate::sealed::folder_of(&path)?;
                Ok(Reply::FolderRequest(
                    crate::state::REQUESTS.get(ctx, &(folder, epoch, signer))?,
                ))
            }
            Query::FolderRequests { path, epoch, page } => Ok(Reply::FolderRequests(
                crate::sealed::personal::pending(ctx, path, epoch, page)?,
            )),
            Query::FolderGrant {
                path,
                epoch,
                signer,
            } => {
                let folder = crate::sealed::folder_of(&path)?;
                Ok(Reply::FolderGrant(
                    crate::state::GRANTS.get(ctx, &(folder, epoch, signer))?,
                ))
            }
            Query::Sealed { path } => Ok(Reply::Sealed(crate::sealed::state(ctx, &path)?)),
            Query::SealedTo { paths } => {
                Ok(Reply::SealedTo(crate::sealed::sealed_to(ctx, &paths)?))
            }
            Query::FolderCommits { path, from, limit } => {
                let folder = crate::sealed::folder_of(&path)?;
                let commits = crate::sealed::commits(
                    ctx,
                    &folder,
                    crate::sealed::generation(ctx, &folder)?,
                    from,
                    limit,
                )?;
                Ok(Reply::Commits(commits))
            }
            Query::FolderWelcome { path, epoch } => {
                let folder = crate::sealed::folder_of(&path)?;
                Ok(Reply::Welcome(crate::sealed::welcome(
                    ctx,
                    &folder,
                    crate::sealed::generation(ctx, &folder)?,
                    epoch,
                )?))
            }
            Query::KeyPackages { devices } => {
                Ok(Reply::KeyPackages(crate::sealed::key_packages::<
                    mls_groups::Asked,
                >(
                    ctx,
                    &ctx.env().program,
                    &devices,
                    crate::sealed::ANY_FOLDER,
                )?))
            }
            Query::FileLimit => Ok(Reply::FileLimit(crate::state::FILE_LIMIT.get(ctx)?)),
            Query::Chain { path, from, limit } => {
                Ok(Reply::Chain(crate::sealed::chain(ctx, &path, from, limit)?))
            }
            Query::Readers { path, after, limit } => Ok(Reply::Readers(crate::sealed::readers_of(
                ctx, &path, after, limit,
            )?)),
            Query::FindByName { text, under, page } => {
                let found = crate::names::find(ctx, &text, &under, &page)?;
                Ok(Reply::Rows(crate::queries::rows(found)))
            }
            Query::LinksFound(ask) => {
                let found = ::store::found::answer(ctx, ask, |typed, page| {
                    crate::names::links(ctx, typed, &page)
                })?;
                Ok(Reply::LinksFound(found))
            }
            Query::LinksInside(ask) => Ok(Reply::LinksInside(crate::inside::links(ctx, &ask)?)),
            Query::FindByExtension { extension, page } => {
                let entries = crate::extensions::find(ctx, &extension, &page)?;
                let snapshot = crate::state::HEAD.get(ctx)?.map(|head| head.id);
                Ok(Reply::Listing { snapshot, entries })
            }
            Query::Tool(tool) => crate::tool_answer::answer(ctx, tool),
        }
    }
}
