//! Sealed folders in Files: what a folder's page knows of its seal (`Seal`), the reads and
//! writes below one, made through this device's member (`sealed`) under clear names that never
//! leave it, and the presses that set the device up, add waiting devices and seal a folder.
use std::sync::Arc;

use files_contract::{BlobId, Change, EntryRow, Layout, NodeRow, SealedState};
use files_sealed::settings::{Shared, Start};
use ownership_contract::{Party, PolicyId};
use policy_view::Holdings;
use view::design::{Ladder, space};
use view::file_preview::Shows;
use view::methods::Submitted;
use view::prelude::Role as Aria;
use view::prelude::*;
use view::{Div, Stateful};

use crate::sealed::{self, Named, Protection, Slot, Source, Writing};
use crate::state::{Drawn, Note, PREVIEW, ROOT, Route, name_of, parent_of, segments_of};
use crate::{Cx, Files, words};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stands {
    Open,
    Unpublished,
    Waiting,
    Adding(u64),
    Behind,
    FolderKey,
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
            Stands::Unpublished | Stands::Waiting | Stands::FolderKey | Stands::Lost { .. } => true,
        }
    }
}

#[derive(Clone)]
enum Act {
    SetUp,
    BringUp,
    Beside(Vec<u8>),
    Start(Start),
    Open(String),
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

#[derive(Default)]
pub(crate) struct Sealing {
    pub(crate) personal: sealed::Personal,
    pub(crate) slot: Slot,
    pub(crate) signer: Option<Vec<u8>>,
    pub(crate) pressing: bool,
    pub(crate) holdings: Loadable<Arc<Holdings>>,
    pub(crate) form: Option<SealForm>,
}

pub(crate) struct SealForm {
    pub(crate) path: String,
    pub(crate) read: Option<PolicyId>,
    pub(crate) recover: Option<PolicyId>,
    pub(crate) audit: Option<PolicyId>,
    pub(crate) layout: Layout,
    pub(crate) sending: bool,
    pub(crate) refused: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Read,
    Recover,
    Audit,
}

impl SealForm {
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

fn split(folder: &str, path: &str) -> Option<(Vec<String>, String)> {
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
        Protection::Personal(_) | Protection::Earlier(..) => Stands::Open,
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
    let named = writing.list(host, &below).await?;
    let found = named.iter().find(|named| named.name == name);
    Ok(match found {
        Some(found) => At::Entry(shown(parent_of(path), found)),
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
    let named = writing.list(host, &below).await?;
    let Some(found) = named.iter().find(|named| named.name == name) else {
        return Ok(None);
    };
    let entry = shown(parent_of(path), found);
    let (bytes, whole, drawn) = match &found.entry.node {
        NodeRow::File { file, size, .. } => {
            let (first, whole) = writing.read(host, found, PREVIEW).await?;
            let wants_all = Drawn::wants_all(path, &first, whole, shows);
            let drawn = match (Drawn::kept_for(kept, file), wants_all, whole) {
                (Some(kept), _, _) => Some(kept),
                (None, false, _) => None,
                (None, true, true) => Drawn::of(path, first.clone(), shows),
                (None, true, false) => {
                    let (all, _) = writing.read(host, found, *size).await?;
                    Drawn::of(path, all, shows)
                }
            };
            (first, whole, drawn)
        }
        _ => (Vec::new(), true, None),
    };
    Ok(Some((base, entry, bytes, whole, drawn)))
}

async fn find(
    host: &Host,
    writing: &Writing<'_>,
    folder: &str,
    path: &str,
) -> Result<(Vec<String>, Named), Error> {
    let (below, name) =
        split(folder, path).ok_or_else(|| Error::new("invalid", words::SEALED_ITSELF))?;
    let named = writing.list(host, &below).await?;
    let found = named.into_iter().find(|named| named.name == name);
    found
        .map(|named| (below, named))
        .ok_or_else(|| Error::new("not_found", format!("{path} is not there any more")))
}

pub(crate) async fn write(
    host: Host,
    device: Option<Device>,
    folder: String,
    base: Option<BlobId>,
    message: String,
    changes: Vec<(Change, Option<Source>)>,
) -> Result<Submitted, Error> {
    let device = device.ok_or_else(|| Error::new("wrong_state", words::SEALED_SET_UP))?;
    let sealed = Protection::at(&host, Some(device.me), &folder, &folder)
        .await?
        .filter(|seal| seal.folder() == folder)
        .ok_or_else(|| Error::new("wrong_state", words::SEALED_GONE))?;
    let ready = sealed.prepare(&host, Some(&device)).await?;
    let writing = ready.writing(&host).await?;
    let mut sealed_changes = Vec::new();
    for (change, source) in changes {
        match change {
            Change::Put { path, .. } => {
                let (below, name) = split(&folder, &path)
                    .ok_or_else(|| Error::new("invalid", words::SEALED_ITSELF))?;
                let source = source.ok_or_else(|| Error::new("invalid", words::SEALED_NO_BYTES))?;
                sealed_changes.push(writing.put(&host, &below, &name, &source).await?);
            }
            Change::Mkdir { path } => {
                let (below, name) = split(&folder, &path)
                    .ok_or_else(|| Error::new("invalid", words::SEALED_ITSELF))?;
                sealed_changes.extend(writing.mkdir(&host, &below, &name).await?);
            }
            Change::Remove { path } => {
                let (below, named) = find(&host, &writing, &folder, &path).await?;
                let dir = matches!(named.entry.node, NodeRow::Dir { .. });
                sealed_changes.extend(writing.remove(&below, &named.name, dir)?);
            }
            Change::Move { from, to } => {
                let (_, named) = find(&host, &writing, &folder, &from).await?;
                let (below, name) = split(&folder, &to)
                    .ok_or_else(|| Error::new("invalid", words::SEALED_ITSELF))?;
                sealed_changes.extend(writing.moved(&host, &named, &below, &name).await?);
            }
            Change::Symlink { .. } | Change::SetOwnership { .. } => {
                return Err(Error::new("invalid", words::SEALED_NO_LINKS));
            }
        }
    }
    let public = match sealed {
        Protection::Group(_) => &message,
        Protection::Personal(_) | Protection::Earlier(..) => words::SEALED_MESSAGE,
    };
    let op = writing.op(base, public, sealed_changes);
    host.ask::<Submit<files_contract::Contract>>(op).await
}

impl Files {
    pub(crate) fn device(&self) -> Option<Device> {
        Some(Device {
            personal: self.sealing.personal.clone(),
            chain: self.chain.clone(),
            slot: self.sealing.slot.clone(),
            me: self.reader.account?,
            signer: self.sealing.signer.clone()?,
        })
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
        let folder = self.folder.ready();
        let file = self.file.ready();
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
            && self.device().is_some()
    }

    pub(crate) fn set_up_device(&mut self, cx: &mut Context<Self>) {
        let Some(device) = self.device().filter(|_| !self.sealing.pressing) else {
            return;
        };
        self.sealing.pressing = true;
        let host = cx.host();
        let work =
            async move { sealed::publish(&host, &device.slot, device.me, &device.signer).await };
        cx.land(work, |view, answer, cx| view.pressed(answer, cx))
            .detach();
        cx.notify();
    }

    pub(crate) fn bring_up(&mut self, folder: String, cx: &mut Context<Self>) {
        let Some(device) = self.device().filter(|_| !self.sealing.pressing) else {
            return;
        };
        self.sealing.pressing = true;
        let host = cx.host();
        let work = async move {
            let held = sealed::ready(&host, &device.slot, device.me).await?;
            sealed::commit(&host, &held, &folder).await
        };
        cx.land(work, |view, answer, cx| view.pressed(answer, cx))
            .detach();
        cx.notify();
    }

    fn start_beside(&mut self, folder: String, key: Vec<u8>, cx: &mut Context<Self>) {
        let Some(device) = self.device().filter(|_| !self.sealing.pressing) else {
            return;
        };
        self.sealing.pressing = true;
        let host = cx.host();
        let work = async move {
            let held = sealed::ready(&host, &device.slot, device.me).await?;
            let to = sealed::beside(&host, &folder).await?;
            let land = crate::policies::seal_beside(&host, device.me, &folder, key, &to);
            sealed::sealed_by(&host, &held, &to, land).await
        };
        cx.land(work, |view, answer, cx| view.pressed(answer, cx))
            .detach();
        cx.notify();
    }

    fn close_lost(&mut self, folder: String, lost: Vec<u8>, cx: &mut Context<Self>) {
        if self.sealing.pressing {
            return;
        }
        self.sealing.pressing = true;
        let (host, path) = (cx.host(), folder.clone());
        let work = async move { sealed::close(&host, &path, lost).await };
        cx.land(work, move |view, answer, cx| {
            if answer.is_ok() {
                view.follow(&Change::Remove { path: folder });
            }
            view.pressed(answer, cx);
        })
        .detach();
        cx.notify();
    }

    fn closes(&self, path: &str) -> bool {
        let folder = self.folder_at(path);
        let guard = folder.and_then(|folder| folder.guard.as_ref());
        guard.is_some_and(|guard| self.reader.writes(guard))
    }

    fn act(&mut self, folder: &str, act: Act, cx: &mut Context<Self>) {
        let folder = folder.to_owned();
        match act {
            Act::SetUp => self.set_up_device(cx),
            Act::BringUp => self.bring_up(folder, cx),
            Act::Beside(key) => self.start_beside(folder, key, cx),
            Act::Start(start) => Shared::start_again(self, start, cx),
            Act::Open(path) => self.open(Route::Folder(path), cx),
            Act::Close(key) => self.close_lost(folder, key, cx),
        }
    }

    fn pressed(&mut self, answer: Result<(), Error>, cx: &mut Context<Self>) {
        self.sealing.pressing = false;
        if let Err(refusal) = answer {
            self.note = Some(Note::Refused(design::sentence(&refusal)));
        }
        self.read_all(cx);
        cx.notify();
    }

    pub(crate) fn begin_seal(&mut self, path: String, cx: &mut Context<Self>) {
        let Some(me) = self.reader.account.filter(|_| self.sealable(&path)) else {
            return;
        };
        self.sealing.form = Some(SealForm {
            path,
            read: None,
            recover: None,
            audit: None,
            layout: Layout::Company,
            sending: false,
            refused: None,
        });
        let host = cx.host();
        let read = async move {
            policy_view::holdings(host, Party::Account(me))
                .await
                .map(Arc::new)
        };
        cx.load(self, read, |view| &mut view.sealing.holdings);
        cx.notify();
    }

    pub(crate) fn pick_seal(&mut self, role: Role, policy: PolicyId, cx: &mut Context<Self>) {
        let Some(form) = &mut self.sealing.form else {
            return;
        };
        match role {
            Role::Read => form.read = Some(policy),
            Role::Recover => form.recover = Some(policy),
            Role::Audit => form.audit = Some(policy),
        }
        cx.notify();
    }

    pub(crate) fn pick_layout(&mut self, layout: Layout, cx: &mut Context<Self>) {
        if let Some(form) = &mut self.sealing.form {
            form.layout = layout;
            cx.notify();
        }
    }

    pub(crate) fn close_seal(&mut self, cx: &mut Context<Self>) {
        self.sealing.form = None;
        cx.notify();
    }

    pub(crate) fn seal(&mut self, cx: &mut Context<Self>) {
        let Some(device) = self.device() else {
            return;
        };
        let Some(form) = &mut self.sealing.form else {
            return;
        };
        let Some(policies) = form.ready() else {
            return;
        };
        form.sending = true;
        form.refused = None;
        let (path, layout) = (form.path.clone(), form.layout.clone());
        let host = cx.host();
        let work = async move {
            let held = sealed::ready(&host, &device.slot, device.me).await?;
            if !sealed::is_live(&host, &device.slot, device.me, &device.signer).await? {
                sealed::publish(&host, &device.slot, device.me, &device.signer).await?;
            }
            sealed::seal(&host, &held, &path, policies, layout).await
        };
        cx.land(work, |view, answer, cx| view.sealed(answer, cx))
            .detach();
        cx.notify();
    }

    fn sealed(&mut self, answer: Result<(), Error>, cx: &mut Context<Self>) {
        match (answer, &mut self.sealing.form) {
            (Ok(()), _) => {
                self.sealing.form = None;
                self.note = Some(Note::Committed(words::SEALED_DONE.into()));
            }
            (Err(refusal), Some(form)) => {
                form.sending = false;
                form.refused = Some(design::sentence(&refusal));
            }
            (Err(refusal), None) => self.note = Some(Note::Refused(design::sentence(&refusal))),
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
    Some(div().px_5().py_2().child(button).into_any_element())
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
    act: Option<(Act, String)>,
    delete: Option<(Act, &'static str)>,
}

impl Card {
    fn new(glyph: &'static str, title: impl Into<String>, caption: impl Into<String>) -> Self {
        Self {
            glyph,
            title: title.into(),
            caption: caption.into(),
            act: None,
            delete: None,
        }
    }

    fn acts(self, act: Act, label: &str) -> Self {
        Self {
            act: Some((act, label.to_owned())),
            ..self
        }
    }

    fn opens(self, newer: Option<&String>) -> Self {
        Self {
            act: newer.map(|path| (Act::Open(path.clone()), words::open_folder(name_of(path)))),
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

fn card(view: &Files, path: &str, seal: &Seal) -> Option<Card> {
    let newer = seal.newer.as_ref();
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
        .acts(Act::SetUp, words::SEALED_SET_UP_VERB),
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
        .acts(Act::BringUp, words::SEALED_ADD_VERB),
        Stands::Behind => Card::new(
            "user-minus",
            words::SEALED_BEHIND,
            words::SEALED_BEHIND_CAPTION,
        )
        .acts(Act::BringUp, words::SEALED_BEHIND_VERB),
        Stands::FolderKey if newer.is_none() && view.shared.lost() => Card::new(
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
        None if reads && writes && !seal.personal => Card::new("key-round", title, caption)
            .acts(Act::Beside(key.to_vec()), words::KEEP_AND_START),
        None => Card::new("key-round", title, caption),
    };
    match writes {
        true => card.deletes(Act::Close(key.to_vec()), delete),
        false => card,
    }
}

pub(crate) fn boxed(
    view: &Files,
    path: &str,
    cx: Cx,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    let seal = view.folder_at(path)?.sealed.as_ref()?;
    let card = card(view, path, seal)?;
    let busy = view.sealing.pressing || view.shared.starting();
    let button = |id: &'static str, act: Act, label: String| {
        let folder = seal.folder.clone();
        let press = cx.listener(move |view: &mut Files, _: &ClickEvent, _, cx| {
            view.act(&folder, act.clone(), cx);
        });
        design::button(id, label, ladder, theme, press).busy(busy)
    };
    let kind = match seal.stands {
        Stands::Open => design::Kind::Outline,
        _ => design::Kind::Primary,
    };
    let act = card
        .act
        .map(|(act, label)| button("files/sealed/act", act, label).kind(kind));
    let delete = card.delete.map(|(act, label)| {
        button("files/sealed/delete", act, label.to_owned())
            .kind(design::Kind::Danger)
            .small()
    });
    let title = div()
        .text_type(ladder.body)
        .font_weight(view::FontWeight::MEDIUM)
        .text_color(theme.foreground)
        .child(card.title);
    let caption = div()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(card.caption);
    let words = div()
        .flex_1()
        .min_w_0()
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
        .children(delete);
    let lead = design::icon(card.glyph, ladder.icon_row).text_color(theme.muted);
    Some(
        div()
            .id("files/sealed/stands")
            .w_full()
            .flex_none()
            .flex()
            .items_start()
            .gap(space::LG)
            .py(space::LG)
            .px(space::BLOCK)
            .border_b_1()
            .border_color(theme.border)
            .role(Aria::Status)
            .aria_live(view::accesskit::Live::Polite)
            .child(design::lead(lead))
            .child(words.child(acts))
            .into_any_element(),
    )
}

pub(crate) fn sheet(view: &Files, cx: Cx, ladder: &Ladder, theme: &Theme) -> Option<AnyElement> {
    let form = view.sealing.form.as_ref()?;
    let title = words::sealing_title(&form.path);
    let dismiss = cx.listener(|view: &mut Files, _: &(), _, cx| view.close_seal(cx));
    let body = div()
        .id("files/seal/body")
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(space::LG)
        .child(
            design::sheet_title("files/seal/head", title.clone(), ladder, theme)
                .child(design::quiet(words::SEALED_FOR_GOOD, theme)),
        );
    let picks: Vec<AnyElement> = match &view.sealing.holdings {
        Loadable::Ready(holdings) | Loadable::Reloading(holdings, _) => ROLES
            .iter()
            .map(|role| choices(form, *role, holdings, cx, ladder, theme))
            .collect(),
        Loadable::Failed(refusal) => {
            vec![design::quiet(design::sentence(refusal), theme).into_any_element()]
        }
        Loadable::Idle | Loadable::Loading(_) => {
            vec![
                design::waiting("files-policies-reading", words::READING_POLICIES, theme)
                    .into_any_element(),
            ]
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
    let layout = design::segmented(
        "files/seal/layout",
        words::SEARCH_RUNS_ON,
        ladder,
        theme,
        picked,
        layouts,
        cx.processor(|view: &mut Files, index: usize, _, cx| {
            if let Some(layout) = LAYOUTS.get(index) {
                view.pick_layout(layout.clone(), cx);
            }
        }),
    );
    let refused = form.refused.as_ref().map(|why| {
        div()
            .id("files/seal/refused")
            .text_color(theme.danger)
            .role(Aria::Alert)
            .child(why.clone())
    });
    let cancel = design::button(
        "files/seal/cancel",
        words::CANCEL,
        ladder,
        theme,
        cx.listener(|view: &mut Files, _: &ClickEvent, _, cx| view.close_seal(cx)),
    )
    .kind(design::Kind::Quiet);
    let seal = design::button(
        "files/seal/seal",
        words::SEAL_FOR_GOOD,
        ladder,
        theme,
        cx.listener(|view: &mut Files, _: &ClickEvent, _, cx| view.seal(cx)),
    )
    .kind(design::Kind::Primary)
    .enabled(form.ready().is_some() || form.sending)
    .busy(form.sending);
    Some(
        design::sheet("files/seal", title, ladder, theme)
            .on_dismiss(dismiss)
            .child(
                body.children(picks)
                    .child(layout)
                    .child(design::quiet(words::SEALED_EMPTY_ONLY, theme))
                    .children(refused)
                    .child(design::form_verbs(cancel, seal)),
            )
            .into_any_element(),
    )
}

fn choices(
    form: &SealForm,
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
        let chosen = form.picked(role) == Some(id);
        let pick = cx
            .listener(move |view: &mut Files, _: &ClickEvent, _, cx| view.pick_seal(role, id, cx));
        design::sheet_row(
            format!("files/seal/{slug}/{id}"),
            policy.name.clone(),
            ladder,
            theme,
            pick,
        )
        .icon(if chosen { "circle-check" } else { "circle" })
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
