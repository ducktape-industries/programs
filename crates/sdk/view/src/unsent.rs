//! What a person wrote in a view and no block has carried, kept in the device's store for as long
//! as that is so: one record a thing, under the account that wrote it. The view says what stands
//! written and shows what the store holds, the same in every pane, and sends none of it by itself.
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::methods::{self, StoreChanges, StoreSet, refusal};
use crate::{Context, View};

mod slots;
pub use slots::{Part, Parts, Sends, Slots};

pub trait Writes: View {
    fn records(&mut self) -> &mut Records;
    fn writer(&self) -> Option<u64>;
    fn written(&self) -> BTreeMap<String, Vec<u8>>;
    fn take_up(&mut self, name: &str, words: Option<&[u8]>, cx: &mut Context<Self>);
    fn hand_over(&mut self, _cx: &mut Context<Self>) {}
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Records {
    writer: Option<u64>,
    settled: BTreeSet<String>,
    answered: bool,
    by_hand: BTreeSet<String>,
    #[serde(skip)]
    stage: Stage,
    #[serde(skip)]
    round: u64,
    #[serde(skip)]
    held: BTreeMap<String, Record>,
    #[serde(skip)]
    late: BTreeSet<String>,
    #[serde(skip)]
    seen: BTreeMap<String, Vec<u8>>,
}

type Marks = (Option<u64>, BTreeSet<String>, bool, BTreeSet<String>);

#[derive(Default)]
enum Stage {
    #[default]
    Unread,
    Reading,
    Read,
}

type Words = Option<Vec<u8>>;

#[derive(Default, PartialEq)]
struct Record {
    kept: Words,
    writing: Option<Words>,
    refused: Option<Words>,
}

impl Record {
    fn of(kept: Words) -> Self {
        Self {
            kept,
            ..Self::default()
        }
    }

    fn holds(&self, words: &Words) -> bool {
        self.writing.is_none() & (self.kept == *words)
    }
}

fn under(writer: u64) -> String {
    format!("unsent/{writer}/")
}

impl Records {
    /// Keeps the view's words from here on: it looks at what stands written after each update the
    /// view notified of, before the view is drawn.
    pub fn follow<V: Writes>(cx: &mut Context<V>) {
        cx.observe_self(|view, _, cx| Self::settle(view, cx))
            .detach();
        cx.follow::<StoreChanges>((), |view, label, cx| {
            let records = view.records();
            let Some(under) = records.writer.map(under) else {
                return;
            };
            let label = label.unwrap_or_default();
            let Some(name) = label.strip_prefix(&under).map(str::to_owned) else {
                return;
            };
            match records.stage {
                Stage::Unread => {}
                Stage::Reading => {
                    records.late.insert(name);
                }
                Stage::Read => Self::reread(view, name, cx),
            }
        })
        .detach();
    }

    fn marks(&self) -> Marks {
        let (settled, by_hand) = (self.settled.clone(), self.by_hand.clone());
        (self.writer, settled, self.answered, by_hand)
    }

    fn settle<V: Writes>(view: &mut V, cx: &mut Context<V>) {
        let before = view.records().marks();
        Self::bring_up(view, cx);
        if view.records().marks() != before {
            cx.notify();
        }
    }

    fn bring_up<V: Writes>(view: &mut V, cx: &mut Context<V>) {
        let writer = view.writer();
        let records = view.records();
        let is_handed_over = (records.writer.zip(writer)).is_some_and(|(left, next)| left != next);
        if is_handed_over {
            *records = Self {
                writer,
                round: records.round + 1,
                ..Self::default()
            };
            view.hand_over(cx);
            cx.notify();
        }
        if !view.records().answered {
            Self::look(view, cx.by_hand());
        }
        let Some(writer) = writer else {
            return;
        };
        view.records().writer = Some(writer);
        match view.records().stage {
            Stage::Unread => Self::read(view, writer, cx),
            Stage::Reading => {}
            Stage::Read => Self::keep(view, writer, cx),
        }
    }

    fn look<V: Writes>(view: &mut V, is_by_hand: bool) {
        let own = view.written();
        let records = view.records();
        let seen = std::mem::replace(&mut records.seen, own);
        if is_by_hand {
            let anew =
                (records.seen.iter()).filter(|(name, words)| seen.get(*name) != Some(*words));
            records.by_hand.extend(anew.map(|(name, _)| name.clone()));
        }
    }

