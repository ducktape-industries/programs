//! The state Files keeps: where the reader is (a stack of pages), who reads,
//! and what each page read. Rows are the program's own types, worded only
//! where they are drawn (`words.rs`, `ui/`).
use std::collections::BTreeSet;
use std::sync::Arc;

use files_contract::client::named_snapshot;
use files_contract::paths::Roots;
use files_contract::{BlobId, Change, DiffEntry, EntryRow, NodeRow, Party, SnapshotRow};
use serde::{Deserialize, Serialize};
use view::Paged;
use view::accounts::Accounts;
use view::borsh_bytes;
use view::design::{Further, Pages};
use view::file_preview::{Preview, Shows};
use view::prelude::*;

use crate::code::Code;
use crate::finding::{Asked, Finding, asked_in};
use crate::menu::Menu;
use crate::write::Form;

pub const SHARED_PATH: &str = "/shared";
/// The whole tree.
pub const ROOT: &str = "/";

const HISTORY_VISIT: &str = "/history";
const BESIDE_VISIT: &str = "/beside";
const SNAPSHOT_VISIT: &str = "/snapshot/";
const FOUND_VISIT: &str = "/found";
const FOUND_EVERYWHERE_VISIT: &str = "/everywhere";

/// The glyphs (Lucide names) rows lead with where the model, not a node,
/// names what the row is.
pub const HOME_GLYPH: &str = "house";
pub const HISTORY_GLYPH: &str = "clock";
pub const SNAPSHOT_GLYPH: &str = "git-commit-horizontal";

/// The glyph an entry's row leads with: a folder's, a link's, else what
/// its name says the file holds.
pub fn entry_glyph(entry: &EntryRow, seen: Seen) -> &'static str {
    match (&entry.node, seen) {
        (NodeRow::Dir { .. }, _) => "folder",
        (NodeRow::Symlink { .. }, Seen::LeadsNowhere) => "unlink",
        (NodeRow::Symlink { .. }, _) => "link",
        (NodeRow::File { .. }, _) => file_glyph(name_of(&entry.path)),
    }
}

/// The glyph a file's row leads with, by what its name says it holds.
pub fn file_glyph(name: &str) -> &'static str {
    match view::file_preview::of_name(name) {
        Preview::Picture => "image",
        Preview::Video => "circle-play",
        Preview::Text | Preview::Page | Preview::Spec | Preview::Schema => "file-text",
        Preview::Sound | Preview::File => "file",
    }
}

/// The places beside the reader's home, in the order both designs list
/// them; each opens its folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Shared,
    Everything,
}

impl Place {
    pub const ALL: [Place; 2] = [Place::Shared, Place::Everything];

    /// What its row is keyed by: `files/place/<key>`.
    pub fn key(self) -> &'static str {
        match self {
            Place::Shared => "shared",
            Place::Everything => "everything",
        }
    }

    pub fn path(self) -> &'static str {
        match self {
            Place::Shared => SHARED_PATH,
            Place::Everything => ROOT,
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            Place::Shared => "users",
            Place::Everything => "hard-drive",
        }
    }
}

/// One page of the browser. Both designs draw the same stack: a phone
/// shows its top alone with Back, a desktop window the top under its bar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Route {
    /// where to start: the reader's home, `/shared`, the whole tree, the
    /// newest snapshots
    Places,
    /// a folder's entries, by path
    Folder(String),
    /// one file, by path
    File(String),
    /// what a link or the window's history leads to, by path, not yet read to be a folder or a file
    Linked(String),
    /// every snapshot, newest first
    History,
    /// one snapshot, by its id, and what it changed
    Snapshot(#[serde(with = "borsh_bytes")] BlobId),
    /// what a name typed in the field found
    Found(Asked),
}

impl Route {
    /// The page an entry of a folder opens: a folder's, else a file's.
    pub fn of(entry: &EntryRow) -> Route {
        match entry.node {
            NodeRow::Dir { .. } => Route::Folder(entry.path.clone()),
            NodeRow::File { .. } | NodeRow::Symlink { .. } => Route::File(entry.path.clone()),
        }
    }

