//! A run's inputs as the host places them: a files input becomes its file's chunks at the snapshot
//! it names (else the head), as files' own Stat answers it over the halo's query.
use abi::role::halo::{QUERY, QueryAsk};
use compute::{File, Id, Input, Source};
use program::{BlobId, Ctx};

async fn stat(
    ctx: &Ctx,
    path: &str,
    at: Option<BlobId>,
) -> Result<Option<files_contract::Node>, String> {
    let query = files_contract::Query::Stat {
        path: path.into(),
        at,
    };
    match asked_files(ctx, &query).await? {
        files_contract::Reply::Stat { entry, .. } => Ok(entry.map(|entry| entry.node)),
        _ => Err("files answered a Stat with another reply".into()),
    }
}

async fn asked_files(
    ctx: &Ctx,
    query: &files_contract::Query,
) -> Result<files_contract::Reply, String> {
    let asked = QueryAsk {
        program: files_contract::PROGRAM.into(),
        query: abi::encode(query),
    };
    let answer = (ctx.call_raw(QUERY, abi::encode(&asked)).await).map_err(|error| error.message)?;
    abi::decode(&answer).map_err(|fault| fault.sentence)
}

async fn chunks_of(ctx: &Ctx, path: &str, at: Option<BlobId>) -> Result<Option<Vec<Id>>, String> {
    let Some(node) = stat(ctx, path, at).await? else {
        return Ok(None);
    };
    let files_contract::Node::File { file, .. } = node else {
        return Err(format!("{path} in files is not a file"));
    };
    let query = files_contract::Query::Spans {
        file,
        offset: 0,
        len: u64::MAX,
    };
    match asked_files(ctx, &query).await? {
        files_contract::Reply::Spans(Some(held)) => {
            Ok(Some(held.spans.iter().map(|span| Id(span.blob)).collect()))
        }
        files_contract::Reply::Spans(None) => {
            Err(format!("the network holds no file object for {path}"))
        }
        _ => Err("files answered Spans with another reply".into()),
    }
}

async fn file_placed(ctx: &Ctx, file: File) -> Result<Source, String> {
    let at = file.snapshot.map(|Id(snapshot)| snapshot);
    let chunks = chunks_of(ctx, &file.path, at).await?;
    let held = chunks.ok_or_else(|| format!("files holds no file at {}", file.path))?;
    Ok(Source::Chunks(held))
}

pub async fn placed(ctx: &Ctx, asked: Vec<Input>) -> Result<Vec<Input>, String> {
    let mut inputs = Vec::with_capacity(asked.len());
    for Input { path, source } in asked {
        let source = match source {
            Source::Files(file) => file_placed(ctx, file).await?,
            held @ (Source::Forge(_) | Source::Chunks(_) | Source::Blob(_)) => held,
        };
        inputs.push(Input { path, source });
    }
    Ok(inputs)
}
