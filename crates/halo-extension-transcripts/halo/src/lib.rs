//! The transcripts extension's placed code: it follows the sounds handed to this node and writes
//! them down one at a time, the longest waiting first, saying of each what it says, that nobody
//! speaks in it, or why it has no words.
mod hearing;
mod hosted;
mod sound;
#[cfg(test)]
mod tests;

use abi::role::halo::{Event, FollowAsk, Heads, KeptFiles, RunOutcome};
use halo_queue::FOLLOWED;
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx};
use transcripts::{Config, Engine, Handed, Kept, Key, ON_NODE, Op, SOUNDS, Said};

pub struct TranscriptsHalo;

impl Program for TranscriptsHalo {
    const NAME: &'static str = transcripts::PROGRAM;
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Placed for TranscriptsHalo {
    const HEADS: Heads = Heads::None;
}

impl Awaiting for TranscriptsHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        let node = hosted::placement(&ctx).await?.node;
        match event {
            Event::Placed { .. } | Event::Unfinished { .. } => followed(&ctx, &node).await,
            Event::Seeded { id: FOLLOWED, .. } | Event::Changed { id: FOLLOWED, .. } => {
                hosted::hold(&ctx).await?;
                written(&ctx, &node).await
            }
            Event::Unanswered {
                id: FOLLOWED, why, ..
            } => {
                hosted::hold(&ctx).await?;
                if let Some((key, _)) = first(&ctx, &node)? {
                    said(&ctx, key, Said::Unwritten(why)).await?;
                }
                written(&ctx, &node).await
            }
            _ => Ok(()),
        }
    }
}

async fn followed(ctx: &Ctx, node: &[u8]) -> Result<(), Error> {
    let ask = FollowAsk {
        id: FOLLOWED,
        program: ctx.env().program.clone(),
        prefixes: vec![ON_NODE.pairs().key(&node.to_vec())],
    };
    halo_queue::placed_follow(ctx, &ask).await?;
    let lost = Op::Lost {
        node: Vec::new(),
        limit: 0,
    };
    halo_queue::placed_hears(ctx, &lost, &Op::Hear).await
}

fn first(ctx: &Ctx, node: &[u8]) -> Result<Option<(Key, Handed)>, Error> {
    let program = &ctx.env().program;
    let longest_waiting = ON_NODE.pairs().prefix_of(&node.to_vec()).limit(1);
    let rows = ON_NODE.pairs().rows_of(ctx, program, longest_waiting)?;
    let Some((_, (_, key))) = rows.into_iter().next() else {
        return Ok(None);
    };
    Ok(match SOUNDS.row_of(ctx, program, &key)? {
        Some(Kept::On(handed)) => Some((key, handed)),
        Some(Kept::Over(_)) | None => None,
    })
}

async fn written(ctx: &Ctx, node: &[u8]) -> Result<(), Error> {
    while let Some((key, handed)) = first(ctx, node)? {
        let what = match heard(ctx, &key, &handed).await {
            Ok(what) => what,
            Err(why) => Said::Unwritten(why),
        };
        let Err(refused) = said(ctx, key, what).await else {
            continue;
        };
        let stands = first(ctx, node)?.is_some_and(|(first, _)| first == key);
        if stands {
            said(ctx, key, Said::Unwritten(refused.message)).await?;
        }
    }
    Ok(())
}

async fn said(ctx: &Ctx, key: Key, said: Said) -> Result<(), Error> {
    hosted::land(
        ctx,
        &Op::Written {
            key,
            said: said.into(),
        },
    )
    .await
}

async fn heard(ctx: &Ctx, key: &Key, handed: &Handed) -> Result<Said, String> {
    let bytes = hosted::blobs(ctx, handed.sound.clone()).await;
    let sound = sound::decoded(bytes.map_err(|error| error.message)?)?;
    let pieces = sound.pieces(handed.with.seconds);
    if pieces.is_empty() {
        return Ok(Said::Nothing);
    }
    let name = format!("{}-{}", abi::hex(key), handed.since);
    let engine = engine(ctx, &name, &handed.with).await?;
    let files = (engine, &handed.with.model, &handed.with.hearing);
    let asked = hearing::Asked {
        name,
        with: &handed.with,
        engine,
        line: abi::hex(&ctx.sha256(abi::encode(&files))),
    };
    let hear = |time: &str| {
        let wavs = pieces.iter().map(|piece| sound.wav(piece)).collect();
        asked.hear(wavs, time)
    };
    let mut kept = ran(ctx, hear("hear")).await?;
    if kept.exit_code == Some(hearing::UNFETCHED) {
        passed(ran(ctx, asked.fetch()).await?)?;
        kept = ran(ctx, hear("hear-fetched")).await?;
    }
    let words = answers(ctx, passed(kept)?).await;
    words
        .map(|heard| hearing::said(&heard))
        .map_err(|error| error.message)
}

async fn engine<'a>(ctx: &Ctx, name: &str, with: &'a Config) -> Result<&'a Engine, String> {
    let mut answers = Vec::new();
    for (place, engine) in with.engines.iter().enumerate() {
        let kept = ran(ctx, hearing::which(name, place, engine)).await?;
        if hearing::is_for(engine, &kept) {
            return Ok(engine);
        }
        answers.push(format!("{}: {}", engine.system, hearing::why(&kept)));
    }
    let answers = answers.join("; ");
    Err(format!(
        "this computer is of no kind the params name an engine for ({answers})"
    ))
}

async fn ran(ctx: &Ctx, steps: abi::role::halo::Steps) -> Result<KeptFiles, String> {
    hosted::ran(ctx, steps).await.map_err(|error| error.message)
}

fn passed(kept: KeptFiles) -> Result<KeptFiles, String> {
    match kept.outcome {
        RunOutcome::Passed => Ok(kept),
        RunOutcome::Failed | RunOutcome::Errored | RunOutcome::Cancelled => {
            Err(hearing::why(&kept))
        }
    }
}

async fn answers(ctx: &Ctx, kept: KeptFiles) -> Result<Vec<String>, Error> {
    let mut outputs = kept.outputs;
    outputs.sort_by(|one, other| one.path.cmp(&other.path));
    let blobs: Vec<abi::BlobId> = outputs.iter().map(|output| output.blob).collect();
    let mut heard = Vec::new();
    for blob in &blobs {
        let words = hosted::blobs(ctx, vec![*blob]).await?;
        heard.push(String::from_utf8_lossy(&words).into_owned());
    }
    hosted::taken(ctx, blobs).await?;
    Ok(heard)
}
