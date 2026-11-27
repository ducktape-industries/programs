//! What a view reads of chat's own rows: the channels a block wrote, which the channel list
//! reads again alone.
use std::collections::BTreeSet;

use store::KeyCodec;

use crate::tables::{CHANNEL_META, CHANNELS};

// The channels `keys` wrote the row or meta of: what the channel list shows of each, which
// `ask::Channel` reads again alone.
pub fn channels_written<'a>(keys: impl IntoIterator<Item = &'a Vec<u8>>) -> BTreeSet<String> {
    let tables = [CHANNELS.key(&()), CHANNEL_META.key(&())];
    keys.into_iter()
        .filter_map(|key| {
            tables.iter().find_map(|table| {
                let mut rest = key.strip_prefix(table.as_slice())?;
                String::decode_key(&mut rest).filter(|_| rest.is_empty())
            })
        })
        .collect()
}
