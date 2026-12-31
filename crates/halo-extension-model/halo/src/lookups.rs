//! What an agent looks up in a talk nobody on the network reads: asked here of the program the talk is of,
//! as this node's query, which stands on no block, and encrypted as an answer is. Why nothing was found is
//! encrypted as what is found is, since it repeats what was asked.
use abi::BLOCK_BYTES;
use contract::Answer;
use harness_provider_trait::{LookedUp, Lookup, LookupSaid, LookupStep};
use model_wire::words::Kind;
use program::{Ctx, Error, all, unexpected_reply};

use crate::hosted;
use crate::reply::Replying;

const UNTOLD: &str =
    "part of what was asked is not a word of this conversation any more: ask it anew";
const LARGEST: usize = BLOCK_BYTES / 4;

struct Found {
    text: String,
    failed: bool,
}

fn failed(text: String) -> Found {
    Found { text, failed: true }
}

/// One look-up as the program the talk is of is asked it.
struct Asked<'a> {
    ctx: &'a Ctx,
    program: &'a str,
    asks: &'a [u8],
    input: &'a str,
}

impl Asked<'_> {
    async fn at(&self, step: LookupStep) -> Result<LookupSaid, Error> {
        let query = [self.asks, &abi::encode(&(self.input, step))].concat();
        let said = hosted::queried(self.ctx, self.program, query).await?;
        abi::decode(&said).map_err(program::kernel::error_from)
    }

    async fn read(&self, read: Vec<u8>) -> Result<Vec<u8>, Error> {
        match self.at(LookupStep::Reads(read)).await? {
            LookupSaid::Read(answer) => Ok(answer),
            other => Err(unexpected_reply(self.program, "Read", &other)),
        }
    }

    async fn found(&self) -> Result<Found, Error> {
        let mut step = LookupStep::Begins;
        loop {
            step = match self.at(step).await? {
                LookupSaid::Found { text, failed } => return Ok(Found { text, failed }),
                LookupSaid::Reads { reads, so_far } => LookupStep::GoesOn {
                    so_far,
                    read: all(reads.into_iter().map(|read| self.read(read))).await,
                },
                other @ LookupSaid::Read(_) => {
                    return Err(unexpected_reply(self.program, "Found", &other));
                }
            };
        }
    }
}

async fn found(asked: Asked<'_>) -> Found {
    match asked.found().await {
        Ok(found) if found.text.len() > LARGEST => failed(format!(
            "it answers {} bytes and at most {LARGEST} come back: ask for less of it",
            found.text.len()
        )),
        Ok(found) => found,
        Err(error) => failed(format!("{}: {}", error.code, error.message)),
    }
}

pub(crate) async fn answered(
    ctx: &Ctx,
    program: &str,
    lookup: &Lookup,
    replying: &mut Replying,
) -> Result<(), Error> {
    let Some(words) = &mut replying.words else {
        return Err(program::invalid("a look-up says its words encrypted"));
    };
    let found = match words.opened(&lookup.input) {
        Some(input) => {
            let asked = Asked {
                ctx,
                program,
                asks: &lookup.asks,
                input: &input,
            };
            found(asked).await
        }
        None => failed(UNTOLD.to_owned()),
    };
    let looked_up = LookedUp {
        found: words.part(Kind::Beside, &found.text),
        failed: found.failed,
        at: ctx.env().height,
    };
    let answer = Answer::Output(abi::encode(&looked_up));
    replying.answered(ctx, answer).await
}
