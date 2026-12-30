//! What the files_* tools write: a file whole or by its spans, a link, a path taken away or moved,
//! each one commit as whoever sends it. What another account left is written over only by one that
//! read it, which its base says.
use std::collections::BTreeMap;

use ::program::{
    AccountNumber, BlobId, Error, ExecCtx, Need, Party, Principal, QueryCtx, invalid, not_found,
    stale,
};
use files_contract::client::snapshot;
use files_contract::tool::{EditArgs, ToolOp, WriteArgs};
use files_trait::{Files as _, Left, What};
use serde_json::{Value, json};
use text_reads::edits::{applied, steps};
use tool_answers::{blob, principal_named};

use super::lists;
use crate::commit::{ReadBy, commit};
use crate::objects::COMMIT_CHUNKS;
use crate::paths::{change_path, join};
use crate::program::Files;
use crate::state::HEAD;
use crate::{Change, Content, EntryInfo, Node, Op, queries};

pub(crate) fn needs(ctx: &QueryCtx, tool: &ToolOp) -> Result<Vec<Need>, Error> {
    Ok(match tool {
        ToolOp::Write(args) => vec![Need::write(args.path.clone())],
        ToolOp::Edit(args) => {
            let (_, stands) = queries::stat(ctx, &args.path, None)?;
            let past_its_links = stands.map(|entry| entry.path);
            vec![Need::write(
                past_its_links.unwrap_or_else(|| args.path.clone()),
            )]
        }
        ToolOp::Remove(args) => vec![Need::delete(args.path.clone())],
        ToolOp::Move(args) => vec![Need::write(args.from.clone()), Need::write(args.to.clone())],
        ToolOp::SetList(_) => Vec::new(),
    })
}

pub(crate) fn run(ctx: &ExecCtx, tool: ToolOp) -> Result<Value, Error> {
    let by = ctx.sender_account()?;
    match tool {
        ToolOp::Write(args) => write(ctx, by, args),
        ToolOp::Edit(args) => {
            let (base, message) = (args.base.clone(), args.message.clone());
            let Edited {
                path,
                exec,
                meta,
                text,
            } = edited(ctx, args)?;
            let change = Change::Put {
                path,
                exec,
                meta,
                content: held(ctx, &text)?,
            };
            committed(ctx, &base, message, change)
        }
        ToolOp::SetList(args) => lists::set(ctx, by, args),
        ToolOp::Remove(args) => {
            if args.base.is_none() {
                left_by_whoever_takes_it(ctx, by, &args.path)?;
            }
            let change = Change::Remove { path: args.path };
            committed(ctx, &args.base, args.message, change)
        }
        ToolOp::Move(args) => {
            if args.base.is_none() {
                left_by_whoever_takes_it(ctx, by, &args.from)?;
            }
            let change = Change::Move {
                from: args.from,
                to: args.to,
            };
            committed(ctx, &args.base, args.message, change)
        }
    }
}

/// What an op leaves at which paths (`files_trait::Query::Leaves`).
pub(crate) fn leaves(ctx: &QueryCtx, op: Op) -> Vec<Left> {
    match op {
        Op::Commit { changes, .. }
        | Op::SealedCommit { changes, .. }
        | Op::PublishPersonal { changes, .. } => (changes.into_iter())
            .filter_map(|change| match change {
                Change::Put {
                    path,
                    content: Content::Chunks { chunks, .. },
                    ..
                } => Some(Left {
                    path,
                    what: What::Blobs(chunks),
                }),
                _ => None,
            })
            .collect(),
        Op::Tool(ToolOp::Write(args)) => {
            let path = change_path(&args.path).map(|segments| join(&segments));
            let left = path.ok().zip(args.content);
            left.map(|(path, text)| Left {
                path,
                what: What::Text(text),
            })
            .into_iter()
            .collect()
        }
        Op::Tool(ToolOp::Edit(args)) => {
            let edited = edited(ctx, args).into_iter();
            edited
                .map(|Edited { path, text, .. }| Left {
                    path,
                    what: What::Text(text),
                })
                .collect()
        }
        _ => Vec::new(),
    }
}

// one change over the snapshot named, else over the newest
fn over(
    ctx: &ExecCtx,
    base: &Option<String>,
    message: Option<String>,
    change: Change,
) -> Result<BlobId, Error> {
    let base = match snapshot(base)? {
        Some(named) => Some(named),
        None => HEAD.get(ctx)?.map(|head| head.id),
    };
    let message = message.unwrap_or_else(|| change.says());
    let changes = vec![change];
    crate::sealed::plain(ctx, &changes)?;
    commit(ctx, ctx.sender()?, base, message, changes, ReadBy::Anyone)
}

fn committed(
    ctx: &ExecCtx,
    base: &Option<String>,
    message: Option<String>,
    change: Change,
) -> Result<Value, Error> {
    let snapshot = over(ctx, base, message, change)?;
    Ok(json!({ "snapshot": blob(&snapshot) }))
}

// a text's bytes put on the network, on the line a commit lets go of once its paths hold them
fn held(ctx: &ExecCtx, text: &str) -> Result<Content, Error> {
    Ok(Content::Chunks {
        size: text.len() as u64,
        chunks: files_trait::put_blobs(ctx, COMMIT_CHUNKS, text.as_bytes())?,
    })
}

