//! The forge_* tools' writes: a tool's arguments as text, run as the op they make, judged by that
//! op's needs and answered as the JSON the tool shows; forge_commit builds its commit itself.
use ::program::{Ctx, Error, ExecCtx, Need, Principal, QueryCtx, not_found, wrong_state};
use serde_json::{Value, json};
use store::PageRequest;

use super::commit::Commit;
use super::{ask, reference, revision};
use crate::state::{load_repo, repo_hash};
use crate::{LineComment, Op, OpReply, Query, Reply, ReviewDraft, Side, Verdict};
use ::program::unexpected_reply;
use forge_contract::tool::{CommentArgs, CommitArgs, ToolOp, ToolSaid};

enum Made {
    Op(Op),
    Commit(CommitArgs),
}

fn made(ctx: &QueryCtx, tool: ToolOp) -> Result<Made, Error> {
    Ok(Made::Op(match tool {
        ToolOp::ChangeOpen {
            repo,
            from,
            into,
            title,
            body,
            reviewers,
        } => Op::ChangeOpen {
            repo,
            from: revision(&from),
            into: reference(&into),
            title,
            body: body.unwrap_or_default(),
            reviewers: reviewers
                .unwrap_or_default()
                .into_iter()
                .map(Principal::Account)
                .collect(),
        },
        ToolOp::ChangeComment { repo, number, body } => comment(
            ctx,
            CommentArgs {
                repo,
                number,
                body,
                path: None,
                line: None,
            },
        )?,
        ToolOp::Comment(args) => comment(ctx, args)?,
        ToolOp::ChangeClose { repo, number } => Op::ChangeClose { repo, n: number },
        ToolOp::Commit(args) => return Ok(Made::Commit(args)),
    }))
}

pub(crate) fn needs(ctx: &QueryCtx, tool: &ToolOp) -> Result<Vec<Need>, Error> {
    match made(ctx, tool.clone())? {
        Made::Op(op) => crate::ops::needs(ctx, &op),
        Made::Commit(args) => Ok(vec![Need::write(crate::repo_key(&args.repo))]),
    }
}

pub(crate) async fn run(ctx: &Ctx, tool: ToolOp) -> Result<ToolSaid, Error> {
    let said = match made(ctx, tool)? {
        Made::Commit(args) => Commit::run(ctx, args).await?,
        Made::Op(op) => answered(ctx, op)?,
    };
    Ok(ToolSaid {
        number: said.get("number").and_then(Value::as_u64),
        json: said.to_string(),
    })
}

fn answered(ctx: &ExecCtx, op: Op) -> Result<Value, Error> {
    let closes = matches!(op, Op::ChangeClose { .. });
    let output = crate::program::ran(ctx, op)?.unwrap_or_default();
    let reply = abi::decode::<OpReply>(&output)
        .map_err(|_| unexpected_reply(crate::PROGRAM, "OpReply", &abi::hex(&output)))?;
    match reply {
        OpReply::Change { n, .. } if closes => {
            Ok(json!({ "ok": true, "number": n, "state": "closed" }))
        }
        OpReply::Change { n, .. } => Ok(json!({ "ok": true, "number": n })),
        OpReply::Review { n, id, .. } => Ok(json!({ "ok": true, "number": n, "review": id })),
        other => Err(unexpected_reply(crate::PROGRAM, "OpReply", &other)),
    }
}

fn comment(ctx: &QueryCtx, args: CommentArgs) -> Result<Op, Error> {
    let CommentArgs {
        repo,
        number,
        body,
        path,
        line,
    } = args;
    if body.trim().is_empty() {
        return Err(::program::invalid("a comment says something"));
    }
    let asked = Query::Change {
        repo: repo.clone(),
        n: number,
        page: PageRequest::first(1),
    };
    let (change, source_head, target_head) = match ask(ctx, asked)? {
        Reply::Change {
            change,
            source_head,
            target_head,
            ..
        } => (change, source_head, target_head),
        other => return Err(unexpected_reply(crate::PROGRAM, "Change", &other)),
    };
    let heads = change
        .merged_heads
        .map(|heads| (heads.source, Some(heads.target)));
    let Some((head, base)) = heads.or(source_head.map(|head| (head, target_head))) else {
        return Err(wrong_state(format!(
            "change {number} has no head to pin a comment to: its branch is gone"
        )));
    };
    let (body, comments) = match (path, line) {
        (None, None) => (body, Vec::new()),
        (Some(path), Some(line)) => {
            let at_the_line = LineComment {
                line: line_of(ctx, &repo, &head, &path, &line)?,
                path: path.into_bytes(),
                side: Side::New,
                body,
            };
            (String::new(), vec![at_the_line])
        }
        _ => {
            return Err(::program::invalid(
                "a comment at a line names both the file's path and the line; one on the change as a whole names neither",
            ));
        }
    };
    Ok(Op::ReviewSubmit {
        repo,
        n: number,
        review: ReviewDraft {
            commit_oid: head,
            base_oid: base,
            verdict: Verdict::Comment,
            body,
            comments,
        },
    })
}

fn line_of(ctx: &QueryCtx, repo: &str, at: &str, path: &str, line: &str) -> Result<u64, Error> {
    let gone = || {
        not_found(format!(
            "the change leaves no file at {path}: forge_tree at rev {at} lists what it holds"
        ))
    };
    let (_, id) = super::entry_at(ctx, repo, at, path)?.ok_or_else(gone)?;
    let hash = repo_hash(&load_repo(ctx, repo)?);
    let text = super::text_of(ctx, hash, &id, path, "comment on the change as a whole")?;
    let line = line.trim_matches('\n');
    if line.trim().is_empty() {
        return Err(::program::invalid(
            "line is the line itself, word for word, and it says something",
        ));
    }
    let mut found: Vec<usize> = text
        .match_indices(line)
        .map(|(start, _)| text[..start + line.len()].matches('\n').count() + 1)
        .collect();
    found.dedup();
    match found.as_slice() {
        [line] => Ok(*line as u64),
        [] => Err(not_found(format!(
            "{path} as the change leaves it holds no line that reads {line:?}: forge_read at rev {at} shows the file"
        ))),
        many => {
            let lines: Vec<String> = many.iter().map(usize::to_string).collect();
            Err(::program::invalid(format!(
                "{path} reads so at lines {}: begin line some lines above the one you mean and end it there",
                lines.join(", ")
            )))
        }
    }
}
