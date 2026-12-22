//! The state Files keeps: where the reader is (a stack of pages), who reads,
//! and what each page read. Rows are the program's own types, worded only
//! where they are drawn (`words.rs`, `ui/`).
use std::collections::BTreeMap;
use std::sync::Arc;

use files_contract::paths::Roots;
use files_contract::{BlobId, DiffEntry, EntryInfo, Node, Party, SnapshotRow};
use serde::{Deserialize, Serialize};
use view::borsh_bytes;
use view::design::Pages;
use view::file_preview::{Preview, Shows};
use view::prelude::*;

use crate::menu::Menu;
use crate::write::Form;

pub const SHARED_PATH: &str = "/shared";
/// The whole tree.
pub const ROOT: &str = "/";

/// The glyphs (Lucide names) rows lead with where the model, not a node,
/// names what the row is.
pub const HOME_GLYPH: &str = "house";
pub const HISTORY_GLYPH: &str = "clock";
pub const SNAPSHOT_GLYPH: &str = "git-commit-horizontal";

/// The glyph an entry's row leads with: a folder's, a link's, else what
/// its name says the file holds.
pub fn entry_glyph(entry: &EntryInfo) -> &'static str {
    match entry.node {
        Node::Dir { .. } => "folder",
        Node::Symlink { .. } => "link",
        Node::File { .. } => file_glyph(name_of(&entry.path)),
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
    /// every snapshot, newest first
    History,
    /// one snapshot, by its id, and what it changed
    Snapshot(#[serde(with = "borsh_bytes")] BlobId),
}

impl Route {
    /// The page an entry of a folder opens: a folder's, else a file's.
    pub fn of(entry: &EntryInfo) -> Route {
        match entry.node {
            Node::Dir { .. } => Route::Folder(entry.path.clone()),
            Node::File { .. } | Node::Symlink { .. } => Route::File(entry.path.clone()),
        }
    }

    pub(crate) fn path(&self) -> String {
        match self {
            Route::Folder(path) | Route::File(path) => path.clone(),
            Route::Places | Route::History | Route::Snapshot(_) => String::new(),
        }
    }

    pub(crate) fn in_the_open(&self, view: &Files) -> Route {
        let (Route::Folder(path) | Route::File(path)) = self else {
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

/// The home folder of the account named `name`.
pub fn home_of(name: &str) -> String {
    format!("/home/{name}")
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Reader {
    pub account: Option<u64>,
    pub name: Reread<Option<String>>,
}

/// Why the reader has no home to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoHome<'a> {
    /// no account is signed in
    SignedOut,
    Asking,
    Unnamed,
    Refused(&'a Error),
}

impl Reader {
    /// The reader's home, `/home/<their name>`, or why there is none.
    pub fn home(&self) -> Result<String, NoHome<'_>> {
        if self.account.is_none() {
            return Err(NoHome::SignedOut);
        }
        match &*self.name {
            Loadable::Ready(Some(name)) | Loadable::Reloading(Some(name), _) => Ok(home_of(name)),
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

/// A folder as `files` listed it at one snapshot.
#[derive(Clone, PartialEq)]
pub struct Folder {
    pub path: String,
    /// the snapshot it was read at; `None` before the first commit. A
    /// write made from this folder is based on it, so `files` refuses it
    /// as stale if what it touches moved since.
    pub snapshot: Option<BlobId>,
    /// folders first, then files and links, each by name
    pub entries: Vec<EntryInfo>,
    /// who writes the folder itself; `None` for `/`, which no change names
    pub guard: Option<Guard>,
    pub sealed: Option<crate::sealing::Seal>,
}

impl Folder {
    pub fn children(&self) -> Guard {
        self.guard.clone().unwrap_or_default()
    }
}

/// How much of a file is read to show it, and the most a file may hold
/// for its text to be edited here: an edit writes the whole file back.
pub const PREVIEW: u64 = 64 * 1024;

/// One file as `files` answered it at one snapshot.
#[derive(Clone, PartialEq)]
pub struct Opened {
    pub path: String,
    pub snapshot: Option<BlobId>,
    /// what is at the path (`Stat`); `None`: nothing any more. A folder
    /// made at the path since is not this page's: see [`Opened::file`].
    pub entry: Option<EntryInfo>,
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
}

/// What a file is drawn as from all its bytes, read once for each content it holds.
#[derive(Clone, PartialEq)]
pub enum Drawn {
    /// a picture the host decodes
    Picture(Arc<Image>),
    /// a `.schema` record drawn as its shapes
    Schema(Arc<schema_view::Record>),
}

impl Drawn {
    pub fn wants_all(path: &str, first: &[u8], whole: bool, shows: Shows) -> bool {
        let preview = view::file_preview::of_bytes(name_of(path), first, whole, shows);
        matches!(preview, Preview::Picture | Preview::Schema)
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
            _ => None,
        }
    }

    pub fn kept_for(kept: Option<(BlobId, Drawn)>, content: &BlobId) -> Option<Drawn> {
        kept.filter(|(was, _)| was == content)
            .map(|(_, drawn)| drawn)
    }
}

impl Opened {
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
    pub fn file(&self) -> Option<&EntryInfo> {
        self.entry
            .as_ref()
            .filter(|entry| !matches!(entry.node, Node::Dir { .. }))
    }

    pub fn kept_drawn(&self) -> Option<(BlobId, Drawn)> {
        self.content().zip(self.drawn.clone())
    }

    pub fn holds(&self, shows: Shows) -> Preview {
        view::file_preview::of_bytes(name_of(&self.path), &self.bytes, self.whole, shows)
    }

    pub fn content(&self) -> Option<BlobId> {
        match self.file().map(|entry| &entry.node) {
            Some(Node::File { file, .. }) => Some(*file),
            _ => None,
        }
    }

    /// The bytes as text, when they are UTF-8; a read cut inside a
    /// character's bytes still is, up to that character.
    pub fn text(&self) -> Option<&str> {
        view::file_preview::text(&self.bytes, self.whole)
    }

    /// The file's size as its tree records it; a link's, the length of
    /// what it points to.
    pub fn size(&self) -> u64 {
        match self.entry.as_ref().map(|entry| &entry.node) {
            Some(Node::File { size, .. }) => *size,
            _ => self.bytes.len() as u64,
        }
    }

    /// Whether its text can be edited here: a file, read whole, as text.
    pub fn editable(&self) -> bool {
        let file = matches!(
            self.file().map(|entry| &entry.node),
            Some(Node::File { .. })
        );
        file && self.whole && self.text().is_some()
    }
}

/// The newest snapshots.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct History {
    /// newest first, at most [`HISTORY_PAGE`]
    #[serde(with = "borsh_bytes")]
    pub snapshots: Vec<SnapshotRow>,
    /// the history holds older snapshots than these
    pub older: bool,
}

/// How many snapshots the history reads, newest first.
// ponytail: one page and no more. Page with `PageRequest::after` when histories outgrow it.
pub const HISTORY_PAGE: u64 = 100;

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

/// Every account's name, by number, as identity lists them: who made a
/// snapshot.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Names(pub BTreeMap<u64, String>);

impl Names {
    pub fn of(&self, account: u64) -> Option<&str> {
        self.0.get(&account).map(String::as_str)
    }
}

/// The line over the page: what the last write or copy did, or, with no
/// form open to show it in, why it did not land. Worded when drawn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Note {
    /// the commit landed: its message
    Committed(String),
    /// a link is on the clipboard
    Copied,
    /// a write that did not land, in every view's words
    /// (`design::failure`)
    Refused(String),
    /// the host saved the open file: its name
    Saved(String),
}

/// What is open over the page.
pub enum Sheet {
    /// the page's Save and writes as a list: a phone has no room for their
    /// buttons (a desktop draws them on the page and never opens this)
    Actions,
    /// a menu at the pointer, on a row or a folder's empty room: a
    /// desktop's right press (a phone never opens this)
    Menu(Menu),
    /// one write being filled in
    Write(Box<Form>),
}

#[derive(Serialize, Deserialize)]
struct Kept {
    pages: Pages<Route>,
    reader: Reader,
    history: Reread<History>,
    snapshot: Loadable<Snapshot>,
    names: Reread<Names>,
    chain: String,
}

#[derive(Serialize)]
struct Keeps<'a> {
    pages: Pages<Route>,
    reader: &'a Reader,
    history: &'a Reread<History>,
    snapshot: &'a Loadable<Snapshot>,
    names: &'a Reread<Names>,
    chain: &'a String,
}

impl Serialize for Files {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let keeps = Keeps {
            pages: self.pages_in_the_open(),
            reader: &self.reader,
            history: &self.history,
            snapshot: &self.snapshot,
            names: &self.names,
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
            history: kept.history,
            snapshot: kept.snapshot,
            names: kept.names,
            chain: kept.chain,
            ..Self::default()
        }
    }
}

#[derive(Deserialize)]
#[serde(from = "Kept")]
pub struct Files {
    pub(crate) pages: Pages<Route>,
    pub(crate) reader: Reader,
    pub(crate) folder: Reread<Folder>,
    pub(crate) file: Reread<Opened>,
    pub(crate) history: Reread<History>,
    pub(crate) snapshot: Loadable<Snapshot>,
    pub(crate) names: Reread<Names>,
    pub(crate) roots: Loadable<Roots>,
    pub(crate) chain: String,
    pub(crate) note: Option<Note>,
    pub(crate) sheet: Option<Sheet>,
    pub(crate) forms: u64,
    pub(crate) list_width: Option<f32>,
    pub(crate) picture_width: f32,
    pub(crate) picture_zoom: f32,
    pub(crate) picking: bool,
    pub(crate) path_policy: policy_view::Editing<Self>,
    pub(crate) source: Option<String>,
    pub(crate) showing: Option<String>,
    pub(crate) titled: Option<String>,
    pub(crate) visits: view::Visits,
    pub(crate) sealing: crate::sealing::Sealing,
    pub(crate) searching: crate::searching::Searching,
    pub(crate) host_draws_videos: bool,
    pub(crate) shows: Shows,
    pub(crate) watching: Option<crate::video::Watching>,
    pub(crate) edits_in: view::Running,
    pub(crate) watch_refused: Option<(BlobId, String)>,
    pub(crate) labels: view::labels::Labels,
    pub(crate) shared: files_sealed::settings::Shared,
    pub(crate) folder_held: bool,
    pub(crate) screens: json_render::Surfaces,
    pub(crate) screens_kept: Option<String>,
    pub(crate) schema_folds: schema_view::Folds,
}

fn picture_zoom() -> f32 {
    1.
}

impl Default for Files {
    fn default() -> Self {
        Self {
            pages: Pages::root(Route::Places),
            reader: Reader::default(),
            folder: Reread::default(),
            file: Reread::default(),
            history: Reread::default(),
            snapshot: Loadable::Idle,
            names: Reread::default(),
            roots: Loadable::Idle,
            chain: String::new(),
            note: None,
            sheet: None,
            forms: 0,
            list_width: None,
            picture_width: 0.,
            picture_zoom: picture_zoom(),
            picking: false,
            path_policy: policy_view::Editing::default(),
            source: None,
            showing: None,
            titled: None,
            visits: Default::default(),
            sealing: Default::default(),
            searching: Default::default(),
            host_draws_videos: false,
            shows: Shows::default(),
            watching: None,
            edits_in: Default::default(),
            watch_refused: None,
            labels: Default::default(),
            shared: Default::default(),
            folder_held: false,
            screens: Default::default(),
            screens_kept: None,
            schema_folds: Default::default(),
        }
    }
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

    pub(crate) fn page(&self) -> &Route {
        self.pages.top()
    }

    pub(crate) fn shows_source(&self, path: &str) -> bool {
        self.source.as_deref() == Some(path)
    }

    pub(crate) fn show_source(&mut self, path: &str, source: bool) {
        self.source = source.then(|| path.to_owned());
    }

    pub(crate) fn page_link(&self, file: &Opened) -> Option<String> {
        let drawn = file.sealed.is_none()
            && file.holds(self.shows) == Preview::Page
            && !self.shows_source(&file.path);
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
            Preview::Page => file.sealed.is_none(),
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

    pub(crate) fn folder_at(&self, path: &str) -> Option<&Folder> {
        self.folder.ready().filter(|folder| folder.path == path)
    }

    pub(crate) fn file_at(&self, path: &str) -> Option<&Opened> {
        self.file.ready().filter(|file| file.path == path)
    }

    pub(crate) fn snapshot_at(&self, id: BlobId) -> Option<&Snapshot> {
        self.snapshot.ready().filter(|snapshot| snapshot.id == id)
    }

    pub(crate) fn sheet_shown(&self) -> Option<&Sheet> {
        match &self.sheet {
            Some(Sheet::Actions) if self.page_offers_nothing() => None,
            Some(Sheet::Menu(menu)) if self.items(&menu.on).is_empty() => None,
            sheet => sheet.as_ref(),
        }
    }

    pub(crate) fn page_offers_nothing(&self) -> bool {
        self.offered().is_empty() && self.file_to_save().is_none()
    }

    pub(crate) fn form(&self) -> Option<&Form> {
        match &self.sheet {
            Some(Sheet::Write(form)) => Some(form),
            _ => None,
        }
    }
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
