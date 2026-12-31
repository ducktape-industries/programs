//! The versions of rooms' keys that something shown is under and this device lacks, each waited for once.
//! Another device of the reader's, or of somebody else who opens the room, hands one over, which no row says,
//! so whoever waits reads again as each is here.
use std::collections::{BTreeMap, BTreeSet};

use encryption_role::Resource;
use encryption_role::device::Keys;
use view::prelude::*;

use crate::Chat;

#[derive(Default)]
pub(crate) struct KeysAwaited(BTreeMap<(String, u32), Option<Task<()>>>);

impl KeysAwaited {
    /// Whether a key of the thing is waited for still.
    pub(crate) fn lacks(&self, thing: &Resource) -> bool {
        let versions = (thing.key(), 0)..=(thing.key(), u32::MAX);
        self.0.range(versions).any(|(_, waiting)| waiting.is_some())
    }
}

impl Chat {
    /// Has `again` run as each of the thing's keys in `lacked` comes. One that came is asked for no more,
    /// since it opens from then on.
    pub(crate) fn await_keys(
        &mut self,
        thing: &Resource,
        lacked: &BTreeSet<u32>,
        again: impl Fn(&mut Chat, &mut Context<Chat>) + Clone + 'static,
        cx: &mut Context<Self>,
    ) {
        let waited_before = self.seals.keys.0.len();
        for version in lacked.iter().copied() {
            let key = (thing.key(), version);
            if self.seals.keys.0.contains_key(&key) {
                continue;
            }
            let (keys, thing) = (Keys(cx.host()), thing.clone());
            let opens = async move { keys.wait_to_open(&thing, version).await };
            let (waited, again) = (key.clone(), again.clone());
            let waiting = cx.hear(opens, move |chat, came, cx| match came {
                Ok(()) => {
                    chat.seals.keys.0.insert(waited, None);
                    again(chat, cx);
                }
                Err(why) => {
                    chat.seals.keys.0.remove(&waited);
                    let (thing, version) = waited;
                    let said = as_is!(
                        "key {version} of {thing} did not come: {why}",
                        version = version,
                        thing = thing,
                        why = why
                    );
                    cx.host().log(said);
                    cx.notify();
                }
            });
            self.seals.keys.0.insert(key, Some(waiting));
        }
        if self.seals.keys.0.len() > waited_before {
            cx.notify();
        }
    }
}
