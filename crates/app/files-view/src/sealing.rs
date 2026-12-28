//! Sealed folders in Files: what a folder's page knows of its seal (`Seal`), the reads and
//! writes below one, made through this device's member (`sealed`) under clear names that never
//! leave it. The presses are parts of their own, each saying how it ended: `Sealing` (`Pressed`),
//! which sets the device up, adds waiting devices, and closes a folder nothing opens or starts one
//! beside it, and `SealForm` (`Sealed`), the sheet that seals a folder.
use std::sync::Arc;

use files_contract::{BlobId, Change, EntryRow, Layout, NodeRow, SealedState};
use files_sealed::settings::{Abreast, Shared, Start};
use ownership_contract::{Party, PolicyId};
use policy_view::Holdings;
use view::design::{Ladder, space};
use view::file_preview::Shows;
use view::prelude::Role as Aria;
use view::prelude::*;
use view::{Div, Ended, Stateful, Whose};

use crate::out::Sent;
use crate::sealed::{self, Named, Protection, Slot, Source, Writing};
use crate::searching::Searching;
use crate::standing::{self, Held, Names, Went};
use crate::state::{Drawn, Note, PREVIEW, ROOT, Route, name_of, parent_of, segments_of};
use crate::write::Write;
use crate::{Cx, Files, words};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stands {
    Open,
    Unpublished,
    Waiting,
    Adding(u64),
    Behind,
    FolderKey,
    Settings,
    Anothers,
    Lost { key: Vec<u8>, reads: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seal {
    pub folder: String,
    pub stands: Stands,
    pub company: bool,
    pub personal: bool,
    pub newer: Option<String>,
}

impl Seal {
    pub(crate) fn shut(&self) -> bool {
        match self.stands {
            Stands::Open | Stands::Adding(_) | Stands::Behind => false,
            Stands::Unpublished | Stands::Waiting | Stands::FolderKey => true,
            Stands::Settings | Stands::Anothers | Stands::Lost { .. } => true,
        }
    }
}

/// What a press on a folder's card does: this device to its seal, or a new personal folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    Press(Press),
    Start(Start),
}

/// What a reader's device does to a seal at a press.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Press {
    SetUp,
    BringUp,
    Beside(Vec<u8>),
    Close(Vec<u8>),
}

#[derive(Clone)]
pub(crate) struct Device {
    pub(crate) personal: sealed::Personal,
    pub(crate) chain: String,
    pub(crate) slot: Slot,
    pub(crate) me: u64,
    pub(crate) signer: Vec<u8>,
}

/// How a press ended, for the page it was made on.
pub(crate) struct Pressed {
    page: String,
    end: End,
}

enum End {
    Landed,
    Closed(String),
    Refused(String),
}

/// The delete a page asks about before it does it, and how far the knob that does it was slid.
#[derive(Default)]
pub(crate) struct Deleting {
    asked: Option<(String, Act)>,
    slid: design::Slid,
}

/// What this device does to the seals the reader opens: one press at a time, as the reader who made
/// it, so another reader's session starts with none out.
pub(crate) struct Sealing {
    device: Device,
    is_pressing: bool,
}

impl EventEmitter<Pressed> for Sealing {}

/// Who opens a folder once it is sealed, and where its search runs, picked before the press.
pub(crate) struct SealForm {
    pub(crate) path: String,
    pub(crate) read: Option<PolicyId>,
    pub(crate) recover: Option<PolicyId>,
    pub(crate) audit: Option<PolicyId>,
    pub(crate) layout: Layout,
    pub(crate) sending: bool,
    pub(crate) refused: Option<String>,
    refusal_told: design::Told,
    pub(crate) holdings: Loadable<Arc<Holdings>>,
    device: Device,
    whose: Whose,
}

/// How sealing the form's folder ended, or why it did not.
pub(crate) struct Sealed(Result<(), String>);

impl EventEmitter<Sealed> for SealForm {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Read,
    Recover,
    Audit,
}

impl Sealing {
    fn on(device: Device) -> Self {
        Self {
            device,
            is_pressing: false,
        }
    }

    fn press(&mut self, page: String, folder: String, press: Press, cx: &mut Context<Self>) {
        self.is_pressing = true;
        let work = pressed(cx.host(), self.device.clone(), folder, press);
        cx.land(work, |sealing, answer, cx| {
            sealing.is_pressing = false;
            let end = answer.unwrap_or_else(|why| End::Refused(design::sentence(&why)));
            cx.emit(Pressed { page, end });
            cx.notify();
        })
        .detach();
        cx.notify();
    }
}

async fn pressed(host: Host, device: Device, folder: String, press: Press) -> Result<End, Error> {
    let held = || sealed::ready(&host, &device.slot, device.me);
    match press {
        Press::SetUp => {
            let held = held().await?;
            sealed::enroll(&host, &held, &device.signer).await?;
        }
        Press::BringUp => {
            let held = held().await?;
            sealed::commit(&host, &held, &folder).await?;
        }
        Press::Beside(key) => {
            let held = held().await?;
            let to = sealed::beside(&host, &folder).await?;
            let land = crate::policies::seal_beside(&host, device.me, &folder, key, &to);
            sealed::sealed_by(&host, &held, &to, land).await?;
        }
        Press::Close(lost) => {
            sealed::close(&host, &folder, lost).await?;
            return Ok(End::Closed(folder));
        }
    }
    Ok(End::Landed)
}

