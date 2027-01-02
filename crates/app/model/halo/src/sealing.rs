//! What this computer encrypts for the devices of the person whose talk it answers: with the public half of
//! the key of the place the words were said in, which opens nothing.
use contract::Attempt;
use contract::talk::{Due, Own, Text};
use encryption_role::{Key, Named, Public, Resource, Sealed};
use program::{Ctx, Error, code, wrong_state};
use sha2::{Digest, Sha256};
use thing_keys::{At, RANDOM, SCHEME, seal_to};

use crate::holding::Talk;
use crate::hosted;

pub(crate) struct Sealing {
    talk: Talk,
    attempt: Attempt,
    thing: Resource,
    under: Under,
}

struct Under {
    version: u32,
    bound_to: String,
    public: Vec<u8>,
}

impl Under {
    fn of(key: Option<Key>) -> Result<Under, Error> {
        let key = key.filter(|key| key.version > 0);
        let key = key.ok_or_else(|| wrong_state("none of your devices made a key for this yet"))?;
        let public = key.public.filter(|public| public.scheme == SCHEME);
        let Some(Public { key: public, .. }) = public else {
            return Err(Error::new(
                code::UNSUPPORTED,
                "this computer does not know how to encrypt for the key this has: its software has to be newer",
            ));
        };
        Ok(Under {
            version: key.version,
            bound_to: key.bound_to.to_string(),
            public,
        })
    }
}

/// The `at`th text's random bytes, off what was `drawn` for all of them.
fn random(drawn: &[u8; 32], at: usize) -> [u8; RANDOM] {
    let mut random = [0; RANDOM];
    for (part, bytes) in random.chunks_mut(32).enumerate() {
        let hash = Sha256::new()
            .chain_update(drawn)
            .chain_update((at as u64).to_le_bytes())
            .chain_update((part as u64).to_le_bytes())
            .finalize();
        bytes.copy_from_slice(&hash[..bytes.len()]);
    }
    random
}

impl Sealing {
    pub(crate) fn of(
        talk: Talk,
        attempt: &Attempt,
        own: &Own,
        under: Option<Key>,
    ) -> Result<Sealing, Error> {
        Ok(Sealing {
            talk,
            attempt: attempt.clone(),
            thing: Named::of(&own.of).thing,
            under: Under::of(under)?,
        })
    }

    pub(crate) async fn sealed(&self, ctx: &Ctx, texts: &[Text]) -> Result<Vec<Sealed>, Error> {
        let drawn = hosted::drawn(ctx).await?;
        let Under {
            version,
            bound_to,
            public,
        } = &self.under;
        let network = sealed_words::network(&String::from_utf8_lossy(&ctx.env().chain_id));
        let at = At {
            network: network.as_bytes(),
            bound_to,
            kind: &self.thing.kind,
            id: &self.thing.id,
            version: *version,
        };
        let sealed = texts.iter().enumerate().map(|(place, text)| {
            let bytes = seal_to(public, &at, &text.item, &text.bytes, random(&drawn, place));
            bytes.map(|bytes| Sealed {
                version: *version,
                bytes,
            })
        });
        let sealed: Result<Vec<Sealed>, _> = sealed.collect();
        sealed.map_err(|refused| wrong_state(format!("an answer to encrypt: {refused:?}")))
    }

    /// Waits until the devices made the key that comes after this one. False once the attempt is over.
    pub(crate) async fn goes_on(&mut self, ctx: &Ctx) -> Result<bool, Error> {
        while let Some(Due { under, .. }) = self.talk.later(ctx, &self.attempt).await? {
            if let Some(key) = under.filter(|key| key.is_current) {
                self.under = Under::of(Some(key))?;
                return Ok(true);
            }
        }
        Ok(false)
    }
}
