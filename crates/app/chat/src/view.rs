//! What a view reads of chat's own rows: the channels and the seats a block wrote, which the
//! channel list and a room's members read again alone.
use std::collections::BTreeSet;

use store::KeyCodec;

use crate::Principal;
use crate::tables::{CHANNEL_META, CHANNELS, MEMBERS};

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

pub fn seats_written<'a>(
    keys: impl IntoIterator<Item = &'a Vec<u8>>,
    holder: &Principal,
) -> BTreeSet<String> {
    (keys.into_iter())
        .filter_map(|key| MEMBERS.key_of(key).ok())
        .filter(|(_, seated)| seated == holder)
        .map(|(room, _)| room)
        .collect()
}

pub fn members_written<'a>(
    keys: impl IntoIterator<Item = &'a Vec<u8>>,
    channel_id: &str,
) -> Vec<Principal> {
    let table = MEMBERS.key(&channel_id.to_owned());
    let mut written: Vec<Principal> = Vec::new();
    for key in keys {
        let Some(mut rest) = key.strip_prefix(table.as_slice()) else {
            continue;
        };
        let principal = Principal::decode_key(&mut rest).filter(|_| rest.is_empty());
        let unnamed = principal.filter(|principal| !written.contains(principal));
        if let Some(principal) = unnamed {
            written.push(principal);
        }
    }
    written
}