impl SealForm {
    fn open(path: String, device: Device, whose: Whose, cx: &mut Context<Self>) -> Self {
        let mut form = Self {
            path,
            read: None,
            recover: None,
            audit: None,
            layout: Layout::Company,
            sending: false,
            refused: None,
            refusal_told: Default::default(),
            holdings: Loadable::Idle,
            device,
            whose,
        };
        let (host, me) = (cx.host(), Party::Account(form.device.me));
        let read = async move { policy_view::holdings(host, me).await.map(Arc::new) };
        cx.load(&mut form, read, |form| &mut form.holdings);
        form
    }

    fn pick(&mut self, role: Role, policy: PolicyId, cx: &mut Context<Self>) {
        match role {
            Role::Read => self.read = Some(policy),
            Role::Recover => self.recover = Some(policy),
            Role::Audit => self.audit = Some(policy),
        }
        cx.notify();
    }

    fn pick_layout(&mut self, layout: Layout, cx: &mut Context<Self>) {
        self.layout = layout;
        cx.notify();
    }

    fn seal(&mut self, cx: &mut Context<Self>) {
        let Some(policies) = self.ready() else {
            return;
        };
        self.sending = true;
        self.refused = None;
        let (path, layout) = (self.path.clone(), self.layout.clone());
        let (host, device) = (cx.host(), self.device.clone());
        let work = async move {
            let held = sealed::ready(&host, &device.slot, device.me).await?;
            sealed::enroll(&host, &held, &device.signer).await?;
            sealed::seal(&host, &held, &path, policies, layout).await
        };
        cx.see_out(work, Self::landed);
        cx.notify();
    }

    fn landed(&mut self, answer: Result<(), Error>, cx: &mut Context<Self>) {
        self.sending = false;
        let ended = answer.map_err(|refusal| design::sentence(&refusal));
        self.refused = ended.clone().err();
        cx.emit(Sealed(ended));
        cx.notify();
    }

    pub(crate) fn picked(&self, role: Role) -> Option<PolicyId> {
        match role {
            Role::Read => self.read,
            Role::Recover => self.recover,
            Role::Audit => self.audit,
        }
    }

    pub(crate) fn ready(&self) -> Option<(u64, u64, u64)> {
        Some((self.read?, self.recover?, self.audit?)).filter(|_| !self.sending)
    }
}

fn below(folder: &str, path: &str) -> Vec<String> {
    let skip = segments_of(folder).len();
    segments_of(path).into_iter().skip(skip).collect()
}

pub(crate) fn split(folder: &str, path: &str) -> Option<(Vec<String>, String)> {
    if !path.starts_with(&format!("{folder}/")) {
        return None;
    }
    let mut below = below(folder, path);
    let name = below.pop()?;
    Some((below, name))
}

fn stands(sealed: &SealedState) -> Stands {
    match (&sealed.behind, sealed.group.seated.len() as u64) {
        (None, _) => Stands::Open,
        (Some(_), 0) => Stands::Behind,
        (Some(_), seated) => Stands::Adding(seated),
    }
}

async fn waiting(host: &Host, sealed: &SealedState) -> Result<Stands, Error> {
    let (plan, targets) = sealed::waiting(host, sealed).await?;
    Ok(
        match (plan.accounts(&targets) as u64, plan.removes.is_empty()) {
            (0, true) => Stands::Open,
            (0, false) => Stands::Behind,
            (adds, _) => Stands::Adding(adds),
        },
    )
}

fn shown(path: &str, named: &Named) -> EntryRow {
    let node = match &named.entry.node {
        NodeRow::File { file, size, exec } => NodeRow::File {
            file: *file,
            size: sealed::crypt::plain_size(*size).unwrap_or_default(),
            exec: *exec,
        },
        other => other.clone(),
    };
    EntryRow {
        path: format!("{}/{}", path.trim_end_matches('/'), named.name),
        node,
        meta: Default::default(),
    }
}

pub(crate) struct Listed {
    pub(crate) base: Option<BlobId>,
    pub(crate) entries: Vec<EntryRow>,
    pub(crate) seal: Seal,
}

