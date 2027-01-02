//! The reader's requests. Notifications orders the rows and each sender supplies its own link,
//! words and ops. Hold the list during a press and keep a changed answer until it is read.
mod row;

use std::collections::{BTreeMap, BTreeSet};

use notifications_trait::ask::Asks;
use notifier_trait::{PanelClear, PanelMark, PanelPress, PanelRow, PanelsFor, Unanswered};
use serde::{Deserialize, Serialize};
use view::accounts::Principal;
use view::design::{self, Kind, Ladder, Rim, Stirs, rem, space};
use view::host::Ended;
use view::methods::{Call, NamedSubmit};
use view::prelude::*;
use view::{Bounds, Div, FontWeight, Pixels, Rems, Stateful, sensor};

use crate::Now;

const PREVIEW_LINES: usize = 2;
const QUESTION_LINES: usize = 6;
const FACE: Rems = rem(28.);
const CHANGED: Words = crate::sentences::show_what_changed;
const NOTHING: Words = crate::sentences::nothing_waits_on_you_now;

/// One thing that waits on the reader, as its program lists it.
#[derive(Clone, Debug, PartialEq)]
struct Waiting {
    id: String,
    program: String,
    row: PanelRow,
}

impl Waiting {
    fn new(program: String, row: PanelRow) -> Self {
        let PanelRow {
            link,
            text,
            at,
            clears,
            ..
        } = &row;
        let thing = link.as_ref().unwrap_or(text);
        let since = at.0.unwrap_or_default();
        let lets_it_go = clears.0.iter().flat_map(|clears| &clears.op);
        let lets_it_go: String = lets_it_go.map(|byte| format!("{byte:02x}")).collect();
        let id = format!("{program}/{thing}/{since}/{lets_it_go}");
        Self { id, program, row }
    }

    fn id(&self) -> &str {
        &self.id
    }

    fn due(&self) -> bool {
        self.row.mark == PanelMark::Due
    }

    fn context(&self) -> (&str, &str) {
        let line = self.row.line.0.as_str();
        line.split_once("\n\n").unwrap_or(("", line))
    }

    fn press(&self) -> Option<&PanelPress> {
        self.row.press.0.as_ref()
    }

    /// The press that lets it go unanswered, under the word for how that leaves it.
    fn clears(&self) -> Option<(&PanelClear, Words)> {
        let clears = self.row.clears.0.as_ref()?;
        let word = match clears.leaves_it {
            Unanswered::Cleared => crate::sentences::clear_unanswered,
            Unanswered::Declined => crate::sentences::decline,
            Unanswered::Other(_) => return None,
        };
        Some((clears, word))
    }
}

/// What the reader's press does to one of them.
#[derive(Clone, PartialEq)]
enum Pressed {
    Answers { says: String },
    Clears,
}

/// How far the reader's press on one of them is.
enum Given {
    Sent { pressed: Pressed, _ends: Task<()> },
    Refused(String),
    Finished(Pressed),
}

#[derive(PartialEq)]
struct Requests {
    rows: Vec<Waiting>,
    places: BTreeMap<String, usize>,
}

