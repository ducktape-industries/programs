//! A program's view follows its settings folder while it is open. An answer Files pushes that
//! moves what this device must do runs one pass under the device's store turn: it reloads what
//! another instance kept, keeps this view's edits, then holds the key and exchanges values.
use std::collections::BTreeSet;

use borsh::BorshDeserialize;
use error::Error;
use files_contract::delivery::{Admission, State};
use files_contract::{BlobId, CHUNK_SIZE, Op, PageRequest, PersonalUpdate, WriteMode, ask};
use mls_view::mls_keys::Store as _;
use rand_chacha::ChaCha20Rng;
use rand_core::SeedableRng;
use view::methods::{BlobBody, NewBlob, PutBlobs};
use view::prelude::*;
use view::{Standing, View};

use super::custody::{self, Custody, Device, PassedOver};
use super::envelope::{self, Keys};
use super::{Arrived, Batch, Declared, Field, Value, Values};
use crate::contents::{self, Contents};
use crate::{FilesHost, PAGE, fault};

const KEPT: &str = "files-settings/values";
const UNREAD: &str = "files-settings/unread";
const STARTED_AGAIN: &str = "files-settings/started-again";

type Edits = Vec<(WriteMode, Vec<(String, Value)>)>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seat {
    pub chain: String,
    pub account: u64,
    pub signer: Vec<u8>,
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
}

struct Followed {
    seen: Option<State>,
    watched: Watched,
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

struct Turn {
    first: bool,
    start: Option<Start>,
}

pub enum Earlier {
    Held,
    Asked,
    Lost,
}

impl Followed {
    fn not_held(seen: Option<State>, watched: Watched) -> Self {
        Self {
            seen,
            watched,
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
    fn shared_held(&mut self, _held: bool, _cx: &mut Context<Self>) {}
    fn shared_loaded(&mut self, _cx: &mut Context<Self>) {}
}

#[derive(Default)]
pub struct Shared {
    program: &'static str,
    declared: Declared,
    values: Values,
    seat: Option<Seat>,
    opening: u64,
    loaded: bool,
    queued: Edits,
    passing: bool,
    again: bool,
    exchanged: bool,
    lost: bool,
    starting: Option<Start>,
    started_again: bool,
    seen: Option<State>,
    watched: Option<Watched>,
    standing: Vec<Standing>,
    folder: Option<((u64, &'static str), Standing)>,
}

impl Shared {
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    pub fn lost(&self) -> bool {
        self.lost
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
        cx.notify();
    }

    pub fn reread<V: Sharing>(view: &mut V, key: &str, cx: &mut Context<V>) {
        if key != STARTED_AGAIN {
            return;
        }
        let opening = view.shared().opening;
        let kept = view::store::get::<bool>(&cx.host(), STARTED_AGAIN);
        cx.land(kept, move |view: &mut V, kept, cx| {
            let shared = view.shared();
            if shared.opening != opening {
                return;
            }
            match kept {
                Ok(started_again) => shared.started_again = started_again.unwrap_or_default(),
                Err(error) => cx.log_refused("reading shared settings", &error),
            }
            cx.notify();
        })
        .detach();
    }

    pub fn start_again<V: Sharing>(view: &mut V, start: Start, cx: &mut Context<V>) {
        let shared = view.shared();
        if !shared.lost || shared.starting() {
            return;
        }
        shared.starting = Some(start);
        Self::kick(view, cx);
        cx.notify();
    }

    fn queued(&self, key: &str) -> Option<&Value> {
        let edits = self
            .queued
            .iter()
            .filter(|(mode, _)| *mode == WriteMode::Edit);
        let items = edits.flat_map(|(_, items)| items.iter()).rev();
        items
            .filter(|(at, _)| at == key)
            .map(|(_, value)| value)
            .next()
    }

    pub fn value<T: BorshDeserialize>(&self, key: &str) -> Option<T> {
        let bytes = match self.queued(key) {
            Some(value) => value.clone(),
            None => self.values.value(&self.declared, key),
        }?;
        borsh::from_slice(&bytes).ok()
    }

    pub fn keys(&self, prefix: &str) -> BTreeSet<String> {
        let mut keys = self.values.keys(&self.declared, prefix);
        let edits = self
            .queued
            .iter()
            .filter(|(mode, _)| *mode == WriteMode::Edit);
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
        shared.lost = false;
        shared.starting = None;
        shared.started_again = false;
        shared.seen = None;
        shared.watched = None;
        shared.standing.clear();
        let opening = shared.opening;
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
                        Self::kick(view, cx);
                    }
                });
                view.shared().folder = Some(((account, program), standing));
            }
        }
        let values = view::store::get::<Values>(&cx.host(), KEPT);
        let started_again = view::store::get::<bool>(&cx.host(), STARTED_AGAIN);
        let kept = async move { Ok::<_, Error>((values.await?, started_again.await?)) };
        cx.land(kept, move |view: &mut V, kept, cx| {
            let shared = view.shared();
            if shared.opening != opening {
                return;
            }
            let (values, started_again) = kept.unwrap_or_else(|error| {
                cx.log_refused("reading shared settings", &error);
                (None, None)
            });
            shared.loaded = true;
            shared.started_again = started_again.unwrap_or_default();
            Self::show(view, values.unwrap_or_default(), cx);
            view.shared_loaded(cx);
            Self::kick(view, cx);
        })
        .detach();
        Ok(())
    }

