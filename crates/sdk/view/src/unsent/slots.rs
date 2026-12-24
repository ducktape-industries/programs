//! What a view sends by itself and no block has carried yet, in the device's store under the one
//! pane that sends it: a pane records its own in a slot whose turn it holds (`store.turn`), and
//! goes on with what is left in the slot of a pane that is gone. A host without turns keeps none.
use std::collections::{BTreeMap, BTreeSet};

use crate::methods::{HostRandom, StoreChanges, StoreSet, StoreTurn, encode, refusal};
use crate::{Context, Task, View, store};

use super::under;

pub trait Sends: View {
    fn slots(&mut self) -> &mut Slots;
    fn writer(&self) -> Option<u64>;
    fn unsent(&self) -> BTreeMap<String, Vec<u8>>;
    fn go_on_with(&mut self, name: &str, words: &[u8], cx: &mut Context<Self>) -> bool;
    fn recorded(&mut self, name: &str, is_recorded: bool);
}

type Unsent = BTreeMap<String, Vec<u8>>;

#[derive(Default)]
pub struct Slots(BTreeMap<u64, Desk>);

#[derive(Default)]
struct Desk {
    told: Option<Task<()>>,
    is_opening: bool,
    slots: BTreeMap<String, Slot>,
    refused: Unsent,
}

struct Slot {
    _turn: Task<()>,
    things: Option<BTreeMap<String, Thing>>,
}

enum Thing {
    Ours(Vec<u8>),
    Left(Vec<u8>),
    Unread,
}

struct Write {
    slot: String,
    name: String,
    words: Option<Vec<u8>>,
}

impl Desk {
    fn held(&mut self) -> impl Iterator<Item = (&String, &mut BTreeMap<String, Thing>)> {
        let slots = self.slots.iter_mut();
        slots.filter_map(|(slot, held)| Some((slot, held.things.as_mut()?)))
    }

    fn things(&mut self, slot: &str) -> Option<&mut BTreeMap<String, Thing>> {
        self.slots.get_mut(slot)?.things.as_mut()
    }

    fn left(&mut self, own: &Unsent) -> BTreeMap<String, (String, Vec<u8>)> {
        let mut left = BTreeMap::new();
        for (slot, things) in self.held() {
            for (name, thing) in things {
                if let Thing::Left(words) = thing
                    && !own.contains_key(name)
                {
                    let place = left.entry(name.clone());
                    place.or_insert_with(|| (slot.clone(), words.clone()));
                }
            }
        }
        left
    }

    fn moved(&mut self, own: &mut Unsent) -> Vec<Write> {
        let mut moved = Vec::new();
        for (slot, things) in self.held() {
            things.retain(|name, thing| {
                let Thing::Ours(kept) = thing else {
                    return true;
                };
                let words = own.remove(name);
                if words.as_ref() == Some(&*kept) {
                    return true;
                }
                moved.push(Write {
                    slot: slot.clone(),
                    name: name.clone(),
                    words: words.clone(),
                });
                let is_unsent = words.is_some();
                *kept = words.unwrap_or_default();
                is_unsent
            });
        }
        moved
    }

    fn put(&mut self, name: &str, words: &[u8]) -> Option<Write> {
        let mut held = self.held();
        let (slot, things) = held.find(|(_, things)| !things.contains_key(name))?;
        things.insert(name.to_owned(), Thing::Ours(words.to_vec()));
        Some(Write {
            slot: slot.clone(),
            name: name.to_owned(),
            words: Some(words.to_vec()),
        })
    }

    fn keep_one_spare(&mut self) {
        let empty = (self.held()).filter(|(_, things)| things.is_empty());
        let spare: Vec<String> = empty.skip(1).map(|(slot, _)| slot.clone()).collect();
        for slot in spare {
            self.slots.remove(&slot);
        }
    }
}

fn label(writer: u64, slot: &str, name: &str) -> String {
    format!("{}{slot}/{name}", under(writer))
}

