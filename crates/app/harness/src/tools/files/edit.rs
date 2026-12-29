//! `files_edit`: change part of a text file, the one a link opens as included. It is read whole at
//! the head, the edits apply in order, and the new text commits on the base, else on what was read:
//! a file changed since is refused stale, and it keeps its mode and meta.
use std::collections::BTreeMap;

use ::program::{BlobId, Error, ExecCtx, QueryCtx, invalid, not_found};
use files_contract::{Change, EntryInfo, Node};
use serde::Deserialize;
use serde_json::{Value, json};

use identity_contract::AccountNumber;

use super::{chunked, commit_noted, committed, message_schema, snapshot, stat, with_file};
use crate::tools::{Run, Seat, Tool, object};
use crate::written::Written;
use text_reads::edits::{EditArg, applied, edit_schema, steps};

#[derive(Deserialize)]
pub(crate) struct EditArgs {
    path: String,
    edits: Vec<EditArg>,
    base: Option<String>,
    message: Option<String>,
}

/// What a file keeps as it is edited, and the path it stands at, past any link.
struct Kept {
    path: String,
    exec: bool,
    meta: BTreeMap<String, String>,
}

fn kept(
    ctx: &QueryCtx,
    agent: AccountNumber,
    path: &str,
    at: Option<&BlobId>,
) -> Result<Kept, Error> {
    match stat(ctx, agent, path, at)? {
        Some(EntryInfo {
            path,
            node: Node::File { exec, .. },
            meta,
        }) => Ok(Kept { path, exec, meta }),
        Some(_) => Err(invalid(format!("{path} is not a file"))),
        None => Err(not_found(format!("there is no file at {path} to edit"))),
    }
}

pub(crate) struct Edit;

impl Tool for Edit {
    const NAME: &'static str = "files_edit";
    const DOING: &'static str = "writing a file";
    const ICON: &'static str = "pencil";
    const DESCRIPTION: &'static str = "Change part of a text file of the network's filesystem without re-sending the rest, in one commit. Each edit replaces a span, inserts text before or after one, or appends text at the end; a span must occur exactly once in the file, or the call is refused with where it occurs. Edits apply in order, each to the text the one before it left, and commit together or not at all. The file keeps its mode and meta, and a path that is a link has the file it opens as edited. The same write lists as files_write decide. The answer names the new snapshot.";
    const WRITES: bool = true;
    type Args = EditArgs;

    fn schema() -> Value {
        object(
            json!({
                "path": { "type": "string", "description": "an absolute path of a text file that exists; files_write makes a new one" },
                "edits": { "type": "array", "items": edit_schema(), "description": "the edits, applied in order" },
                "base": { "type": "string", "description": "the snapshot the edit is based on, from a read; the edit is refused if the file changed since. Omitted, the newest" },
                "message": message_schema(),
            }),
            &["path", "edits"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: EditArgs) -> Result<Run, Error> {
        if args.edits.is_empty() {
            return Err(invalid("files_edit takes at least one edit"));
        }
        let steps = steps(args.edits)?;
        let base = snapshot(&args.base)?;
        kept(ctx, seat.agent, &args.path, None)?;
        let (thread, agent) = (seat.thread, seat.agent);
        let call = seat.call.to_owned();
        let path = args.path.clone();
        with_file(ctx, agent, path, None, move |ctx, read_at, bytes| {
            let Kept { path, exec, meta } = kept(ctx, agent, &args.path, Some(&read_at))?;
            let text = String::from_utf8(bytes)
                .map_err(|_| invalid(format!("{} is not text", args.path)))?;
            let text = applied(text, steps, &args.path)?;
            let written = Written {
                by: agent,
                named: &args.path,
                path: &path,
                text: &text,
            };
            written.keeps_its_writer_running(ctx)?;
            let note = written.comes_to(ctx)?;
            let held_for_the_call = crate::tools::held_for(thread, &call);
            let put = Change::Put {
                path,
                exec,
                meta,
                content: chunked(ctx, &held_for_the_call, text.as_bytes())?,
            };
            let base = base.or(Some(read_at));
            Ok(commit_noted(base, args.message, put, note))
        })
    }

    fn render(_: &QueryCtx, output: &[u8]) -> Result<Value, Error> {
        committed(output)
    }
}