impl Requests {
    fn new(rows: Vec<Waiting>) -> Self {
        let places = rows
            .iter()
            .enumerate()
            .map(|(at, row)| (row.id.clone(), at))
            .collect();
        Self { rows, places }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Waits {
    #[serde(skip)]
    read: Reread<Requests>,
    /// As they stand on screen, which may be behind what was read.
    #[serde(skip)]
    drawn: Vec<Waiting>,
    #[serde(skip)]
    rows: ListState,
    #[serde(skip)]
    moved: bool,
    told: Option<String>,
    #[serde(skip)]
    given: BTreeMap<String, Given>,
    #[serde(skip)]
    dismissed: BTreeSet<String>,
    #[serde(skip)]
    fits: BTreeSet<String>,
}

impl Waits {
    fn refusal(&self) -> Option<&Error> {
        self.read.failed().or(self.read.refused())
    }

    pub(super) fn has_answer(&self) -> bool {
        self.read.ready().is_some() || self.refusal().is_some()
    }

    pub(super) fn is_present(&self) -> bool {
        !self.drawn.is_empty() || self.refusal().is_some()
    }

    pub(super) fn reveal_first(&self) -> bool {
        if self.refusal().is_some() {
            return true;
        }
        if self.read.ready().is_none() || self.moved {
            return false;
        }
        if let Some(at) = self.drawn.iter().position(|row| self.still_asks(row.id())) {
            self.rows.scroll_to_reveal_item(at);
        }
        true
    }

    fn place(&self, id: &str) -> Option<usize> {
        self.drawn.iter().position(|waiting| waiting.id() == id)
    }

    fn told(&self) -> Option<&Waiting> {
        self.drawn.get(self.place(self.told.as_deref()?)?)
    }

    fn read_as(&self, id: &str) -> Option<&Waiting> {
        let read = self.read.ready()?;
        read.rows.get(*read.places.get(id)?)
    }

    fn available(&self, id: &str) -> bool {
        matches!(self.given.get(id), None | Some(Given::Refused(_)))
    }

    pub(super) fn remeasure(&mut self) {
        self.rows.remeasure();
        self.fits.clear();
    }

    fn whole(&self, waiting: &Waiting, slim: bool) -> bool {
        self.told.as_deref() == Some(waiting.id())
            || (!slim && waiting.due() && self.fits.contains(waiting.id()))
    }

    fn still_asks(&self, id: &str) -> bool {
        !matches!(self.given.get(id), Some(Given::Finished(_)))
    }

    fn count(&self) -> usize {
        let asking = self.drawn.iter();
        asking
            .filter(|waiting| self.still_asks(waiting.id()))
            .count()
    }

    fn has_changed(&self, waiting: &Waiting) -> bool {
        self.read_as(waiting.id()) != Some(waiting)
    }

    fn take_what_was_read(&mut self) -> bool {
        let Some(read) = self.read.ready() else {
            return false;
        };
        let keeps: BTreeMap<_, _> = self
            .drawn
            .iter()
            .filter(|row| {
                self.told.as_deref() == Some(row.id())
                    || row.press().is_some()
                    || self.given.contains_key(row.id())
            })
            .map(|row| (row.id(), row))
            .collect();
        let mut latest = read
            .rows
            .iter()
            .filter(|row| !self.dismissed.contains(row.id()))
            .map(|row| keeps.get(row.id()).copied().unwrap_or(row));
        let mut drawn = Vec::new();
        let absent = self.drawn.iter().enumerate().filter(|(_, row)| {
            self.given.contains_key(row.id()) && !read.places.contains_key(row.id())
        });
        for (at, row) in absent {
            let before = at.saturating_sub(drawn.len());
            drawn.extend(latest.by_ref().take(before).cloned());
            drawn.push(row.clone());
        }
        drawn.extend(latest.cloned());
        let draws_others = self.drawn != drawn;
        if draws_others {
            fn ids(rows: &[Waiting]) -> Vec<&str> {
                rows.iter().map(Waiting::id).collect()
            }
            self.rows.follow_from_top(&ids(&self.drawn), &ids(&drawn));
            self.drawn = drawn;
            self.fits
                .retain(|id| read.places.contains_key(id) || self.given.contains_key(id));
        }
        self.dismissed.retain(|id| read.places.contains_key(id));
        self.moved = false;
        draws_others
    }

    pub(super) fn leave_receipts(&mut self) {
        self.given.retain(|id, given| match given {
            Given::Finished(_) => {
                self.dismissed.insert(id.clone());
                self.moved = true;
                false
            }
            Given::Refused(_) => {
                let present = self
                    .read
                    .ready()
                    .is_none_or(|read| read.places.contains_key(id));
                self.moved |= !present;
                present
            }
            Given::Sent { .. } => true,
        });
    }

    fn take_what_changed(&mut self, id: &str) {
        if !self.available(id) {
            return;
        }
        let (at, read) = (self.place(id), self.read_as(id).cloned());
        if let Some((at, read)) = at.zip(read).filter(|(at, read)| self.drawn[*at] != *read) {
            self.drawn[at] = read;
            self.fits.remove(id);
            self.given.remove(id);
        }
    }

    fn let_go(&mut self, id: String) {
        if let Some(at) = self.place(&id) {
            self.drawn.remove(at);
            self.rows.splice(at..at + 1, 0);
        }
        self.given.remove(&id);
        if self.told.as_ref() == Some(&id) {
            self.told = None;
        }
        self.fits.remove(&id);
    }

    fn settle(&mut self, held: bool) -> bool {
        if !self.moved || held {
            return false;
        }
        let changed = self.take_what_was_read();
        if self.told().is_none() {
            self.told = None;
        }
        changed
    }
}

impl Now {
    pub(crate) fn follow_waits(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.reader.as_ref().and_then(|(_, account)| *account) else {
            return;
        };
        let of = PanelsFor {
            account,
            rows: u8::MAX,
        };
        cx.stand(
            self,
            |view| &mut view.waits.read,
            Asks { of },
            |asks| {
                let readable = |(program, row): (String, abi::open::Open<PanelRow>)| {
                    let row = row.read()?;
                    Some(Waiting::new(program, row))
                };
                Requests::new(asks.into_iter().filter_map(readable).collect())
            },
            Self::waits_landed,
        );
    }

    fn waits_landed(&mut self, cx: &mut Context<Self>) {
        self.waits.moved = true;
        self.settle_waits(cx);
        cx.notify();
    }

    pub(super) fn settle_waits(&mut self, cx: &mut Context<Self>) {
        if self.waits.settle(self.attention.holds()) {
            self.history_room.keep_fold();
            cx.notify();
        }
    }

    fn turn_wait(&mut self, id: &str, cx: &mut Context<Self>) {
        let waits = &mut self.waits;
        self.history_room.keep_fold();
        let opens = waits.told.as_deref() != Some(id);
        waits.told = opens.then(|| id.to_owned());
        if opens {
            waits.take_what_changed(id);
        }
        cx.notify();
    }

    fn show_what_changed(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.waits.available(id) {
            return;
        }
        if self.waits.read_as(id).is_some() {
            self.waits.take_what_changed(id);
            self.waits.told = Some(id.to_owned());
        } else {
            self.waits.let_go(id.to_owned());
        }
        cx.notify();
    }

    fn press_wait(&mut self, waiting: &Waiting, pressed: Pressed, cx: &mut Context<Self>) {
        let id = waiting.id();
        let available = self.waits.available(id);
        let still_shown = self
            .waits
            .place(id)
            .is_some_and(|at| &self.waits.drawn[at] == waiting);
        let told = self.waits.told.as_deref() == Some(id);
        let can_give = available && still_shown && !self.waits.has_changed(waiting);
        if !can_give {
            return;
        }
        let op = match &pressed {
            Pressed::Answers { .. } => {
                let whole = self.waits.whole(waiting, self.slim());
                let Some(press) = waiting.press().filter(|_| whole) else {
                    return;
                };
                press.op.clone()
            }
            Pressed::Clears => {
                let Some((clear, _)) = waiting.clears().filter(|_| told) else {
                    return;
                };
                clear.op.clone()
            }
        };
        let call = Call {
            target: waiting.program.clone(),
            body: op,
        };
        let host = cx.host();
        let sent = async move {
            let program = call.target.clone();
            let answer = host.ask::<NamedSubmit>(call).await;
            host.ended(&program, answer).await
        };
        let (of, does) = (id.to_owned(), pressed.clone());
        let ends = cx.hear(sent, move |view, ended, cx| {
            view.press_ended(of, does, &ended, cx);
        });
        let sent = Given::Sent {
            pressed,
            _ends: ends,
        };
        self.history_room.keep_fold();
        self.waits.given.insert(id.to_owned(), sent);
        cx.notify();
    }

    fn press_ended(&mut self, id: String, pressed: Pressed, ended: &Ended, cx: &mut Context<Self>) {
        let waits = &mut self.waits;
        let result = match design::ended(ended) {
            Some(why) => Given::Refused(why),
            None => Given::Finished(pressed),
        };
        waits.given.insert(id, result);
        cx.notify();
    }
}
