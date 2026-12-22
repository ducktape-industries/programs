//! A drawn image kept as files chunk blobs: one `blobs` host call puts its pieces and holds them
//! before it answers their ids, so the node's events name the chunks and size, never the bytes;
//! an image it cannot read or keep ends the turn saying why.
use abi::BlobId;
use abi::role::halo::{BLOBS, BlobsAsk};
use base64::Engine as _;
use model_wire::{Block, Class, Event, Failure};
use program::Ctx;

pub(crate) struct Drawing {
    pub(crate) ask: BlobsAsk,
    images: Vec<(usize, u64)>,
}

pub(crate) async fn kept(ctx: &Ctx, event: Event) -> Event {
    let held = match drawing(&event) {
        Ok(drawing) if drawing.ask.blobs.is_empty() => Ok((drawing, Vec::new())),
        Ok(drawing) => put(ctx, &drawing.ask).await.map(|ids| (drawing, ids)),
        Err(why) => Err(why),
    };
    match held {
        Ok((drawing, ids)) => named(event, drawing, ids),
        Err(why) => failed(why),
    }
}

async fn put(ctx: &Ctx, ask: &BlobsAsk) -> Result<Vec<BlobId>, String> {
    let unkept = |why: String| format!("this node kept no chunk of the image it drew: {why}");
    let answer = ctx.call_raw(BLOBS, abi::encode(ask)).await;
    let answer = answer.map_err(|error| unkept(error.message.to_string()))?;
    abi::decode(&answer).map_err(|error| unkept(error.to_string()))
}

pub(crate) fn drawing(event: &Event) -> Result<Drawing, String> {
    let mut drawing = Drawing {
        ask: BlobsAsk { blobs: Vec::new() },
        images: Vec::new(),
    };
    for block in blocks(event) {
        let Block::Image { data, .. } = block else {
            continue;
        };
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|error| format!("the image the provider drew is not base64: {error}"))?;
        let pieces = bytes.chunks(files_contract::CHUNK_SIZE as usize);
        drawing.images.push((pieces.len(), bytes.len() as u64));
        let blobs = pieces.map(|piece| (files_contract::CHUNK.to_owned(), piece.to_vec()));
        drawing.ask.blobs.extend(blobs);
    }
    Ok(drawing)
}

fn blocks(event: &Event) -> Vec<&Block> {
    match event {
        Event::Block { block, .. } => vec![block],
        Event::Reply(reply) => reply.said.iter().collect(),
        _ => Vec::new(),
    }
}

pub(crate) fn named(event: Event, drawing: Drawing, ids: Vec<BlobId>) -> Event {
    let wanted: usize = drawing.images.iter().map(|(chunks, _)| chunks).sum();
    if ids.len() != wanted {
        return failed(format!(
            "this node answered {} chunk ids for the {wanted} chunks of the image it drew",
            ids.len()
        ));
    }
    let mut images = drawing.images.into_iter();
    let mut ids = ids.into_iter();
    let mut name = |block: Block| match block {
        Block::Image {
            media,
            revised_prompt,
            ..
        } => {
            let (chunks, size) = images.next().unwrap_or_default();
            let chunks = ids.by_ref().take(chunks);
            Block::Kept {
                media,
                chunks: chunks.map(|id| abi::hex(id.digest())).collect(),
                size,
                revised_prompt,
            }
        }
        other => other,
    };
    match event {
        Event::Block { index, block } => Event::Block {
            index,
            block: name(block),
        },
        Event::Reply(mut reply) => {
            let said = std::mem::take(&mut reply.said);
            reply.said = said.into_iter().map(&mut name).collect();
            Event::Reply(reply)
        }
        other => other,
    }
}

fn failed(why: String) -> Event {
    Event::Failed(Failure::new(Class::Wire, why))
}
