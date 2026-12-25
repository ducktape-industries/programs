//! What a view sends by itself and no block has carried yet, in the device's store under the one
//! pane that sends it: a pane records its own in a slot whose turn it holds (`store.turn`), and
//! goes on with what is left in the slot of a pane that is gone. A host without turns keeps none.
use std::collections::{BTreeMap, BTreeSet};

use crate::methods::{HostRandom, StoreChanges, StoreSet, StoreTurn, encode, refusal};
use crate::{Context, Task, View, store};

use super::under;
use lying::{Left, Lying, Set, Thing, Told};
pub use lying::{Part, Parts};

mod lying;

pub trait Sends: View {
    fn slots(&mut self) -> &mut Slots;
    fn writer(&self) -> Option<u64>;
    /// The words of each thing with something unsent, by a name that holds no `/`.
    fn unsent(&self) -> BTreeMap<String, Vec<u8>>;
    /// The parts a long thing stands on beside its words, so a change writes those it moved and no
    /// other. They stay in the store until the view names none.
    fn parts(&mut self, _name: &str) -> Parts {
        Parts::new()
    }
    fn go_on_with(&mut self, name: &str, words: &[u8], cx: &mut Context<Self>) -> bool;
    /// [`Sends::go_on_with`] of a thing recorded in parts.
    fn go_on_with_parts(
        &mut self,
        _name: &str,
        _words: &[u8],
        _parts: &BTreeMap<String, Vec<u8>>,
        _cx: &mut Context<Self>,
    ) -> bool {
        false
    }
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

struct Write {
    slot: String,
    name: String,
    words: Option<Vec<u8>>,
    sets: Vec<Set>,
}

impl Desk {
    fn held(&mut self) -> impl Iterator<Item = (&String, &mut BTreeMap<String, Thing>)> {
        let slots = self.slots.iter_mut();
        slots.filter_map(|(slot, held)| Some((slot, held.things.as_mut()?)))
    }

    fn things(&mut self, slot: &str) -> Option<&mut BTreeMap<String, Thing>> {
        self.slots.get_mut(slot)?.things.as_mut()
    }

    /// What panes that are gone left of things with nothing unsent here, taken up from its slots.
    fn left(&mut self, own: &Unsent) -> BTreeMap<String, (String, Left)> {
        let mut left = BTreeMap::new();
        for (slot, things) in self.held() {
            for (name, thing) in things {
                let is_free = !own.contains_key(name) & !left.contains_key(name);
                if !is_free | !matches!(thing, Thing::Left(_)) {
                    continue;
                }
                if let Thing::Left(found) = std::mem::replace(thing, Thing::Unread) {
                    left.insert(name.clone(), (slot.clone(), found));
                }
            }
        }
        left
    }

    fn ours(&mut self) -> BTreeSet<String> {
        let things = self.held().flat_map(|(_, things)| things.iter());
        let ours = things.filter(|(_, thing)| matches!(thing, Thing::Ours(_)));
        ours.map(|(name, _)| name.clone()).collect()
    }

    fn moved(&mut self, told: &mut BTreeMap<String, Told>) -> Vec<Write> {
        let mut moved = Vec::new();
        for (slot, things) in self.held() {
            things.retain(|name, thing| {
                let Thing::Ours(lying) = thing else {
                    return true;
                };
                let told = told.remove(name).unwrap_or_default();
                let sets = lying.becomes(name, &told);
                if !sets.is_empty() {
                    moved.push(Write {
                        slot: slot.clone(),
                        name: name.clone(),
                        words: told.words,
                        sets,
                    });
                }
                !lying.is_gone()
            });
        }
        moved
    }

    fn put(&mut self, name: &str, told: &Told) -> Option<Write> {
        let mut held = self.held();
        let (slot, things) = held.find(|(_, things)| !things.contains_key(name))?;
        let mut lying = Lying::default();
        let sets = lying.becomes(name, told);
        things.insert(name.to_owned(), Thing::Ours(lying));
        Some(Write {
            slot: slot.clone(),
            name: name.to_owned(),
            words: told.words.clone(),
            sets,
        })
    }