    pub(crate) fn path(&self) -> String {
        match self {
            Route::Folder(path) | Route::File(path) | Route::Linked(path) => path.clone(),
            Route::Places | Route::History | Route::Snapshot(_) | Route::Found(_) => String::new(),
        }
    }

    pub(crate) fn visit(&self, from_a_list: bool) -> String {
        match self {
            Route::Places => String::new(),
            Route::File(path) if from_a_list => format!("{BESIDE_VISIT}{path}"),
            Route::Folder(path) | Route::Linked(path) if path == ROOT => ROOT.to_owned(),
            Route::Folder(path) | Route::File(path) | Route::Linked(path) => {
                path.trim_start_matches('/').to_owned()
            }
            Route::History => HISTORY_VISIT.to_owned(),
            Route::Snapshot(id) => format!("{SNAPSHOT_VISIT}{}", abi::hex(id.digest())),
            Route::Found(asked) => {
                let visit = match asked.everywhere {
                    true => FOUND_EVERYWHERE_VISIT,
                    false => FOUND_VISIT,
                };
                let typed_on = asked.typed_on.visit(from_a_list);
                let ends = match &*asked.typed_on {
                    Route::Folder(path) if path != ROOT => "/",
                    _ => "",
                };
                format!("{visit}\n{}\n{typed_on}{ends}", asked.text)
            }
        }
    }

    pub(crate) fn visited(visit: &str) -> Option<Pages<Route>> {
        if let Some(path) = visit.strip_prefix(BESIDE_VISIT) {
            return Some(Route::beside_its_folder(path.to_owned()));
        }
        let mut pages = Pages::root(Route::Places);
        match visit {
            "" => {}
            ROOT => pages.push(Route::Folder(ROOT.to_owned())),
            HISTORY_VISIT => pages.push(Route::History),
            _ if visit.contains('\n') => {
                let (found, asked) = visit.split_once('\n')?;
                let everywhere = match found {
                    FOUND_VISIT => false,
                    FOUND_EVERYWHERE_VISIT => true,
                    _ => return None,
                };
                let (text, typed_on) = asked.split_once('\n')?;
                pages = Route::typed_on(typed_on);
                let asked = Asked {
                    typed_on: Box::new(pages.top().clone()),
                    everywhere,
                    text: text.to_owned(),
                };
                pages.push(Route::Found(asked));
            }
            _ => {
                let id = named_snapshot(visit.strip_prefix(SNAPSHOT_VISIT)?).ok()?;
                pages.push(Route::Snapshot(id));
            }
        }
        Some(pages)
    }

    fn typed_on(visit: &str) -> Pages<Route> {
        Route::visited(visit).unwrap_or_else(|| {
            let mut pages = Pages::root(Route::Places);
            pages.push(match visit.strip_suffix('/') {
                Some(folder) => Route::Folder(format!("/{folder}")),
                None => Route::File(format!("/{visit}")),
            });
            pages
        })
    }

    pub(crate) fn beside_its_folder(path: String) -> Pages<Route> {
        let mut pages = Pages::root(Route::Places);
        pages.push(Route::Folder(parent_of(&path).to_owned()));
        pages.push(Route::File(path));
        pages
    }

    pub(crate) fn lists(&self) -> Option<&str> {
        match self {
            Route::Folder(path) => Some(path),
            Route::File(path) => Some(parent_of(path)),
            Route::Linked(_)
            | Route::Places
            | Route::History
            | Route::Snapshot(_)
            | Route::Found(_) => None,
        }
    }

    pub(crate) fn after(&self, change: &Change) -> Option<Route> {
        let path = match self {
            Route::Folder(path) | Route::File(path) => path,
            Route::Found(asked) => {
                let folder = || Route::Folder(asked.typed_on.lists()?.to_owned()).after(change);
                let typed_on = Box::new(asked.typed_on.after(change).or_else(folder)?);
                return Some(Route::Found(Asked {
                    typed_on,
                    ..asked.clone()
                }));
            }
            Route::Linked(_) | Route::Places | Route::History | Route::Snapshot(_) => {
                return Some(self.clone());
            }
        };
        let path = match change {
            Change::Remove { path: gone } if files_sealed::inside(gone, path) => return None,
            Change::Move { from, to } if files_sealed::inside(from, path) => {
                format!("{to}{}", &path[from.len()..])
            }
            _ => return Some(self.clone()),
        };
        Some(match self {
            Route::File(_) => Route::File(path),
            _ => Route::Folder(path),
        })
    }

