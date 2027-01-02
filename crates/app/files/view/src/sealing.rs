//! Sealed folders in Files: what a folder's page knows of its seal (`Seal`), the reads and
//! writes below one, made through this device's member (`sealed`) under clear names that never
//! leave it. The presses are parts of their own, each saying how it ended: `Sealing` (`Pressed`),
//! which sets the device up, adds waiting devices, and closes a folder nothing opens or starts one
//! beside it, and `SealForm` (`Sealed`), the sheet that seals a folder.
use std::sync::Arc;

use files_contract::{BlobId, Change, EntryRow, Layout, NodeRow, SnapshotRow};
pub use files_sealed::Stands;
use files_sealed::settings::{Abreast, Shared, Start};
use files_sealed::{Below, Unwritten, below, split, up_to_date};
use ownership_role::{Party, PolicyId};
use policy_view::Holdings;
use view::design::{Ladder, space};
use view::file_preview::Shows;
use view::prelude::Role as Aria;
use view::prelude::*;
use view::{Div, Ended, Stateful, Whose};

use crate::out::Sent;
use crate::queries::Shown;
use crate::sealed::{self, Named, Protection, Source};
use crate::searching::Searching;
use crate::standing::{self, Held, Names, Went};
use crate::state::{Drawn, Note, PREVIEW, Place, ROOT, Route, name_of, parent_of};
use crate::write::Write;
use crate::{Cx, Files, words};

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

pub(crate) type Device = files_sealed::Reader<Host>;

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
        let chosen = match role {
            Role::Read => self.read,
            Role::Recover => self.recover,
            Role::Audit => self.audit,
        };
        chosen.or_else(|| self.only_one_there())
    }

    fn only_one_there(&self) -> Option<PolicyId> {
        let mut live = self.holdings.ready()?.live();
        let first = live.next()?.id;
        live.next().is_none().then_some(first)
    }

    pub(crate) fn ready(&self) -> Option<(u64, u64, u64)> {
        let [read, recover, audit] = ROLES.map(|role| self.picked(role));
        Some((read?, recover?, audit?)).filter(|_| !self.sending)
    }
}

