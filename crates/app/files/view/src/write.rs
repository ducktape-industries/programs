//! The writes `files` takes from this view, each one commit with a
//! message: a new folder, a new text file, files uploaded from the
//! reader's device (`upload.rs`), a text file's new text, a link or a
//! copy (`links_and_copies.rs`), a rename or move, a removal. Which of them a path on screen offers is
//! [`Files::offered`], made of what a folder takes in it
//! ([`Files::made_in`]) and what a path takes itself ([`Files::own`]),
//! which a row's menu offers too (`menu.rs`). One that landed moves or
//! closes every page it moved or removed ([`Files::follow`]). A form is a part of its own
//! ([`Form`]): [`Files::begin`] opens it, its changes are built by
//! [`built`] (pure, unit tested), it sends them itself ([`Form::submit`])
//! and says how they ended ([`Wrote`]), to the end though its sheet was
//! closed. What stands where it writes is read as it is pressed
//! (`standing.rs`). A file's bytes never ride in the commit: each file it puts goes
//! to the network first as `chunk` blobs (`op.put`, answered once the
//! network holds them), and the commit names its chunks. The app's confirm
//! card is the yes for every op; nothing here asks again.
use std::collections::BTreeMap;

use files_contract::{BlobId, Change, Content, NodeRow, Ownership, Party};
use policy_view::item::{self, Found};
use policy_view::link;
use view::design::Pages;
use view::methods::{BlobBody, NewBlob, PutBlobs};
use view::prelude::*;
use view::{Ended, Whose};

use crate::again::Began;
use crate::sealing::Device;
use crate::standing::{self, Names};
use crate::state::{Guard, Note, Seen, Sheet, child_of, parent_of};
use crate::upload::{self, Upload};
use crate::{Files, words};

pub(crate) const NAME_FIELD: &str = "files/write/name";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Write {
    NewFolder {
        folder: String,
    },
    NewFile {
        folder: String,
    },
    Upload {
        folder: String,
    },
    Edit {
        path: String,
        exec: bool,
        meta: BTreeMap<String, String>,
    },
    Link {
        path: String,
    },
    Copy {
        path: String,
        exec: bool,
    },
    Rename {
        path: String,
    },
    Remove {
        path: String,
        thing: Thing,
    },
}

/// What stands at a path, as its page or its row shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Thing {
    File { exec: bool },
    Folder,
    Link,
}