    pub(crate) fn in_the_open(&self, view: &Files) -> Route {
        let (Route::Folder(path) | Route::File(path) | Route::Linked(path)) = self else {
            return self.clone();
        };
        let clear = view.clear_to(path);
        match (clear == *path, clear == ROOT) {
            (true, _) => self.clone(),
            (false, true) => Route::Places,
            (false, false) => Route::Folder(clear),
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Reader {
    pub account: Option<u64>,
    pub folder: Reread<Option<String>>,
}

/// Why the reader has no home to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoHome<'a> {
    /// no account is here
    SignedOut,
    Asking,
    Unnamed,
    Refused(&'a Error),
}

impl Reader {
    pub fn home(&self) -> Result<String, NoHome<'_>> {
        if self.account.is_none() {
            return Err(NoHome::SignedOut);
        }
        match &*self.folder {
            Loadable::Ready(Some(home)) | Loadable::Reloading(Some(home), _) => Ok(home.clone()),
            Loadable::Ready(None) | Loadable::Reloading(None, _) => Err(NoHome::Unnamed),
            Loadable::Failed(refusal) => Err(NoHome::Refused(refusal)),
            Loadable::Idle | Loadable::Loading(_) => Err(NoHome::Asking),
        }
    }

    pub fn writes(&self, guard: &Guard) -> bool {
        self.account.is_some() && guard.admits.unwrap_or(true)
    }

    pub fn owns(&self, guard: &Guard) -> bool {
        self.account
            .is_some_and(|account| guard.owner == Some(Party::Account(account)))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Guard {
    pub at: Option<String>,
    pub admits: Option<bool>,
    pub owner: Option<Party>,
}

/// A folder as `files` lists it, and the commit it has stood so since: the base of a write here.
#[derive(Clone, PartialEq)]
pub struct Folder {
    pub path: String,
    pub base: Option<BlobId>,
    /// folders first, then files and links, each by name
    pub entries: Arc<Vec<EntryRow>>,
    pub pages: usize,
    pub goes_on: bool,
    /// who writes the folder itself; `None` for `/`, which no change names
    pub guard: Option<Guard>,
    pub sealed: Option<crate::sealing::Seal>,
    pub marks: Arc<Marks>,
}

/// What a row can say of its entry: a folder's count is known where names lie in the open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    InTheOpen,
    BelowASeal,
    Sealed,
    /// A link whose path holds nothing.
    LeadsNowhere,
}

/// What the rows of a listing in the open do not say themselves: which of its folders are sealed, and
/// which of its links lead nowhere.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    pub sealed: BTreeSet<String>,
    pub lead_nowhere: BTreeSet<String>,
}

impl Marks {
    pub fn seen(&self, path: &str) -> Seen {
        match (self.sealed.contains(path), self.lead_nowhere.contains(path)) {
            (true, _) => Seen::Sealed,
            (false, true) => Seen::LeadsNowhere,
            (false, false) => Seen::InTheOpen,
        }
    }
}

impl Folder {
    pub fn seen(&self, entry: &EntryRow) -> Seen {
        match self.sealed {
            Some(_) => Seen::BelowASeal,
            None => self.marks.seen(&entry.path),
        }
    }

    pub fn children(&self) -> Guard {
        self.guard.clone().unwrap_or_default()
    }

    pub fn shown(&self) -> &[EntryRow] {
        match self.sealed.as_ref().is_some_and(|seal| seal.shut()) {
            true => &[],
            false => &self.entries,
        }
    }

    pub fn drawn(&self) -> Folder {
        Folder {
            base: None,
            ..self.clone()
        }
    }
}

/// How much of a file is read to show it, and the most a file may hold
/// for its text to be edited here: an edit writes the whole file back.
pub const PREVIEW: u64 = 64 * 1024;

/// One file as `files` answers it, and the commit it has stood so since, which the page tells and a
/// write here is based on.
#[derive(Clone, PartialEq)]
pub struct Opened {
    pub path: String,
    pub changed: Option<SnapshotRow>,
    pub entry: Option<EntryRow>,
    /// its first [`PREVIEW`] bytes (its object's chunks); a link's are its target
    pub bytes: Vec<u8>,
    /// `bytes` is the whole file
    pub whole: bool,
    pub drawn: Option<Drawn>,
    /// who writes it
    pub guard: Option<Guard>,
    // a markdown file's text as its blocks, read once as it lands. Never
    // kept: a restored view reads the file again
    pub doc: Option<Arc<Vec<markdown::Block>>>,
    pub chunks: Option<Vec<[u8; 32]>>,
    pub sealed: Option<crate::sealing::Seal>,
    /// the zip it lies in, which is all that files knows of it: nobody writes or downloads it alone
    pub zip: Option<String>,
}

/// What a file is drawn as from all its bytes, read once for each content it holds.
#[derive(Clone, PartialEq)]
pub enum Drawn {
    /// a picture the host decodes
    Picture(Arc<Image>),
    /// a `.schema` record drawn as its shapes
    Schema(Arc<schema_view::Record>),
    /// what a page is written as, read once its code is asked for
    Code(Arc<Code>),
}

impl Drawn {
    pub fn wants_all(path: &str, first: &[u8], whole: bool, shows: Shows, code: bool) -> bool {
        match view::file_preview::of_bytes(name_of(path), first, whole, shows) {
            Preview::Picture | Preview::Schema => true,
            Preview::Page => code,
            _ => false,
        }
    }

    pub fn of(path: &str, all: Vec<u8>, shows: Shows) -> Option<Drawn> {
        match view::file_preview::of_bytes(name_of(path), &all, true, shows) {
            Preview::Picture => {
                let format = view::file_preview::drawn_format(&all, shows)?;
                Some(Drawn::Picture(Arc::new(Image::from_bytes(format, all))))
            }
            Preview::Schema => {
                let record = schema_view::Record::read(&all)?;
                Some(Drawn::Schema(Arc::new(record)))
            }
            Preview::Page => {
                let code = String::from_utf8(all).ok()?;
                Some(Drawn::Code(Arc::new(Code::of(code))))
            }
            _ => None,
        }
    }

    pub fn kept_for(kept: Option<(BlobId, Drawn)>, content: &BlobId) -> Option<Drawn> {
        kept.filter(|(was, _)| was == content)
            .map(|(_, drawn)| drawn)
    }
}

impl Opened {
    pub fn base(&self) -> Option<BlobId> {
        self.changed.as_ref().map(|commit| commit.id)
    }

    pub fn read_doc(&mut self) {
        self.doc = self.parsed();
    }

    pub fn picture(&self) -> Option<&Arc<Image>> {
        match &self.drawn {
            Some(Drawn::Picture(picture)) => Some(picture),
            _ => None,
        }
    }

    pub fn schema(&self) -> Option<&schema_view::Record> {
        match &self.drawn {
            Some(Drawn::Schema(record)) => Some(record),
            _ => None,
        }
    }

    // Its text as markdown's blocks, when its name says it is markdown
    // (`.md`, `.markdown`) and it reads as text.
    fn parsed(&self) -> Option<Arc<Vec<markdown::Block>>> {
        let name = name_of(&self.path).to_ascii_lowercase();
        let named = name.ends_with(".md") || name.ends_with(".markdown");
        let text = self.text().filter(|_| named)?;
        Some(Arc::new(markdown::parse(text)))
    }

    /// What is at the path, while it is a file or a link: a folder made at
    /// the path since the page opened is not a file to show.
    pub fn file(&self) -> Option<&EntryRow> {
        self.entry
            .as_ref()
            .filter(|entry| !matches!(entry.node, NodeRow::Dir { .. }))
    }

    pub fn kept_drawn(&self) -> Option<(BlobId, Drawn)> {
        self.content().zip(self.drawn.clone())
    }

    pub fn holds(&self, shows: Shows) -> Preview {
        view::file_preview::of_bytes(name_of(&self.path), &self.bytes, self.whole, shows)
    }

    pub fn content(&self) -> Option<BlobId> {
        match self.file().map(|entry| &entry.node) {
            Some(NodeRow::File { file, .. }) => Some(*file),
            _ => None,
        }
    }

    /// The bytes as text, when they are UTF-8; a read cut inside a
    /// character's bytes still is, up to that character. A page's code, once
    /// read, is all of it.
    pub fn text(&self) -> Option<&str> {
        match &self.drawn {
            Some(Drawn::Code(code)) => Some(code.text()),
            _ => view::file_preview::text(&self.bytes, self.whole),
        }
    }

    pub fn text_is_cut(&self) -> bool {
        !(self.whole | matches!(self.drawn, Some(Drawn::Code(_))))
    }

    /// The file's size as its tree records it; a link's, the length of
    /// what it points to.
    pub fn size(&self) -> u64 {
        match self.entry.as_ref().map(|entry| &entry.node) {
            Some(NodeRow::File { size, .. }) => *size,
            _ => self.bytes.len() as u64,
        }
    }

    /// Whether its text can be edited here: a file, read whole, as text.
    pub fn editable(&self) -> bool {
        let file = matches!(
            self.file().map(|entry| &entry.node),
            Some(NodeRow::File { .. })
        );
        file && self.whole && self.text().is_some()
    }
}

pub const HISTORY_PAGE: u64 = 100;
pub const FOLDER_PAGE: u64 = 100;

/// One snapshot, and what it changed against its parent (`Diff`).
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    /// the snapshot asked for
    #[serde(with = "borsh_bytes")]
    pub id: BlobId,
    /// its row; `None`: files names no such snapshot
    #[serde(with = "borsh_bytes")]
    pub row: Option<SnapshotRow>,
    /// what it changed; empty for the first, whose whole tree is new
    #[serde(with = "borsh_bytes")]
    pub changes: Vec<DiffEntry>,
}

/// The line over the page: what the last press did, which passes, or, with no
/// form open to show it in, why it did not land, which stands. Worded when drawn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Note {
    /// the commit landed: its message
    Committed(String),
    /// a write that did not land, in every view's words
    /// (`design::failure`)
    Refused(String),
    /// what a form was to delete was deleted before it: its path
    GoneAlready(String),
    /// the host saved the open file: its name
    Saved(String),
    /// a link to what the menu was opened on is on the clipboard
    LinkCopied,
}

