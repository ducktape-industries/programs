//! The program: the account the host resolved, then every op and every query, each handed to its
//! function (`ops.rs`, `changes.rs`, `queries.rs`, `reads.rs`, `change_queries.rs`). What a listener
//! refused to hear undoes nothing.

use ::program::requires::Requires;
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};

use crate::already::Asked;
use crate::change_queries::{change, review_requests};
use crate::changes::{
    Amend, Draft, Edit, MergeRequest, RebaseRequest, SquashRequest, amend, close, edit,
    merge_heads, open, rebase, repoint, squash, submit_review,
};
use crate::checks::{Report, status, statuses};
use crate::ops::{
    SettingsFields, configure, create, delete_branch, edit_settings, init, needs, protect, push,
    receive, resource, stage, touch,
};
use crate::queries::{
    advertise, by_activity, closure, down_from, entries, history, protected_branches, ref_names,
    refs, refs_after, refs_back, refs_named, refs_under, repos, shallow, upload,
};
use crate::reads::{
    blob, comparison, comparisons, diff, lines, log, owned_repos, repo_card, repo_cards, tree,
};
use crate::state::{load_bounds, load_repo};
use crate::*;

const RECORDED_AS_MADE: &str = "this recorded the owners of repositories, changes and reviews from before ownership kept any, and nothing is sent in its place: each has its owner on record as it is made";

pub struct Forge;

