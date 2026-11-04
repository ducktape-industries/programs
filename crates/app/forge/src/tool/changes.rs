//! The forge_* tools' writes: a tool's arguments as text, run as the op they make, judged by that
//! op's needs and answered as the JSON the tool shows; forge_commit builds its commit itself.
use ::program::{Error, ExecCtx, Need, Principal, QueryCtx, wrong_state};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde_json::{Value, json};
use store::PageRequest;

use super::commit::{Commit, CommitArgs};
use super::{ask, reference, revision};
use crate::{Op, OpReply, Query, Reply, ReviewDraft, Verdict};
use ::program::unexpected_reply;

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub enum ToolOp {
    ChangeOpen {
        repo: String,
        from: String,
        into: String,
        title: String,
        body: Option<String>,
        reviewers: Option<Vec<u64>>,
    },
    ChangeComment {
        repo: String,
        number: u64,
        body: String,
    },
    ChangeClose {
        repo: String,
        number: u64,
    },
    Commit(CommitArgs),
}

impl ToolOp {
    pub fn repo(&self) -> &str {
        match self {
            ToolOp::ChangeOpen { repo, .. }
            | ToolOp::ChangeComment { repo, .. }
            | ToolOp::ChangeClose { repo, .. } => repo,
            ToolOp::Commit(args) => &args.repo,
        }
    }
}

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
        ToolOp::ChangeComment { repo, number, body } => comment(ctx, repo, number, body)?,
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

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ToolSaid {
    pub json: String,
    pub room: Option<String>,
}

pub(crate) fn run(ctx: &ExecCtx, tool: ToolOp) -> Result<ToolSaid, Error> {
    let (said, room) = match made(ctx, tool)? {
        Made::Commit(args) => (Commit::run(ctx, args)?, None),
        Made::Op(op) => answered(ctx, op)?,
    };
    Ok(ToolSaid {
        json: said.to_string(),
        room,
    })
}

fn answered(ctx: &ExecCtx, op: Op) -> Result<(Value, Option<String>), Error> {
    let (closes, opens) = match &op {
        Op::ChangeClose { .. } => (true, None),
        Op::ChangeOpen { repo, .. } => (false, Some(repo.clone())),
        _ => (false, None),
    };
    let output = crate::program::ran(ctx, op)?.unwrap_or_default();
    let reply = abi::decode::<OpReply>(&output)
        .map_err(|_| unexpected_reply(crate::PROGRAM, "OpReply", &abi::hex(&output)))?;
    match reply {
        OpReply::Change { n, .. } if closes => {
            Ok((json!({ "ok": true, "number": n, "state": "closed" }), None))
        }
        OpReply::Change { n, .. } => {
            let room = opens.map(|repo| crate::room_of(&repo, n));
            Ok((json!({ "ok": true, "number": n }), room))
        }
        OpReply::Review { n, id, .. } => {
            Ok((json!({ "ok": true, "number": n, "review": id }), None))
        }
        other => Err(unexpected_reply(crate::PROGRAM, "OpReply", &other)),
    }
}

fn comment(ctx: &QueryCtx, repo: String, number: u64, body: String) -> Result<Op, Error> {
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
    Ok(Op::ReviewSubmit {
        repo,
        n: number,
        review: ReviewDraft {
            commit_oid: head,
            base_oid: base,
            verdict: Verdict::Comment,
            body,
            comments: Vec::new(),
        },
    })
}