fn shown(path: &str, named: &Named) -> EntryRow {
    let node = match &named.entry.node {
        NodeRow::File { file, size, exec } => NodeRow::File {
            file: *file,
            size: sealed::segments::plain_size(*size).unwrap_or_default(),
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
    let below = below(sealed.folder(), path).unwrap_or_default();
    let base = crate::queries::base(host, &writing.path(&below)?).await?;
    let named = writing.list(host, &below).await?;
    let mut entries: Vec<EntryRow> = named.iter().map(|named| shown(path, named)).collect();
    entries.sort_by_key(|entry| !matches!(entry.node, NodeRow::Dir { .. }));
    let stands = sealed.stands(host).await?;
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
    if split(sealed.folder(), path).is_none() {
        return Ok(shut());
    }
    let ready = sealed.prepare(host, device).await?;
    let Ok(writing) = ready.open(host).await? else {
        return Ok(shut());
    };
    Ok(match writing.entry(host, path).await? {
        Some(found) => At::Entry(shown(parent_of(path), &found)),
        None => At::Nothing,
    })
}

pub(crate) type Found = (Option<SnapshotRow>, EntryRow, Vec<u8>, bool, Option<Drawn>);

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
    let changed = crate::queries::last_change(host, &stored).await?;
    let Some(found) = writing.entry(host, path).await? else {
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
    Ok(Some((changed, entry, bytes, whole, drawn)))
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
            Went::Held(Held::Moved(say!(who_may_read_this_folder)))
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
    let device = device.ok_or_else(|| Error::new("wrong_state", say!(set_this_device_up_for)))?;
    let sealed = up_to_date(host, &device, folder)
        .await?
        .ok_or_else(|| Error::new("wrong_state", say!(this_folder_is_in_no)))?;
    let ready = sealed.prepare(host, Some(&device)).await?;
    let writing = ready
        .open(host)
        .await?
        .map_err(|_| Error::new("wrong_state", say!(waiting_for_reader_to_add)))?;
    let public = match sealed {
        Protection::Group(_) => message.as_str(),
        Protection::Personal(_) | Protection::Earlier(..) | Protection::Account(..) => {
            files_sealed::SEALED_MESSAGE
        }
    };
    let clear: Vec<Change> = changes.iter().map(|(change, _)| change.clone()).collect();
    let send = async |base| {
        let sealed_changes = writing.sealed(host, clear_below(changes)?).await;
        let sealed_changes = sealed_changes.map_err(unwritten)?;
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

fn clear_below(changes: Vec<(Change, Option<Source>)>) -> Result<Vec<Below<Source>>, Error> {
    let below = |(change, source): (Change, Option<Source>)| match change {
        Change::Put { path, .. } => {
            let plain =
                source.ok_or_else(|| Error::new("invalid", say!(sealed_file_was_sent_with)))?;
            Ok(Below::Put { path, plain })
        }
        Change::Mkdir { path } => Ok(Below::Mkdir { path }),
        Change::Remove { path } => Ok(Below::Remove { path }),
        Change::Move { from, to } => Ok(Below::Move { from, to }),
        Change::Symlink { .. } | Change::SetOwnership { .. } => {
            Err(Error::new("invalid", say!(sealed_folder_holds_no_links)))
        }
    };
    changes.into_iter().map(below).collect()
}

fn unwritten(why: Unwritten) -> Error {
    match why {
        Unwritten::NotBelow => Error::new("invalid", say!(write_below_sealed_folder_not)),
        Unwritten::Gone(path) => Error::new("not_found", say!(path_is_not_there_any, path)),
        Unwritten::Refused(refusal) => refusal,
    }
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
        self.as_shown(path).clear
    }

    /// How the places, the folder and the file on the screen show `path`, which a read of it goes by.
    pub(crate) fn as_shown(&self, path: &str) -> Shown {
        let folder = self.folder_shown().ready();
        let file = self.file_shown().ready();
        let seals = [
            folder.and_then(|folder| folder.sealed.as_ref()),
            file.and_then(|file| file.sealed.as_ref()),
        ];
        let over = seals.into_iter().flatten().map(|seal| &seal.folder);
        if let Some(seal) = over.into_iter().find(|seal| sealed::inside(seal, path)) {
            return Shown {
                clear: seal.clone(),
                unsealed: false,
            };
        }
        let open = folder.filter(|folder| folder.sealed.is_none());
        let leads_to_it = open.is_some_and(|folder| sealed::inside(path, &folder.path));
        let is_in_it = open.is_some_and(|folder| parent_of(path) == folder.path);
        let has_a_row = open.is_some_and(|folder| {
            let mut rows = folder.entries.iter();
            rows.any(|row| row.path == path)
        });
        let has_a_sealed_row = open.is_some_and(|folder| folder.marks.sealed.contains(path));
        let is_a_place = self.is_a_place(path);
        let clear = match leads_to_it || is_in_it || is_a_place {
            true => path,
            false => ROOT,
        };
        Shown {
            clear: clear.to_owned(),
            unsealed: (leads_to_it || has_a_row || is_a_place) && !has_a_sealed_row,
        }
    }

    /// A place's name is in this code or came from files (`queries::home`), so no question gives it away.
    fn is_a_place(&self, path: &str) -> bool {
        let is_home = self.reader.home().is_ok_and(|home| home == path);
        is_home || Place::ALL.iter().any(|place| place.path() == path)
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
                self.did(Note::Committed(say!(sealed_folder).into()), cx);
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
    let button = design::button("files/seal/begin", say!(seal_folder), ladder, theme, press)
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

pub(crate) fn folder_readers(
    folder: &crate::state::Folder,
    k: &crate::Kit,
) -> Option<Stateful<Div>> {
    let seal = folder.sealed.as_ref()?;
    Some(badge(
        "files/sealed",
        seal,
        say!(only_you_can_read_files),
        k,
    ))
}

pub(crate) fn file_readers(file: &crate::state::Opened, k: &crate::Kit) -> Option<Stateful<Div>> {
    file.file()?;
    let seal = file.sealed.as_ref()?;
    Some(badge(
        "files/file-sealed",
        seal,
        say!(only_you_can_read_this_file),
        k,
    ))
}

fn badge(id: &'static str, seal: &Seal, personal: &'static str, k: &crate::Kit) -> Stateful<Div> {
    let who = match (seal.shut(), seal.personal) {
        (true, _) => None,
        (false, true) => Some(personal),
        (false, false) => Some(say!(read_or_recovery_access)),
    };
    let sealed = say!(sealed);
    let said = design::heard(std::iter::once(sealed.to_owned()).chain(who.map(str::to_owned)));
    let tag = design::badge(
        format!("{id}/badge"),
        sealed,
        &k.ladder,
        k.theme.accent,
        k.theme.accent_soft,
    );
    div()
        .id(id)
        .px(space::BLOCK)
        .pt(space::SM)
        .flex()
        .items_center()
        .gap(space::SM)
        .role(Aria::Group)
        .aria_label(said)
        .child(tag.flex_none())
        .children(who.map(|text| design::quiet(text, &k.theme).flex_1().min_w_0()))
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
            Card::new("folder-open", started, say!(both_folders_open_now_each)).opens(newer)
        }
        Stands::Unpublished => Card::new(
            "smartphone",
            say!(this_device_cant_open_sealed),
            say!(set_it_up_once_your),
        )
        .acts(Act::Press(Press::SetUp), say!(set_up_this_device)),
        Stands::Waiting => waiting_card(
            say!(waiting_for_reader_to_add),
            say!(once_another_readers_device_opens),
            say!(once_another_readers_device_opens_this),
            newer,
        ),
        Stands::Adding(readers) => Card::new(
            "user-plus",
            words::sealed_adding(*readers),
            say!(nothing_new_is_written_here),
        )
        .acts(Act::Press(Press::BringUp), say!(add_them)),
        Stands::Behind => Card::new(
            "user-minus",
            say!(reader_or_device_left),
            say!(their_keys_are_taken_out),
        )
        .acts(Act::Press(Press::BringUp), say!(update_readers)),
        Stands::FolderKey if no_device_opens_it => Card::new(
            "key-round",
            say!(none_of_your_devices_can),
            say!(devices_that_held_their_key),
        )
        .acts(Act::Start(Start::Beside), say!(keep_files_start_new_folder))
        .deletes(Act::Start(Start::Over), say!(delete_them_and_start_again)),
        Stands::FolderKey => waiting_card(
            say!(waiting_for_folder_key),
            say!(open_ducktape_on_device_that),
            say!(open_ducktape_on_device_that_has),
            newer,
        ),
        Stands::Settings => Card::new(
            "lock",
            say!(app_keeps_your_settings_here),
            say!(they_are_sealed_for_your),
        ),
        Stands::Anothers => Card::new(
            "lock",
            say!(sealed_for_someones_own_devices),
            say!(only_person_who_keeps_this),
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
            say!(none_of_your_devices_can),
            say!(devices_that_held_their_key),
            say!(delete_these_files),
        ),
        false => (
            say!(no_readers_device_can_open),
            say!(devices_that_held_its_key),
            say!(delete_this_folder),
        ),
    };
    let writes = view.closes(path);
    let card = match &seal.newer {
        Some(newer) => {
            let started = words::kept_beside(name_of(newer));
            Card::new("key-round", started, say!(these_files_stay_here_locked)).opens(Some(newer))
        }
        None if reads && writes && !seal.personal => Card::new("key-round", title, caption).acts(
            Act::Press(Press::Beside(key.to_vec())),
            say!(keep_files_start_new_folder),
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
        let folder = design::coming("files-key-reading", say!(reading_folder), ladder, theme);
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
        slide: say!(slide_to_delete),
        done: say!(deleting),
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
    let keep = design::button(KEEP, say!(cancel), ladder, theme, keep)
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
            .child(design::quiet(say!(for_good_from_now_on), theme)),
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
            let lists = design::coming(id, say!(reading_your_lists), ladder, theme).inset();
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
    let search_runs_on = design::section_head(
        "files/seal/layout/head",
        say!(search_runs_on),
        ladder,
        theme,
    );
    let pressed = shown.clone();
    let layout = design::segmented(
        "files/seal/layout",
        say!(search_runs_on),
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
        say!(cancel),
        ladder,
        theme,
        cx.listener(|view: &mut Files, _: &ClickEvent, _, cx| view.close_seal(cx)),
    )
    .kind(design::Kind::Quiet);
    let pressed = shown.clone();
    let seal = design::button(
        "files/seal/seal",
        say!(seal_for_good),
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
        .child(design::quiet(say!(readers_whose_devices_are_not), theme))
        .children(refused)
        .child(told)
        .child(design::form_verbs(cancel, seal));
    Some(
        design::sheet("files/seal", title, ladder, theme)
            .on_dismiss(dismiss)
            .child(body.children(picks).child(search_runs_on).child(foot))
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