pub(crate) async fn folder(
    host: &Host,
    device: Option<&Device>,
    sealed: &Protection,
    path: &str,
) -> Result<Listed, Error> {
    let newer = sealed.newer(host).await?;
    let seal = |stands| Seal {
        folder: sealed.folder().to_owned(),
        stands,
        company: sealed.company(),
        personal: sealed.personal(),
        newer,
    };
    let ready = sealed.prepare(host, device).await?;
    let writing = match ready.open(host).await? {
        Ok(writing) => writing,
        Err(stands) => {
            return Ok(Listed {
                base: None,
                entries: Vec::new(),
                seal: seal(stands),
            });
        }
    };
    let below = below(sealed.folder(), path);
    let base = crate::queries::base(host, &writing.path(&below)?).await?;
    let named = writing.list(host, &below).await?;
    let mut entries: Vec<EntryRow> = named.iter().map(|named| shown(path, named)).collect();
    entries.sort_by_key(|entry| !matches!(entry.node, NodeRow::Dir { .. }));
    let stands = match sealed {
        Protection::Personal(_) | Protection::Earlier(..) | Protection::Account(..) => Stands::Open,
        Protection::Group(state) => match stands(state) {
            Stands::Open => waiting(host, state).await?,
            marked => marked,
        },
    };
    Ok(Listed {
        base,
        entries,
        seal: seal(stands),
    })
}

pub(crate) enum At {
    Nothing,
    Entry(EntryRow),
    Shut(String),
}

pub(crate) async fn entry(
    host: &Host,
    device: Option<&Device>,
    sealed: &Protection,
    path: &str,
) -> Result<At, Error> {
    let shut = || At::Shut(sealed.folder().to_owned());
    let Some((below, name)) = split(sealed.folder(), path) else {
        return Ok(shut());
    };
    let ready = sealed.prepare(host, device).await?;
    let Ok(writing) = ready.open(host).await? else {
        return Ok(shut());
    };
    Ok(match one(host, &writing, (below, name)).await? {
        Some(found) => At::Entry(shown(parent_of(path), &found)),
        None => At::Nothing,
    })
}

pub(crate) type Found = (Option<BlobId>, EntryRow, Vec<u8>, bool, Option<Drawn>);

pub(crate) async fn file(
    host: &Host,
    device: Option<&Device>,
    sealed: &Protection,
    path: &str,
    kept: Option<(BlobId, Drawn)>,
    shows: Shows,
) -> Result<Option<Found>, Error> {
    let Some((below, name)) = split(sealed.folder(), path) else {
        return Ok(None);
    };
    let ready = sealed.prepare(host, device).await?;
    let Ok(writing) = ready.open(host).await? else {
        return Ok(None);
    };
    let stored = format!("{}/{}", writing.path(&below)?, writing.id(&name)?);
    let base = crate::queries::base(host, &stored).await?;
    let Some(found) = one(host, &writing, (below, name)).await? else {
        return Ok(None);
    };
    let entry = shown(parent_of(path), &found);
    let (bytes, whole, drawn) = match &found.entry.node {
        NodeRow::File { file, size, .. } => {
            let (first, whole) = writing.read(host, &found, PREVIEW).await?;
            let wants_all = Drawn::wants_all(path, &first, whole, shows, false);
            let drawn = match (Drawn::kept_for(kept, file), wants_all, whole) {
                (Some(kept), _, _) => Some(kept),
                (None, false, _) => None,
                (None, true, true) => Drawn::of(path, first.clone(), shows),
                (None, true, false) => {
                    let (all, _) = writing.read(host, &found, *size).await?;
                    Drawn::of(path, all, shows)
                }
            };
            (first, whole, drawn)
        }
        _ => (Vec::new(), true, None),
    };
    Ok(Some((base, entry, bytes, whole, drawn)))
}

async fn one(
    host: &Host,
    writing: &Writing<'_>,
    asked: (Vec<String>, String),
) -> Result<Option<Named>, Error> {
    let found = writing.find(host, &[asked]).await?;
    Ok(found.into_iter().next().flatten())
}

async fn find(
    host: &Host,
    writing: &Writing<'_>,
    folder: &str,
    path: &str,
) -> Result<(Vec<String>, Named), Error> {
    let (below, name) =
        split(folder, path).ok_or_else(|| Error::new("invalid", words::SEALED_ITSELF))?;
    let found = one(host, writing, (below.clone(), name)).await?;
    found
        .map(|named| (below, named))
        .ok_or_else(|| Error::new("not_found", format!("{path} is not there any more")))
}

async fn protected(host: &Host, device: &Device, folder: &str) -> Result<Protection, Error> {
    Protection::at(host, Some(device.me), folder, folder)
        .await?
        .filter(|seal| seal.folder() == folder)
        .ok_or_else(|| Error::new("wrong_state", words::SEALED_GONE))
}

/// The folder's protection once its readers are who its policy says: nothing new is written until
/// then, and what the person wrote goes with this press.
async fn up_to_date(host: &Host, device: &Device, folder: &str) -> Result<Protection, Error> {
    let sealed = protected(host, device, folder).await?;
    let is_behind = matches!(&sealed, Protection::Group(state) if state.behind.is_some());
    if !is_behind {
        return Ok(sealed);
    }
    let held = sealed::ready(host, &device.slot, device.me).await?;
    sealed::commit(host, &held, folder).await?;
    protected(host, device, folder).await
}