/// What is open over the page.
pub enum Sheet {
    /// the page's Download and writes as a list: a phone has no room for their
    /// buttons (a desktop draws them on the page and never opens this)
    Actions,
    /// a right press on a row or the room around it, or a finger held on a row
    Menu(Menu),
    /// one write being filled in
    Write(Entity<Form>),
}

#[derive(Serialize, Deserialize)]
struct Kept {
    pages: Pages<Route>,
    reader: Reader,
    snapshot: Loadable<Snapshot>,
    chain: String,
}

#[derive(Serialize)]
struct Keeps<'a> {
    pages: Pages<Route>,
    reader: &'a Reader,
    snapshot: &'a Loadable<Snapshot>,
    chain: &'a String,
}

impl Serialize for Files {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let keeps = Keeps {
            pages: self.pages_in_the_open(),
            reader: &self.reader,
            snapshot: &self.snapshot,
            chain: &self.chain,
        };
        keeps.serialize(serializer)
    }
}

impl From<Kept> for Files {
    fn from(kept: Kept) -> Self {
        Self {
            pages: kept.pages,
            reader: kept.reader,
            snapshot: kept.snapshot,
            chain: kept.chain,
            ..Self::default()
        }
    }
}

#[derive(Deserialize)]
#[serde(from = "Kept")]
pub struct Files {
    pub(crate) pages: Pages<Route>,
    pub(crate) left: Option<Left>,
    pub(crate) reader: Reader,
    pub(crate) folder: Reread<Folder>,
    pub(crate) listed: (String, usize),
    pub(crate) file: Reread<Opened>,
    pub(crate) history: Option<Paged<SnapshotRow, Files>>,
    pub(crate) snapshot: Loadable<Snapshot>,
    pub(crate) changes_shown: usize,
    pub(crate) accounts: Accounts,
    pub(crate) roots: Reread<Roots>,
    pub(crate) chain: String,
    pub(crate) note: Option<Note>,
    pub(crate) answers: design::Answers,
    pub(crate) saving: BTreeSet<String>,
    pub(crate) out: crate::out::Out,
    pub(crate) deleting: crate::sealing::Deleting,
    pub(crate) sheet: Option<Sheet>,
    pub(crate) come_back: Vec<view::Entity<crate::write::Form>>,
    pub(crate) whose: view::Whose,
    pub(crate) opening: Option<crate::actions::Opening>,
    pub(crate) list_width: Option<f32>,
    pub(crate) list_scroll: view::ScrollHandle,
    pub(crate) page_scroll: view::ScrollHandle,
    pub(crate) picture: crate::picture::Zoomed,
    pub(crate) picking: bool,
    pub(crate) folder_policy: policy_view::Held,
    pub(crate) file_policy: policy_view::Held,
    pub(crate) source: Option<String>,
    pub(crate) code_rows: view::ListState,
    pub(crate) visits: view::Visits,
    pub(crate) sealing: Option<Entity<crate::sealing::Sealing>>,
    pub(crate) seal_form: Option<Entity<crate::sealing::SealForm>>,
    pub(crate) searching: Option<Entity<crate::searching::Searching>>,
    pub(crate) finding: Finding,
    pub(crate) shows: Shows,
    pub(crate) video: crate::video::Video,
    pub(crate) labels: view::labels::Labels,
    pub(crate) shared: files_sealed::settings::Shared,
    pub(crate) links: shareable_view::OpenLinks,
    pub(crate) folder_held: bool,
    pub(crate) fences: fence_view::Fences,
    pub(crate) schema_folds: schema_view::Folds,
    pub(crate) keys: crate::keys::Keys,
    pub(crate) aloud: crate::aloud::Aloud,
    /// Whether a link's card frames it.
    pub(crate) in_a_card: bool,
    pub(crate) framing_heard: bool,
    pub(crate) card: view::CardOpens,
}

