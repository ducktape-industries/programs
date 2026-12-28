//! A program's view follows its settings folder while it is open. An answer Files pushes that
//! moves what this device must do runs a pass under the device's store turn: it reloads what
//! another instance kept, keeps this view's edits, then holds the key and exchanges values. What
//! another instance keeps meanwhile is read and shown as the device's store tells of it.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use borsh::BorshDeserialize;
use error::Error;
use files_contract::delivery::{Admission, State};
use files_contract::{BlobId, CHUNK_SIZE, Node, Op, PageRequest, PersonalContent, ask};
use mls_view::mls_keys::Store as _;
use rand_chacha::ChaCha20Rng;
use rand_core::SeedableRng;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use view::methods::{BlobBody, NewBlob, PutBlobs, StoreChanges};
use view::prelude::*;
use view::{AskAgain, Standing, Task, View};

use super::custody::{self, Custody, Device, PassedOver, Seat, files};
use super::envelope::{self, Keys};
use super::user_files::open_user_files;
use super::{Arrived, Batch, Declared, Entry, Field, Joining, Value, Values, Write};
use crate::{FilesHost, PAGE, fault};

const KEPT: &str = "files-settings/values";
const JOINING: &str = "files-settings/joining";
const UNREAD: &str = "files-settings/unread";
const STARTED_AGAIN: &str = "files-settings/started-again";
const KEPT_HERE: [&str; 3] = [KEPT, JOINING, STARTED_AGAIN];

pub type Edits = Vec<(Write, Vec<(String, Value)>)>;

fn kept(host: &Host) -> impl Future<Output = Result<Values, Error>> + 'static + use<> {
    let values = view::store::get::<Values>(host, KEPT);
    let joining = view::store::get::<Joining>(host, JOINING);
    async move {
        let values = values.await?.unwrap_or_default();
        Ok(values.with(joining.await?.unwrap_or_default()))
    }
}

fn keep(host: &Host, values: &Values) {
    view::store::set(host, KEPT, Some(values));
    view::store::set(host, JOINING, Some(values.joining()));
}