pub(crate) async fn write(
    host: Host,
    device: Option<Device>,
    folder: String,
    on: (Write, Option<BlobId>),
    message: String,
    changes: Vec<(Change, Option<Source>)>,
) -> Went {
    let went = pressed_below(&host, device, &folder, on, message, changes).await;
    match went.unwrap_or_else(|refusal| Went::Ended(Ended::Unsent(refusal))) {
        Went::Ended(Ended::Refused(refusal)) if refusal.code == "wrong_state" => {
            Went::Held(Held::Moved(words::SEALED_MOVED_AS_SENT))
        }
        went => went,
    }
}

async fn pressed_below(
    host: &Host,
    device: Option<Device>,
    folder: &str,
    (write, base): (Write, Option<BlobId>),
    message: String,
    changes: Vec<(Change, Option<Source>)>,
) -> Result<Went, Error> {
    let device = device.ok_or_else(|| Error::new("wrong_state", words::SEALED_SET_UP))?;
    let sealed = up_to_date(host, &device, folder).await?;
    let ready = sealed.prepare(host, Some(&device)).await?;
    let writing = ready.writing(host).await?;
    let public = match sealed {
        Protection::Group(_) => message.as_str(),
        Protection::Personal(_) | Protection::Earlier(..) | Protection::Account(..) => {
            words::SEALED_MESSAGE
        }
    };
    let clear: Vec<Change> = changes.iter().map(|(change, _)| change.clone()).collect();
    let send = async |base| {
        let sealed_changes = sealed_below(host, &writing, folder, changes).await?;
        let op = writing.op(base, public, sealed_changes);
        let answer = host.ask::<Submit<files_contract::Contract>>(op).await;
        Ok::<_, Error>(host.ended(files_contract::PROGRAM, answer).await)
    };
    let names = Names::Sealed {
        folder,
        writing: &writing,
    };
    Ok(standing::pressed(host, &names, &write, &clear, base, send).await)
}

async fn sealed_below(
    host: &Host,
    writing: &Writing<'_>,
    folder: &str,
    changes: Vec<(Change, Option<Source>)>,
) -> Result<Vec<Change>, Error> {
    let mut sealed_changes = Vec::new();
    for (change, source) in changes {
        match change {
            Change::Put { path, .. } => {
                let (below, name) = split(folder, &path)
                    .ok_or_else(|| Error::new("invalid", words::SEALED_ITSELF))?;
                let source = source.ok_or_else(|| Error::new("invalid", words::SEALED_NO_BYTES))?;
                sealed_changes.push(writing.put(host, &below, &name, &source).await?);
            }
            Change::Mkdir { path } => {
                let (below, name) = split(folder, &path)
                    .ok_or_else(|| Error::new("invalid", words::SEALED_ITSELF))?;
                sealed_changes.extend(writing.mkdir(host, &below, &name).await?);
            }
            Change::Remove { path } => {
                let (below, named) = find(host, writing, folder, &path).await?;
                let dir = matches!(named.entry.node, NodeRow::Dir { .. });
                sealed_changes.extend(writing.remove(&below, &named.name, dir)?);
            }
            Change::Move { from, to } => {
                let (_, named) = find(host, writing, folder, &from).await?;
                let (below, name) = split(folder, &to)
                    .ok_or_else(|| Error::new("invalid", words::SEALED_ITSELF))?;
                sealed_changes.extend(writing.moved(host, &named, &below, &name).await?);
            }
            Change::Symlink { .. } | Change::SetOwnership { .. } => {
                return Err(Error::new("invalid", words::SEALED_NO_LINKS));
            }
        }
    }
    Ok(sealed_changes)
}

impl Files {
    /// Seats this device's member for a session's account and key: what the seat before it had out is
    /// told to nobody.
    pub(crate) fn sit(&mut self, sits: Option<(u64, Vec<u8>)>, cx: &mut Context<Self>) {
        let device = sits.map(|(me, signer)| Device {
            personal: Default::default(),
            chain: self.chain.clone(),
            slot: Default::default(),
            me,
            signer,
        });
        self.searching = device
            .clone()
            .map(|device| cx.new(|_| Searching::on(device)));
        self.sealing = device.map(|device| cx.new(|_| Sealing::on(device)));
        if let Some(sealing) = &self.sealing {
            cx.subscribe(sealing, Self::pressed).detach();
        }
        self.seal_form = None;
        self.out = Default::default();
        self.deleting = Default::default();
    }

    pub(crate) fn device(&self) -> Option<Device> {
        let sealing = self.sealing.as_ref()?;
        Some(sealing.get().device.clone())
    }

    pub(crate) fn seal_of(&self, path: &str) -> Option<&Seal> {
        let listed = self
            .folder_at(path)
            .or_else(|| self.folder_at(parent_of(path)));
        match listed {
            Some(folder) => folder.sealed.as_ref(),
            None => self.file_at(path)?.sealed.as_ref(),
        }
    }

