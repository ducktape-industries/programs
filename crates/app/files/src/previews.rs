//! File labels are read from the current filesystem, never copied into chat.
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