    fn read<V: Writes>(view: &mut V, writer: u64, cx: &mut Context<V>) {
        let mut own = view.written();
        let records = view.records();
        records.stage = Stage::Reading;
        records.held = (records.settled.iter())
            .map(|name| (name.clone(), Record::of(own.remove(name))))
            .collect();
        let round = records.round;
        let host = cx.host();
        let read = async move {
            let under = under(writer);
            let mut kept = BTreeMap::new();
            for label in crate::store::list(&host, &under).await? {
                let words = crate::store::get::<Vec<u8>>(&host, &label).await?;
                let name = label.strip_prefix(&under).unwrap_or(&label);
                kept.extend(words.map(|words| (name.to_owned(), words)));
            }
            Ok::<_, crate::host::Error>(kept)
        };
        cx.land_after_events(read, move |view, read, cx| {
            if view.records().round != round {
                return;
            }
            let kept = match read {
                Ok(kept) => kept,
                Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {
                    view.records().held.clear();
                    BTreeMap::new()
                }
                Err(refused) => return cx.log_refused("the words kept and not sent", &refused),
            };
            Self::opened(view, kept, cx);
        })
        .detach();
    }

    fn opened<V: Writes>(view: &mut V, mut kept: BTreeMap<String, Vec<u8>>, cx: &mut Context<V>) {
        let mut own = view.written();
        let records = view.records();
        let mut was = std::mem::take(&mut records.held);
        let late = std::mem::take(&mut records.late);
        let by_hand = std::mem::take(&mut records.by_hand);
        let was_answered = std::mem::replace(&mut records.answered, true);
        records.seen.clear();
        records.stage = Stage::Read;
        let names: BTreeSet<String> = (own.keys().chain(kept.keys()).chain(was.keys()))
            .cloned()
            .collect();
        let mut taken = Vec::new();
        for name in names {
            let stored = kept.remove(&name);
            let ours = own.remove(&name);
            let is_unkept = was.remove(&name).unwrap_or_default().kept != ours;
            let stands = was_answered | by_hand.contains(&name) | stored.is_none();
            if is_unkept & stands {
                view.records().held.insert(name, Record::of(stored));
                continue;
            }
            if stored != ours {
                view.take_up(&name, stored.as_deref(), cx);
            }
            taken.push(name);
        }
        Self::adopted(view, taken);
        for name in late {
            Self::reread(view, name, cx);
        }
        cx.notify();
    }

    fn adopted<V: Writes>(view: &mut V, names: Vec<String>) {
        let mut own = view.written();
        let held = &mut view.records().held;
        for name in names {
            let words = own.remove(&name);
            held.insert(name, Record::of(words));
        }
    }

    fn reread<V: Writes>(view: &mut V, name: String, cx: &mut Context<V>) {
        let records = view.records();
        let Some(under) = records.writer.map(under) else {
            return;
        };
        let round = records.round;
        let read = crate::store::get::<Vec<u8>>(&cx.host(), &format!("{under}{name}"));
        cx.land_after_events(read, move |view, read, cx| {
            if view.records().round != round {
                return;
            }
            match read {
                Ok(stored) => Self::heard(view, name, stored, cx),
                Err(refused) => cx.log_refused("words kept and not sent", &refused),
            }
        })
        .detach();
    }

    fn heard<V: Writes>(view: &mut V, name: String, stored: Words, cx: &mut Context<V>) {
        let ours = view.written().remove(&name);
        let record = view.records().held.entry(name.clone()).or_default();
        let is_news = stored != ours;
        if !record.holds(&ours) | !is_news {
            return;
        }
        view.take_up(&name, stored.as_deref(), cx);
        Self::adopted(view, vec![name]);
        cx.notify();
    }