    pub fn edit<V: Sharing>(
        view: &mut V,
        mode: WriteMode,
        items: Vec<(String, Value)>,
        cx: &mut Context<V>,
    ) -> Result<(), Error> {
        let shared = view.shared();
        let keys: Vec<String> = items.iter().map(|(key, _)| key.clone()).collect();
        shared
            .values
            .clone()
            .keep(&shared.declared, mode, items.clone())?;
        shared.queued.push((mode, items));
        if mode == WriteMode::Edit {
            view.shared_changed(keys, cx);
        }
        Self::kick(view, cx);
        Ok(())
    }

    fn show<V: Sharing>(view: &mut V, values: Values, cx: &mut Context<V>) {
        let shared = view.shared();
        let old = std::mem::replace(&mut shared.values, values);
        let declared = &shared.declared;
        let mut keys = old.keys(declared, "");
        keys.extend(shared.values.keys(declared, ""));
        let changed: Vec<String> = keys
            .into_iter()
            .filter(|key| old.value(declared, key) != shared.values.value(declared, key))
            .collect();
        if !changed.is_empty() {
            view.shared_changed(changed, cx);
        }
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
        let start = shared.starting;
        let work = pass(
            cx.host(),
            shared.program,
            shared.seat.clone(),
            shared.declared.clone(),
            shared.queued.clone(),
            Turn { first, start },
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
        shared.passing = false;
        if start.is_some() {
            shared.starting = None;
        }
        match passed {
            Ok(passed) => {
                shared.queued.drain(..passed.taken);
                match passed.followed {
                    Ok(Some(followed)) => {
                        shared.seen = followed.seen;
                        shared.exchanged |= followed.held;
                        shared.lost = followed.lost;
                        shared.started_again |= followed.started_again;
                        for passed in followed.passed {
                            let what = format!("sharing settings, {} passed over", passed.what);
                            cx.log_refused(&what, &passed.why);
                        }
                        Self::stand(view, followed.watched, cx);
                        view.shared_held(followed.held, cx);
                    }
                    Ok(None) => {}
                    Err(error) => cx.log_refused("sharing settings", &error),
                }
                Self::show(view, passed.values, cx);
            }
            Err(error) => cx.log_refused("keeping shared settings", &error),
        }
        cx.notify();
        let shared = view.shared();
        if shared.again || !shared.queued.is_empty() {
            Self::kick(view, cx);
        }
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
        }
        let shared = view.shared();
        shared.standing = standing;
        shared.watched = Some(watched);
    }
}

pub async fn before(host: &Host, account: u64) -> Result<Vec<State>, Error> {
    let mut page = PageRequest::default();
    let mut folders = Vec::new();
    loop {
        let asked = ask::PersonalBefore {
            account,
            program: super::FILES.to_owned(),
            page: page.clone(),
        };
        let answered = host.query(asked).await?;
        folders.extend(answered.items.iter().filter_map(|state| state.read()));
        match answered.next {
            Some(after) => page.after = Some(after),
            None => return Ok(folders),
        }
    }
}