    /// The write of `name` as it lay in `words` was refused: what is to be taken off, unless what
    /// the store was told since holds all of it anew.
    fn refuse(&mut self, slot: &str, name: &str, words: &[u8]) -> Option<Vec<Set>> {
        let things = self.things(slot)?;
        let Some(Thing::Ours(lying)) = things.get(name) else {
            return None;
        };
        if (lying.words() != Some(words)) & !lying.is_in_parts() {
            return None;
        }
        let Some(Thing::Ours(mut lying)) = things.remove(name) else {
            return None;
        };
        let refused = lying.words().map(<[u8]>::to_vec);
        let gone = lying.becomes(name, &Told::default());
        (self.refused).extend(refused.map(|words| (name.to_owned(), words)));
        Some(gone)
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
        let told = Self::told(view, writer, own);
        Self::record(view, writer, told, cx);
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
        let read = async move { lying::found(&host, &under).await };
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
        for (name, (slot, left)) in left {
            let is_read = match &left.parts {
                Some(parts) => view.go_on_with_parts(&name, &left.words, parts, cx),
                None => view.go_on_with(&name, &left.words, cx),
            };
            view.recorded(&name, is_read);
            let things = Self::desk(view, writer).things(&slot);
            if let Some(things) = things.filter(|_| is_read) {
                let ours = Thing::Ours(left.gone_on_with(&name));
                things.insert(name, ours);
            }
        }
        cx.notify();
        view.unsent()
    }

    fn told<V: Sends>(view: &mut V, writer: u64, own: Unsent) -> BTreeMap<String, Told> {
        let mut words: BTreeMap<String, Option<Vec<u8>>> = BTreeMap::new();
        for name in Self::desk(view, writer).ours() {
            words.insert(name, None);
        }
        words.extend(own.into_iter().map(|(name, words)| (name, Some(words))));
        let told = words.into_iter().map(|(name, words)| {
            let parts = view.parts(&name);
            (name, Told { words, parts })
        });
        told.collect()
    }