    fn keep<V: Writes>(view: &mut V, writer: u64, cx: &mut Context<V>) {
        let mut own = view.written();
        let records = view.records();
        let names: BTreeSet<String> = own.keys().chain(records.held.keys()).cloned().collect();
        let mut due = Vec::new();
        for name in names {
            let ours = own.remove(&name);
            let record = records.held.entry(name.clone()).or_default();
            let is_kept = record.holds(&ours);
            match is_kept & ours.is_some() {
                true => records.settled.insert(name.clone()),
                false => records.settled.remove(&name),
            };
            let is_asked = record.writing.is_some() | (record.refused.as_ref() == Some(&ours));
            if !is_kept & !is_asked {
                record.writing = Some(ours.clone());
                due.push((name, ours));
            }
        }
        records
            .held
            .retain(|_, record| *record != Record::default());
        let round = records.round;
        for (name, words) in due {
            let label = format!("{}{name}", under(writer));
            let words = words.as_ref().map(methods::encode);
            let kept = cx.host().ask::<StoreSet>((label, words));
            cx.land(kept, move |view, kept, cx| {
                let records = view.records();
                if records.round != round {
                    return;
                }
                let Some(record) = records.held.get_mut(&name) else {
                    return;
                };
                let words = record.writing.take().flatten();
                match kept {
                    Ok(()) => *record = Record::of(words),
                    Err(refused) => {
                        record.refused = Some(words);
                        cx.log_refused("keeping words not sent", &refused);
                    }
                }
                cx.notify();
            })
            .detach();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    use crate::testing::TestAppContext;

    const ADA: u64 = 7;
    const BO: u64 = 8;

    #[derive(Default, Serialize, Deserialize)]
    #[serde(default)]
    struct Pad {
        by: Option<u64>,
        field: TextField,
        notes: BTreeMap<String, String>,
        records: Records,
    }

    impl View for Pad {
        const NAME: &'static str = "Pad";
        const CAPABILITIES: &'static [Capability] = &[Capability::Host, Capability::Store];
        fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
            cx.observe_self(|pad, _, cx| pad.note_typed(cx)).detach();
            Records::follow(cx);
        }
    }

    impl Pad {
        fn note_typed(&mut self, cx: &mut Context<Self>) {
            let typed = self.field.text();
            let is_news = !typed.is_empty() && self.notes.get("a") != Some(&typed);
            if is_news {
                self.notes.insert("a".to_owned(), typed);
                cx.notify();
            }
        }
    }

    impl Render for Pad {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let notes = self
                .notes
                .iter()
                .map(|(name, note)| format!("{name}: {note}"));
            div()
                .children(notes.collect::<Vec<_>>())
                .child(Input::new("a", &self.field, "A note"))
        }
    }

    impl Writes for Pad {
        fn records(&mut self) -> &mut Records {
            &mut self.records
        }
        fn writer(&self) -> Option<u64> {
            self.by
        }
        fn written(&self) -> BTreeMap<String, Vec<u8>> {
            let mine = self.by.iter().flat_map(|_| &self.notes);
            mine.map(|(name, note)| (name.clone(), note.clone().into_bytes()))
                .collect()
        }
        fn take_up(&mut self, name: &str, words: Option<&[u8]>, _: &mut Context<Self>) {
            self.field.reset("");
            self.notes.remove(name);
            let note = words.and_then(|words| String::from_utf8(words.to_vec()).ok());
            self.notes.extend(note.map(|note| (name.to_owned(), note)));
        }
        fn hand_over(&mut self, _: &mut Context<Self>) {
            self.field.reset("");
            self.notes.clear();
        }
    }

    fn pane_beside(other: Option<&TestAppContext>) -> (TestAppContext, Entity<Pad>) {
        let mut cx = TestAppContext::new();
        if let Some(other) = other {
            cx.host().share_store(&other.host());
        }
        let pad = cx.open::<Pad>();
        seat(&mut cx, &pad, Some(ADA));
        (cx, pad)
    }

    fn seat(cx: &mut TestAppContext, pad: &Entity<Pad>, by: Option<u64>) {
        cx.update(pad, |pad, _, cx| {
            pad.by = by;
            cx.notify();
        });
        cx.run_until_parked();
    }

    fn write(cx: &mut TestAppContext, pad: &Entity<Pad>, name: &str, note: &str) {
        cx.update(pad, |pad, _, cx| {
            pad.notes.insert(name.to_owned(), note.to_owned());
            cx.notify();
        });
        cx.run_until_parked();
    }

    fn sent(cx: &mut TestAppContext, pad: &Entity<Pad>, name: &str) {
        cx.update(pad, |pad, _, cx| {
            pad.notes.remove(name);
            cx.notify();
        });
        cx.run_until_parked();
    }

    fn told(cx: &mut TestAppContext, by: u64, name: &str) {
        let label = format!("{}{name}", under(by));
        cx.host().stream::<StoreChanges>().send(label);
        cx.run_until_parked();
    }

    fn note(pad: &Entity<Pad>, name: &str) -> Option<String> {
        pad.read(|pad| pad.notes.get(name).cloned())
    }

    fn stored(cx: &TestAppContext, by: u64, name: &str) -> Option<String> {
        let words = cx.host().kept::<Vec<u8>>(&format!("{}{name}", under(by)))?;
        String::from_utf8(words).ok()
    }