    pub(crate) fn clear_to(&self, path: &str) -> String {
        let folder = self.folder_shown().ready();
        let file = self.file_shown().ready();
        let seals = [
            folder.and_then(|folder| folder.sealed.as_ref()),
            file.and_then(|file| file.sealed.as_ref()),
        ];
        let over = seals.into_iter().flatten().map(|seal| &seal.folder);
        if let Some(seal) = over.into_iter().find(|seal| sealed::inside(seal, path)) {
            return seal.clone();
        }
        let open = folder.filter(|folder| folder.sealed.is_none());
        let is_listed_open = open.is_some_and(|folder| {
            sealed::inside(path, &folder.path) | (parent_of(path) == folder.path)
        });
        match is_listed_open {
            true => path.to_owned(),
            false => ROOT.to_owned(),
        }
    }

    pub(crate) fn sealed_shut(&self, path: &str) -> bool {
        self.seal_of(path)
            .is_some_and(|seal| seal.stands != Stands::Open)
    }

    pub(crate) fn sealable(&self, path: &str) -> bool {
        let Some(folder) = self.folder_at(path) else {
            return false;
        };
        let own = folder
            .guard
            .as_ref()
            .filter(|guard| guard.at.as_deref() == Some(path));
        folder.sealed.is_none()
            && folder.entries.is_empty()
            && own.is_some_and(|guard| self.reader.writes(guard))
            && self.sealing.is_some()
    }

    fn closes(&self, path: &str) -> bool {
        let folder = self.folder_at(path);
        let guard = folder.and_then(|folder| folder.guard.as_ref());
        guard.is_some_and(|guard| self.reader.writes(guard))
    }

    fn takes_a_press(&self, page: &str) -> bool {
        let seals = (self.sealing.as_ref()).is_some_and(|sealing| sealing.get().is_pressing);
        let is_out = seals || self.shared.starting() || self.out.on(page).is_some();
        !is_out
    }

    fn act(&mut self, page: &str, folder: &str, act: Act, cx: &mut Context<Self>) {
        if !self.takes_a_press(page) {
            return;
        }
        let goes = match &act {
            Act::Start(start) => Shared::start_again(self, *start, cx),
            Act::Press(press) => {
                let (page, folder, press) = (page.to_owned(), folder.to_owned(), press.clone());
                let sealing = self.sealing.as_ref().map(|sealing| {
                    sealing.update(cx, |sealing, cx| sealing.press(page, folder, press, cx))
                });
                sealing.is_some()
            }
        };
        if goes {
            self.out.sends(page, Sent::Seal(act));
            self.deleting.asked = None;
            let is_the_one_read = self.left.is_none();
            if is_the_one_read {
                self.folder.rest();
                self.file.rest();
            }
            cx.notify();
        }
    }

    fn pressed(&mut self, _: Entity<Sealing>, pressed: &Pressed, cx: &mut Context<Self>) {
        let Pressed { page, end } = pressed;
        match end {
            End::Landed => self.out.lands(page),
            End::Closed(path) => {
                self.out.lands(page);
                self.follow(&Change::Remove { path: path.clone() });
            }
            End::Refused(why) => {
                self.out.ends(page);
                self.note = Some(Note::Refused(why.clone()));
            }
        }
        self.read_all(cx);
        cx.notify();
    }

    pub(crate) fn begin_seal(&mut self, path: String, cx: &mut Context<Self>) {
        let Some(device) = self.device().filter(|_| self.sealable(&path)) else {
            return;
        };
        let whose = self.whose.clone();
        let form = cx.new(|cx| SealForm::open(path, device, whose, cx));
        cx.subscribe(&form, Self::sealed).detach();
        self.seal_form = Some(form);
        cx.notify();
    }

    pub(crate) fn close_seal(&mut self, cx: &mut Context<Self>) {
        self.seal_form = None;
        cx.notify();
    }

    fn sealed(&mut self, form: Entity<SealForm>, Sealed(ended): &Sealed, cx: &mut Context<Self>) {
        let is_anothers = form.get().whose != self.whose;
        if is_anothers {
            return;
        }
        let is_shown = self.seal_form.as_ref() == Some(&form);
        match ended {
            Ok(()) => {
                if is_shown {
                    self.seal_form = None;
                }
                self.did(Note::Committed(words::SEALED_DONE.into()), cx);
            }
            Err(why) if !is_shown => self.note = Some(Note::Refused(why.clone())),
            Err(_) => {}
        }
        self.read_all(cx);
        cx.notify();
    }
}

const ROLES: [Role; 3] = [Role::Read, Role::Recover, Role::Audit];

pub(crate) fn seal_button(
    view: &Files,
    path: &str,
    cx: Cx,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    if !view.sealable(path) {
        return None;
    }
    let path = path.to_owned();
    let press = cx
        .listener(move |view: &mut Files, _: &ClickEvent, _, cx| view.begin_seal(path.clone(), cx));
    let button = design::button("files/seal/begin", words::SEAL_FOLDER, ladder, theme, press)
        .kind(design::Kind::Outline);
    Some(
        div()
            .px(space::BLOCK)
            .py(space::SM)
            .flex()
            .when(ladder.touch, Styled::flex_col)
            .child(button)
            .into_any_element(),
    )
}
const LAYOUTS: [Layout; 2] = [Layout::Company, Layout::Shared];

