//! The program: the account the host resolved, then every op and every
//! query, each handed to its function (`ops.rs`, `changes.rs`,
//! `queries.rs`, `reads.rs`, `change_queries.rs`).

use ::program::requires::Requires;
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};

use crate::already::Asked;
use crate::change_queries::{change, review_requests};
use crate::changes::{
    Draft, Edit, MergeRequest, RebaseRequest, SquashRequest, close, edit, merge_heads, open,
    rebase, repoint, squash, submit_review,
};
use crate::checks::{Report, status, statuses};
use crate::ops::{
    SettingsFields, configure, create, delete_branch, edit_settings, init, needs, protect, push,
    receive, resource, stage, touch,
};
use crate::queries::{
    advertise, closure, entries, history, listing, protected_branches, ref_names, refs, refs_after,
    refs_named, refs_under, repos, shallow, upload,
};
use crate::reads::{
    blob, comparison, comparisons, diff, lines, log, owned_repos, repo_card, repo_cards, tree,
};
use crate::state::{load_bounds, load_repo};
use crate::watchers::watch;
use crate::*;

pub struct Forge;

impl Program for Forge {
    const NAME: &'static str = crate::PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [::program::schema::Table] = crate::kept::TABLES;

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    const TOOL_FILES: ::program::tools::ToolFiles = &crate::tool::FILES;