    #[test]
    fn words_come_back_in_a_pane_opened_later_and_are_kept_only_until_they_are_sent() {
        let (mut first, pad) = pane_beside(None);
        write(&mut first, &pad, "a", "half a thought");
        assert_eq!(stored(&first, ADA, "a").as_deref(), Some("half a thought"));

        let (mut later, again) = pane_beside(Some(&first));
        assert_eq!(note(&again, "a").as_deref(), Some("half a thought"));
        sent(&mut later, &again, "a");
        assert_eq!(stored(&later, ADA, "a"), None);
    }

    #[test]
    fn two_panes_show_one_draft_and_the_one_sent_is_offered_in_neither() {
        let (mut one, here) = pane_beside(None);
        let (mut two, there) = pane_beside(Some(&one));
        write(&mut one, &here, "a", "first");
        told(&mut two, ADA, "a");
        assert_eq!(note(&there, "a").as_deref(), Some("first"));

        write(&mut two, &there, "a", "first, and more");
        told(&mut one, ADA, "a");
        assert_eq!(note(&here, "a").as_deref(), Some("first, and more"));

        sent(&mut one, &here, "a");
        told(&mut two, ADA, "a");
        assert_eq!(note(&there, "a"), None);
        assert_eq!(stored(&two, ADA, "a"), None);
    }

    #[test]
    fn a_pane_put_back_lets_go_of_what_was_sent_since_and_keeps_what_the_store_never_had() {
        let (mut left, pad) = pane_beside(None);
        write(&mut left, &pad, "a", "sent elsewhere");
        let snapshot = left.snapshot().unwrap();
        let (mut other, there) = pane_beside(Some(&left));
        sent(&mut other, &there, "a");

        let back = left.restore::<Pad>(&snapshot).unwrap();
        left.run_until_parked();
        assert_eq!(note(&back, "a"), None);

        let mut older = TestAppContext::new();
        let pad = older.open_dressed::<Pad>(|pad| {
            pad.by = Some(ADA);
            pad.notes.insert("b".to_owned(), "from before".to_owned());
        });
        older.run_until_parked();
        assert_eq!(note(&pad, "b").as_deref(), Some("from before"));
        assert_eq!(stored(&older, ADA, "b").as_deref(), Some("from before"));
    }

    fn left_by_an_older_view() -> Vec<u8> {
        let mut older = TestAppContext::new();
        older.open_dressed::<Pad>(|pad| {
            for name in ["a", "b"] {
                pad.notes.insert(name.to_owned(), "from before".to_owned());
            }
        });
        older.snapshot().unwrap()
    }

    fn written_since() -> TestAppContext {
        let (mut cx, pad) = pane_beside(None);
        for name in ["a", "b"] {
            write(&mut cx, &pad, name, "written since");
        }
        cx
    }

    fn back_and_unanswered(
        store: &TestAppContext,
        snapshot: &[u8],
    ) -> (TestAppContext, Entity<Pad>) {
        let mut cx = TestAppContext::new();
        cx.host().share_store(&store.host());
        cx.host().never::<StoreList>();
        let pad = cx.restore::<Pad>(snapshot).unwrap();
        seat(&mut cx, &pad, Some(ADA));
        (cx, pad)
    }

    fn answer(cx: &mut TestAppContext) {
        let kept = ["a", "b"].map(|name| format!("{}{name}", under(ADA)));
        cx.host().handle::<StoreList>(move |_| Ok(kept.to_vec()));
        cx.host().answer_held::<StoreList>();
        cx.run_until_parked();
    }

    #[test]
    fn what_an_older_view_left_gives_way_to_the_store_s_and_stands_where_it_has_none() {
        let (mut cx, pad) = pane_beside(None);
        write(&mut cx, &pad, "a", "written since");

        let mut older = TestAppContext::new();
        older.host().share_store(&cx.host());
        let pad = older.restore::<Pad>(&left_by_an_older_view()).unwrap();
        seat(&mut older, &pad, Some(ADA));
        assert_eq!(note(&pad, "a").as_deref(), Some("written since"));
        assert_eq!(stored(&older, ADA, "a").as_deref(), Some("written since"));
        assert_eq!(note(&pad, "b").as_deref(), Some("from before"));
        assert_eq!(stored(&older, ADA, "b").as_deref(), Some("from before"));
    }