pub(crate) fn badge(
    view: &Files,
    path: &str,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    view.folder_at(path)?.sealed.as_ref()?;
    Some(design::badge(
        "files/sealed",
        words::SEALED,
        ladder,
        theme.accent,
        theme.accent_soft,
    ))
}

struct Card {
    glyph: &'static str,
    title: String,
    caption: String,
    act: Option<(Act, &'static str)>,
    opens: Option<String>,
    delete: Option<(Act, &'static str)>,
}

impl Card {
    fn new(glyph: &'static str, title: impl Into<String>, caption: impl Into<String>) -> Self {
        Self {
            glyph,
            title: title.into(),
            caption: caption.into(),
            act: None,
            opens: None,
            delete: None,
        }
    }

    fn acts(self, act: Act, label: &'static str) -> Self {
        Self {
            act: Some((act, label)),
            ..self
        }
    }

    fn opens(self, newer: Option<&String>) -> Self {
        Self {
            opens: newer.cloned(),
            ..self
        }
    }

    fn deletes(self, act: Act, label: &'static str) -> Self {
        Self {
            delete: Some((act, label)),
            ..self
        }
    }
}

fn finds_its_key(view: &Files, path: &str, seal: &Seal) -> bool {
    let waits_for_it = seal.stands == Stands::FolderKey && seal.newer.is_none();
    let may_have_it = waits_for_it && !is_lost(view, path);
    let goes_on = matches!(view.shared.abreast(), Abreast::InStep | Abreast::Receiving);
    let is_found_out = view.shared.settled() && !(view.sealing.is_some() && goes_on);
    may_have_it && !is_found_out
}

fn is_lost(view: &Files, path: &str) -> bool {
    let starts = matches!(view.out.on(path), Some(Sent::Seal(Act::Start(_))));
    starts || view.shared.lost()
}

fn card(view: &Files, path: &str, seal: &Seal) -> Option<Card> {
    let newer = seal.newer.as_ref();
    let no_device_opens_it = newer.is_none() && is_lost(view, path);
    let card = match &seal.stands {
        Stands::Open => {
            let started = words::started_beside(name_of(newer?));
            Card::new("folder-open", started, words::BOTH_OPEN).opens(newer)
        }
        Stands::Unpublished => Card::new(
            "smartphone",
            words::SEALED_UNPUBLISHED,
            words::SEALED_UNPUBLISHED_CAPTION,
        )
        .acts(Act::Press(Press::SetUp), words::SEALED_SET_UP_VERB),
        Stands::Waiting => waiting_card(
            words::SEALED_WAITING,
            words::SEALED_WAITING_CAPTION,
            words::SEALED_WAITING_OR_START,
            newer,
        ),
        Stands::Adding(readers) => Card::new(
            "user-plus",
            words::sealed_adding(*readers),
            words::SEALED_ADDING_CAPTION,
        )
        .acts(Act::Press(Press::BringUp), words::SEALED_ADD_VERB),
        Stands::Behind => Card::new(
            "user-minus",
            words::SEALED_BEHIND,
            words::SEALED_BEHIND_CAPTION,
        )
        .acts(Act::Press(Press::BringUp), words::SEALED_BEHIND_VERB),
        Stands::FolderKey if no_device_opens_it => Card::new(
            "key-round",
            words::PERSONAL_LOST,
            words::PERSONAL_LOST_CAPTION,
        )
        .acts(Act::Start(Start::Beside), words::KEEP_AND_START)
        .deletes(Act::Start(Start::Over), words::PERSONAL_LOST_DELETE),
        Stands::FolderKey => waiting_card(
            words::PERSONAL_WAITING,
            words::PERSONAL_WAITING_CAPTION,
            words::PERSONAL_WAITING_OR_START,
            newer,
        ),
        Stands::Settings => Card::new(
            "lock",
            words::SETTINGS_FOLDER,
            words::SETTINGS_FOLDER_CAPTION,
        ),
        Stands::Anothers => Card::new(
            "lock",
            words::ANOTHERS_FOLDER,
            words::ANOTHERS_FOLDER_CAPTION,
        ),
        Stands::Lost { key, reads } => lost(view, path, seal, key, *reads),
    };
    Some(card)
}

fn waiting_card(title: &str, ends: &str, or_start: &str, newer: Option<&String>) -> Card {
    let caption = match newer {
        Some(_) => ends,
        None => or_start,
    };
    Card::new("hourglass", title, caption).opens(newer)
}

fn lost(view: &Files, path: &str, seal: &Seal, key: &[u8], reads: bool) -> Card {
    let (title, caption, delete) = match seal.personal {
        true => (
            words::PERSONAL_LOST,
            words::PERSONAL_LOST_CAPTION,
            words::PERSONAL_DELETE,
        ),
        false => (
            words::SEALED_LOST,
            words::SEALED_LOST_CAPTION,
            words::SEALED_DELETE,
        ),
    };
    let writes = view.closes(path);
    let card = match &seal.newer {
        Some(newer) => {
            let started = words::kept_beside(name_of(newer));
            Card::new("key-round", started, words::STAYS_LOCKED).opens(Some(newer))
        }
        None if reads && writes && !seal.personal => Card::new("key-round", title, caption).acts(
            Act::Press(Press::Beside(key.to_vec())),
            words::KEEP_AND_START,
        ),
        None => Card::new("key-round", title, caption),
    };
    match writes {
        true => card.deletes(Act::Press(Press::Close(key.to_vec())), delete),
        false => card,
    }
}

pub(crate) fn stands_said(view: &Files, path: &str) -> Option<String> {
    let seal = view.folder_at(path)?.sealed.as_ref()?;
    if finds_its_key(view, path, seal) {
        return None;
    }
    let card = card(view, path, seal)?;
    Some(design::heard([card.title, card.caption]))
}

pub(crate) fn boxed(
    view: &Files,
    path: &str,
    cx: Cx,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    let seal = view.folder_at(path)?.sealed.as_ref()?;
    if finds_its_key(view, path, seal) {
        let folder = design::coming("files-key-reading", words::READING_FOLDER, ladder, theme);
        let folder = folder.names(design::Lead::Icon, design::placeholder::PAGE);
        return Some(folder.build().into_any_element());
    }
    let card = card(view, path, seal)?;
    let kind = match seal.stands {
        Stands::Open => design::Kind::Outline,
        _ => design::Kind::Primary,
    };
    let act = card.act.map(|(act, label)| {
        let is_sent = view.out.on(path) == Some(&Sent::Seal(act.clone()));
        let (page, folder) = (path.to_owned(), seal.folder.clone());
        let press = cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| {
            view.act(&page, &folder, act.clone(), cx);
        });
        design::button("files/sealed/act", label, ladder, theme, press)
            .kind(kind)
            .enabled(is_sent || view.takes_a_press(path))
            .busy(is_sent)
    });
    let opens = card.opens.map(|newer| {
        let label = words::open_folder(name_of(&newer));
        let press = cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| {
            view.open(Route::Folder(newer.clone()), cx);
        });
        design::button("files/sealed/open", label, ladder, theme, press).kind(kind)
    });
    let delete = (card.delete).map(|delete| deletes(view, (path, seal), delete, cx, ladder, theme));
    let named = card.title.clone();
    let title = div()
        .text_type(ladder.body)
        .font_weight(view::FontWeight::MEDIUM)
        .text_color(theme.foreground)
        .child(card.title);
    let caption = div()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(card.caption);
    let words = design::beside(div())
        .flex()
        .flex_col()
        .gap(space::XS)
        .child(title)
        .child(caption);
    let acts = div()
        .flex()
        .flex_col()
        .items_start()
        .gap(space::SM)
        .pt(space::MD)
        .children(act)
        .children(opens)
        .children(delete);
    let lead = design::icon(card.glyph, ladder.icon_row).text_color(theme.muted);
    Some(
        div()
            .id("files/sealed/stands")
            .w_full()
            .flex_none()
            .flex()
            .when(ladder.narrow, |stands| stands.flex_wrap())
            .items_start()
            .gap(space::LG)
            .py(space::LG)
            .px(space::BLOCK)
            .border_b_1()
            .border_color(theme.border)
            .role(Aria::Group)
            .aria_label(named)
            .child(design::lead(lead))
            .child(words.child(acts))
            .into_any_element(),
    )
}