impl Seat {
    pub fn of(session: &view::methods::Session) -> Option<Self> {
        let signer = crate::crypt::unhex(&session.signer).filter(|key| !key.is_empty())?;
        Some(Self {
            chain: session.chain_id.clone(),
            account: session.account?,
            signer,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Watched {
    Folder,
    Asked(State),
    Held(State, u64),
    WhichFilesRuns,
}

#[derive(Clone, Debug)]
struct Place {
    since: u64,
    after: Vec<u8>,
}

struct Followed {
    keys: Option<Rc<Keys>>,
    seen: Option<State>,
    watched: Watched,
    goes_on_from: Option<Place>,
    held: bool,
    lost: bool,
    started_again: bool,
    passed: Vec<PassedOver>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    Beside,
    Over,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Abreast {
    InStep,
    Receiving,
    WaitsForAKey,
    Refused,
    TriesAgain,
    OnItsOwn,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub why: Error,
    pub is_kept: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Failed {
    Refused(Refusal),
    FilesCannotShare,
}

impl Failed {
    fn of(why: &Error, is_kept: bool) -> Self {
        match why.code == custody::CANNOT_SHARE {
            true => Self::FilesCannotShare,
            false => Self::Refused(Refusal {
                why: why.clone(),
                is_kept,
            }),
        }
    }
}

/// A start a person asked for: for the next pass to do, or done and its folder not yet held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Starting {
    Asked(Start),
    Founding,
}

/// All a view asks of its settings beside their values.
#[derive(PartialEq)]
struct Tells {
    abreast: Abreast,
    refusal: Option<Refusal>,
    keys: Option<*const Keys>,
    has_joined: bool,
    settled: bool,
    lost: bool,
    starting: bool,
    started_again: bool,
}

struct Turn {
    first: bool,
    start: Option<Start>,
    keys: Option<Rc<Keys>>,
    from: Option<Place>,
}

impl Followed {
    fn not_held(seen: Option<State>, watched: Watched) -> Self {
        Self {
            keys: None,
            seen,
            watched,
            goes_on_from: None,
            held: false,
            lost: false,
            started_again: false,
            passed: Vec::new(),
        }
    }
}

struct Passed {
    values: Values,
    taken: usize,
    followed: Result<Option<Followed>, Error>,
}

pub trait Sharing: View {
    fn shared(&mut self) -> &mut Shared;
    fn shared_changed(&mut self, keys: Vec<String>, cx: &mut Context<Self>);
    fn shared_started(&mut self, _ended: Result<(), Error>, _cx: &mut Context<Self>) {}
    fn shared_held(&mut self, _held: bool, _cx: &mut Context<Self>) {}
    fn shared_loaded(&mut self, _cx: &mut Context<Self>) {}
    fn shared_settled(&mut self, _cx: &mut Context<Self>) {}
}

#[derive(Default)]
pub struct Shared {
    program: &'static str,
    declared: Declared,
    values: Values,
    seat: Option<Seat>,
    opening: u64,
    loaded: bool,
    told: Option<Task<()>>,
    reading: Option<Task<()>>,
    queued: Edits,
    passing: bool,
    again: bool,
    exchanged: bool,
    settled: bool,
    lost: bool,
    failed: Option<Failed>,
    has_others: bool,
    starting: Option<Starting>,
    started_again: bool,
    seen: Option<State>,
    keys: Option<Rc<Keys>>,
    has_moved: bool,
    goes_on_from: Option<Place>,
    watched: Option<Watched>,
    standing: Vec<Standing>,
    folder: Option<((u64, &'static str), Standing)>,
    unanswered: Option<Task<()>>,
}

/// The settings as a view shows them, which is what it hands new code in its state. The new code draws
/// them from its first picture on and writes nothing until it has read what the device keeps.
#[derive(Serialize, Deserialize)]
struct Shown {
    #[serde(with = "view::borsh_bytes")]
    declared: Declared,
    #[serde(with = "view::borsh_bytes")]
    values: BTreeMap<Entry, Value>,
}

impl Serialize for Shared {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let values = self.visible().into_iter();
        let values = values.filter_map(|(key, value)| Some((self.declared.entry(&key)?, value)));
        let shown = Shown {
            declared: self.declared.clone(),
            values: values.collect(),
        };
        view::undrawn::serialize(&shown, s)
    }
}

impl<'de> Deserialize<'de> for Shared {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let Shown { declared, values } = view::undrawn::deserialize(d)?;
        let values = Values {
            received: values,
            ..Values::default()
        };
        Ok(Self {
            declared,
            values,
            ..Self::default()
        })
    }
}

impl Shared {
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// Whether what this device keeps of them was asked for and is still out.
    pub fn loading(&self) -> bool {
        self.opening > 0 && !self.loaded
    }

    pub fn settled(&self) -> bool {
        self.settled
    }

    pub fn has_joined(&self) -> bool {
        self.values.has_joined()
    }

    pub fn found_at_joining(&self, field: &str) -> Option<bool> {
        self.values.found_at_joining(field)
    }

    pub fn lost(&self) -> bool {
        self.lost
    }

    pub fn row_keys(&self) -> Option<Rc<Keys>> {
        self.keys.clone().filter(|_| !self.has_moved)
    }

    pub fn abreast(&self) -> Abreast {
        match (&self.failed, self.passing, self.has_others) {
            (Some(Failed::Refused(_)), true, _) => return Abreast::TriesAgain,
            (Some(Failed::Refused(_)), false, _) => return Abreast::Refused,
            (Some(Failed::FilesCannotShare), _, true) => return Abreast::OnItsOwn,
            (Some(Failed::FilesCannotShare), _, false) => return Abreast::InStep,
            (None, _, _) => {}
        }
        let waits_for_a_key = !self.lost && matches!(self.watched, Some(Watched::Asked(_)));
        if waits_for_a_key {
            return Abreast::WaitsForAKey;
        }
        match !self.has_joined() && self.values.through() > 0 {
            true => Abreast::Receiving,
            false => Abreast::InStep,
        }
    }

    pub fn refusal(&self) -> Option<&Refusal> {
        match &self.failed {
            Some(Failed::Refused(refusal)) => Some(refusal),
            _ => None,
        }
    }

    fn tells(&self) -> Tells {
        Tells {
            abreast: self.abreast(),
            refusal: self.refusal().cloned(),
            keys: self.row_keys().map(|keys| Rc::as_ptr(&keys)),
            has_joined: self.has_joined(),
            settled: self.settled,
            lost: self.lost,
            starting: self.starting(),
            started_again: self.started_again,
        }
    }

    fn has_its_key(&mut self) {
        let waited_for_it = matches!(self.watched, Some(Watched::Asked(_)));
        if waited_for_it {
            self.watched = None;
            self.standing.clear();
        }
    }

    pub fn try_again<V: Sharing>(view: &mut V, cx: &mut Context<V>) {
        Self::kick(view, cx);
        cx.notify();
    }

    pub fn starting(&self) -> bool {
        self.starting.is_some()
    }

    pub fn started_again(&self) -> bool {
        self.started_again
    }

    pub fn heard_started_again<V: Sharing>(view: &mut V, cx: &mut Context<V>) {
        view::store::remove(&cx.host(), STARTED_AGAIN);
        view.shared().started_again = false;
        Self::read_what_was_kept_since(view, cx);
        cx.notify();
    }

    pub fn start_again<V: Sharing>(view: &mut V, start: Start, cx: &mut Context<V>) -> bool {
        let shared = view.shared();
        let starts = shared.lost && !shared.starting();
        if starts {
            shared.starting = Some(Starting::Asked(start));
            Self::kick(view, cx);
            cx.notify();
        }
        starts
    }

    fn start_ended(
        &mut self,
        asked: Option<Start>,
        passed: &Result<Passed, Error>,
    ) -> Option<Result<(), Error>> {
        let is_founding = self.starting == Some(Starting::Founding);
        let is_another_pass = asked.is_none() && !is_founding;
        if is_another_pass {
            return None;
        }
        let ended = match passed {
            Ok(Passed {
                followed: Ok(followed),
                ..
            }) => {
                let founds = |followed: &Followed| followed.watched == Watched::Folder;
                (!followed.as_ref().is_some_and(founds)).then_some(Ok(()))
            }
            Ok(Passed {
                followed: Err(why), ..
            })
            | Err(why) => {
                let is_asked_again = is_founding && view::host::unanswered(why);
                (!is_asked_again).then(|| Err(why.clone()))
            }
        };
        self.starting = ended.is_none().then_some(Starting::Founding);
        ended
    }

    fn queued(&self, key: &str) -> Option<&Value> {
        let edits = self
            .queued
            .iter()
            .filter(|(write, _)| *write != Write::Offer);
        let items = edits.flat_map(|(_, items)| items.iter()).rev();
        items
            .filter(|(at, _)| at == key)
            .map(|(_, value)| value)
            .next()
    }

    fn bytes(&self, key: &str) -> Value {
        match self.queued(key) {
            Some(value) => value.clone(),
            None => self.values.value(&self.declared, key),
        }
    }

    pub fn value<T: BorshDeserialize>(&self, key: &str) -> Option<T> {
        borsh::from_slice(&self.bytes(key)?).ok()
    }

    pub fn keys(&self, prefix: &str) -> BTreeSet<String> {
        let mut keys = self.values.keys(&self.declared, prefix);
        let edits = self
            .queued
            .iter()
            .filter(|(write, _)| *write != Write::Offer);
        for (key, value) in edits.flat_map(|(_, items)| items.iter()) {
            if !key.starts_with(prefix) || self.declared.entry(key).is_none() {
                continue;
            }
            match value {
                Some(_) => keys.insert(key.clone()),
                None => keys.remove(key),
            };
        }
        keys
    }

    pub fn has_ever_kept(&self, prefix: &str) -> bool {
        let mut queued = self.queued.iter().flat_map(|(_, items)| items);
        self.values.has_ever_kept(prefix) || queued.any(|(key, _)| key.starts_with(prefix))
    }

    fn visible(&self) -> BTreeMap<String, Value> {
        let keys = self.keys("").into_iter();
        keys.map(|key| (key.clone(), self.bytes(&key))).collect()
    }

    fn let_go_of_edits_made_before_joining(&mut self, joined: &Values) {
        let (had, declared) = (&self.values, &self.declared);
        for (_, items) in &mut self.queued {
            items.retain(|(key, _)| {
                had.has_received(declared, key) || !joined.found_the_field_of(declared, key)
            });
        }
    }

    pub fn open<V: Sharing>(
        view: &mut V,
        program: &'static str,
        fields: Vec<Field>,
        seat: Option<Seat>,
        cx: &mut Context<V>,
    ) -> Result<(), Error> {
        let declared = Declared::new(fields)?;
        let shared = view.shared();
        let signer = |seat: &Option<Seat>| seat.as_ref().map(|seat| seat.signer.clone());
        if signer(&shared.seat).is_some() && signer(&shared.seat) != signer(&seat) {
            shared.queued.clear();
        }
        shared.program = program;
        shared.declared = declared;
        shared.opening += 1;
        shared.seat = seat;
        shared.loaded = false;
        shared.passing = false;
        shared.exchanged = false;
        shared.settled = false;
        shared.lost = false;
        shared.failed = None;
        shared.has_others = false;
        shared.starting = None;
        shared.started_again = false;
        shared.seen = None;
        shared.keys = None;
        shared.has_moved = false;
        shared.goes_on_from = None;
        shared.watched = None;
        shared.standing.clear();
        shared.unanswered = None;
        let wanted = shared.seat.as_ref().map(|seat| (seat.account, program));
        let stands = (shared.folder.as_ref()).is_some_and(|(at, _)| Some(*at) == wanted);
        if !stands {
            shared.folder = None;
            if let Some((account, program)) = wanted {
                let folder = ask::ProgramPersonalOf {
                    account,
                    program: program.to_owned(),
                };
                let standing = cx.watch(folder, |view: &mut V, answer, cx| {
                    if answer.is_ok_and(|state| state != view.shared().seen) {
                        view.shared().has_moved = true;
                        Self::kick(view, cx);
                    }
                });
                view.shared().folder = Some(((account, program), standing));
            }
        }
        let told = cx.follow::<StoreChanges>((), |view: &mut V, key, cx| {
            let is_kept_here = |key: String| KEPT_HERE.contains(&key.as_str());
            if key.is_ok_and(is_kept_here) {
                Self::read_kept(view, cx);
            }
        });
        view.shared().told = Some(told);
        Self::read_kept(view, cx);
        Ok(())
    }

    fn read_kept<V: Sharing>(view: &mut V, cx: &mut Context<V>) {
        let values = kept(&cx.host());
        let started_again = view::store::get::<bool>(&cx.host(), STARTED_AGAIN);
        let read = async move { Ok::<_, Error>((values.await?, started_again.await?)) };
        let reading = cx.land(read, |view: &mut V, kept, cx| {
            view.shared().reading = None;
            match kept {
                Ok((values, started_again)) => {
                    Self::was_kept(view, values, started_again.unwrap_or_default(), cx);
                }
                Err(error) => {
                    cx.log_refused("reading shared settings", &error);
                    if !view.shared().loaded {
                        Self::was_kept(view, Values::default(), false, cx);
                    }
                }
            }
        });
        view.shared().reading = Some(reading);
    }

    /// A read still out may bring what stood before this view kept something itself: it is made again.
    fn read_what_was_kept_since<V: Sharing>(view: &mut V, cx: &mut Context<V>) {
        if view.shared().reading.is_some() {
            Self::read_kept(view, cx);
        }
    }

    fn was_kept<V: Sharing>(
        view: &mut V,
        values: Values,
        started_again: bool,
        cx: &mut Context<V>,
    ) {
        let shared = view.shared();
        let is_opening = !std::mem::replace(&mut shared.loaded, true);
        let told = shared.tells();
        let before = shared.visible();
        shared.values = values;
        shared.started_again = started_again;
        let has_changed = Self::tell_changed(view, &before, cx);
        if is_opening {
            view.shared_loaded(cx);
            return Self::kick(view, cx);
        }
        if has_changed | (view.shared().tells() != told) {
            cx.notify();
        }
    }

    pub fn edit<V: Sharing>(
        view: &mut V,
        write: Write,
        items: Vec<(String, Value)>,
        cx: &mut Context<V>,
    ) -> Result<(), Error> {
        Self::edits(view, vec![(write, items)], cx)
    }

    pub fn edits<V: Sharing>(view: &mut V, edits: Edits, cx: &mut Context<V>) -> Result<(), Error> {
        let shared = view.shared();
        let mut tried = shared.values.clone();
        for (write, items) in &edits {
            tried.keep(&shared.declared, *write, items.clone())?;
        }
        let mut moved = Vec::new();
        for (write, mut items) in edits {
            if write == Write::Add {
                items.retain(|(key, _)| shared.bytes(key).is_none());
            }
            if write != Write::Offer {
                moved.extend(items.iter().map(|(key, _)| key.clone()));
            }
            shared.queued.push((write, items));
        }
        if !moved.is_empty() {
            view.shared_changed(moved, cx);
        }
        Self::kick(view, cx);
        Ok(())
    }

    fn tell_changed<V: Sharing>(
        view: &mut V,
        before: &BTreeMap<String, Value>,
        cx: &mut Context<V>,
    ) -> bool {
        let now = view.shared().visible();
        let keys: BTreeSet<&String> = before.keys().chain(now.keys()).collect();
        let changed: Vec<String> = keys
            .into_iter()
            .filter(|key| before.get(*key) != now.get(*key))
            .cloned()
            .collect();
        let has_changed = !changed.is_empty();
        if has_changed {
            view.shared_changed(changed, cx);
        }
        has_changed
    }

    fn kick<V: Sharing>(view: &mut V, cx: &mut Context<V>) {
        let shared = view.shared();
        if !shared.loaded {
            return;
        }
        if shared.passing {
            shared.again = true;
            return;
        }
        shared.passing = true;
        shared.again = false;
        let opening = shared.opening;
        let first = !shared.exchanged;
        let start = match shared.starting {
            Some(Starting::Asked(start)) => Some(start),
            Some(Starting::Founding) | None => None,
        };
        let keys = shared.keys.clone();
        let from = shared.goes_on_from.clone();
        let work = pass(
            cx.host(),
            shared.program,
            shared.seat.clone(),
            shared.declared.clone(),
            shared.queued.clone(),
            Turn {
                first,
                start,
                keys,
                from,
            },
        );
        cx.land(work, move |view: &mut V, passed, cx| {
            Self::landed(view, opening, start, passed, cx);
        })
        .detach();
    }

    fn landed<V: Sharing>(
        view: &mut V,
        opening: u64,
        start: Option<Start>,
        passed: Result<Passed, Error>,
        cx: &mut Context<V>,
    ) {
        let shared = view.shared();
        if shared.opening != opening {
            return;
        }
        let told = shared.tells();
        let mut has_changed = false;
        shared.passing = false;
        let start_ended = shared.start_ended(start, &passed);
        let failed = match &passed {
            Ok(passed) => passed.followed.as_ref().err().map(|why| (why, true)),
            Err(why) => Some((why, false)),
        };
        let has_no_answer = failed.is_some_and(|(why, _)| view::host::unanswered(why));
        match has_no_answer {
            true => Self::ask_again(view, cx),
            false => {
                shared.unanswered = None;
                let failed = failed.map(|(why, is_kept)| Failed::of(why, is_kept));
                let is_made_again = failed.is_some() && shared.again;
                if !is_made_again {
                    shared.failed = failed;
                }
            }
        }
        if let Some(ended) = start_ended {
            view.shared_started(ended, cx);
        }
        let shared = view.shared();
        match passed {
            Ok(passed) => {
                let before = shared.visible();
                shared.queued.drain(..passed.taken);
                shared.let_go_of_edits_made_before_joining(&passed.values);
                shared.again |= passed.values.found_anything_at_joining();
                shared.values = passed.values;
                let settled = match passed.followed {
                    Ok(Some(followed)) => {
                        if shared.keys != followed.keys {
                            shared.keys = followed.keys;
                        }
                        shared.has_moved = shared.again;
                        shared.exchanged |= followed.held;
                        shared.lost = followed.lost;
                        shared.started_again |= followed.started_again;
                        for passed in followed.passed {
                            let what = format!("sharing settings, {} passed over", passed.what);
                            cx.log_refused(&what, &passed.why);
                        }
                        shared.goes_on_from = followed.goes_on_from;
                        let ended = shared.goes_on_from.is_none();
                        if ended {
                            shared.seen = followed.seen;
                            Self::stand(view, followed.watched, cx);
                        } else {
                            shared.again = true;
                            shared.has_its_key();
                        }
                        view.shared_held(followed.held, cx);
                        ended
                    }
                    Ok(None) => true,
                    Err(error) => {
                        shared.goes_on_from = None;
                        cx.log_refused("sharing settings", &error);
                        !has_no_answer
                    }
                };
                has_changed = Self::tell_changed(view, &before, cx);
                if settled {
                    view.shared().settled = true;
                    view.shared_settled(cx);
                }
            }
            Err(error) => cx.log_refused("keeping shared settings", &error),
        }
        Self::read_what_was_kept_since(view, cx);
        if view.shared().failed == Some(Failed::FilesCannotShare) {
            Self::stand(view, Watched::WhichFilesRuns, cx);
        }
        if has_changed | (view.shared().tells() != told) {
            cx.notify();
        }
        if view.shared().again {
            Self::kick(view, cx);
        }
    }

    fn ask_again<V: Sharing>(view: &mut V, cx: &mut Context<V>) {
        if view.shared().unanswered.is_some() {
            return;
        }
        let mut again = AskAgain::new(cx.host());
        let asks = cx.spawn(async move |this, cx| {
            while again.due().await {
                let asked = this.update(cx, |view: &mut V, cx| {
                    if !view.shared().passing {
                        Self::kick(view, cx);
                    }
                });
                if asked.is_err() {
                    return;
                }
            }
            let _ = this.update(cx, |view: &mut V, _| view.shared().unanswered = None);
        });
        view.shared().unanswered = Some(asks);
    }

    fn stand<V: Sharing>(view: &mut V, watched: Watched, cx: &mut Context<V>) {
        let shared = view.shared();
        if shared.watched.as_ref() == Some(&watched) {
            return;
        }
        let Some(seat) = shared.seat.clone() else {
            return;
        };
        let mut standing = Vec::new();
        match &watched {
            Watched::Folder => {}
            Watched::Asked(state) => {
                let grant = ask::FolderGrant {
                    path: state.folder.clone(),
                    epoch: state.personal.epoch,
                    signer: seat.signer.clone(),
                };
                standing.push(cx.watch(grant, |view: &mut V, answer, cx| {
                    if let Ok(Some(_)) = answer {
                        Self::kick(view, cx);
                    }
                }));
            }
            Watched::Held(state, through) => {
                let requests = ask::FolderRequests {
                    path: state.folder.clone(),
                    epoch: state.personal.epoch,
                    page: PageRequest::default(),
                };
                standing.push(cx.watch(requests, |view: &mut V, answer, cx| {
                    if answer.is_ok_and(|page| !page.items.is_empty()) {
                        Self::kick(view, cx);
                    }
                }));
                let updates = ask::PersonalUpdates {
                    path: state.folder.clone(),
                    since: *through,
                    page: PageRequest::default(),
                };
                standing.push(cx.watch(updates, |view: &mut V, answer, cx| {
                    if answer.is_ok_and(|page| !page.items.is_empty()) {
                        Self::kick(view, cx);
                    }
                }));
            }
            Watched::WhichFilesRuns => {
                let live = programs_contract::ask::Program(files_contract::PROGRAM.to_owned());
                let mut tried = None;
                standing.push(cx.watch(live, move |view: &mut V, answer, cx| {
                    let Ok((_, entry)) = answer else {
                        return;
                    };
                    let runs = Some(entry.map(|entry| entry.code));
                    if tried != runs {
                        tried = runs;
                        Self::kick(view, cx);
                    }
                }));
                let devices = identity_contract::ask::Devices {
                    account: seat.account,
                    page: PageRequest::default(),
                };
                let own = seat.signer;
                standing.push(cx.watch(devices, move |view: &mut V, answer, cx| {
                    let Ok(devices) = answer else {
                        return;
                    };
                    let shared = view.shared();
                    let told = shared.tells();
                    shared.has_others = devices.items.iter().any(|device| device.key != own);
                    if shared.tells() != told {
                        cx.notify();
                    }
                }));
            }
        }
        let shared = view.shared();
        shared.standing = standing;
        shared.watched = Some(watched);
    }
}

async fn pass(
    host: Host,
    program: &'static str,
    seat: Option<Seat>,
    declared: Declared,
    queued: Edits,
    turn: Turn,
) -> Result<Passed, Error> {
    let _turn = custody::turn(&host, program).await?;
    let mut values = kept(&host).await?;
    let taken = queued.len();
    for (write, items) in queued {
        values.keep(&declared, write, items)?;
    }
    keep(&host, &values);
    let followed = match seat {
        Some(seat) => follow(&host, program, seat, &declared, &mut values, turn)
            .await
            .map(Some),
        None => Ok(None),
    };
    keep(&host, &values);
    Ok(Passed {
        values,
        taken,
        followed,
    })
}

async fn follow(
    host: &Host,
    program: &str,
    seat: Seat,
    declared: &Declared,
    values: &mut Values,
    turn: Turn,
) -> Result<Followed, Error> {
    let device = Device::of(host, seat).await?;
    let mut custody = custody::hold(host, &device, program, turn.keys.as_deref()).await?;
    let mut started_again = false;
    let holds_settings_alone = program != super::FILES;
    let start = match holds_settings_alone {
        true => Some(Start::Over),
        false => turn.start,
    };
    if let Some(start) = start
        && let Custody::Lost(state) = custody
    {
        values.start_again();
        keep(host, values);
        match start {
            Start::Beside => custody::beside(host, &device, program, state).await?,
            Start::Over => custody::close(host, state).await?,
        }
        if holds_settings_alone {
            view::store::set(host, STARTED_AGAIN, Some(&true));
            started_again = true;
        }
        custody = custody::hold(host, &device, program, turn.keys.as_deref()).await?;
    }
    let followed = match custody {
        Custody::Founded => Followed::not_held(None, Watched::Folder),
        Custody::Rotated(state) => Followed::not_held(Some(state), Watched::Folder),
        Custody::Asked(state) => Followed::not_held(Some(state.clone()), Watched::Asked(state)),
        Custody::Lost(state) => Followed {
            lost: true,
            ..Followed::not_held(Some(state.clone()), Watched::Asked(state))
        },
        Custody::Held(keys, mut passed) => {
            if program == super::FILES {
                open_user_files(host, &keys).await?;
            }
            let mut unread = Unread::load(host).await?;
            let goes_on_from =
                exchange(host, &device, &keys, declared, values, &mut unread, turn).await?;
            passed.append(&mut unread.passed);
            Followed {
                watched: Watched::Held(keys.state.clone(), values.through()),
                seen: Some(keys.state.clone()),
                keys: Some(Rc::new(keys)),
                goes_on_from,
                held: true,
                lost: false,
                started_again: false,
                passed,
            }
        }
    };
    Ok(Followed {
        started_again,
        ..followed
    })
}

struct Unread {
    paths: BTreeSet<String>,
    passed: Vec<PassedOver>,
}

impl Unread {
    async fn load(host: &Host) -> Result<Self, Error> {
        let paths = view::store::get::<BTreeSet<String>>(host, UNREAD).await?;
        Ok(Self {
            paths: paths.unwrap_or_default(),
            passed: Vec::new(),
        })
    }

    fn keep(&self, host: &Host) {
        let kept = Some(&self.paths).filter(|paths| !paths.is_empty());
        view::store::set(host, UNREAD, kept);
    }

    async fn again(
        &mut self,
        host: &Host,
        keys: &Keys,
        declared: &Declared,
        values: &mut Values,
    ) -> Result<(), Error> {
        if self.paths.is_empty() {
            return Ok(());
        }
        let mut rows = Vec::new();
        for path in std::mem::take(&mut self.paths) {
            let within = path.rsplit_once('/').map(|(folder, _)| folder);
            if within != Some(keys.state.folder.as_str()) {
                continue;
            }
            let asked = ask::Stat {
                path: path.clone(),
                at: None,
            };
            let (_, entry) = files(host, asked).await?;
            let is_a_file = |node: &Node| matches!(node, Node::File { .. });
            let bytes = match entry.as_ref().is_some_and(|entry| is_a_file(&entry.node)) {
                true => chunk(host, &path, 0).await?,
                false => Vec::new(),
            };
            rows.push(PersonalContent {
                seq: values.through(),
                path,
                entry,
                bytes,
            });
        }
        let arrived = open(host, keys, rows, self).await?;
        values.arrive(declared, values.through(), arrived, None);
        self.keep(host);
        Ok(())
    }

    fn pass_over(&mut self, path: &str, why: Error) {
        self.paths.insert(path.to_owned());
        self.passed.push(PassedOver {
            what: path.to_owned(),
            why,
        });
    }
}

async fn applied(host: &Host, path: &str, device: &Admission) -> Result<u64, Error> {
    let asked = ask::PersonalApplied {
        path: path.to_owned(),
        device: device.clone(),
    };
    files(host, asked).await
}

async fn chunk(host: &Host, path: &str, index: u64) -> Result<Vec<u8>, Error> {
    let asked = ask::Read {
        path: path.to_owned(),
        at: None,
        offset: index * CHUNK_SIZE,
        len: CHUNK_SIZE,
    };
    Ok(files(host, asked).await?.bytes)
}

async fn exchange(
    host: &Host,
    device: &Device,
    keys: &Keys,
    declared: &Declared,
    values: &mut Values,
    unread: &mut Unread,
    turn: Turn,
) -> Result<Option<Place>, Error> {
    let path = keys.state.folder.clone();
    let epoch = keys.state.personal.epoch;
    let mut previous = applied(host, &path, &device.admission).await?;
    values.start_joining(previous > 0);
    if turn.first {
        unread.again(host, keys, declared, values).await?;
    }
    let mut acknowledged = None;
    if let Some(batch) = values.flight().cloned() {
        let same = batch.device == device.admission;
        let landed = match same {
            true => previous,
            false => applied(host, &path, &batch.device).await?,
        };
        if landed >= batch.sequence {
            acknowledged = Some(batch);
        } else if !same || batch.sequence != previous + 1 {
            values.release(&batch);
        }
    }
    let from = turn.from;
    let goes_on_from = pull(host, keys, declared, values, unread, acknowledged, from).await?;
    let is_shown_first = goes_on_from.is_some() || values.found_anything_at_joining();
    if is_shown_first {
        return Ok(goes_on_from);
    }
    let mut random = ChaCha20Rng::from_seed(host.random32().await?);
    loop {
        let staged = values.stage(device.admission.clone(), previous, PAGE as usize)?;
        let Some(batch) = staged else {
            return Ok(None);
        };
        keep(host, values);
        let (chunks, puts) = keys.seal(&batch, &mut random)?;
        let blobs = chunks
            .into_iter()
            .map(|bytes| NewBlob {
                kind: files_contract::CHUNK.into(),
                body: BlobBody::Bytes(bytes),
            })
            .collect();
        let ids: Vec<BlobId> = host
            .put(PutBlobs { blobs })
            .await?
            .into_iter()
            .map(BlobId::Sha256)
            .collect();
        let op = Op::PublishPersonal {
            path: path.clone(),
            epoch,
            sequence: batch.sequence,
            mode: batch.mode,
            changes: envelope::changes(puts, &ids)?,
        };
        let receipt = host.submit_files(op).await?;
        let landed: u64 = borsh::from_slice(&receipt)
            .map_err(|_| fault("PublishPersonal answered no sequence"))?;
        if landed < batch.sequence {
            return Err(fault("Files did not apply this batch"));
        }
        previous = landed;
        let landed = Some(batch);
        let goes_on_from = pull(host, keys, declared, values, unread, landed, None).await?;
        if goes_on_from.is_some() {
            return Ok(goes_on_from);
        }
    }
}

async fn pull(
    host: &Host,
    keys: &Keys,
    declared: &Declared,
    values: &mut Values,
    unread: &mut Unread,
    completed: Option<Batch>,
    from: Option<Place>,
) -> Result<Option<Place>, Error> {
    let (since, after) = match from {
        Some(place) => (place.since, Some(place.after)),
        None => (values.through(), None),
    };
    let asked = ask::PersonalContents {
        path: keys.state.folder.clone(),
        since,
        page: PageRequest::resume(after, PAGE.into()),
    };
    let page = files(host, asked).await?;
    let rows = page.items.iter().map(|row| row.read());
    let rows: Option<Vec<PersonalContent>> = rows.collect();
    let rows = rows.ok_or_else(|| fault("an update this build cannot read"))?;
    let finished = page.next.is_none();
    let through = match rows.last().map(|row| row.seq) {
        Some(seq) if finished => seq,
        Some(seq) => seq.saturating_sub(1),
        None => since,
    };
    let arrived = open(host, keys, rows, unread).await?;
    unread.keep(host);
    let acknowledged = completed.as_ref().filter(|_| finished);
    values.arrive(declared, through, arrived, acknowledged);
    if finished {
        values.join(declared);
    }
    Ok(page.next.map(|after| Place { since, after }))
}

async fn open(
    host: &Host,
    keys: &Keys,
    rows: Vec<PersonalContent>,
    unread: &mut Unread,
) -> Result<Arrived, Error> {
    let mut arrived = Arrived::new();
    for row in rows {
        let (parent, id) = row
            .path
            .rsplit_once('/')
            .ok_or_else(|| fault("an update names no folder"))?;
        if parent != keys.state.folder {
            return Err(fault("an update from another folder"));
        }
        unread.paths.remove(&row.path);
        let Some(entry) = row.entry else {
            arrived.insert(id.to_owned(), None);
            continue;
        };
        if crate::epoch_of(&entry.meta).is_some_and(|epoch| epoch > keys.state.personal.epoch) {
            let moved = "sealed folder: its key changed since it was read";
            return Err(Error::new(error::code::STALE, moved));
        }
        let download = match keys.download(id, entry) {
            Ok(Some(download)) => download,
            Ok(None) => continue,
            Err(why) => {
                unread.pass_over(&row.path, why);
                continue;
            }
        };
        let mut chunks = vec![row.bytes];
        for index in 1..download.chunks() {
            chunks.push(chunk(host, &row.path, index).await?);
        }
        match download.open(&chunks) {
            Ok(value) => {
                arrived.insert(download.id.clone(), Some((download.entry.clone(), value)));
            }
            Err(why) => unread.pass_over(&row.path, why),
        }
    }
    Ok(arrived)
}
