//! [`describe`]: an op as a person reads it, a title and its fields. The
//! source of the `ducktape.describe` module this program ships
//! (`make wasm-programs`); people show as their accounts.
use describe::{Description, Value, field};

use crate::{Op, Principal, Revision, Verdict};

/// An op as a person reads it: a title and its fields. The source of the
/// `ducktape.describe` module this program ships (`make wasm-programs`).
pub fn describe(op: &Op) -> Description {
    let text = |bytes: &[u8]| Value::Text(String::from_utf8_lossy(bytes).into_owned());
    let revision = |revision: &Revision| match revision {
        Revision::Ref(name) => text(name),
        Revision::Oid(oid) => Value::text(oid),
    };
    let change = |n: &u64| field("change", Value::Text(format!("#{n}")));
    let (verb, repo, fields) = match op {
        Op::Tool(crate::tool::ToolOp::ChangeOpen {
            repo,
            from,
            into,
            title,
            ..
        }) => (
            "Open a change",
            repo,
            vec![
                field("from", Value::text(from)),
                field("into", Value::text(into)),
                field("title", Value::text(title)),
            ],
        ),
        Op::Tool(crate::tool::ToolOp::ChangeComment { repo, number, body }) => (
            "Comment on a change",
            repo,
            vec![change(number), field("comment", Value::text(body))],
        ),
        Op::Tool(crate::tool::ToolOp::Comment(args)) => (
            "Comment on a change",
            &args.repo,
            commented(args, change(&args.number)),
        ),
        Op::Tool(crate::tool::ToolOp::Commit(args)) => (
            "Commit",
            &args.repo,
            vec![
                field(
                    "branch",
                    Value::text(args.branch.as_deref().unwrap_or("the head branch")),
                ),
                field("message", Value::text(&args.message)),
            ],
        ),
        Op::Tool(crate::tool::ToolOp::ChangeClose { repo, number }) => {
            ("Close a change", repo, vec![change(number)])
        }
        Op::Create { repo, hash } => (
            "Create",
            repo,
            vec![field(
                "hash",
                Value::text(match hash {
                    abi::HashKind::Sha256 => "SHA-256",
                    abi::HashKind::Sha1 => "SHA-1",
                }),
            )],
        ),
        Op::RequireReview { repo, required } => (
            "Require review",
            repo,
            vec![field("required", Value::Text(required.to_string()))],
        ),
        Op::RequireStatus {
            repo,
            context,
            reporter,
            required,
        } => (
            "Require status",
            repo,
            vec![
                field("context", Value::text(context)),
                field("reporter", principal(reporter)),
                field("required", Value::Text(required.to_string())),
            ],
        ),
        Op::SetMergeDepth { repo, depth } => (
            "Set how many changes of a merge line are tested at once",
            repo,
            vec![field("depth", Value::text(depth.to_string()))],
        ),
        Op::Configure { repo, settings } => (
            "Configure",
            repo,
            vec![
                field("head", text(&settings.head)),
                field("allow force", Value::Text(settings.allow_force.to_string())),
                field(
                    "allow delete",
                    Value::Text(settings.allow_delete.to_string()),
                ),
            ],
        ),
        Op::SettingsEdit {
            repo,
            head,
            allow_force,
            allow_delete,
        } => {
            let allows = |allowed: &bool| Value::Text(allowed.to_string());
            let changed = [
                head.as_ref().map(|head| field("head", text(head))),
                allow_force
                    .as_ref()
                    .map(|it| field("allow force", allows(it))),
                allow_delete
                    .as_ref()
                    .map(|it| field("allow delete", allows(it))),
            ];
            ("Configure", repo, changed.into_iter().flatten().collect())
        }
        Op::Push {
            repo,
            request,
            pack,
        } => {
            let mut fields = vec![field("request", Value::bytes(request))];
            if let Some(pack) = pack {
                fields.push(field("pack", Value::Hash(pack.digest().to_vec())));
            }
            ("Push", repo, fields)
        }
        Op::Merge {
            repo,
            into,
            from,
            result,
            change: n,
            ..
        } => (
            "Merge",
            repo,
            vec![
                field("from", revision(from)),
                field("into", text(into)),
                field("result", Value::text(result)),
                n.as_ref()
                    .map_or_else(|| field("change", Value::text("—")), change),
            ],
        ),
        Op::ChangeOpen {
            repo,
            from,
            into,
            title,
            reviewers,
            ..
        } => (
            "Open change",
            repo,
            vec![
                field("title", Value::text(title)),
                field("from", revision(from)),
                field("into", text(into)),
                field(
                    "reviewers",
                    Value::List(reviewers.iter().map(principal).collect()),
                ),
            ],
        ),
        Op::ChangeEdit {
            repo,
            n,
            title,
            reviewers,
            ..
        } => {
            let mut fields = vec![
                change(n),
                field(
                    "title",
                    Value::Text(title.clone().unwrap_or_else(|| "—".into())),
                ),
            ];
            if let Some(reviewers) = reviewers {
                let reviewers = reviewers.iter().map(principal).collect();
                fields.push(field("reviewers", Value::List(reviewers)));
            }
            ("Edit change", repo, fields)
        }
        Op::ChangeAmend {
            repo,
            n,
            title,
            body,
            add,
            remove,
        } => {
            let listed =
                |reviewers: &[Principal]| Value::List(reviewers.iter().map(principal).collect());
            let title = title
                .as_ref()
                .map(|title| field("title", Value::text(title)));
            let body = body
                .as_ref()
                .map(|body| field("body", Value::text(&body.text)));
            let add = (!add.is_empty()).then(|| field("ask", listed(add)));
            let remove = (!remove.is_empty()).then(|| field("take off", listed(remove)));
            let edits = [title, body, add, remove].into_iter().flatten();
            let fields = std::iter::once(change(n)).chain(edits).collect();
            ("Edit change", repo, fields)
        }
        Op::ChangeClose { repo, n } => ("Close change", repo, vec![change(n)]),
        Op::MergeAsk {
            repo,
            n,
            expected_from,
        } => (
            "Ask to merge change",
            repo,
            vec![change(n), field("head", Value::text(expected_from))],
        ),
        Op::MergeLeave { repo, n } => ("Take change out of its merge line", repo, vec![change(n)]),
        Op::MergeStage { repo, into } => (
            "Stage the merge line's next change",
            repo,
            vec![field("into", text(into))],
        ),
        Op::MergeStageRefused {
            repo,
            into,
            refused,
        } => (
            "Say why the merge line's step was refused",
            repo,
            vec![
                field("into", text(into)),
                field("refusal", Value::text(refused.refusal.sentence.clone())),
            ],
        ),
        Op::Stage { repo, pack } => (
            "Stage objects",
            repo,
            vec![field("pack", Value::Hash(pack.digest().to_vec()))],
        ),
        Op::Receive {
            repo, pack, refs, ..
        } => {
            let pack = pack
                .iter()
                .map(|from| field("pack", Value::Hash(from.pack.digest().to_vec())));
            let refs = refs.iter().map(|moved| field("ref", text(&moved.name)));
            ("Push", repo, pack.chain(refs).collect())
        }
        Op::SquashMerge {
            repo,
            into,
            from,
            change: n,
            ..
        } => (
            "Squash merge",
            repo,
            vec![
                field("from", revision(from)),
                field("into", text(into)),
                n.as_ref()
                    .map_or_else(|| field("change", Value::text("—")), change),
            ],
        ),
        Op::Rebase {
            repo,
            n,
            onto,
            expected_head,
        } => (
            "Rebase change",
            repo,
            vec![
                change(n),
                field("onto", revision(onto)),
                field("head", Value::text(expected_head)),
            ],
        ),
        Op::ChangeRepoint { repo, n, from } => (
            "Re-point change",
            repo,
            vec![change(n), field("from", revision(from))],
        ),
        Op::ChangeRetarget { repo, n, into } => (
            "Send change into another branch",
            repo,
            vec![change(n), field("into", text(into))],
        ),
        Op::Retarget {
            repo, from, into, ..
        } => (
            "Retarget open changes",
            repo,
            vec![field("from", text(from)), field("into", text(into))],
        ),
        Op::Prune { repo, prefix, .. } => ("Prune refs", repo, vec![field("prefix", text(prefix))]),
        Op::DeleteBranch {
            repo,
            branch,
            expected,
        } => (
            "Delete branch",
            repo,
            vec![
                field("branch", text(branch)),
                field("at", Value::text(expected)),
            ],
        ),
        Op::Protect {
            repo,
            branch,
            protected,
        } => (
            match protected {
                true => "Protect branch",
                false => "Unprotect branch",
            },
            repo,
            vec![field("branch", text(branch))],
        ),
        Op::Watch { deliver } => return watching(deliver),
        Op::DropWatch => {
            return Description {
                title: DROPS_ITS_WATCH.into(),
                fields: Vec::new(),
            };
        }
        Op::Status {
            repo,
            commit,
            context,
            state,
            ..
        } => (
            "Report status",
            repo,
            vec![
                field("commit", Value::text(commit)),
                field("context", Value::text(context)),
                field("state", Value::text(state.word())),
            ],
        ),
        Op::SetTrain { repo, .. } => ("Refuse retired merge train", repo, Vec::new()),
        Op::Dispatch {
            repo, event_type, ..
        } => (
            "Dispatch",
            repo,
            vec![field("event", Value::text(event_type))],
        ),
        Op::Archive { repo, archived } => {
            let verb = match archived {
                true => "Archive repository",
                false => "Un-archive repository",
            };
            (verb, repo, Vec::new())
        }
        Op::Unreached { step } => {
            let (title, fields) = match step {
                crate::UnreachedStep::Open => ("Open a collection", Vec::new()),
                crate::UnreachedStep::Let {
                    base,
                    oids,
                    unstaged,
                    ..
                } => (
                    "Let go of unreached objects",
                    vec![
                        field("base", Value::count(*base)),
                        field("objects", Value::count(oids.len() as u64)),
                        field("stages", Value::count(unstaged.len() as u64)),
                    ],
                ),
                crate::UnreachedStep::Close { base, .. } => (
                    "Close the collection",
                    vec![field("base", Value::count(*base))],
                ),
            };
            return Description {
                title: title.into(),
                fields,
            };
        }
        Op::AdoptOwners { kind, .. } => {
            return Description {
                title: format!("Record the owners of {kind} items"),
                fields: vec![field("kind", Value::text(kind))],
            };
        }
        Op::LetChecksGo { .. } => {
            return Description {
                title: "Let go of the checks forge ran itself".into(),
                fields: Vec::new(),
            };
        }
        Op::Discuss => {
            return Description {
                title: "Register forge's changes with conversations".into(),
                fields: Vec::new(),
            };
        }
        Op::Unstage { repo } => {
            return Description {
                title: "Give up staged objects".into(),
                fields: vec![field("repository", Value::text(repo))],
            };
        }
        Op::CarryOn => {
            return Description {
                title: "Move forge's older rows on by a page".into(),
                fields: Vec::new(),
            };
        }
        Op::TellReviews { .. } => {
            return Description {
                title: "Tell the notifications role who each open change asks to review it".into(),
                fields: Vec::new(),
            };
        }
        Op::IndexRepos { limit } => {
            return Description {
                title: "Index the repositories forge's listings read".into(),
                fields: vec![field("limit", Value::text(limit.to_string()))],
            };
        }
        Op::Transferred { event } => {
            let ownership_contract::KeyEvent::Transferred { key } = event;
            return Description {
                title: "Hear that an item was handed over".into(),
                fields: vec![field("key", Value::bytes(key))],
            };
        }
        Op::SetFileLimit { bytes } => {
            let title = match bytes {
                Some(bytes) => format!("Limit each new file in git to {bytes} bytes"),
                None => "Lift the limit on a new file's size in git".into(),
            };
            return Description {
                title,
                fields: Vec::new(),
            };
        }
        Op::Unwatch { program } => {
            return Description {
                title: "Stop telling a program that no longer runs".into(),
                fields: vec![field("program", Value::text(program))],
            };
        }
        Op::Migrate {
            height,
            first,
            last,
        } => {
            let bound = |bound: &Option<::program::ProgramId>, open: &str| {
                Value::text(bound.clone().unwrap_or_else(|| open.to_owned()))
            };
            return Description {
                title: "Migrate".into(),
                fields: vec![
                    field("height", Value::text(height.to_string())),
                    field("first", bound(first, "the first")),
                    field("last", bound(last, "the last")),
                ],
            };
        }
        Op::ReviewSubmit { repo, n, review } => (
            "Review",
            repo,
            vec![
                change(n),
                field(
                    "verdict",
                    Value::text(match review.verdict {
                        Verdict::Approve => "approve",
                        Verdict::RequestChanges => "request changes",
                        Verdict::Comment => "comment",
                    }),
                ),
                field("commit", Value::text(&review.commit_oid)),
                field("comments", Value::Text(review.comments.len().to_string())),
            ],
        ),
    };
    let mut all = vec![field("repo", Value::text(repo))];
    all.extend(fields);
    Description {
        title: format!("{verb} · {repo}"),
        fields: all,
    }
}

const DROPS_ITS_WATCH: &str = "Drop a watch kept from before";

fn watching(deliver: &[u8]) -> Description {
    let title = match deliver.is_empty() {
        true => DROPS_ITS_WATCH,
        false => "Refused: watch forge",
    };
    Description {
        title: title.to_owned(),
        fields: vec![field("prefix", Value::count(deliver.len() as u64))],
    }
}

fn principal(principal: &Principal) -> Value {
    match principal {
        Principal::Account(number) => Value::Account(*number),
        Principal::Root => Value::text("system"),
    }
}

fn commented(args: &crate::tool::CommentArgs, change: describe::Field) -> Vec<describe::Field> {
    let mut fields = vec![change];
    if let (Some(path), Some(line)) = (&args.path, &args.line) {
        fields.push(field("at", Value::Text(format!("{path}: {}", line.trim()))));
    }
    fields.push(field("comment", Value::text(&args.body)));
    fields
}
