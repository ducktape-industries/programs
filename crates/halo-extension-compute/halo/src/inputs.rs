//! A run's inputs as the host places them: a files input becomes its file's chunks at the snapshot
//! it names (else the head), as files' own Stat answers it over the halo's query, and a forge input
//! carries the chunks of the pack files holds for its commit, if any, so its fetch fills a commit forge lacks.
use abi::role::halo::{QUERY, QueryAsk};
use program::{BlobId, Ctx};
use serde_json::{Value, json};

pub fn blob_json(id: &BlobId) -> Value {
    match id {
        BlobId::Sha256(digest) => json!({ "sha256": abi::hex(digest) }),
        BlobId::Sha1(digest) => json!({ "sha1": abi::hex(digest) }),
    }
}

fn digest<const N: usize>(text: &str) -> Result<[u8; N], String> {
    let bad = || format!("{text} is no {N}-byte hex digest");
    let bytes: Vec<u8> = (0..text.len())
        .step_by(2)
        .map(|at| {
            text.get(at..at + 2)
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
        })
        .collect::<Option<_>>()
        .ok_or_else(bad)?;
    bytes.try_into().map_err(|_| bad())
}

pub fn blob_of(value: &Value) -> Result<BlobId, String> {
    if let Some(text) = value.as_str() {
        return digest(text).map(BlobId::Sha256);
    }
    let named = value.as_object().filter(|object| object.len() == 1);
    match named.and_then(|object| object.iter().next()) {
        Some((kind, Value::String(text))) if kind == "sha256" => digest(text).map(BlobId::Sha256),
        Some((kind, Value::String(text))) if kind == "sha1" => digest(text).map(BlobId::Sha1),
        _ => Err(format!(
            "{value} is no snapshot id: a sha256 hex digest or {{\"sha256\": hex}}"
        )),
    }
}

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

async fn chunks_of(
    ctx: &Ctx,
    path: &str,
    at: Option<BlobId>,
) -> Result<Option<Vec<BlobId>>, String> {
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
            Ok(Some(held.spans.iter().map(|span| span.blob).collect()))
        }
        files_contract::Reply::Spans(None) => {
            Err(format!("the network holds no file object for {path}"))
        }
        _ => Err("files answered Spans with another reply".into()),
    }
}

fn listed(chunks: Vec<BlobId>) -> Value {
    Value::Array(chunks.iter().map(blob_json).collect())
}

async fn placed_input(ctx: &Ctx, input: &mut Value) -> Result<(), String> {
    let object = input.as_object_mut().ok_or("an input is no object")?;
    if let Some(files) = object.remove("files") {
        let path = files["path"]
            .as_str()
            .ok_or("a files input names no path")?;
        let at = match &files["snapshot"] {
            Value::Null => None,
            snapshot => Some(blob_of(snapshot)?),
        };
        let chunks = (chunks_of(ctx, path, at).await?)
            .ok_or_else(|| format!("files holds no file at {path}"))?;
        object.insert("chunks".into(), listed(chunks));
        return Ok(());
    }
    let Some(forge) = object.get_mut("forge") else {
        return Ok(());
    };
    let (Some(repo), Some(commit)) = (forge["repo"].as_str(), forge["commit"].as_str()) else {
        return Err("a forge input names its repo and commit".into());
    };
    let pack = format!("{}/{repo}/{commit}.pack", compute::PACKS);
    if let Some(chunks) = chunks_of(ctx, &pack, None).await? {
        forge["pack"] = listed(chunks);
    }
    Ok(())
}

pub async fn placed(ctx: &Ctx, body: &[u8]) -> Result<Value, String> {
    let mut body: Value = serde_json::from_slice(body)
        .map_err(|error| format!("the run's body is no JSON: {error}"))?;
    if let Some(inputs) = body.get_mut("inputs").and_then(Value::as_array_mut) {
        for input in inputs.iter_mut() {
            placed_input(ctx, input).await?;
        }
    }
    Ok(body)
}