pub async fn hold_earlier(host: &Host, seat: Seat, state: State) -> Result<Earlier, Error> {
    let _turn = custody::turn(host, super::FILES).await?;
    let device = Device::of(host, seat).await?;
    match custody::hold_folder(host, &device, state).await? {
        Custody::Held(keys, _) => {
            open_user_files(host, &keys).await?;
            Ok(Earlier::Held)
        }
        Custody::Founded | Custody::Rotated(_) | Custody::Asked(_) => Ok(Earlier::Asked),
        Custody::Lost(_) => Ok(Earlier::Lost),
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
    let mut values = view::store::get::<Values>(&host, KEPT)
        .await?
        .unwrap_or_default();
    let taken = queued.len();
    for (mode, items) in queued {
        values.keep(&declared, mode, items)?;
    }
    view::store::set(&host, KEPT, Some(&values));
    let followed = match seat {
        Some(seat) => follow(&host, program, seat, &declared, &mut values, turn)
            .await
            .map(Some),
        None => Ok(None),
    };
    view::store::set(&host, KEPT, Some(&values));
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
    let mut custody = custody::hold(host, &device, program).await?;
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
        view::store::set(host, KEPT, Some(&*values));
        match start {
            Start::Beside => custody::beside(host, &device, program, state).await?,
            Start::Over => custody::close(host, state).await?,
        }
        if holds_settings_alone {
            view::store::set(host, STARTED_AGAIN, Some(&true));
            started_again = true;
        }
        custody = custody::hold(host, &device, program).await?;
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
            if turn.first {
                unread.again(host, &keys, declared, values).await?;
            }
            exchange(host, &device, &keys, declared, values, &mut unread).await?;
            passed.append(&mut unread.passed);
            Followed {
                watched: Watched::Held(keys.state.clone(), values.through()),
                seen: Some(keys.state),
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
            let (_, entry) = host.query(asked).await?;
            rows.push(PersonalUpdate {
                seq: values.through(),
                path,
                entry,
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

async fn open_user_files(host: &Host, keys: &Keys) -> Result<(), Error> {
    let slot = contents::slot(&keys.state);
    let kept = view::store::secret_get::<Contents>(host, &slot).await?;
    if kept.is_some_and(|kept| kept.opens(&keys.state)) {
        return Ok(());
    }
    let current = keys.key(keys.state.personal.epoch)?;
    let opened = Contents::for_folder(&keys.folder(), &keys.state, current)?;
    view::store::secret_set(host, &slot, Some(&opened)).await
}

async fn applied(host: &Host, path: &str, device: &Admission) -> Result<u64, Error> {
    let asked = ask::PersonalApplied {
        path: path.to_owned(),
        device: device.clone(),
    };
    host.query(asked).await
}

async fn exchange(
    host: &Host,
    device: &Device,
    keys: &Keys,
    declared: &Declared,
    values: &mut Values,
    unread: &mut Unread,
) -> Result<(), Error> {
    let path = keys.state.folder.clone();
    let epoch = keys.state.personal.epoch;
    let mut previous = applied(host, &path, &device.admission).await?;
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
    pull(host, keys, declared, values, unread, acknowledged).await?;
    let mut random = ChaCha20Rng::from_seed(host.random32().await?);
    loop {
        let staged = values.stage(device.admission.clone(), previous, PAGE as usize)?;
        let Some(batch) = staged else {
            return Ok(());
        };
        view::store::set(host, KEPT, Some(&*values));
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
        pull(host, keys, declared, values, unread, Some(batch)).await?;
    }
}

async fn pull(
    host: &Host,
    keys: &Keys,
    declared: &Declared,
    values: &mut Values,
    unread: &mut Unread,
    completed: Option<Batch>,
) -> Result<(), Error> {
    let since = values.through();
    let mut completed = completed;
    let mut page = PageRequest::default();
    loop {
        let asked = ask::PersonalUpdates {
            path: keys.state.folder.clone(),
            since,
            page: page.clone(),
        };
        let result = host.query(asked).await?;
        let finished = result.next.is_none();
        if result.items.is_empty() && completed.is_none() {
            return Ok(());
        }
        let through = match result.items.last().map(|row| row.seq) {
            Some(seq) if finished => seq,
            Some(seq) => seq.saturating_sub(1),
            None => since,
        };
        let arrived = open(host, keys, result.items, unread).await?;
        unread.keep(host);
        let ack = if finished { completed.take() } else { None };
        values.arrive(declared, through, arrived, ack.as_ref());
        let Some(after) = result.next else {
            return Ok(());
        };
        page.after = Some(after);
    }
}

async fn open(
    host: &Host,
    keys: &Keys,
    rows: Vec<PersonalUpdate>,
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
            return Err(fault("the folder's key changed since it was read"));
        }
        let download = match keys.download(id, entry) {
            Ok(Some(download)) => download,
            Ok(None) => continue,
            Err(why) => {
                unread.pass_over(&row.path, why);
                continue;
            }
        };
        let mut chunks = Vec::new();
        for index in 0..download.chunks() {
            let asked = ask::Read {
                path: row.path.clone(),
                at: None,
                offset: index * CHUNK_SIZE,
                len: CHUNK_SIZE,
            };
            chunks.push(host.query(asked).await?.bytes);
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
