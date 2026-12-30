//! File labels are read from the current filesystem, never copied into chat.
use ::program::preview::{Preview, PreviewBody, byte_size, first_lines};
use ::program::{BlobId, Error, QueryCtx};
use ::store::contents::{LinkContents, LinkedContents};

use crate::objects::{At, file_at};
use crate::queries::entry_now;

/// What a link stands at: its path's entry, or the file whose own inside its last step names, as a
/// canvas's frame.
pub(crate) type Stands<'a> = Option<(&'a [String], crate::EntryInfo)>;

pub(crate) fn stands<'a>(ctx: &QueryCtx, path: &'a [String]) -> Result<Stands<'a>, Error> {
    let entry_at = |path: &[String]| entry_now(ctx, &format!("/{}", path.join("/")));
    if let Some(entry) = entry_at(path)? {
        return Ok(Some((path, entry)));
    }
    let Some((_, above)) = path.split_last() else {
        return Ok(None);
    };
    let file = entry_at(above)?.filter(|entry| matches!(entry.node, crate::Node::File { .. }));
    Ok(file.map(|file| (above, file)))
}

pub(crate) fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    Ok(stands(ctx, path)?.map(|(path, entry)| match entry.node {
        crate::Node::File { size, .. } => format!(
            "{} · {}",
            path.last().map(String::as_str).unwrap_or("/"),
            byte_size(size)
        ),
        crate::Node::Dir { entries, .. } => format!("{} · {}", path.join("/"), items(entries)),
        crate::Node::Symlink { target } => format!("{} → {target}", path.join("/")),
    }))
}

pub(crate) fn preview(
    ctx: &QueryCtx,
    path: &[String],
    lines: u64,
) -> Result<Option<Preview>, Error> {
    let Some((path, entry)) = stands(ctx, path)? else {
        return Ok(None);
    };
    let joined = format!("/{}", path.join("/"));
    let name = path.last().cloned().unwrap_or_else(|| "/".into());
    let preview = match entry.node {
        crate::Node::File { size, .. } if names_a_page(&name) => Preview {
            title: name,
            caption: format!("Page · {}", byte_size(size)),
            body: PreviewBody::Page,
        },
        crate::Node::File { file, size, .. } => {
            let first = first_bytes(ctx, &file, crate::CHUNK_SIZE.min(size))?;
            Preview {
                title: name,
                caption: format!("{joined} · {}", byte_size(size)),
                body: match text_of(&first) {
                    Some(text) => PreviewBody::Lines {
                        first: 1,
                        lines: first_lines(text, lines),
                    },
                    None => PreviewBody::Nothing,
                },
            }
        }
        crate::Node::Dir { entries, .. } => Preview {
            title: name,
            caption: format!("Folder · {}", items(entries)),
            body: PreviewBody::Nothing,
        },
        crate::Node::Symlink { target } => Preview {
            title: name,
            caption: format!("→ {target}"),
            body: PreviewBody::Nothing,
        },
    };
    Ok(Some(preview))
}

pub(crate) fn contents(ctx: &QueryCtx, ask: LinkContents) -> Result<Option<LinkedContents>, Error> {
    let path = format!("/{}", ask.path.join("/"));
    let entry = entry_now(ctx, &path)?;
    let Some(crate::Node::File { file, .. }) = entry.map(|entry| entry.node) else {
        return Ok(None);
    };
    let held = crate::objects::spans(ctx, &file, ask.offset, ask.len)?;
    Ok(held.map(|held| LinkedContents {
        version: file.digest().to_vec(),
        size: held.size,
        spans: held.spans,
    }))
}

pub(crate) fn first_bytes(ctx: &QueryCtx, file: &BlobId, len: u64) -> Result<Vec<u8>, Error> {
    crate::objects::read(ctx, &file_at(ctx, file, At::Head)?, 0, len)
}

fn items(entries: u64) -> String {
    match entries {
        1 => "1 item".to_owned(),
        entries => format!("{entries} items"),
    }
}

pub(crate) fn names_a_page(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(".html") || name.ends_with(".htm")
}

pub(crate) fn text_of(bytes: &[u8]) -> Option<&str> {
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(cut) if cut.error_len().is_none() => {
            std::str::from_utf8(&bytes[..cut.valid_up_to()]).ok()?
        }
        Err(_) => return None,
    };
    let holds_no_nul = !text.contains('\0');
    holds_no_nul.then_some(text)
}
