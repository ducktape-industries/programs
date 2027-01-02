//! The keys that words, titles, notes and reasons for no answer in a conversation with an agent wait
//! for. The network needn't change at all when a key arrives on this device, so each reader reads again.
use std::collections::{BTreeMap, BTreeSet};

use encryption_role::Resource;
use encryption_role::device::Keys;
use view::prelude::*;

/// A reader waits once per conversation and key version. Drop its waits with the reader.
#[derive(Default)]
pub struct Waits(BTreeMap<(String, u32), Option<Task<()>>>);

impl Waits {
    /// Has `again` run as each of the thing's keys in `lacked` comes. One that came is asked for no more,
    /// since it opens from then on.
    pub fn wait<V: 'static>(
        &mut self,
        thing: &Resource,
        lacked: &BTreeSet<u32>,
        of: fn(&mut V) -> &mut Waits,
        again: impl Fn(&mut V, &mut Context<V>) + Clone + 'static,
        cx: &mut Context<V>,
    ) {
        let waited_before = self.0.len();
        for version in lacked.iter().copied() {
            let key = (thing.key(), version);
            if self.0.contains_key(&key) {
                continue;
            }
            let (keys, thing) = (Keys(cx.host()), thing.clone());
            let opens = async move { keys.wait_to_open(&thing, version).await };
            let (waited, again) = (key.clone(), again.clone());
            let waiting = cx.hear(opens, move |view, came, cx| match came {
                Ok(()) => {
                    of(view).0.insert(waited, None);
                    again(view, cx);
                }
                Err(why) => {
                    of(view).0.remove(&waited);
                    let (thing, version) = waited;
                    let said = view::as_is!(
                        "key {version} of {thing} did not come: {why}",
                        version = version,
                        thing = thing,
                        why = why
                    );
                    cx.host().log(said);
                    cx.notify();
                }
            });
            self.0.insert(key, Some(waiting));
        }
        if self.0.len() > waited_before {
            cx.notify();
        }
    }

    /// Whether a key of the thing is waited for still.
    pub fn lacks(&self, thing: &Resource) -> bool {
        let versions = (thing.key(), 0)..=(thing.key(), u32::MAX);
        self.0.range(versions).any(|(_, waiting)| waiting.is_some())
    }
}