    const REQUIRES: Requires = Requires {
        programs: &[conversations_contract::PROGRAM, forge_ci_contract::PROGRAM],
        roles: &[
            ::program::abi::role::OWNERSHIP,
            ::program::abi::role::SCHEDULER,
        ],
        halo: None,
    };

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
        init(ctx, params)?;
        crate::conversation::discuss(ctx);
        moves::founded(ctx, crate::upgrade::MOVES);
        crate::state::CHANGES_LISTED.begun(ctx);
        Ok(())
    }

    fn upgraded(ctx: &ExecCtx, _from: ::program::BlobId) -> Result<(), Error> {
        crate::upgrade::upgraded(ctx)
    }

    fn reply(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        crate::ci::answered(ctx, id, outcome)
    }

    /// Runs one op as the account the host resolved
    /// ([`ExecCtx::sender_account`]): a signed frame's key's account, a
    /// program's own, or the agent a program runs and sends it for (as
    /// harness does); never the chain itself, and never a key that holds no
    /// account. Every op names its repository; an accepted one marks it
    /// active.
    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        if let Some(output) = ran(ctx, op)? {
            ctx.set_return_data(output);
        }
        Ok(())
    }

    /// Git's own wire: the ref advertisement and upload-pack answer with
    /// git's bytes, unframed, so a git client reads them off the node as is.
    /// Every other query is one height-bearing [`Reply`], as borsh.
    fn answer(ctx: &QueryCtx, query: Query) -> Result<Vec<u8>, Error> {
        match &query {
            Query::Advertise { repo, service } => advertise(ctx, repo, *service),
            Query::Upload { repo, request } => upload(ctx, repo, request),
            _ => Ok(abi::encode(&Self::query(ctx, query)?)),
        }
    }

    fn access(ctx: &QueryCtx, op: &Op) -> Result<Vec<::program::Need>, Error> {
        needs(ctx, op)
    }

    fn resource(ctx: &QueryCtx, key: &str) -> Result<::program::Resource, Error> {
        resource(ctx, key)
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        crate::watchers::renamed(ctx, from, to)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        let height = ctx.env().height;
        let bounds = load_bounds(ctx)?;
        let scope = query.scope();
        let listing =
            |page: &PageRequest| listing(ctx, page.bounded(bounds.page_size as u64), scope.clone());
        Ok(match &query {
            Query::Tool(tool) => Reply::Tool {
                height,
                json: crate::tool::answer(ctx, tool.clone())?.to_string(),
            },
            Query::LinkPreviews(ask) => {
                Reply::LinkPreviews(::store::labels::answer(ctx, ask.clone(), |path| {
                    crate::previews::label(ctx, path)
                })?)
            }
            Query::LinkStandings(ask) => {
                Reply::LinkStandings(::store::standings::answer(ctx, ask.clone(), |path| {
                    crate::standings::standing(ctx, path)
                })?)
            }
            Query::Link { tail } => Reply::Link(crate::conversation::link(tail)),
            Query::LinkPreview { path, lines } => {
                Reply::LinkPreview(crate::previews::preview(ctx, &bounds, path, *lines)?)
            }
            // `answer` takes git's two queries before `query` sees them
            Query::Advertise { .. } | Query::Upload { .. } => {
                return Err(::program::invalid(
                    "a git-wire query answers git's bytes, not a Reply",
                ));
            }
            Query::Repos { page } => Reply::Repos {
                height,
                page: repos(ctx, &listing(page)?)?,
            },
            Query::RepoCards { page } => Reply::RepoCards {
                height,
                page: repo_cards(ctx, &bounds, &listing(page)?)?,
            },
            Query::Repo { repo } => Reply::Repo {
                height,
                repo: RepoInfo {
                    name: repo.clone(),
                    repo: load_repo(ctx, repo)?,
                },
                bounds,
            },
            Query::Refs { repo, page } => Reply::Refs {
                height,
                page: refs(ctx, repo, &listing(page)?)?,
            },
            Query::Log {
                repo,
                from,
                exclude,
                page,
            } => log(
                ctx,
                height,
                &bounds,
                repo,
                from,
                exclude.as_ref(),
                &listing(page)?,
            )?,
            Query::Tree {
                repo,
                at,
                path,
                page,
            } => tree(ctx, height, &bounds, repo, at, path, &listing(page)?)?,
            Query::Blob { repo, oid, range } => blob(ctx, height, &bounds, repo, oid, *range)?,
            Query::Lines { reads, page } => {
                lines(ctx, height, &bounds, reads.clone(), &listing(page)?)?
            }
            Query::Diff {
                repo,
                base,
                head,
                path,
                page,
            } => diff(
                ctx,
                height,
                &bounds,
                repo,
                base,
                head,
                path.as_deref(),
                &listing(page)?,
            )?,
            Query::Compare { repo, from, into } => {
                comparison(ctx, height, &bounds, repo, from, into)?
            }
            Query::Changes { repo, filter, page } => Reply::Changes {
                height,
                page: crate::change_lists::matching(
                    ctx,
                    repo,
                    filter,
                    &page
                        .bounded(bounds.page_size as u64)
                        .listing(ctx, scope.clone())?,
                )?,
            },
            Query::Change { repo, n, page } => change(ctx, height, repo, *n, &listing(page)?)?,
            Query::Review { repo, n, id } => Reply::Review {
                height,
                review: crate::state::review_asked(ctx, repo, *n, *id)?,
            },
            Query::ReviewRequests { principal, page } => Reply::ReviewRequests {
                height,
                page: review_requests(ctx, principal, &listing(page)?)?,
            },
            Query::Closure { repo, walk } => closure(ctx, height, &bounds, repo, walk)?,
            Query::Entries {
                repo,
                oids,
                first_entry_from,
            } => entries(ctx, height, &bounds, repo, oids, *first_entry_from)?,
            Query::History { repo, walk } => history(ctx, height, &bounds, repo, walk)?,
            Query::Shallow { repo, walk } => shallow(ctx, height, &bounds, repo, walk)?,
            Query::Compares { repo, into, from } => {
                comparisons(ctx, height, &bounds, repo, from, into)?
            }
            Query::Protected { repo, page } => Reply::Protected {
                height,
                page: protected_branches(ctx, repo, &listing(page)?)?,
            },
            Query::RefNames { repo, prefix, page } => Reply::RefNames {
                height,
                page: ref_names(ctx, repo, prefix, &listing(page)?)?,
            },
            Query::DiffStat {
                repo,
                base,
                head,
                page,
            } => crate::reads::diff_stat(ctx, height, &bounds, repo, base, head, &listing(page)?)?,
            Query::Statuses { repo, commit, page } => Reply::Statuses {
                height,
                page: statuses(ctx, repo, commit, &listing(page)?)?,
            },
            Query::Archived { repo } => Reply::Archived {
                height,
                archived: crate::queries::archived(ctx, repo)?,
            },
            Query::ArchivedRepos { page } => Reply::ArchivedRepos {
                height,
                page: crate::queries::archived_repos(ctx, &listing(page)?)?,
            },
            Query::Boundaries { repo, oids } => Reply::Boundaries {
                height,
                boundaries: crate::queries::boundaries(ctx, repo, oids)?,
            },
            Query::ReviewRequired { repo } => {
                load_repo(ctx, repo)?;
                Reply::ReviewRequired {
                    height,
                    required: crate::state::REVIEW_REQUIRED.has(ctx, repo),
                }
            }
            Query::StatusRequired { repo, page } => Reply::StatusRequired {
                height,
                page: crate::checks::required_statuses(ctx, repo, &listing(page)?)?,
            },
            Query::MergeLine { repo, into, page } => {
                let (staged, page) = crate::line::waiting(ctx, repo, into, &listing(page)?)?;
                Reply::MergeLine {
                    height,
                    staged,
                    page,
                }
            }
            Query::MergeTested { repo, into, page } => Reply::MergeTested {
                height,
                depth: crate::line::depth(ctx, repo)?,
                page: crate::line::tested(ctx, repo, into, &listing(page)?)?,
            },
            Query::MergeLeft { repo, n } => {
                crate::state::load_change(ctx, repo, *n)?;
                Reply::MergeLeft {
                    height,
                    left: crate::line::last_left(ctx, repo, *n)?,
                }
            }
            Query::RepoCount => Reply::RepoCount {
                height,
                repos: crate::listing::count(ctx)?,
            },
            Query::OwnedRepos { owner, page } => Reply::OwnedRepos {
                height,
                page: owned_repos(ctx, &bounds, owner, &listing(page)?)?,
            },
            Query::Bounds => Reply::Bounds { height, bounds },
            Query::FileLimit => Reply::FileLimit {
                height,
                bytes: crate::state::FILE_LIMIT.get(ctx)?,
            },
            Query::Discussable { kind, id } => {
                Reply::Discussable(crate::conversation::discussable(ctx, kind, id)?)
            }
            Query::Label { kind, id } => Reply::Label(crate::conversation::label(ctx, kind, id)?),
            Query::Words { change } => {
                Reply::Words(crate::told::words(ctx, &change.0)?.map(Box::new))
            }
            Query::Conversation { repo, n } => {
                Reply::Conversation(crate::conversation::conversation(ctx, repo, *n)?)
            }
            Query::Admits {
                repo,
                account,
                right,
            } => Reply::Admits {
                height,
                admitted: crate::admits::admits(ctx, repo, *account, *right)?,
            },
            Query::Folder {
                repo,
                at,
                into,
                path,
                page,
            } => Reply::Folder {
                height,
                page: crate::folder::folder(ctx, repo, at, into.as_deref(), path, &listing(page)?)?,
            },
            Query::Collection { .. } => Reply::Collection {
                height,
                collection: None,
                page: None,
            },
            Query::Reaches { oids } => Reply::Reaches {
                height,
                children: crate::collect::reaches(ctx, oids)?,
            },
            Query::Unreached => Reply::Unreached {
                height,
                unreached: crate::state::UNREACHED.get(ctx)?.unwrap_or_default(),
                newest_named: crate::state::NEWEST_NAMED.get(ctx)?,
            },
            Query::Commits {
                packed,
                after,
                limit,
            } => {
                let (commits, next) =
                    crate::collect::commits(ctx, *packed, after.as_deref(), *limit)?;
                Reply::Commits {
                    height,
                    commits,
                    next,
                }
            }
            Query::RefsAfter { repo, after, limit } => {
                refs_after(ctx, height, &bounds, repo, after.as_deref(), *limit)?
            }
            Query::ChangesListed { repo, filter, page } => {
                let listing = page.bounded(bounds.page_size as u64).listing(ctx, scope)?;
                let page = crate::change_lists::newest(ctx, repo, filter, &listing)?;
                Reply::ChangesListed(page)
            }
            Query::RepoCard { repo } => Reply::RepoCard(repo_card(ctx, &bounds, repo.clone())?),
            Query::RefsUnder { repo, prefix, page } => {
                let listing = page.bounded(bounds.page_size as u64).listing(ctx, scope)?;
                Reply::RefsUnder(refs_under(ctx, repo, prefix, &listing)?.into())
            }
            Query::RefsNamed { repo, names } => Reply::RefsNamed(refs_named(ctx, repo, names)?),
            Query::MergeStanding { repo, n } => {
                Reply::MergeStanding(crate::merging::standing(ctx, &bounds, repo, *n)?.into())
            }
        })
    }
}