impl Default for Files {
    fn default() -> Self {
        Self {
            pages: Pages::root(Route::Places),
            left: None,
            reader: Reader::default(),
            folder: Reread::default(),
            listed: (String::new(), 1),
            file: Reread::default(),
            history: None,
            snapshot: Loadable::Idle,
            changes_shown: FOLDER_PAGE as usize,
            accounts: Accounts::default(),
            roots: Reread::default(),
            chain: String::new(),
            note: None,
            answers: Default::default(),
            saving: BTreeSet::new(),
            out: Default::default(),
            deleting: Default::default(),
            sheet: None,
            come_back: Vec::new(),
            whose: Default::default(),
            opening: None,
            list_width: None,
            list_scroll: Default::default(),
            page_scroll: Default::default(),
            picture: Default::default(),
            picking: false,
            folder_policy: Default::default(),
            file_policy: Default::default(),
            source: None,
            code_rows: Default::default(),
            visits: Default::default(),
            sealing: None,
            seal_form: None,
            searching: None,
            finding: Finding::default(),
            shows: Shows::default(),
            video: Default::default(),
            labels: Default::default(),
            shared: Default::default(),
            links: Default::default(),
            folder_held: false,
            fences: Default::default(),
            schema_folds: Default::default(),
            keys: Default::default(),
            aloud: Default::default(),
            in_a_card: false,
            framing_heard: false,
            card: Default::default(),
        }
    }
}