    fn record<V: Sends>(
        view: &mut V,
        writer: u64,
        mut told: BTreeMap<String, Told>,
        cx: &mut Context<V>,
    ) {
        let desk = Self::desk(view, writer);
        (desk.refused).retain(|name, words| {
            let told = told.get(name).and_then(|told| told.words.as_ref());
            told == Some(words)
        });
        let mut writes = desk.moved(&mut told);
        for (name, told) in told {
            if desk.refused.contains_key(&name) {
                continue;
            }
            let put = desk.put(&name, &told);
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
        let Write {
            slot,
            name,
            words,
            sets,
        } = write;
        let host = cx.host();
        let asked: Vec<_> = (sets.into_iter())
            .map(|(key, words)| {
                let words = words.as_ref().map(encode);
                host.ask::<StoreSet>((label(writer, &slot, &key), words))
            })
            .collect();
        let kept = async move {
            for asked in asked {
                asked.await?;
            }
            Ok::<_, crate::host::Error>(())
        };
        cx.land(kept, move |view, answer, cx| {
            let (Err(refused), Some(words)) = (answer, words) else {
                return;
            };
            cx.log_refused("keeping words not sent yet", &refused);
            let Some(gone) = Self::desk(view, writer).refuse(&slot, &name, &words) else {
                return;
            };
            for (key, _) in gone {
                store::remove(&cx.host(), &label(writer, &slot, &key));
            }
            view.recorded(&name, false);
            cx.notify();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use serde::{Deserialize, Serialize};

    use super::*;
    use crate::host::Error;
    use crate::methods::decode;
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
        stands_on: BTreeMap<String, Parts>,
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
        fn parts(&mut self, name: &str) -> Parts {
            self.stands_on.get(name).cloned().unwrap_or_default()
        }
        fn go_on_with_parts(
            &mut self,
            name: &str,
            words: &[u8],
            parts: &BTreeMap<String, Vec<u8>>,
            cx: &mut Context<Self>,
        ) -> bool {
            let parts = parts.iter().map(|(part, words)| {
                let words = words.clone();
                (part.clone(), Part::of(move || words.clone()))
            });
            self.stands_on.insert(name.to_owned(), parts.collect());
            self.go_on_with(name, words, cx)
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

    fn says_on(
        cx: &mut TestAppContext,
        desk: &Entity<Desk>,
        name: &str,
        (words, moved): (&str, &[(&str, &str)]),
    ) {
        cx.update(desk, |desk, _, _| {
            let parts = desk.stands_on.entry(name.to_owned()).or_default();
            for (part, words) in moved {
                let words = words.as_bytes().to_vec();
                parts.insert((*part).to_owned(), Part::of(move || words.clone()));
            }
        });
        says(cx, desk, name, words);
    }

    fn closed(cx: &mut TestAppContext, desk: &Entity<Desk>, name: &str) {
        cx.update(desk, |desk, _, cx| {
            desk.stands_on.remove(name);
            cx.notify();
        });
        cx.run_until_parked();
    }

    /// The words of a thing and of each part it stands on.
    type Whole = (String, Vec<(String, String)>);

    fn whole(words: &str, parts: &[(&str, &str)]) -> Whole {
        let parts = parts
            .iter()
            .map(|(part, words)| (part.to_string(), words.to_string()));
        (words.to_owned(), parts.collect())
    }

    fn stands_whole(desk: &Entity<Desk>, name: &str) -> Option<Whole> {
        desk.read(|desk| {
            let parts = desk.stands_on.get(name).into_iter().flatten();
            let parts = parts.map(|(part, stands)| {
                let words = String::from_utf8(stands.words());
                (part.clone(), words.expect("a part reads"))
            });
            Some((desk.going.get(name)?.clone(), parts.collect()))
        })
    }

    /// What the store was told since `from`: each key of the first pane's slot, and whether it was
    /// written or taken off.
    fn told_since(cx: &TestAppContext, from: usize) -> Vec<(String, bool)> {
        let under = label(ADA, &slot(1), "");
        let sets = cx.host().requests::<StoreSet>().into_iter().skip(from);
        let told = sets.filter_map(|(key, words)| {
            let key = key.strip_prefix(&under)?.to_owned();
            Some((key, words.is_some()))
        });
        told.collect()
    }

    fn sets_so_far(cx: &TestAppContext) -> usize {
        cx.host().requests::<StoreSet>().len()
    }

    fn written(keys: &[&str]) -> Vec<(String, bool)> {
        keys.iter().map(|key| ((*key).to_owned(), true)).collect()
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

    #[test]
    fn a_change_writes_the_parts_it_moved_and_no_other() {
        let (mut cx, desk) = pane(1, None);
        let page = [("one", "1"), ("three", "3"), ("two", "2")];
        says_on(&mut cx, &desk, "a", ("x", &page));
        let first = ["", "a/one.1", "a/three.1", "a/two.1", "a/"];
        assert_eq!(told_since(&cx, 0), written(&first));
        assert!(is_recorded(&desk, "a"));

        let from = sets_so_far(&cx);
        says_on(&mut cx, &desk, "a", ("xy", &[]));
        assert_eq!(told_since(&cx, from), written(&["a/"]), "the words alone");

        let from = sets_so_far(&cx);
        says_on(&mut cx, &desk, "a", ("xyz", &[("two", "2 and more")]));
        let mut told = written(&["a/two.2", "a/"]);
        told.push(("a/two.1".to_owned(), false));
        assert_eq!(told_since(&cx, from), told, "and the part that moved");
    }

    #[test]
    fn a_long_things_parts_stay_while_it_is_open_and_go_with_it() {
        let (mut cx, desk) = pane(1, None);
        says_on(&mut cx, &desk, "a", ("x", &[("one", "1"), ("two", "2")]));
        let from = sets_so_far(&cx);
        sent(&mut cx, &desk, "a");
        assert_eq!(told_since(&cx, from), [("a/".to_owned(), false)]);
        assert!(!is_recorded(&desk, "a"));

        let from = sets_so_far(&cx);
        says(&mut cx, &desk, "a", "more");
        assert_eq!(told_since(&cx, from), written(&["a/"]));

        sent(&mut cx, &desk, "a");
        let from = sets_so_far(&cx);
        closed(&mut cx, &desk, "a");
        let gone = ["a/one.1", "a/two.1"].map(|key| (key.to_owned(), false));
        assert_eq!(told_since(&cx, from), gone);
    }

    #[test]
    fn a_long_thing_is_whole_wherever_its_writes_were_cut_off() {
        let (mut one, here) = pane(1, None);
        let states = [
            whole("x", &[("one", "1"), ("two", "2")]),
            whole("xy", &[("one", "1"), ("two", "2, too")]),
            whole("xyz", &[("one", "1!"), ("two", "2, too")]),
            whole("z", &[("two", "2, too")]),
        ];
        says_on(&mut one, &here, "a", ("x", &[("one", "1"), ("two", "2")]));
        says_on(&mut one, &here, "a", ("xy", &[("two", "2, too")]));
        says_on(&mut one, &here, "a", ("xyz", &[("one", "1!")]));
        one.update(&here, |desk, _, _| {
            let parts = desk.stands_on.get_mut("a").expect("the parts of a");
            parts.remove("one");
        });
        says(&mut one, &here, "a", "z");
        let sets = one.host().requests::<StoreSet>();
        let words_of_it = label(ADA, &slot(1), "a/");
        for cut in 1..=sets.len() {
            let mut two = TestAppContext::new();
            let mut lies: BTreeMap<String, Vec<u8>> = BTreeMap::new();
            for (key, words) in &sets[..cut] {
                match words {
                    Some(words) => lies.insert(key.clone(), words.clone()),
                    None => lies.remove(key),
                };
            }
            for (key, words) in &lies {
                match decode::<Vec<u8>>(words) {
                    Ok(words) => two.host().keep(key, &words),
                    Err(_) => two.host().keep(key, &()),
                }
            }
            let desk = two.open::<Desk>();
            seat(&mut two, &desk, ADA);
            let said = sets[..cut].iter().filter(|(key, _)| *key == words_of_it);
            let expected = said.count().checked_sub(1).map(|at| states[at].clone());
            assert_eq!(stands_whole(&desk, "a"), expected, "cut off after {cut}");
            let is_kept = expected.is_some();
            assert_eq!(is_recorded(&desk, "a"), is_kept, "cut off after {cut}");
        }
    }

    #[test]
    fn parts_no_words_stand_on_are_taken_off_by_the_next_pane() {
        let (mut one, here) = pane(1, None);
        says_on(&mut one, &here, "a", ("x", &[("one", "1")]));
        sent(&mut one, &here, "a");
        one.close();
        let part = label(ADA, &slot(1), "a/one.1");
        assert!(one.host().kept::<Vec<u8>>(&part).is_some());
        let (two, there) = pane(2, Some(&one));
        assert_eq!(two.host().kept::<Vec<u8>>(&part), None);
        assert_eq!(going(&there, "a"), None);
    }

    #[test]
    fn a_long_thing_with_a_part_the_store_refused_is_written_whole_at_its_next_change() {
        let (mut cx, desk) = pane(1, None);
        cx.host()
            .handle::<StoreSet>(|(key, _)| match key.ends_with("/a/two.1") {
                true => Err(Error::new(refusal::HOST_FAULT, "the disk is full")),
                false => Ok(()),
            });
        says_on(&mut cx, &desk, "a", ("x", &[("one", "1"), ("two", "2")]));
        assert!(!is_recorded(&desk, "a"), "its words would stand on nothing");

        let from = sets_so_far(&cx);
        cx.host().handle::<StoreSet>(|_| Ok(()));
        says(&mut cx, &desk, "a", "xy");
        assert!(is_recorded(&desk, "a"));
        let told = written(&["a/one.1", "a/two.1", "a/"]);
        assert_eq!(told_since(&cx, from), told);
    }

    #[test]
    fn a_record_in_parts_this_view_cannot_read_is_left_as_it_is() {
        let mut cx = TestAppContext::new();
        let host = cx.host();
        host.handle::<HostRandom>(|_| Ok(vec![2; 8]));
        let keys = ["a/", "a/one.1"].map(|key| label(ADA, &slot(1), key));
        for key in &keys {
            host.keep(key, &vec![0xffu8, 0xfe]);
        }
        let desk = cx.open::<Desk>();
        seat(&mut cx, &desk, ADA);
        assert_eq!(going(&desk, "a"), None);
        for key in &keys {
            assert_eq!(host.kept::<Vec<u8>>(key), Some(vec![0xff, 0xfe]));
        }
    }
}