const DELETE: &str = "files/sealed/delete";
const KEEP: &str = "files/sealed/delete-cancel";

fn deletes(
    view: &Files,
    (path, seal): (&str, &Seal),
    (act, label): (Act, &'static str),
    cx: Cx,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let is_sent = view.out.on(path) == Some(&Sent::Seal(act.clone()));
    let asked = view.deleting.asked.as_ref();
    let is_asked = asked.is_some_and(|(page, asked)| page == path && *asked == act);
    let (page, folder) = (path.to_owned(), seal.folder.clone());
    let stands_still = !is_sent && !is_asked;
    if stands_still {
        let ask = cx.listener(move |view: &mut Files, _: &ClickEvent, window, cx| {
            view.deleting.asked = Some((page.clone(), act.clone()));
            window.focus(KEEP);
            cx.notify();
        });
        return design::button(DELETE, label, ladder, theme, ask)
            .kind(design::Kind::Danger)
            .small()
            .enabled(view.takes_a_press(path))
            .into_any_element();
    }
    let says = design::Says {
        slide: words::SLIDE_TO_DELETE,
        done: words::DELETING,
        glyph: "trash",
    };
    let track = design::slide_to(
        "files/sealed/delete-confirm",
        says,
        (view.deleting.slid, is_sent),
        ladder,
        theme,
        cx,
        |view| &mut view.deleting.slid,
        move |view, _, cx| view.act(&page, &folder, act.clone(), cx),
    );
    let keep = cx.listener(|view: &mut Files, _: &ClickEvent, window, cx| {
        view.deleting.asked = None;
        window.focus(DELETE);
        cx.notify();
    });
    let keep = design::button(KEEP, words::CANCEL, ladder, theme, keep)
        .kind(design::Kind::Quiet)
        .enabled(!is_sent);
    design::slide_verbs(track, keep, ladder).into_any_element()
}

pub(crate) fn sheet(view: &Files, cx: Cx, ladder: &Ladder, theme: &Theme) -> Option<AnyElement> {
    let shown = view.seal_form.as_ref()?;
    let form = &*shown.get();
    let title = words::sealing_title(&form.path);
    let dismiss = cx.listener(|view: &mut Files, _: &(), _, cx| view.close_seal(cx));
    let body = div().flex().flex_col().gap(space::LG).child(
        design::sheet_title("files/seal/head", title.clone(), ladder, theme)
            .child(design::quiet(words::SEALED_FOR_GOOD, theme)),
    );
    let picks: Vec<AnyElement> = match &form.holdings {
        Loadable::Ready(holdings) | Loadable::Reloading(holdings, _) => ROLES
            .iter()
            .map(|role| choices(shown, *role, holdings, cx, ladder, theme))
            .collect(),
        Loadable::Failed(refusal) => {
            vec![design::quiet(design::sentence(refusal), theme).into_any_element()]
        }
        Loadable::Idle | Loadable::Loading(_) => {
            let id = "files-policies-reading";
            let lists = design::coming(id, words::READING_POLICIES, ladder, theme).inset();
            let lists = lists.names(design::Lead::Nothing, design::placeholder::ROWS);
            vec![lists.build().into_any_element()]
        }
    };
    let picked = LAYOUTS.iter().position(|layout| *layout == form.layout);
    let layouts = LAYOUTS.map(|layout| {
        let slug = match layout {
            Layout::Company => "company",
            Layout::Shared => "shared",
        };
        (
            ElementId::Name(format!("files/seal/layout/{slug}").into()),
            SharedString::from(words::search_layout(&layout)),
        )
    });
    let pressed = shown.clone();
    let layout = design::segmented(
        "files/seal/layout",
        words::SEARCH_RUNS_ON,
        ladder,
        theme,
        picked,
        layouts,
        cx.processor(move |_: &mut Files, index: usize, _, cx| {
            if let Some(layout) = LAYOUTS.get(index) {
                pressed.update(cx, |form, cx| form.pick_layout(layout.clone(), cx));
            }
        }),
    );
    let refused = form.refused.as_ref().map(|why| {
        div()
            .id("files/seal/refused")
            .text_color(theme.danger)
            .child(why.clone())
    });
    let refusal = form.refused.clone().map(design::Said::alert);
    let told = (form.refusal_told).tells("files/seal/refused-told", refusal, cx);
    let cancel = design::button(
        "files/seal/cancel",
        words::CANCEL,
        ladder,
        theme,
        cx.listener(|view: &mut Files, _: &ClickEvent, _, cx| view.close_seal(cx)),
    )
    .kind(design::Kind::Quiet);
    let pressed = shown.clone();
    let seal = design::button(
        "files/seal/seal",
        words::SEAL_FOR_GOOD,
        ladder,
        theme,
        cx.listener(move |_: &mut Files, _: &ClickEvent, _, cx| pressed.update(cx, SealForm::seal)),
    )
    .kind(design::Kind::Primary)
    .enabled(form.ready().is_some() || form.sending)
    .busy(form.sending);
    let foot = div()
        .flex()
        .flex_col()
        .gap(space::LG)
        .px(space::BLOCK)
        .pb(space::BLOCK)
        .child(layout)
        .child(design::quiet(words::SEALED_EMPTY_ONLY, theme))
        .children(refused)
        .child(told)
        .child(design::form_verbs(cancel, seal));
    Some(
        design::sheet("files/seal", title, ladder, theme)
            .on_dismiss(dismiss)
            .child(body.children(picks).child(foot))
            .into_any_element(),
    )
}

fn choices(
    form: &Entity<SealForm>,
    role: Role,
    holdings: &Holdings,
    cx: Cx,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let slug = match role {
        Role::Read => "read",
        Role::Recover => "recover",
        Role::Audit => "audit",
    };
    let rows = holdings.live().map(|policy| {
        let id = policy.id;
        let chosen = form.get().picked(role) == Some(id);
        let pressed = form.clone();
        let pick = cx.listener(move |_: &mut Files, _: &ClickEvent, _, cx| {
            pressed.update(cx, |form, cx| form.pick(role, id, cx));
        });
        design::sheet_row(
            format!("files/seal/{slug}/{id}"),
            policy.name.clone(),
            ladder,
            theme,
            pick,
        )
        .picked(chosen)
        .hint(holdings.writers(policy))
    });
    div()
        .id(ElementId::Name(format!("files/seal/{slug}").into()))
        .flex()
        .flex_col()
        .role(Aria::RadioGroup)
        .aria_label(words::seal_role(role))
        .child(design::section_head(
            ElementId::Name(format!("files/seal/{slug}/head").into()),
            words::seal_role(role).to_owned(),
            ladder,
            theme,
        ))
        .children(rows)
        .into_any_element()
}