impl Thing {
    fn of(node: &NodeRow) -> Self {
        match node {
            NodeRow::File { exec, .. } => Thing::File { exec: *exec },
            NodeRow::Dir { .. } => Thing::Folder,
            NodeRow::Symlink { .. } => Thing::Link,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ListChoice {
    #[default]
    AsItsFolder,
    OnlyMe,
    Listed,
    Anyone,
}

impl ListChoice {
    pub(crate) const ALL: [ListChoice; 4] = [
        ListChoice::AsItsFolder,
        ListChoice::OnlyMe,
        ListChoice::Listed,
        ListChoice::Anyone,
    ];

    pub(crate) fn slug(self) -> &'static str {
        match self {
            ListChoice::AsItsFolder => "folder",
            ListChoice::OnlyMe => "me",
            ListChoice::Listed => "listed",
            ListChoice::Anyone => "anyone",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Naming {
    Name,
    NewPath,
    LinkPath,
    CopyPath,
}

impl Write {
    pub(crate) fn on(&self) -> &str {
        match self {
            Write::NewFolder { folder } | Write::NewFile { folder } | Write::Upload { folder } => {
                folder
            }
            Write::Edit { path, .. }
            | Write::Link { path }
            | Write::Copy { path, .. }
            | Write::Rename { path }
            | Write::Remove { path, .. } => path,
        }
    }

    pub(crate) fn naming(&self) -> Option<Naming> {
        match self {
            Write::NewFolder { .. } | Write::NewFile { .. } => Some(Naming::Name),
            Write::Rename { .. } => Some(Naming::NewPath),
            Write::Link { .. } => Some(Naming::LinkPath),
            Write::Copy { .. } => Some(Naming::CopyPath),
            Write::Upload { .. } | Write::Edit { .. } | Write::Remove { .. } => None,
        }
    }

    pub(crate) fn takes_list(&self) -> bool {
        matches!(self, Write::NewFolder { .. } | Write::NewFile { .. })
    }

    pub(crate) fn takes_text(&self) -> bool {
        matches!(self, Write::NewFile { .. } | Write::Edit { .. })
    }

    pub(crate) fn slug(&self) -> &'static str {
        match self {
            Write::NewFolder { .. } => "new-folder",
            Write::NewFile { .. } => "new-file",
            Write::Upload { .. } => "upload",
            Write::Edit { .. } => "edit",
            Write::Link { .. } => "make-link",
            Write::Copy { .. } => "make-copy",
            Write::Rename { .. } => "rename",
            Write::Remove { .. } => "remove",
        }
    }

    pub(crate) fn glyph(&self) -> &'static str {
        match self {
            Write::NewFolder { .. } => "folder-plus",
            Write::NewFile { .. } => "file-plus",
            Write::Upload { .. } => "upload",
            Write::Edit { .. } => "pencil",
            Write::Link { .. } => "file-symlink",
            Write::Copy { .. } => "copy",
            Write::Rename { .. } => "folder-input",
            Write::Remove { .. } => "trash",
        }
    }
}

/// The sealed folder a form writes below, and this device's member of it.
#[derive(Clone)]
pub(crate) struct Below {
    pub(crate) folder: String,
    pub(crate) device: Option<Device>,
}

pub(crate) struct Form {
    pub(crate) write: Write,
    pub(crate) name: TextField,
    pub(crate) text: TextField,
    pub(crate) upload: Vec<Upload>,
    pub(crate) contents: Vec<Content>,
    pub(crate) list: ListChoice,
    pub(crate) listed: TextField,
    pub(crate) writers: Vec<Party>,
    pub(crate) message: TextField,
    pub(crate) problem: Option<String>,
    pub(crate) refused: Option<String>,
    pub(crate) refusal_told: view::design::Told,
    pub(crate) sending: bool,
    pub(crate) below: Option<Below>,
    pub(crate) began: Option<Began>,
    pub(crate) base: Option<BlobId>,
    pub(crate) whose: Whose,
    is_closed: bool,
    is_stopped: bool,
}

/// How a form's write ended, where the form has no one to show it to.
pub(crate) enum Wrote {
    Landed {
        changes: Vec<Change>,
        message: String,
    },
    /// What it was to delete, gone before it was sent.
    GoneAlready(String),
    /// Its sheet was closed first: why it did not land. One that holds a text comes back with it.
    RefusedUnseen(String),
    /// Its sheet was closed while its bytes went up, before a commit left: nothing did.
    Stopped,
}

impl EventEmitter<Wrote> for Form {}

impl Form {
    pub(crate) fn new(
        write: Write,
        base: Option<BlobId>,
        whose: Whose,
        below: Option<Below>,
    ) -> Self {
        Self {
            write,
            name: TextField::default(),
            text: TextField::default(),
            upload: Vec::new(),
            contents: Vec::new(),
            list: ListChoice::default(),
            listed: TextField::default(),
            writers: Vec::new(),
            message: TextField::default(),
            problem: None,
            refused: None,
            refusal_told: Default::default(),
            sending: false,
            below,
            began: None,
            base,
            whose,
            is_closed: false,
            is_stopped: false,
        }
    }

    pub(crate) fn takes_list(&self) -> bool {
        self.write.takes_list() && self.below.is_none()
    }

    pub(crate) fn committable(&self) -> bool {
        let empty =
            matches!(self.write, Write::Upload { .. }) && upload::sent(&self.upload).is_empty();
        !self.sending && !empty
    }

    pub(crate) fn progress(&self) -> Option<(u64, u64)> {
        let Write::Upload { .. } = self.write else {
            return None;
        };
        let all = upload::going(&self.upload).count() as u64;
        Some((self.contents.len() as u64, all))
    }

    fn content(&self, index: usize) -> Content {
        self.contents
            .get(index)
            .cloned()
            .unwrap_or(Content::Chunks {
                size: 0,
                chunks: Vec::new(),
            })
    }

    pub(crate) fn placeholder(&self) -> String {
        if let Write::Upload { .. } = self.write {
            return words::uploads(&upload::sent(&self.upload));
        }
        built(self).map_or_else(
            |_| say!(says_what_was_done_if).to_owned(),
            |(message, _)| message,
        )
    }

    pub(crate) fn pick_list(&mut self, choice: ListChoice, cx: &mut Context<Self>) {
        self.list = choice;
        cx.notify();
    }

    /// Its sheet is gone, which stops a write whose bytes still go up. A write below a seal still
    /// reads what was picked and gives it back as it ends; any other has nothing left to read.
    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
        self.is_closed = true;
        self.is_stopped = self.sending && self.goes_up();
        let is_still_read = self.below.is_some() && self.sending;
        if !is_still_read {
            self.give_back(cx);
        }
    }

    fn goes_up(&self) -> bool {
        let contents = match self.write {
            Write::Copy { .. } => 1,
            _ => files_of(self).len(),
        };
        self.below.is_none() && self.contents.len() < contents
    }

    /// Whether its sheet was closed before a commit left, and then it says so.
    pub(crate) fn stopped(&self, cx: &mut Context<Self>) -> bool {
        if self.is_stopped {
            cx.emit(Wrote::Stopped);
        }
        self.is_stopped
    }

    fn give_back(&mut self, cx: &mut Context<Self>) {
        let picked = std::mem::take(&mut self.upload);
        upload::release(upload::handles(&picked), &cx.host());
    }

    pub(crate) fn submit(&mut self, cx: &mut Context<Self>) {
        if self.sending {
            return;
        }
        self.problem = None;
        self.refused = None;
        self.upload.iter_mut().for_each(|file| file.refused = None);
        let is_sent_as_it_went_up = matches!(self.write, Write::Upload { .. });
        if !is_sent_as_it_went_up {
            self.contents.clear();
        }
        self.sending = true;
        let names_writers = self.takes_list() & matches!(self.list, ListChoice::Listed);
        match names_writers {
            true => self.find_writers(cx),
            false => self.send(cx),
        }
        cx.notify();
    }

    fn find_writers(&mut self, cx: &mut Context<Self>) {
        let typed = names_in(&self.listed.text());
        let problem = match built(self) {
            Err(problem) => Some(problem),
            Ok(_) => typed
                .is_empty()
                .then(|| say!(type_who_can_edit_it).to_owned()),
        };
        if let Some(problem) = problem {
            return self.stop(problem);
        }
        let host = cx.host();
        let work = async move {
            let mut writers = Vec::new();
            for name in typed {
                match item::find(host.clone(), name.clone()).await {
                    Ok(Found::Party(party, _)) => writers.extend(link::listed(&party)),
                    Ok(Found::Nobody) => return Err(words::nobody_named(&name)),
                    Ok(Found::Several) => return Err(words::several_named(&name)),
                    Err(refusal) => return Err(design::sentence(&refusal)),
                }
            }
            Ok(writers)
        };
        cx.see_out(work, |form, found, cx| form.found_writers(found, cx));
    }

    fn found_writers(&mut self, found: Result<Vec<Party>, String>, cx: &mut Context<Self>) {
        if self.stopped(cx) {
            return;
        }
        match found {
            Ok(writers) => {
                self.writers = writers;
                self.send(cx);
            }
            Err(problem) if self.is_closed => self.ends_unlanded(problem, cx),
            Err(problem) => self.stop(problem),
        }
        cx.notify();
    }

    pub(crate) fn is_closed(&self) -> bool {
        self.is_closed
    }

    pub(crate) fn stop(&mut self, problem: String) {
        self.sending = false;
        self.problem = Some(problem);
    }

    pub(crate) fn send(&mut self, cx: &mut Context<Self>) {
        let made =
            built(self).and_then(|(message, changes)| Ok((message, changes, write_list(self)?)));
        let (message, changes, list) = match made {
            Ok(made) => made,
            Err(problem) => return self.stop(problem),
        };
        if let Some(below) = self.below.clone() {
            return self.send_below(below, message, changes, cx);
        }
        if let (Write::Copy { path, .. }, []) = (&self.write, self.contents.as_slice()) {
            let path = path.clone();
            return self.reads_what_it_copies(path, cx);
        }
        if let Some(blobs) = files_of(self).into_iter().nth(self.contents.len()) {
            return self.put(blobs, cx);
        }
        let (host, account) = (self.host(cx), self.whose.account());
        let (write, base) = (self.write.clone(), self.base);
        let (said, made) = (message.clone(), changes.clone());
        let work = async move {
            let send = async |base| {
                let op = files_contract::Op::Commit {
                    base,
                    message: said,
                    changes: made.clone(),
                };
                Ok::<_, Error>(match list {
                    None => {
                        let answer = host.ask::<Submit<files_contract::Contract>>(op).await;
                        host.ended(files_contract::PROGRAM, answer).await
                    }
                    Some((path, list)) => {
                        let (host, write) = (host.clone(), link::writers(&list));
                        crate::policies::with_its_list(host, account, op, path, write).await
                    }
                })
            };
            let names = Names::Open { reader: account };
            standing::pressed(&host, &names, &write, &made, base, send).await
        };
        cx.see_out(work, move |form, went, cx| {
            form.went(message, changes, went, cx)
        });
    }

    fn put(&mut self, blobs: Vec<NewBlob>, cx: &mut Context<Self>) {
        let size = size(&blobs);
        if blobs.is_empty() {
            self.contents.push(Content::Chunks {
                size,
                chunks: Vec::new(),
            });
            return self.send(cx);
        }
        let ask = cx.host().put(PutBlobs { blobs });
        cx.see_out(ask, move |form, answer, cx| form.held(size, answer, cx));
    }

    fn held(&mut self, size: u64, answer: Result<Vec<[u8; 32]>, Error>, cx: &mut Context<Self>) {
        if self.stopped(cx) {
            return;
        }
        match answer {
            Ok(digests) => {
                let chunks = digests.into_iter().map(BlobId::Sha256).collect();
                self.contents.push(Content::Chunks { size, chunks });
                self.send(cx);
            }
            Err(refusal) if self.is_closed => self.ends_unlanded(design::sentence(&refusal), cx),
            Err(refusal) => {
                self.sending = false;
                let why = design::sentence(&refusal);
                let at = self.contents.len();
                let mut going = self.upload.iter_mut().filter(|file| file.path.is_ok());
                match going.nth(at) {
                    Some(file) => file.refused = Some(why),
                    None => self.refused = Some(why),
                }
            }
        }
        cx.notify();
    }

    fn send_below(
        &mut self,
        below: Below,
        message: String,
        changes: Vec<Change>,
        cx: &mut Context<Self>,
    ) {
        let sourced = changes.iter().map(|change| {
            let source = match change {
                Change::Put { path, .. } => source_of(self, path),
                _ => None,
            };
            (change.clone(), source)
        });
        let work = crate::sealing::write(
            self.host(cx),
            below.device,
            below.folder,
            (self.write.clone(), self.base),
            message.clone(),
            sourced.collect(),
        );
        cx.see_out(work, move |form, went, cx| {
            form.went(message, changes, went, cx)
        });
    }

    /// The host its commit goes by: an edit goes on from a file someone else changed, so that refusal
    /// alone is not felt as one.
    fn host(&self, cx: &Context<Self>) -> Host {
        match self.began {
            Some(_) => cx.host().past(view::host::is_stale),
            None => cx.host(),
        }
    }

    pub(crate) fn landed(
        &mut self,
        message: String,
        changes: Vec<Change>,
        ended: &Ended,
        cx: &mut Context<Self>,
    ) {
        if ended.is_stale() & self.began.is_some() {
            return self.read_again(ended, cx);
        }
        match design::ended(ended) {
            None => {
                self.sending = false;
                if self.is_closed {
                    self.give_back(cx);
                }
                cx.emit(Wrote::Landed { changes, message });
            }
            Some(problem) => self.ends_unlanded(problem, cx),
        }
        cx.notify();
    }

    pub(crate) fn ends_unlanded(&mut self, problem: String, cx: &mut Context<Self>) {
        self.refused = Some(problem.clone());
        self.goes_unlanded(problem, cx);
    }

    pub(crate) fn goes_unlanded(&mut self, problem: String, cx: &mut Context<Self>) {
        self.sending = false;
        if self.is_closed {
            self.give_back(cx);
            cx.emit(Wrote::RefusedUnseen(problem));
        }
        cx.notify();
    }

    fn reopen(&mut self, cx: &mut Context<Self>) {
        (self.is_closed, self.is_stopped) = (false, false);
        cx.notify();
    }
}

pub(crate) fn files_of(form: &Form) -> Vec<Vec<NewBlob>> {
    match &form.write {
        Write::NewFile { .. } | Write::Edit { .. } => {
            let text = form.text.text().into_bytes();
            let chunks = text
                .chunks(files_contract::CHUNK_SIZE as usize)
                .map(|chunk| NewBlob {
                    kind: files_contract::CHUNK.into(),
                    body: BlobBody::Bytes(chunk.to_vec()),
                });
            vec![chunks.collect()]
        }
        Write::Upload { .. } => upload::going(&form.upload)
            .map(|(upload, _)| upload.blobs())
            .collect(),
        Write::NewFolder { .. }
        | Write::Link { .. }
        | Write::Copy { .. }
        | Write::Rename { .. }
        | Write::Remove { .. } => Vec::new(),
    }
}

fn size(blobs: &[NewBlob]) -> u64 {
    blobs
        .iter()
        .map(|blob| match &blob.body {
            BlobBody::Bytes(bytes) => bytes.len() as u64,
            BlobBody::Picked { len, .. } | BlobBody::Offered { len, .. } => *len,
            BlobBody::Sealed { .. } => crate::sealed::segments::SEALED,
        })
        .sum()
}

impl Files {
    pub(crate) fn offered(&self, path: &str) -> Vec<Write> {
        let mut offered = self.made_in(path);
        offered.extend(self.own(path));
        offered
    }

    pub(crate) fn made_in(&self, folder: &str) -> Vec<Write> {
        let Some(listed) = self.folder_at(folder) else {
            return Vec::new();
        };
        let closed = !self.reader.writes(&listed.children())
            || self.holds_roots(listed)
            || self.sealed_shut(folder);
        if closed {
            return Vec::new();
        }
        let folder = folder.to_owned();
        vec![
            Write::NewFolder {
                folder: folder.clone(),
            },
            Write::NewFile {
                folder: folder.clone(),
            },
            Write::Upload { folder },
        ]
    }

    pub(crate) fn own(&self, path: &str) -> Vec<Write> {
        let mut writes: Vec<Write> = self.edits(path).into_iter().collect();
        writes.extend(self.made_of(path));
        writes.extend(self.moves(path));
        writes
    }

    fn edits(&self, path: &str) -> Option<Write> {
        let file = self.file_at(path).filter(|file| file.editable())?;
        let entry = file.file().filter(|entry| entry.path == path)?;
        let NodeRow::File { exec, .. } = entry.node else {
            return None;
        };
        self.stands_to_change(path).map(|_| Write::Edit {
            path: path.to_owned(),
            exec,
            meta: entry.meta.clone(),
        })
    }

    fn moves(&self, path: &str) -> Vec<Write> {
        let Some(thing) = self.stands_to_change(path) else {
            return Vec::new();
        };
        let path = path.to_owned();
        vec![
            Write::Rename { path: path.clone() },
            Write::Remove { path, thing },
        ]
    }

    fn stands_to_change(&self, path: &str) -> Option<Thing> {
        let (thing, guard) = self.stands_at(path)?;
        self.reader.writes(&guard).then_some(thing)
    }

    /// What stands at `path` and who writes it, as its page or its row shows them; none for what the
    /// network was founded with and for a sealed folder itself, which stay as they are.
    pub(crate) fn stands_at(&self, path: &str) -> Option<(Thing, Guard)> {
        let stays = self.is_root(path) || self.sealed_shut(path);
        if stays {
            return None;
        }
        if let Some(file) = self.file_at(path) {
            let entry = file.file()?;
            let thing = match entry.path == path {
                true => Thing::of(&entry.node),
                false => Thing::Link,
            };
            return Some((thing, file.guard.clone()?));
        }
        if let Some(folder) = self.folder_at(path) {
            let seal = folder.sealed.as_ref();
            let is_sealed_itself = seal.is_some_and(|seal| seal.folder == path);
            let guard = folder.guard.clone().filter(|_| !is_sealed_itself)?;
            return Some((Thing::Folder, guard));
        }
        let listed = self.folder_at(parent_of(path))?;
        let entry = self.entry_at(path)?;
        let is_sealed_itself = listed.seen(entry) == Seen::Sealed;
        (!is_sealed_itself).then(|| (Thing::of(&entry.node), listed.children()))
    }

    fn read_at(&self, path: &str) -> Option<BlobId> {
        match self.file_at(path) {
            Some(file) => file.base(),
            None => self
                .folder_at(path)
                .or_else(|| self.folder_at(parent_of(path)))
                .and_then(|folder| folder.base),
        }
    }

    /// Puts `sheet` in the shown one's place: a form that stood there is closed, and what it sent
    /// is still told ([`Wrote`]).
    pub(crate) fn show_sheet(&mut self, sheet: Option<Sheet>, cx: &mut Context<Self>) {
        let old = std::mem::replace(&mut self.sheet, sheet);
        if let Some(Sheet::Write(form)) = old {
            form.update(cx, Form::close);
            self.a_form_closed();
        }
        if self.sheet.is_none() {
            self.sheet = self.come_back.pop().map(|form| {
                form.update(cx, Form::reopen);
                Sheet::Write(form)
            });
        }
    }

    pub(crate) fn begin(&mut self, write: Write, cx: &mut Context<Self>) {
        if let Write::Upload { folder } = write {
            return self.pick(folder, cx);
        }
        let name = match &write {
            Write::Rename { path } => path.clone(),
            Write::Link { .. } | Write::Copy { .. } => self.suggested_path(&write),
            _ => String::new(),
        };
        let text = match &write {
            Write::Edit { path, .. } => self.file_at(path).and_then(|file| file.text()),
            _ => None,
        };
        let text = text.unwrap_or_default().to_owned();
        let base = self.read_at(write.on());
        let began = matches!(write, Write::Edit { .. }).then(|| Began {
            text: text.clone(),
            shown: self.as_shown(write.on()),
            chain: self.chain.clone(),
            shows: self.shows,
        });
        let mut form = self.form_for(write, base);
        form.name = TextField::new(name);
        form.text = TextField::new(text);
        form.began = began;
        self.show_form(form, cx);
    }

    pub(crate) fn open_upload(
        &mut self,
        write: Write,
        base: Option<BlobId>,
        upload: Vec<Upload>,
        cx: &mut Context<Self>,
    ) {
        let mut form = self.form_for(write, base);
        form.upload = upload;
        self.show_form(form, cx);
    }

    fn form_for(&self, write: Write, base: Option<BlobId>) -> Form {
        let below = self.seal_of(write.on()).map(|seal| Below {
            folder: seal.folder.clone(),
            device: self.device(),
        });
        Form::new(write, base, self.whose.clone(), below)
    }

    fn show_form(&mut self, form: Form, cx: &mut Context<Self>) {
        let form = cx.new(|_| form);
        cx.subscribe(&form, Self::wrote).detach();
        self.show_sheet(Some(Sheet::Write(form)), cx);
        cx.notify();
    }

    pub(crate) fn with_form(
        &mut self,
        act: impl FnOnce(&mut Form, &mut Context<Form>),
        cx: &mut Context<Self>,
    ) {
        if let Some(form) = self.form().cloned() {
            form.update(cx, act);
        }
    }

    pub(crate) fn send_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.with_form(Form::submit, cx);
        let is_misnamed = self.form().is_some_and(|form| {
            let form = form.get();
            form.problem.is_some() && form.write.naming().is_some() && built(&form).is_err()
        });
        if is_misnamed {
            window.focus(NAME_FIELD);
        }
    }

    fn wrote(&mut self, form: Entity<Form>, wrote: &Wrote, cx: &mut Context<Self>) {
        let is_anothers = form.get().whose != self.whose;
        if is_anothers {
            return;
        }
        match wrote {
            Wrote::Landed { changes, message } => {
                if self.form() == Some(&form) {
                    self.show_sheet(None, cx);
                }
                changes.iter().for_each(|change| self.follow(change));
                self.did(Note::Committed(message.clone()), cx);
                self.read_all(cx);
            }
            Wrote::RefusedUnseen(_) if form.get().write.takes_text() => {
                self.come_back.push(form);
                if self.sheet.is_none() {
                    self.show_sheet(None, cx);
                }
            }
            Wrote::GoneAlready(path) => {
                if self.form() == Some(&form) {
                    self.show_sheet(None, cx);
                }
                self.follow(&Change::Remove { path: path.clone() });
                self.did(Note::GoneAlready(path.clone()), cx);
                self.read_all(cx);
            }
            Wrote::RefusedUnseen(problem) => self.note = Some(Note::Refused(problem.clone())),
            Wrote::Stopped => {
                self.note = Some(Note::Refused(say!(stopped_before_it_was_sent).into()))
            }
        }
        cx.notify();
    }

    pub(crate) fn follow(&mut self, change: &Change) {
        if let Change::Move { to, .. } = change {
            self.stands_on(to);
        }
        let mut pages = Pages::root(self.pages.first().clone());
        let stand = self.pages.iter().skip(1);
        stand
            .filter_map(|page| page.after(change))
            .for_each(|page| pages.push(page));
        if pages == self.pages {
            return;
        }
        self.note = None;
        self.leaves_for(pages, false);
    }
}

pub(crate) fn built(form: &Form) -> Result<(String, Vec<Change>), String> {
    let content = || form.content(0);
    let change = match &form.write {
        Write::NewFolder { folder } => Change::Mkdir {
            path: path_in(folder, &form.name.text())?,
        },
        Write::NewFile { folder } => Change::Put {
            path: path_in(folder, &form.name.text())?,
            exec: false,
            meta: BTreeMap::new(),
            content: content(),
        },
        Write::Upload { .. } => {
            let puts = upload::puts(&form.upload, |index| form.content(index))?;
            let said = words::uploads(&upload::sent(&form.upload));
            return Ok((message(form, said), puts));
        }
        Write::Edit { path, exec, meta } => Change::Put {
            path: path.clone(),
            exec: *exec,
            meta: meta.clone(),
            content: content(),
        },
        Write::Link { path } => Change::Symlink {
            path: another_path(form, path)?,
            target: path.clone(),
        },
        Write::Copy { path, exec } => {
            let to = another_path(form, path)?;
            let said = words::copies(path, &to);
            let put = Change::Put {
                path: to,
                exec: *exec,
                meta: BTreeMap::new(),
                content: content(),
            };
            return Ok((message(form, said), vec![put]));
        }
        Write::Rename { path } => Change::Move {
            from: path.clone(),
            to: another_path(form, path)?,
        },
        Write::Remove { path, .. } => Change::Remove { path: path.clone() },
    };
    Ok((message(form, change.says()), vec![change]))
}

fn source_of(form: &Form, path: &str) -> Option<crate::sealed::Source> {
    match &form.write {
        Write::NewFile { .. } | Write::Edit { .. } => {
            Some(crate::sealed::Source::Bytes(form.text.text().into_bytes()))
        }
        Write::Upload { .. } => upload::going(&form.upload)
            .find(|(_, at)| *at == path)
            .map(|(upload, _)| upload.source()),
        Write::NewFolder { .. }
        | Write::Link { .. }
        | Write::Copy { .. }
        | Write::Rename { .. }
        | Write::Remove { .. } => None,
    }
}

pub(crate) fn write_list(form: &Form) -> Result<Option<(String, Ownership)>, String> {
    if form.below.is_some() {
        return Ok(None);
    }
    let folder = match &form.write {
        Write::NewFolder { folder } | Write::NewFile { folder } => folder,
        Write::Upload { .. }
        | Write::Edit { .. }
        | Write::Link { .. }
        | Write::Copy { .. }
        | Write::Rename { .. }
        | Write::Remove { .. } => return Ok(None),
    };
    let list = match form.list {
        ListChoice::AsItsFolder => return Ok(None),
        ListChoice::OnlyMe => Ownership::Owner,
        ListChoice::Anyone => Ownership::Anyone,
        ListChoice::Listed => Ownership::Listed(form.writers.clone()),
    };
    Ok(Some((path_in(folder, &form.name.text())?, list)))
}

pub(crate) fn names_in(typed: &str) -> Vec<String> {
    (typed.split(',').map(str::trim))
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

fn message(form: &Form, said: String) -> String {
    let typed = form.message.text().trim().to_owned();
    match (typed.is_empty(), form.below.is_some()) {
        (true, true) => files_sealed::SEALED_MESSAGE.to_owned(),
        (true, false) => said,
        (false, _) => typed,
    }
}

fn another_path(form: &Form, path: &str) -> Result<String, String> {
    let to = form.name.text().trim().to_owned();
    checked(&to)?;
    if to == path {
        return Err(say!(it_is_at_that_path).into());
    }
    Ok(to)
}

pub(crate) fn path_in(folder: &str, name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(say!(name_it).into());
    }
    if name.contains('/') {
        return Err(say!(name_has_no_rename_it).into());
    }
    let path = child_of(folder, name);
    checked(&path)?;
    Ok(path)
}

fn checked(path: &str) -> Result<(), String> {
    files_contract::paths::change_path(path)
        .map(drop)
        .map_err(|refusal| refusal.message)
}