    #[test]
    fn what_was_typed_before_the_store_answered_stands_and_what_was_only_shown_gives_way() {
        let since = written_since();
        let (mut slow, pad) = back_and_unanswered(&since, &left_by_an_older_view());
        slow.simulate_input("a", "typed just now");
        slow.run_until_parked();
        answer(&mut slow);
        assert_eq!(note(&pad, "a").as_deref(), Some("typed just now"));
        assert_eq!(stored(&slow, ADA, "a").as_deref(), Some("typed just now"));
        assert_eq!(note(&pad, "b").as_deref(), Some("written since"));
    }

    fn type_as_the_store_answers(cx: &mut TestAppContext, stored: &str, typed: &str) {
        let stored = methods::encode(&stored.as_bytes().to_vec());
        cx.host()
            .handle::<StoreGet>(move |_| Ok(Some(stored.clone())));
        cx.host().answer_held::<StoreGet>();
        cx.simulate_input("a", typed);
    }

    #[test]
    fn what_is_typed_in_the_tick_the_store_answers_stands() {
        let (mut one, here) = pane_beside(None);
        write(&mut one, &here, "a", "written since");
        let mut two = TestAppContext::new();
        two.host().share_store(&one.host());
        two.host().never::<StoreGet>();
        let there = two.open::<Pad>();
        seat(&mut two, &there, Some(ADA));
        type_as_the_store_answers(&mut two, "written since", "typed just now");
        assert_eq!(note(&there, "a").as_deref(), Some("typed just now"));
        assert_eq!(stored(&two, ADA, "a").as_deref(), Some("typed just now"));

        two.host().never::<StoreGet>();
        told(&mut two, ADA, "a");
        type_as_the_store_answers(&mut two, "written beside it", "typed again");
        assert_eq!(note(&there, "a").as_deref(), Some("typed again"));
        assert_eq!(stored(&two, ADA, "a").as_deref(), Some("typed again"));
    }

    #[test]
    fn a_pane_left_before_the_store_answered_still_knows_what_was_typed_in_it() {
        let since = written_since();
        let (mut slow, _) = back_and_unanswered(&since, &left_by_an_older_view());
        slow.simulate_input("a", "typed just now");
        slow.run_until_parked();
        let snapshot = slow.snapshot().unwrap();

        let (mut back, pad) = back_and_unanswered(&since, &snapshot);
        answer(&mut back);
        assert_eq!(note(&pad, "a").as_deref(), Some("typed just now"));
        assert_eq!(note(&pad, "b").as_deref(), Some("written since"));
    }

    #[test]
    fn one_account_s_words_are_not_the_next_one_s_and_return_with_their_writer() {
        let (mut cx, pad) = pane_beside(None);
        write(&mut cx, &pad, "a", "ada's");
        seat(&mut cx, &pad, None);
        assert_eq!(note(&pad, "a").as_deref(), Some("ada's"));

        seat(&mut cx, &pad, Some(BO));
        assert_eq!(note(&pad, "a"), None);
        write(&mut cx, &pad, "a", "bo's");
        assert_eq!(stored(&cx, ADA, "a").as_deref(), Some("ada's"));
        assert_eq!(stored(&cx, BO, "a").as_deref(), Some("bo's"));

        seat(&mut cx, &pad, Some(ADA));
        assert_eq!(note(&pad, "a").as_deref(), Some("ada's"));
    }

    #[test]
    fn a_word_of_the_store_never_undoes_what_was_typed_since_it_was_asked() {
        let (mut one, here) = pane_beside(None);
        let (mut two, there) = pane_beside(Some(&one));
        write(&mut one, &here, "a", "one");
        two.update(&there, |pad, _, cx| {
            pad.notes.insert("a".to_owned(), "two".to_owned());
            cx.notify();
        });
        told(&mut two, ADA, "a");
        assert_eq!(note(&there, "a").as_deref(), Some("two"));
        told(&mut one, ADA, "a");
        assert_eq!(note(&here, "a").as_deref(), Some("two"));
    }

    #[test]
    fn words_the_store_refused_stay_and_are_asked_for_again_only_when_they_change() {
        let (mut cx, pad) = pane_beside(None);
        cx.host()
            .handle::<StoreSet>(|_| Err(Error::new("full", "the disk is full")));
        write(&mut cx, &pad, "a", "one");
        cx.update(&pad, |_, _, cx| cx.notify());
        cx.run_until_parked();
        assert_eq!(cx.host().requests::<StoreSet>().len(), 1);
        write(&mut cx, &pad, "a", "one more");
        assert_eq!(cx.host().requests::<StoreSet>().len(), 2);
        assert_eq!(note(&pad, "a").as_deref(), Some("one more"));
    }
}