impl Program for Forge {
    const NAME: &'static str = crate::PROGRAM;
    const IMPLEMENTS: Option<::program::implements::Implements> = Some(
        ::program::implements!(Forge: figures_trait, forge_trait, notifier_trait, resource_trait),
    );
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const OWNS: &'static [::program::owns::Owns] = &[
        crate::state::CUSTODY.owned(sentence::in_each!(crate::sentences::forge_repositories)),
        crate::state::SETTINGS_CUSTODY.owned(sentence::in_each!(
            crate::sentences::forge_repository_settings
        )),
        crate::state::AUTHORSHIP.owned(sentence::in_each!(crate::sentences::forge_changes)),
        crate::state::REVIEWS.owned(sentence::in_each!(crate::sentences::forge_reviews)),
    ];
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [::program::schema::Table] = crate::kept::TABLES;
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);

    const ASKS: ::program::implements::Traits = ::program::asks!();

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    const TOOL_FILES: ::program::tools::ToolFiles = &crate::tool::FILES;

    const REQUIRES: Requires = Requires {
        programs: &[forge_ci_contract::PROGRAM],
        roles: &[
            ::program::abi::role::OWNERSHIP,
            ::program::abi::role::SCHEDULER,
            messaging_trait::NAME,
        ],
        halo: None,
    };

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
        init(ctx, params)?;
        moves::founded(ctx, crate::upgrade::MOVES);
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        crate::upgrade::upgraded(ctx)
    }

    fn reply(_ctx: &ExecCtx, _id: &MessageId, _outcome: &Outcome) -> Result<(), Error> {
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
        let bounded = |page: &PageRequest| page.bounded(bounds.page_size as u64);
        let listing = |page: &PageRequest| bounded(page).listing(ctx, scope.clone());
        let by_activity = |page: &PageRequest| by_activity(ctx, bounded(page), scope.clone());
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
            Query::LinkEnds(ask) => {
                Reply::LinkEnds(::store::ends::answer(ctx, ask.clone(), |path| {
                    crate::link_ends::end(ctx, path)
                })?)
            }
            Query::LinkThings(ask) => {
                Reply::LinkThings(::store::things::answer(ctx, ask.clone(), |path| {
                    crate::things::thing(ctx, path)
                })?)
            }
            Query::LinksFound(ask) => {
                let found = ::store::found::answer(ctx, ask.clone(), |typed, page| {
                    crate::finding::links(ctx, typed, &bounded(&page))
                });
                Reply::LinksFound(found?)
            }
            Query::LivesAt { repo } => {
                load_repo(ctx, repo)?;
                Reply::LivesAt(crate::state::LIVES_AT.get(ctx, repo)?)
            }
            Query::LinksInside(ask) => Reply::LinksInside(crate::inside::links(ctx, &bounds, ask)?),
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
                page: repos(ctx, &by_activity(page)?)?,
            },
            Query::RepoCards { page } => Reply::RepoCards {
                height,
                page: repo_cards(ctx, &bounds, &by_activity(page)?)?,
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
                |commits| down_from(ctx, bounded(page), scope.clone(), commits),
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
                page: crate::change_lists::matching(ctx, repo, filter, &listing(page)?)?,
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
            Query::MergeAskedAt { repo, n } => {
                crate::state::load_change(ctx, repo, *n)?;
                Reply::MergeAskedAt(crate::state::MERGE_ASKED_AT.get(ctx, &(repo.clone(), *n))?)
            }
            Query::ClosedAt { repo, n } => {
                crate::state::load_change(ctx, repo, *n)?;
                Reply::ClosedAt(crate::state::CLOSED_AT.get(ctx, &(repo.clone(), *n))?)
            }
            Query::MergeTimes { page } => Reply::MergeTimes(crate::merge_times::listed(ctx, page)?),
            Query::RepoCount => Reply::RepoCount {
                height,
                repos: crate::listing::count(ctx)?,
            },
            Query::OwnedRepos { owner, page } => Reply::OwnedRepos {
                height,
                page: owned_repos(ctx, &bounds, owner, &by_activity(page)?)?,
            },
            Query::Bounds => Reply::Bounds { height, bounds },
            Query::FileLimit => Reply::FileLimit {
                height,
                bytes: crate::state::FILE_LIMIT.get(ctx)?,
            },
            Query::Discussable { kind, id } => {
                Reply::Discussable(crate::conversation::access(ctx, kind, id)?.map(Into::into))
            }
            Query::Label { kind, id } => Reply::Label(crate::conversation::label(ctx, kind, id)?),
            Query::Words { change } => {
                notifier_trait::for_the_seat(ctx)?;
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
            Query::Reaches { oids } => Reply::Reaches {
                height,
                children: crate::held::reaches(ctx, oids)?,
            },
            Query::Unreached => Reply::Unreached {
                height,
                unreached: crate::state::UNREACHED.get(ctx)?.unwrap_or_default(),
                newest_named: None,
            },
            Query::Commits {
                packed,
                after,
                limit,
            } => {
                let (commits, next) = crate::held::commits(ctx, *packed, after.as_deref(), *limit)?;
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
                let page = crate::change_lists::newest(ctx, repo, filter, &listing(page)?)?;
                Reply::ChangesListed(page)
            }
            Query::RepoCard { repo } => Reply::RepoCard(repo_card(ctx, &bounds, repo.clone())?),
            Query::RefsUnder { repo, prefix, page } => {
                Reply::RefsUnder(refs_under(ctx, repo, prefix, &listing(page)?)?.into())
            }
            Query::RefsBack { repo, prefix, page } => {
                Reply::RefsUnder(refs_back(ctx, repo, prefix, &listing(page)?)?.into())
            }
            Query::RefsNamed { repo, names } => Reply::RefsNamed(refs_named(ctx, repo, names)?),
            Query::MergeStanding { repo, n } => {
                Reply::MergeStanding(crate::merging::standing(ctx, &bounds, repo, *n)?.into())
            }
            Query::Access { repo } => {
                let [push, settings] = crate::admits::access(ctx, repo)?;
                Reply::Access {
                    height,
                    push,
                    settings,
                }
            }
        })
    }
}

impl Awaiting for Forge {
    /// Runs one op as the account the host resolved
    /// ([`ExecCtx::sender_account`]): a signed frame's key's account, a
    /// program's own, or the agent a program runs and sends it for (as
    /// harness does); never the chain itself, and never a key that holds no
    /// account. Every op names its repository; an accepted one marks it
    /// active. What it made happen is told to CI before it answers.
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        let ends = crate::ends::of(&op);
        let answer = match op {
            Op::Tool(ref tool) => {
                ctx.sender_account()?;
                crate::ops::writable(&ctx, &op)?;
                said(crate::tool::run(&ctx, tool.clone()).await?)
            }
            op => ran(&ctx, op)?,
        };
        let became = crate::ends::told(&ctx, ends, answer.is_some()).await?;
        if let Some(output) = became.and_then(said).or(answer) {
            ctx.set_return_data(output);
        }
        Ok(())
    }
}

fn said(answer: impl borsh::BorshSerialize) -> Option<Vec<u8>> {
    Some(abi::encode(&answer))
}

