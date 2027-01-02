//! From the key of one version of a thing back to those before it.
use crate::{At, ThingKey};

/// One version as whoever opens the thing is answered it.
#[derive(Clone, Copy, Debug)]
pub struct Link<'a> {
    pub version: u32,
    pub public: &'a [u8],
    pub backs: &'a [Vec<u8>],
}

pub fn back_from(at: &At, (above, key): (&Link, &ThingKey), before: &[Link]) -> Vec<ThingKey> {
    let mut reached = Vec::new();
    let mut last = (*above, key.clone());
    for link in before {
        let (above, key) = &last;
        let at = At {
            version: above.version,
            ..*at
        };
        let opened = above
            .backs
            .iter()
            .filter_map(|back| key.before(&at, back).ok());
        let is_next = above.version == link.version + 1;
        let found = opened.into_iter().find(|key| key.public() == link.public);
        let Some(found) = found.filter(|_| is_next) else {
            break;
        };
        reached.push(found.clone());
        last = (*link, found);
    }
    reached
}