/// The pages as they stood when the reader left the top one, with the folder and the file they draw
/// once those are read for another: they stay on the screen until the folder of the page gone to is read.
pub(crate) struct Left {
    pub(crate) pages: Pages<Route>,
    pub(crate) note: Option<Note>,
    pub(crate) goes_back: bool,
    pub(crate) folder: Option<Reread<Folder>>,
    pub(crate) file: Option<Reread<Opened>>,
}

impl Files {
    fn pages_in_the_open(&self) -> Pages<Route> {
        let mut kept = Pages::root(self.pages.first().in_the_open(self));
        for page in self.pages.iter().skip(1) {
            let page = page.in_the_open(self);
            if *kept.top() != page {
                kept.push(page);
            }
        }
        kept
    }

    pub(crate) fn on_screen(&self) -> &Pages<Route> {
        self.left.as_ref().map_or(&self.pages, |left| &left.pages)
    }

    pub(crate) fn page(&self) -> &Route {
        self.on_screen().top()
    }

    pub(crate) fn is_from_a_list(&self) -> bool {
        let pages: Vec<&Route> = self.on_screen().iter().collect();
        let to_the_file = match pages.as_slice() {
            [typed_on @ .., Route::Found(_)] => typed_on,
            pages => pages,
        };
        matches!(
            to_the_file,
            [.., Route::Folder(_) | Route::Found(_), Route::File(_)]
        )
    }