#[allow(deprecated)]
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
        return Ok(reply.and_then(said));
    }
    let answer = match op {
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
        } => crate::checks::set_required(ctx, &repo, context, reporter, required).map(said),
        Op::SetMergeDepth { repo, depth } => {
            crate::line::set_depth(ctx, &repo, depth).map(|()| None)
        }
        Op::DropWatch => return crate::watchers::drop_kept(ctx).map(|()| None),
        Op::TellApproval { repo, n } => crate::approval::tell(ctx, &repo, n).map(|()| None),
        Op::LivesAt { repo, at } => crate::copies::lives_at(ctx, &repo, at).map(|()| None),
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
        } => push(ctx, actor, &repo, &request, pack).map(Some),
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
            merge_heads(ctx, actor, &repo, merge).map(said)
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
            open(ctx, actor, &repo, draft).map(said)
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
            edit(ctx, &repo, n, fields).map(said)
        }
        Op::ChangeAmend {
            repo,
            n,
            title,
            body,
            add,
            remove,
        } => {
            let fields = Amend {
                title,
                body,
                add,
                remove,
            };
            amend(ctx, &repo, n, fields).map(said)
        }
        Op::ChangeClose { repo, n } => close(ctx, actor, &repo, n).map(said),
        Op::ReviewSubmit { repo, n, review } => {
            submit_review(ctx, actor, &repo, n, review).map(said)
        }
        Op::Stage { repo, pack } => stage(ctx, actor, &repo, pack).map(|()| None),
        Op::Receive {
            repo,
            pack,
            shallow,
            refs,
        } => receive(ctx, actor, &repo, pack, &shallow, &refs).map(said),
        Op::Unstage { repo } => crate::stages::given_up(ctx, actor, repo).map(said),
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
            squash(ctx, actor, &repo, request).map(said)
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
            rebase(ctx, actor, &repo, request).map(said)
        }
        Op::ChangeRepoint { repo, n, from } => repoint(ctx, &repo, n, from).map(said),
        Op::ChangeRetarget { repo, n, into } => {
            crate::changes::retarget_one(ctx, &repo, n, into).map(said)
        }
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
        Op::AdoptOwners { .. } => Err(::program::invalid(RECORDED_AS_MADE)),
        Op::Archive { repo, archived } => crate::ops::archive(ctx, &repo, archived).map(|()| None),
        Op::Dispatch {
            repo,
            event_type,
            payload,
            at,
        } => crate::watchers::dispatch(ctx, actor, &repo, event_type, payload, &at).map(|()| None),
        Op::SetFileLimit { bytes } => crate::file_limit::set(ctx, bytes).map(|()| None),
        Op::CarryOn => crate::upgrade::carry_on(ctx).map(|()| None),
        Op::Transferred { event } => {
            let crate::KeyEvent::Transferred { key } = event;
            crate::listing::changed_hands(ctx, &key).map(|()| None)
        }
        Op::Retarget {
            repo,
            from,
            into,
            after: _,
            limit,
        } => crate::changes::retarget(ctx, &repo, &from, &into, limit).map(said),
        Op::Prune {
            repo,
            prefix,
            after,
            limit,
        } => crate::ops::prune(ctx, &repo, &prefix, after, limit).map(said),
        Op::MergeAsk {
            repo,
            n,
            expected_from,
        } => crate::line::enter(ctx, actor, &repo, n, &expected_from).map(|()| None),
        Op::MergeLeave { repo, n } => crate::line::leave(ctx, actor, &repo, n).map(said),
        Op::MergeStage { repo, into } => crate::line::stage(ctx, &repo, &into).map(|()| None),
        Op::Tool(_) => Err(::program::invalid(
            "a tool may await files, so forge runs it in its awaiting execute",
        )),
        Op::MergeStageRefused {
            repo,
            into,
            refused,
        } => crate::line::booked_step_refused(ctx, &repo, &into, &refused).map(|()| None),
        Op::LetChecksGo { after, limit } => {
            crate::let_checks_go::let_checks_go(ctx, after, limit).map(said)
        }
    }?;
    if let Some(repo) = &governed {
        crate::state::kept(ctx, repo, changes_settings)?;
    }
    if let Some(repo) = repo {
        touch(ctx, &repo, ctx.env().height)?;
    }
    Ok(answer)
}