fn slot_of(writer: u64, label: &str) -> Option<String> {
    let (slot, _) = label.strip_prefix(&under(writer))?.split_once('/')?;
    Some(slot.to_owned())
}

impl Slots {
    /// Keeps what the view has not sent from here on: it looks at it after each update the view
    /// notified of, before the view is drawn.
    pub fn follow<V: Sends>(cx: &mut Context<V>) {
        cx.observe_self(|view, _, cx| Self::settle(view, cx))
            .detach();
    }

    fn settle<V: Sends>(view: &mut V, cx: &mut Context<V>) {
        let Some(writer) = view.writer() else {
            return;
        };
        if Self::desk(view, writer).told.is_none() {
            Self::list(view, writer, cx);
        }
        let own = Self::go_on(view, writer, cx);
        Self::record(view, writer, own, cx);
    }

    fn desk<V: Sends>(view: &mut V, writer: u64) -> &mut Desk {
        view.slots().0.entry(writer).or_default()
    }

    fn list<V: Sends>(view: &mut V, writer: u64, cx: &mut Context<V>) {
        let told = cx.follow::<StoreChanges>((), move |view, label, cx| {
            let slot = label.ok().and_then(|label| slot_of(writer, &label));
            if let Some(slot) = slot {
                Self::take(view, writer, slot, cx);
            }
        });
        Self::desk(view, writer).told = Some(told);
        let listed = store::list(&cx.host(), &under(writer));
        cx.land(listed, move |view, labels, cx| {
            if view.writer() != Some(writer) {
                Self::desk(view, writer).told = None;
                return;
            }
            let labels = labels.unwrap_or_else(|refused| {
                cx.log_refused("the slots of unsent words", &refused);
                Vec::new()
            });
            let slots: BTreeSet<String> = (labels.iter())
                .filter_map(|label| slot_of(writer, label))
                .collect();
            for slot in slots {
                Self::take(view, writer, slot, cx);
            }
        })
        .detach();
    }

    fn take<V: Sends>(view: &mut V, writer: u64, slot: String, cx: &mut Context<V>) {
        if Self::desk(view, writer).slots.contains_key(&slot) {
            return;
        }
        let mine = slot.clone();
        let turn =
            cx.follow::<StoreTurn>(label(writer, &slot, ""), move |_, turn, cx| match turn {
                Ok(()) => Self::read(writer, mine.clone(), cx),
                Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
                Err(refused) => cx.log_refused("the turn of a slot of unsent words", &refused),
            });
        let held = Slot {
            _turn: turn,
            things: None,
        };
        Self::desk(view, writer).slots.insert(slot, held);
    }

    fn read<V: Sends>(writer: u64, slot: String, cx: &mut Context<V>) {
        let host = cx.host();
        let under = label(writer, &slot, "");
        let read = async move {
            let labels = store::list(&host, &under).await?;
            if !labels.contains(&under) {
                store::set(&host, &under, Some(&()));
            }
            let mut things = BTreeMap::new();
            for label in labels {
                let name = label.strip_prefix(&under).unwrap_or_default();
                if name.is_empty() {
                    continue;
                }
                let words = store::get::<Vec<u8>>(&host, &label).await?;
                things.extend(words.map(|words| (name.to_owned(), Thing::Left(words))));
            }
            Ok::<_, crate::host::Error>(things)
        };
        cx.land_after_events(read, move |view, things, cx| {
            let is_seated = view.writer() == Some(writer);
            let desk = Self::desk(view, writer);
            match things {
                Ok(things) if is_seated => {
                    desk.is_opening = false;
                    if let Some(held) = desk.slots.get_mut(&slot) {
                        held.things = Some(things);
                    }
                    cx.notify();
                }
                Ok(_) => {
                    desk.slots.remove(&slot);
                    (desk.told, desk.is_opening) = (None, false);
                }
                Err(refused) => {
                    desk.slots.remove(&slot);
                    cx.log_refused("a slot of unsent words", &refused);
                }
            }
        })
        .detach();
    }