    pub(crate) fn shows_source(&self, path: &str) -> bool {
        self.source.as_deref() == Some(path)
    }

    pub(crate) fn show_source(&mut self, path: &str, source: bool) {
        self.source = source.then(|| path.to_owned());
        self.code_rows = view::ListState::default();
    }

    /// The code of a page read whole, while it shows.
    pub(crate) fn code_shown<'a>(&self, file: &'a Opened) -> Option<&'a Arc<Code>> {
        match &file.drawn {
            Some(Drawn::Code(code)) if self.shows_source(&file.path) => Some(code),
            _ => None,
        }
    }

    /// Where the code that shows stands, drawn in so many rows: a page written again while it is read
    /// keeps its reader's place.
    pub(crate) fn code_rows(&self, count: usize) -> view::ListState {
        let held = self.code_rows.item_count();
        let kept = held.min(count);
        if held != count {
            self.code_rows.splice(kept..held, count - kept);
        }
        self.code_rows.clone()
    }

    /// Whether it is a page the host draws: a file, not a link that reaches none, and one in no sealed
    /// folder, which the host reads as ciphertext.
    pub(crate) fn is_a_page(&self, file: &Opened) -> bool {
        let is_read_by_the_host = file.content().is_some() && file.sealed.is_none();
        is_read_by_the_host && file.holds(self.shows) == Preview::Page
    }

    pub(crate) fn page_link(&self, file: &Opened) -> Option<String> {
        let drawn = self.is_a_page(file) && !self.shows_source(&file.path);
        drawn
            .then(|| crate::actions::link(&self.chain, &file.path))
            .flatten()
    }

    pub(crate) fn drawn_screen<'a>(&self, file: &'a Opened) -> Option<&'a str> {
        let drawn = file.holds(self.shows) == Preview::Spec && !self.shows_source(&file.path);
        file.text().filter(|_| drawn)
    }

    pub(crate) fn drawn_schema<'a>(&self, file: &'a Opened) -> Option<&'a schema_view::Record> {
        let drawn = !self.shows_source(&file.path);
        file.schema().filter(|_| drawn)
    }

    pub(crate) fn drawn_beside_its_source(&self, file: &Opened) -> bool {
        let drawn = match file.holds(self.shows) {
            Preview::Page => self.is_a_page(file),
            Preview::Picture | Preview::Spec => true,
            Preview::Schema => file.schema().is_some(),
            _ => false,
        };
        drawn && file.text().is_some()
    }

    pub(crate) fn is_root(&self, path: &str) -> bool {
        self.roots
            .ready()
            .is_none_or(|roots| roots.is_namespace_root(&segments_of(path)))
    }

    pub(crate) fn holds_roots(&self, folder: &Folder) -> bool {
        self.roots
            .ready()
            .is_none_or(|roots| roots.holds_namespace_roots(&segments_of(&folder.path)))
    }

    pub(crate) fn folder_shown(&self) -> &Reread<Folder> {
        let aside = self.left.as_ref().and_then(|left| left.folder.as_ref());
        aside.unwrap_or(&self.folder)
    }

    pub(crate) fn file_shown(&self) -> &Reread<Opened> {
        let aside = self.left.as_ref().and_then(|left| left.file.as_ref());
        aside.unwrap_or(&self.file)
    }

    pub(crate) fn folder_at(&self, path: &str) -> Option<&Folder> {
        let shown = self.folder_shown().ready();
        shown.filter(|folder| folder.path == path)
    }

    pub(crate) fn rows_of<'a>(&self, folder: &'a Folder) -> (&'a [EntryRow], bool) {
        let all = folder.shown();
        let rows = first_of(all, self.pages_of(folder) * FOLDER_PAGE as usize);
        let goes_on = folder.goes_on | (rows.len() < all.len());
        (rows, goes_on & !all.is_empty())
    }

    fn pages_of(&self, folder: &Folder) -> usize {
        match self.listed.0 == folder.path {
            true => self.listed.1,
            false => folder.pages,
        }
    }

    pub(crate) fn awaits_rows(&self, folder: &Folder) -> bool {
        folder.goes_on & (folder.pages < self.pages_of(folder))
    }

    pub(crate) fn further_in(&self, folder: &Folder) -> Further<'_> {
        let (_, goes_on) = self.rows_of(folder);
        let awaits = self.awaits_rows(folder);
        let shown = self.folder_shown();
        let refused = shown.refused().filter(|_| awaits);
        let is_reading = matches!(**shown, Loadable::Reloading(..)) & refused.is_none();
        Further::of(goes_on, awaits & is_reading, refused)
    }

    pub(crate) fn stale_folder(&self, folder: &Folder) -> Option<&Error> {
        let refused = self.folder_shown().refused();
        refused.filter(|_| !self.awaits_rows(folder))
    }

    pub(crate) fn changes_of<'a>(&self, snapshot: &'a Snapshot) -> (&'a [DiffEntry], bool) {
        let rows = first_of(&snapshot.changes, self.changes_shown);
        (rows, rows.len() < snapshot.changes.len())
    }

    pub(crate) fn file_at(&self, path: &str) -> Option<&Opened> {
        self.file_shown().ready().filter(|file| file.path == path)
    }

    pub(crate) fn entry_at(&self, path: &str) -> Option<&EntryRow> {
        let folder = self.folder_at(parent_of(path));
        let listed = folder.and_then(|folder| folder.entries.iter().find(|row| row.path == path));
        listed.or_else(|| {
            let opened = self.file_at(path).and_then(|file| file.entry.as_ref());
            let opened = opened.filter(|row| row.path == path);
            opened.or_else(|| self.hit_at(path))
        })
    }

    pub(crate) fn hit_at(&self, path: &str) -> Option<&EntryRow> {
        asked_in(self.on_screen())?;
        self.finding.hit(path)
    }

    pub(crate) fn snapshot_at(&self, id: BlobId) -> Option<&Snapshot> {
        self.snapshot.ready().filter(|snapshot| snapshot.id == id)
    }

    pub(crate) fn sheet_shown(&self) -> Option<&Sheet> {
        match &self.sheet {
            Some(Sheet::Actions) if self.offers_nothing(&self.page().path()) => None,
            Some(Sheet::Menu(menu)) if self.items(&menu.on).is_empty() => None,
            sheet => sheet.as_ref(),
        }
    }

    pub(crate) fn offers_nothing(&self, path: &str) -> bool {
        let offers_a_write = !self.offered(path).is_empty();
        !offers_a_write && self.file_to_save(path).is_none() && !self.opens_outside(path)
    }

    pub(crate) fn form(&self) -> Option<&Entity<Form>> {
        match &self.sheet {
            Some(Sheet::Write(form)) => Some(form),
            _ => None,
        }
    }
}

fn first_of<T>(rows: &[T], most: usize) -> &[T] {
    &rows[..rows.len().min(most)]
}

/// A path's last segment: a folder's or a file's name; `/` for the root.
pub fn name_of(path: &str) -> &str {
    match path.rsplit_once('/') {
        Some((_, "")) | None => ROOT,
        Some((_, name)) => name,
    }
}

/// The folder a path is in; `/` for the root's own entries.
pub fn parent_of(path: &str) -> &str {
    match path.rsplit_once('/') {
        Some(("", _)) | None => ROOT,
        Some((folder, _)) => folder,
    }
}

/// `name` inside `folder`.
pub fn child_of(folder: &str, name: &str) -> String {
    match folder {
        ROOT => format!("/{name}"),
        folder => format!("{folder}/{name}"),
    }
}

pub fn segments_of(path: &str) -> Vec<String> {
    path.split('/')
        .filter(|segment| !segment.is_empty())
        .map(str::to_owned)
        .collect()
}
