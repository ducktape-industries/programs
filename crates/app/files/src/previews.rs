//! File labels are read from the current filesystem, never copied into chat.
use ::program::preview::{Preview, PreviewBody, first_lines};
use ::program::{Error, QueryCtx};
use store::{PageRequest, PageResponse};

type Labels = PageResponse<(Vec<String>, Option<String>)>;

pub(crate) fn read(
    ctx: &QueryCtx,
    mut paths: Vec<Vec<String>>,
    page: &PageRequest,
) -> Result<Labels, Error> {
    paths.sort();
    paths.dedup();
    let page = PageRequest {
        after: page.after.clone(),
        limit: Some(page.limit.unwrap_or(1)),
    };
    let scope = abi::encode(&("link-previews", &paths));
    page.listing(ctx, scope)?.slice(&paths)?.try_map(|path| {
        let (_, entry) = crate::queries::stat(ctx, &format!("/{}", path.join("/")), None)?;
        let label = entry.map(|entry| match entry.node {
            crate::Node::File { size, .. } => format!(
                "{} · {size} bytes",
                path.last().map(String::as_str).unwrap_or("/")
            ),
            crate::Node::Dir { entries, .. } => format!("{} · {entries} entries", path.join("/")),
            crate::Node::Symlink { target } => format!("{} → {target}", path.join("/")),
        });
        Ok((path, label))
    })
}

pub(crate) fn preview(
    ctx: &QueryCtx,
    path: &[String],
    lines: u64,
) -> Result<Option<Preview>, Error> {
    let joined = format!("/{}", path.join("/"));
    let (_, entry) = crate::queries::stat(ctx, &joined, None)?;
    let Some(entry) = entry else {
        return Ok(None);
    };
    let name = path.last().cloned().unwrap_or_else(|| "/".into());
    let preview = match entry.node {
        crate::Node::File { size, .. } if names_a_page(&name) => Preview {
            title: name,
            caption: format!("Page · {size} bytes"),
            body: PreviewBody::Page,
        },
        crate::Node::File { size, .. } => {
            let first = crate::queries::read(ctx, &joined, None, 0, crate::CHUNK_SIZE.min(size))?;
            Preview {
                title: name,
                caption: format!("{joined} · {size} bytes"),
                body: match text_of(&first.bytes) {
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
            caption: format!("Folder · {entries} entries"),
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

fn names_a_page(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(".html") || name.ends_with(".htm")
}

fn text_of(bytes: &[u8]) -> Option<&str> {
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