    fn go_on<V: Sends>(view: &mut V, writer: u64, cx: &mut Context<V>) -> Unsent {
        let own = view.unsent();
        let left = Self::desk(view, writer).left(&own);
        if left.is_empty() {
            return own;
        }
        for (name, (slot, words)) in left {
            let is_read = view.go_on_with(&name, &words, cx);
            view.recorded(&name, is_read);
            let thing = match is_read {
                true => Thing::Ours(words),
                false => Thing::Unread,
            };
            if let Some(things) = Self::desk(view, writer).things(&slot) {
                things.insert(name, thing);
            }
        }
        cx.notify();
        view.unsent()
    }

    fn record<V: Sends>(view: &mut V, writer: u64, mut own: Unsent, cx: &mut Context<V>) {
        let desk = Self::desk(view, writer);
        (desk.refused).retain(|name, words| own.get(name) == Some(words));
        let mut writes = desk.moved(&mut own);
        for (name, words) in own {
            if desk.refused.contains_key(&name) {
                continue;
            }
            let put = desk.put(&name, &words);
            let opens = put.is_none() && !std::mem::replace(&mut desk.is_opening, true);
            if opens {
                Self::open(writer, cx);
            }
            writes.extend(put);
        }
        desk.keep_one_spare();
        if !writes.is_empty() {
            cx.notify();
        }
        for write in writes {
            view.recorded(&write.name, write.words.is_some());
            Self::write(writer, write, cx);
        }
    }

    fn open<V: Sends>(writer: u64, cx: &mut Context<V>) {
        cx.land(
            cx.host().ask::<HostRandom>(8),
            move |view, named, cx| match named {
                Ok(named) => {
                    let slot = named.iter().map(|byte| format!("{byte:02x}")).collect();
                    Self::take(view, writer, slot, cx);
                }
                Err(refused) => cx.log_refused("a name for a slot of unsent words", &refused),
            },
        )
        .detach();
    }