fn write(ctx: &ExecCtx, by: AccountNumber, args: WriteArgs) -> Result<Value, Error> {
    let WriteArgs {
        path,
        content,
        link_to,
        executable,
        write,
        base,
        message,
    } = args;
    let (_, stands) = queries::stat(ctx, &path, None)?;
    if let Some(entry) = &stands {
        let is_a_folder = matches!(entry.node, Node::Dir { .. });
        if is_a_folder && entry.path == join(&change_path(&path)?) {
            return Err(invalid(format!(
                "{path} is a folder, and a file written there would take the place of all it holds, so nothing was written: name a file inside it"
            )));
        }
        if base.is_none() {
            left_by_whoever_writes_over(ctx, by, &path)?;
        }
    }
    let list = match write {
        Some(list) => Some(lists::beside_a_write(ctx, by, &path, list)?),
        None => None,
    };
    let change = match (content, link_to) {
        (Some(text), None) => {
            let (stood_exec, meta) = match stands {
                Some(EntryInfo {
                    node: Node::File { exec, .. },
                    meta,
                    ..
                }) => (exec, meta),
                _ => (false, BTreeMap::new()),
            };
            Change::Put {
                path: path.clone(),
                exec: executable.unwrap_or(stood_exec),
                meta,
                content: held(ctx, &text)?,
            }
        }
        (None, Some(target)) => link(ctx, path.clone(), target)?,
        _ => {
            return Err(invalid(format!(
                "{path}: give content, the whole file, or link_to, the path it opens as: one of the two"
            )));
        }
    };
    let mut answer = committed(ctx, &base, message, change)?;
    if let Some(list) = list {
        lists::replace(ctx, by, &path, list)?;
        answer["write"] = json!("set");
        answer["read_by"] = json!(lists::READ_BY);
        if let Some(folder) = lists::folder_left_open(ctx, by, &path)? {
            answer["still_open"] = json!(format!(
                "{folder}, the folder it is in: the list stands on {path} alone, so everyone may still add files there and change the others. files_set_list on {folder} covers them all"
            ));
        }
    }
    Ok(answer)
}

fn link(ctx: &QueryCtx, path: String, target: String) -> Result<Change, Error> {
    if !target.starts_with('/') {
        return Err(invalid(format!(
            "link_to is an absolute path, and {target} is not"
        )));
    }
    match queries::stat(ctx, &target, None)? {
        (_, Some(_)) => Ok(Change::Symlink { path, target }),
        (_, None) => Err(not_found(format!(
            "nothing is at {target}, so {path} would open nothing"
        ))),
    }
}

/// A file as its edits leave it, at the path it stands at past any link.
struct Edited {
    path: String,
    exec: bool,
    meta: BTreeMap<String, String>,
    text: String,
}

fn edited(ctx: &QueryCtx, args: EditArgs) -> Result<Edited, Error> {
    let named = args.path;
    if args.edits.is_empty() {
        return Err(invalid("files_edit takes at least one edit"));
    }
    let steps = steps(args.edits)?;
    let (_, stands) = queries::stat(ctx, &named, None)?;
    let (path, file, exec, meta) = match stands {
        Some(EntryInfo {
            path,
            node: Node::File { file, exec, .. },
            meta,
        }) => (path, file, exec, meta),
        Some(_) => return Err(invalid(format!("{named} is not a file"))),
        None => {
            return Err(not_found(format!("there is no file at {named} to edit")));
        }
    };
    let holds_it = match Files::held(ctx, file)? {
        Some(held) => held.is_of(ctx, &args.held)?,
        None => false,
    };
    if !holds_it {
        return Err(stale(format!(
            "{named} holds something else than was read for this edit, so nothing was changed: send the edit again, which reads it anew"
        )));
    }
    let text = String::from_utf8(args.held).map_err(|_| invalid(format!("{named} is not text")))?;
    let text = applied(text, steps, &named)?;
    Ok(Edited {
        path,
        exec,
        meta,
        text,
    })
}

// What another account made or changed last goes only with a base, which says that whoever takes
// it away read it.
fn left_by_whoever_takes_it(ctx: &QueryCtx, by: AccountNumber, path: &str) -> Result<(), Error> {
    if queries::stat(ctx, path, None)?.1.is_none() {
        return Ok(());
    }
    let Some(last) = queries::last_change(ctx, path)? else {
        return Ok(());
    };
    let made = match crate::sight::hidden(ctx, path)? {
        true => None,
        false => crate::guards::owner(ctx, path)?,
    };
    let is_own = |maker: &Party| *maker == Party::Account(by);
    if last.author == Principal::Account(by) && made.as_ref().is_none_or(is_own) {
        return Ok(());
    }
    let maker = match made {
        Some(Party::Account(number)) => {
            let maker = Principal::Account(number);
            format!("{} made it and ", principal_named(ctx, &maker))
        }
        Some(Party::Program(program)) => format!("program {program} made it and "),
        None => String::new(),
    };
    Err(stale(format!(
        "{path} is not yours alone: {maker}{} changed it last, or something in it, at block {} ({:?}), and this call names no base. Nobody has to sign for this. Look at what it holds, and if whoever asked you means this very path, send it again with base {}",
        principal_named(ctx, &last.author),
        last.height,
        last.message,
        abi::hex(last.id.digest()),
    )))
}

fn left_by_whoever_writes_over(ctx: &QueryCtx, by: AccountNumber, path: &str) -> Result<(), Error> {
    let Some(last) = queries::last_change(ctx, path)? else {
        return Ok(());
    };
    if last.author == Principal::Account(by) {
        return Ok(());
    }
    Err(stale(format!(
        "{path} stands as {} left it at block {}, and this write names no base: read it at snapshot {}, then write with that as base",
        principal_named(ctx, &last.author),
        last.height,
        abi::hex(last.id.digest()),
    )))
}