impl Awaiting for Forge {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        match op {
            Op::MergeAsk { ref repo, n, .. } => {
                let repo = repo.clone();
                match ran(&ctx, op)? {
                    Some(stands) => {
                        ctx.set_return_data(stands);
                        Ok(())
                    }
                    None => crate::line::entered(&ctx, &repo, n).await,
                }
            }
            Op::Tool(ref tool) => {
                ctx.sender_account()?;
                crate::ops::writable(&ctx, &op)?;
                let said = crate::tool::run(&ctx, tool.clone()).await?;
                ctx.set_return_data(abi::encode(&said));
                Ok(())
            }
            op => <Forge as Program>::execute(&ctx, op),
        }
    }
}

pub(crate) fn ran(ctx: &ExecCtx, op: Op) -> Result<Option<Vec<u8>>, Error> {
    let repo = op.repo().map(str::to_owned);
    let actor = &Principal::Account(ctx.sender_account()?);
    let governed = crate::ops::governed(ctx, &op).map(str::to_owned);
    let changes_settings = crate::ops::changes_settings(&op);
    crate::ops::writable(ctx, &op)?;
    if let Asked::Stands(reply) = crate::already::asked(ctx, actor, &op)? {
        if let Some(repo) = &governed {
            crate::state::kept(ctx, repo, changes_settings)?;
        }
        return Ok(reply.map(|reply| abi::encode(&reply)));
    }
    let mut pushed = None;
    let reply = match op {
        Op::RequireReview { repo, required } => {
            load_repo(ctx, &repo)?;
            if required {
                crate::state::REVIEW_REQUIRED.insert(ctx, &repo);
            } else {
                crate::state::REVIEW_REQUIRED.remove(ctx, &repo);
            }
            Ok(None)
        }
        Op::RequireStatus {
            repo,
            context,
            reporter,
            required,
        } => crate::checks::set_required(ctx, &repo, context, reporter, required).map(|()| None),
        Op::SetMergeDepth { repo, depth } => {
            crate::line::set_depth(ctx, &repo, depth).map(|()| None)
        }
        Op::Watch { deliver } => return watch(ctx, deliver).map(|()| None),
        Op::Create { repo, hash } => create(ctx, actor, &repo, hash).map(|()| None),
        Op::Configure { repo, settings } => configure(ctx, &repo, settings).map(|()| None),
        Op::SettingsEdit {
            repo,
            head,
            allow_force,
            allow_delete,
        } => {
            let fields = SettingsFields {
                head,
                allow_force,
                allow_delete,
            };
            edit_settings(ctx, &repo, fields).map(|()| None)
        }
        Op::Push {
            repo,
            request,
            pack,
        } => push(ctx, &repo, &request, pack).map(|report| {
            pushed = Some(report);
            None
        }),
        Op::Merge {
            repo,
            into,
            from,
            expected_into,
            expected_from,
            result,
            change,
        } => {
            let merge = MergeRequest {
                into,
                from,
                expected_into,
                expected_from,
                result,
                change,
            };
            merge_heads(ctx, actor, &repo, merge).map(Some)
        }
        Op::ChangeOpen {
            repo,
            from,
            into,
            title,
            body,
            reviewers,
        } => {
            let draft = Draft {
                from,
                into,
                title,
                body,
                reviewers,
            };
            open(ctx, actor, &repo, draft).map(Some)
        }
        Op::ChangeEdit {
            repo,
            n,
            title,
            body,
            reviewers,
        } => {
            let fields = Edit {
                title,
                body,
                reviewers,
            };
            edit(ctx, &repo, n, fields).map(Some)
        }
        Op::ChangeClose { repo, n } => close(ctx, actor, &repo, n).map(Some),
        Op::ReviewSubmit { repo, n, review } => {
            submit_review(ctx, actor, &repo, n, review).map(Some)
        }
        Op::Stage { repo, pack } => stage(ctx, actor, &repo, pack).map(|()| None),
        Op::Receive {
            repo,
            pack,
            shallow,
            refs,
        } => receive(ctx, actor, &repo, pack, &shallow, &refs).map(|received| {
            ctx.set_return_data(abi::encode(&received));
            None
        }),
        Op::Unstage { repo } => {
            let more = crate::collect::given_up(ctx, actor, repo)?;
            ctx.set_return_data(abi::encode(&more));
            Ok(None)
        }
        Op::SquashMerge {
            repo,
            into,
            from,
            expected_into,
            expected_from,
            message,
            change,
        } => {
            let request = SquashRequest {
                into,
                from,
                expected_into,
                expected_from,
                message,
                change,
            };
            squash(ctx, actor, &repo, request).map(Some)
        }
        Op::Rebase {
            repo,
            n,
            onto,
            expected_head,
        } => {
            let request = RebaseRequest {
                n,
                onto,
                expected_head,
            };
            rebase(ctx, actor, &repo, request).map(Some)
        }
        Op::ChangeRepoint { repo, n, from } => repoint(ctx, &repo, n, from).map(Some),
        Op::DeleteBranch {
            repo,
            branch,
            expected,
        } => delete_branch(ctx, &repo, &branch, &expected).map(|()| None),
        Op::Protect {
            repo,
            branch,
            protected,
        } => protect(ctx, &repo, &branch, protected).map(|()| None),
        Op::Status {
            repo,
            commit,
            context,
            state,
            url,
        } => {
            let report = Report {
                commit,
                context,
                state,
                url,
            };
            status(ctx, actor, &repo, report).map(|()| None)
        }
        Op::SetTrain { .. } => {
            return Err(::program::wrong_state(
                "merge scheduling is retired: MergeAsk puts a change in its target's merge line, and SquashMerge merges at once where the repository requires no status",
            ));
        }
        Op::AdoptOwners { kind, after, limit } => {
            crate::adopt::adopt_owners(ctx, &kind, after, limit).map(|()| None)
        }
        Op::Discuss => {
            crate::conversation::discuss(ctx);
            Ok(None)
        }
        Op::Unwatch { program } => crate::watchers::unwatch(ctx, program).map(|()| None),
        Op::Migrate { .. } => store::Renamed::migrate().map(|()| None),
        Op::Archive { repo, archived } => crate::ops::archive(ctx, &repo, archived).map(|()| None),
        Op::Dispatch {
            repo,
            event_type,
            payload,
            at,
        } => crate::watchers::dispatch(ctx, actor, &repo, event_type, payload, &at).map(|()| None),
        Op::Unreached { step } => crate::collect::unreached(ctx, step).map(|()| None),
        Op::SetFileLimit { bytes } => crate::file_limit::set(ctx, bytes).map(|()| None),
        Op::CarryOn => crate::upgrade::carry_on(ctx).map(|()| None),
        Op::TellReviews { after, limit } => {
            crate::told::tell_reviews(ctx, after, limit).map(|next| {
                ctx.set_return_data(abi::encode(&next));
                None
            })
        }
        Op::IndexRepos { limit } => crate::listing::index_repos(ctx, limit).map(|done| {
            ctx.set_return_data(abi::encode(&done));
            None
        }),
        Op::Transferred { event } => crate::listing::heard(ctx, event).map(|()| None),
        Op::Retarget {
            repo,
            from,
            into,
            after,
            limit,
        } => crate::changes::retarget(ctx, &repo, &from, &into, after, limit).map(|next| {
            ctx.set_return_data(abi::encode(&next));
            None
        }),
        Op::Prune {
            repo,
            prefix,
            after,
            limit,
        } => crate::ops::prune(ctx, &repo, &prefix, after, limit).map(|next| {
            ctx.set_return_data(abi::encode(&next));
            None
        }),
        Op::MergeAsk {
            repo,
            n,
            expected_from,
        } => crate::line::enter(ctx, actor, &repo, n, &expected_from).map(|()| None),
        Op::MergeLeave { repo, n } => crate::line::leave(ctx, actor, &repo, n).map(Some),
        Op::MergeStage { repo, into } => crate::line::stage(ctx, &repo, &into).map(|()| None),
        Op::Tool(_) => Err(::program::invalid(
            "a tool may await files, so forge runs it in its awaiting execute",
        )),
        Op::MergeStageRefused {
            repo,
            into,
            refused,
        } => crate::line::booked_step_refused(ctx, &repo, &into, &refused).map(|()| None),
        Op::LetChecksGo { after, limit } => crate::let_checks_go::let_checks_go(ctx, after, limit)
            .map(|next| {
                ctx.set_return_data(abi::encode(&next));
                None
            }),
    }?;
    if let Some(repo) = &governed {
        crate::state::kept(ctx, repo, changes_settings)?;
    }
    if let Some(repo) = repo {
        touch(ctx, &repo, ctx.env().height)?;
    }
    Ok(pushed.or_else(|| reply.map(|reply| abi::encode(&reply))))
}