    fn write<V: Sends>(writer: u64, write: Write, cx: &mut Context<V>) {
        let Write { slot, name, words } = write;
        let key = label(writer, &slot, &name);
        let asked = (cx.host()).ask::<StoreSet>((key.clone(), words.as_ref().map(encode)));
        cx.land(asked, move |view, answer, cx| {
            let (Err(refused), Some(words)) = (answer, words) else {
                return;
            };
            cx.log_refused("keeping words not sent yet", &refused);
            let desk = Self::desk(view, writer);
            let things = desk.things(&slot);
            let is_newest = things.is_some_and(|things| {
                let kept = things.get(&name);
                let is_newest = matches!(kept, Some(Thing::Ours(kept)) if *kept == words);
                if is_newest {
                    things.remove(&name);
                }
                is_newest
            });
            if is_newest {
                desk.refused.insert(name.clone(), words);
                store::remove(&cx.host(), &key);
                view.recorded(&name, false);
                cx.notify();
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use serde::{Deserialize, Serialize};

    use super::*;
    use crate::host::Error;
    use crate::prelude::*;
    use crate::testing::TestAppContext;

    const ADA: u64 = 7;
    const BO: u64 = 8;

    #[derive(Default, Serialize, Deserialize)]
    #[serde(default)]
    struct Desk {
        by: Option<u64>,
        going: BTreeMap<String, String>,
        #[serde(skip)]
        recorded: BTreeSet<String>,
        #[serde(skip)]
        slots: Slots,
    }

    impl View for Desk {
        const NAME: &'static str = "Desk";
        const CAPABILITIES: &'static [Capability] = &[Capability::Host, Capability::Store];
        fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
            Slots::follow(cx);
        }
    }

    impl Render for Desk {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    impl Sends for Desk {
        fn slots(&mut self) -> &mut Slots {
            &mut self.slots
        }
        fn writer(&self) -> Option<u64> {
            self.by
        }
        fn unsent(&self) -> BTreeMap<String, Vec<u8>> {
            let going = self.going.iter();
            going
                .map(|(name, words)| (name.clone(), words.clone().into_bytes()))
                .collect()
        }
        fn go_on_with(&mut self, name: &str, words: &[u8], _: &mut Context<Self>) -> bool {
            let words = String::from_utf8(words.to_vec()).ok();
            let is_read = words.is_some();
            self.going
                .extend(words.map(|words| (name.to_owned(), words)));
            is_read
        }
        fn recorded(&mut self, name: &str, is_recorded: bool) {
            match is_recorded {
                true => self.recorded.insert(name.to_owned()),
                false => self.recorded.remove(name),
            };
        }
    }

    fn pane(number: u8, beside: Option<&TestAppContext>) -> (TestAppContext, Entity<Desk>) {
        let mut cx = TestAppContext::new();
        if let Some(other) = beside {
            cx.host().share_store(&other.host());
        }
        cx.host()
            .handle::<HostRandom>(move |len| Ok(vec![number; len as usize]));
        let desk = cx.open::<Desk>();
        seat(&mut cx, &desk, ADA);
        (cx, desk)
    }

    fn seat(cx: &mut TestAppContext, desk: &Entity<Desk>, by: u64) {
        cx.update(desk, |desk, _, cx| {
            desk.by = Some(by);
            cx.notify();
        });
        cx.run_until_parked();
    }

    fn says(cx: &mut TestAppContext, desk: &Entity<Desk>, name: &str, words: &str) {
        cx.update(desk, |desk, _, cx| {
            desk.going.insert(name.to_owned(), words.to_owned());
            cx.notify();
        });
        cx.run_until_parked();
    }

    fn sent(cx: &mut TestAppContext, desk: &Entity<Desk>, name: &str) {
        cx.update(desk, |desk, _, cx| {
            desk.going.remove(name);
            cx.notify();
        });
        cx.run_until_parked();
    }

    fn going(desk: &Entity<Desk>, name: &str) -> Option<String> {
        desk.read(|desk| desk.going.get(name).cloned())
    }

    fn is_recorded(desk: &Entity<Desk>, name: &str) -> bool {
        desk.read(|desk| desk.recorded.contains(name))
    }

    fn slot(number: u8) -> String {
        format!("{number:02x}").repeat(8)
    }

    fn stored(cx: &TestAppContext, number: u8, name: &str) -> Option<String> {
        let words = cx
            .host()
            .kept::<Vec<u8>>(&label(ADA, &slot(number), name))?;
        String::from_utf8(words).ok()
    }

    fn stands(cx: &TestAppContext, number: u8) -> bool {
        let marker = label(ADA, &slot(number), "");
        cx.host().kept::<()>(&marker).is_some()
    }

    #[test]
    fn words_are_kept_as_they_change_until_they_are_sent() {
        let (mut cx, desk) = pane(1, None);
        says(&mut cx, &desk, "a", "half");
        says(&mut cx, &desk, "a", "half a thought");
        assert_eq!(stored(&cx, 1, "a").as_deref(), Some("half a thought"));
        assert!(is_recorded(&desk, "a"));
        sent(&mut cx, &desk, "a");
        assert_eq!(stored(&cx, 1, "a"), None);
        assert!(!is_recorded(&desk, "a"));
    }

    #[test]
    fn a_pane_goes_on_with_anothers_words_only_once_that_pane_is_gone() {
        let (mut one, here) = pane(1, None);
        let (mut two, there) = pane(2, Some(&one));
        says(&mut one, &here, "a", "on its way");
        two.host()
            .stream::<StoreChanges>()
            .send(label(ADA, &slot(1), "a"));
        two.run_until_parked();
        assert_eq!(going(&there, "a"), None, "the pane that sends it stands");

        one.close();
        two.run_until_parked();
        assert_eq!(going(&there, "a").as_deref(), Some("on its way"));
        sent(&mut two, &there, "a");
        assert_eq!(stored(&two, 1, "a"), None);
    }

    #[test]
    fn words_left_wait_while_the_same_thing_is_unsent_here() {
        let (mut one, here) = pane(1, None);
        says(&mut one, &here, "a", "older");
        one.close();
        let mut two = TestAppContext::new();
        two.host().share_store(&one.host());
        two.host().handle::<HostRandom>(|_| Ok(vec![2; 8]));
        let desk = two.open_dressed::<Desk>(|desk| {
            desk.by = Some(ADA);
            desk.going.insert("a".to_owned(), "newer".to_owned());
        });
        two.run_until_parked();
        assert_eq!(going(&desk, "a").as_deref(), Some("newer"));
        assert_eq!(stored(&two, 2, "a").as_deref(), Some("newer"));
        sent(&mut two, &desk, "a");
        assert_eq!(going(&desk, "a").as_deref(), Some("older"));
        says(&mut two, &desk, "a", "older, and more");
        assert_eq!(stored(&two, 1, "a").as_deref(), Some("older, and more"));
    }

    #[test]
    fn slots_are_used_again_and_never_grow_with_the_panes_opened() {
        let (mut last, desk) = pane(1, None);
        says(&mut last, &desk, "a", "sent");
        sent(&mut last, &desk, "a");
        last.close();
        for number in 2..5 {
            let (mut cx, desk) = pane(number, Some(&last));
            says(&mut cx, &desk, "a", "sent");
            sent(&mut cx, &desk, "a");
            cx.close();
            assert!(stands(&cx, 1) & !stands(&cx, number), "pane {number}");
            last = cx;
        }
    }

    #[test]
    fn a_host_without_turns_keeps_no_words() {
        let mut cx = TestAppContext::new();
        cx.host().handle::<HostRandom>(|_| Ok(vec![1; 8]));
        cx.host()
            .refuse::<StoreTurn>(refusal::UNKNOWN_REQUEST, "no turns here");
        let desk = cx.open::<Desk>();
        seat(&mut cx, &desk, ADA);
        says(&mut cx, &desk, "a", "in the snapshot alone");
        assert_eq!(stored(&cx, 1, "a"), None);
        assert!(!is_recorded(&desk, "a"));
    }

    #[test]
    fn words_the_store_does_not_take_are_not_said_to_be_recorded() {
        let (mut cx, desk) = pane(1, None);
        cx.host()
            .handle::<StoreSet>(|_| Err(Error::new(refusal::HOST_FAULT, "the disk is full")));
        says(&mut cx, &desk, "a", "nowhere");
        assert!(!is_recorded(&desk, "a"));
    }

    #[test]
    fn a_record_this_view_cannot_read_is_left_as_it_is() {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.handle::<HostRandom>(|_| Ok(vec![2; 8]));
        let key = label(ADA, &slot(1), "a");
        host.keep(&key, &vec![0xffu8, 0xfe]);
        let desk = cx.open::<Desk>();
        seat(&mut cx, &desk, ADA);
        assert_eq!(going(&desk, "a"), None);
        assert_eq!(host.kept::<Vec<u8>>(&key), Some(vec![0xff, 0xfe]));
    }

    #[test]
    fn one_accounts_words_are_not_gone_on_with_as_anothers() {
        let (mut one, here) = pane(1, None);
        says(&mut one, &here, "a", "ada's");
        one.close();
        let mut two = TestAppContext::new();
        two.host().share_store(&one.host());
        let desk = two.open::<Desk>();
        seat(&mut two, &desk, BO);
        assert_eq!(going(&desk, "a"), None);
        seat(&mut two, &desk, ADA);
        assert_eq!(going(&desk, "a").as_deref(), Some("ada's"));
    }
}
