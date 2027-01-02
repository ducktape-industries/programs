//! What a run's body names in files, read as the run is asked: a file becomes the chunks that hold it,
//! a folder one input for each file under it. So the run is placed what files held then, however long
//! it waits for a computer, and what is not there is said to whoever asks.
use ::program::{BlobId, Error, QueryCtx, invalid, not_found};
use contract::{File, Id, Input, Job, Source};
use files_trait::{Node, Snapshot, Which};

pub(crate) fn read(ctx: &QueryCtx, body: Job) -> Result<Job, Error> {
    let mut inputs = Vec::with_capacity(body.inputs.len());
    for input in body.inputs {
        match &input.source {
            Source::Files(named) => inputs.extend(held(ctx, &input.path, named)?),
            Source::Forge(_) | Source::Chunks(_) | Source::Blob(_) => inputs.push(input),
        }
    }
    Ok(Job { inputs, ..body })
}

fn held(ctx: &QueryCtx, to: &str, named: &File) -> Result<Vec<Input>, Error> {
    let at = named.snapshot.map(|Id(snapshot)| Snapshot::named(snapshot));
    let path = &named.path;
    let found = files_trait::stat(ctx, path, at)?;
    let found = found.ok_or_else(|| {
        not_found(format!(
            "files holds nothing at {path}, which input {to} names"
        ))
    })?;
    match found.node {
        Node::File { file, .. } => Ok(vec![placed(ctx, to.to_owned(), file)?]),
        Node::Dir { .. } => beneath(ctx, to, &found.path, at),
        Node::Symlink { target } => Err(leads_away(path, &target)),
    }
}

fn beneath(
    ctx: &QueryCtx,
    to: &str,
    folder: &str,
    at: Option<Snapshot>,
) -> Result<Vec<Input>, Error> {
    let folder = format!("{}/", folder.trim_end_matches('/'));
    let mut inputs = Vec::new();
    for entry in files_trait::listed(ctx, Which::Beneath(folder.clone()), at)? {
        let name = entry.path.strip_prefix(&folder).unwrap_or(&entry.path);
        match entry.node {
            Node::File { file, .. } => inputs.push(placed(ctx, format!("{to}/{name}"), file)?),
            Node::Dir { .. } => {}
            Node::Symlink { target } => return Err(leads_away(&entry.path, &target)),
        }
    }
    Ok(inputs)
}

fn leads_away(path: &str, target: &str) -> Error {
    invalid(format!(
        "{path} in files is a link to {target}, and a run is placed files alone: name what the link leads to as an input of its own"
    ))
}

fn placed(ctx: &QueryCtx, path: String, file: BlobId) -> Result<Input, Error> {
    let chunks = files_trait::blobs(ctx, file)?;
    Ok(Input {
        path,
        source: Source::Chunks(chunks.into_iter().map(Id).collect()),
    })
}
