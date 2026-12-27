//! The Code tab as an editor, one a repository: its files open in tabs, the trail a jump to a
//! definition leaves, find, and each edited file on its way to a commit. What an editor cannot do
//! alone (move the reader, open a change) it tells the view.
use std::cell::Ref;
use std::collections::BTreeMap;
use std::ops::Range;

use serde::{Deserialize, Serialize};
use view::prelude::*;
use view::{Div, Entity, EventEmitter, Shortcut, Stateful, Words};

use crate::Forge;
use crate::blob::Lines;
use crate::commit::Sent;
use crate::state::{RepoTab, Scope};
use crate::words;
use symbols::{Item, Kind, Lookup};

pub(crate) const SHORTCUTS: &[Shortcut] = &[Shortcut::FIND, BACK, FORWARD, CLOSE, NEXT, PREVIOUS];
const BACK: Shortcut = Shortcut::new(
    "code/back",
    Words::new("Back to where you read", "읽던 곳으로"),
    &["secondary-["],
)
.on_a_mac(&[]);
const FORWARD: Shortcut = Shortcut::new(
    "code/forward",
    Words::new("Forward again", "다시 앞으로"),
    &["secondary-]"],
)
.on_a_mac(&[]);
const CLOSE: Shortcut = Shortcut::new("code/close", Words::new("Close the file", "파일 닫기"), &[]);
const NEXT: Shortcut = Shortcut::new("code/next", Words::new("Next file", "다음 파일"), &[]);
const PREVIOUS: Shortcut = Shortcut::new(
    "code/previous",
    Words::new("Previous file", "이전 파일"),
    &[],
);

/// A file open in a tab; a tab never pinned is the preview the next file replaces.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct OpenFile {
    pub(crate) path: Vec<u8>,
    pub(crate) oid: String,
    pub(crate) pinned: bool,
}

/// A line of a file the trail returns to, counted from 1.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Spot {
    pub(crate) path: Vec<u8>,
    pub(crate) oid: String,
    pub(crate) line: usize,
}

/// A name under the pointer while the command key is held, and where the pointer came onto it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Pointed {
    pub(crate) line: usize,
    pub(crate) word: Range<usize>,
    pub(crate) at: (f32, f32),
}

impl Pointed {
    pub(crate) fn names(&self, other: &Pointed) -> bool {
        self.line == other.line && self.word == other.word
    }
}

/// Where a name is defined.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Definition {
    pub(crate) path: Vec<u8>,
    pub(crate) oid: String,
    pub(crate) line: usize,
    pub(crate) kind: Kind,
    pub(crate) name: String,
    pub(crate) signature: String,
    pub(crate) doc: Option<String>,
}

/// The definitions one click found when it found more than one.
pub(crate) struct Choices {
    pub(crate) name: String,
    pub(crate) at: (f32, f32),
    pub(crate) active: usize,
    pub(crate) definitions: Vec<Definition>,
}

/// Where a lookup of a name in the repository's other files has got to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Found {
    Asking,
    Defined(Vec<Definition>),
    Failed(String),
}

/// A file being edited: who edits it and where, the ref and commit it began at, its first blob, its
/// text so far and the commit being written for it.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Edit {
    #[serde(default)]
    pub(crate) by: Option<u64>,
    #[serde(default)]
    pub(crate) repo: String,
    pub(crate) path: Vec<u8>,
    pub(crate) rev: Vec<u8>,
    pub(crate) head: String,
    pub(crate) base: String,
    pub(crate) text: TextField,
    /// taken up from its record, so written in though its field is new
    #[serde(default)]
    pub(crate) kept: bool,
    #[serde(skip)]
    pub(crate) commit: Option<CommitForm>,
}

/// Who edits, and the edit's name: one edit among all of a repository.
pub(crate) type EditKey = (Option<u64>, String);

impl Edit {
    pub(crate) fn name(&self) -> String {
        let (rev, path) = (abi::hex(&self.rev), abi::hex(&self.path));
        format!("edit/{rev}/{path}/{}", self.repo)
    }

    pub(crate) fn key(&self) -> EditKey {
        (self.by, self.name())
    }

    pub(crate) fn is_written(&self) -> bool {
        self.kept | self.text.is_typed()
    }

    pub(crate) fn still(&self) -> Self {
        Self {
            text: self.text.still(),
            kept: true,
            commit: None,
            ..self.clone()
        }
    }

    pub(crate) fn fresh(&self) -> Self {
        Self {
            text: self.text.fresh(),
            ..self.clone()
        }
    }
}

/// Where a commit of an edit lands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Destination {
    #[default]
    NewBranch,
    Browsed,
}

/// Where a commit of an edit has got to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Saving {
    Working,
    Failed(String),
}

/// The commit dialog of one edit: its fields, and where the commit has got to once it is asked for.
#[derive(Clone)]
pub(crate) struct CommitForm {
    pub(crate) message: TextField,
    pub(crate) branch: TextField,
    pub(crate) destination: Destination,
    pub(crate) saving: Option<Saving>,
}

/// One repository's editor.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Editor {
    pub(crate) repo: String,
    pub(crate) tabs: Vec<OpenFile>,
    pub(crate) back: Vec<Spot>,
    pub(crate) forward: Vec<Spot>,
    pub(crate) find: Option<TextField>,
    pub(crate) edits: Vec<Edit>,
    #[serde(skip)]
    pub(crate) found_at: usize,
    #[serde(skip)]
    pub(crate) line: Option<usize>,
    #[serde(skip)]
    stands: Option<(String, usize)>,
    #[serde(skip)]
    pub(crate) pointed: Option<Pointed>,
    #[serde(skip)]
    pub(crate) choices: Option<Choices>,
    #[serde(skip)]
    pub(crate) target: Option<crate::resolve::Aim>,
    #[serde(skip)]
    pub(crate) resolved: BTreeMap<String, Found>,
    #[serde(skip)]
    pub(crate) follow_when_found: bool,
    #[serde(skip)]
    pub(crate) scroll: UniformListScrollHandle,
}

/// What an editor tells the view it is part of.
#[derive(Clone, Debug)]
pub(crate) enum Told {
    /// the one definition of the name pressed while it was still looked up
    Found(Definition),
    /// an edit is a commit on its branch: the file it was of, and its new blob
    Committed {
        by: Option<u64>,
        path: Option<Vec<u8>>,
        blob: String,
        sent: Sent,
    },
    NotCommitted {
        edit: EditKey,
        path: Vec<u8>,
        why: String,
    },
}

impl EventEmitter<Told> for Editor {}

impl Editor {
    pub(crate) fn of(repo: String) -> Self {
        Self {
            repo,
            ..Self::default()
        }
    }

    fn holds_nothing(&self) -> bool {
        let trail = self.back.is_empty() & self.forward.is_empty();
        self.tabs.is_empty() & self.edits.is_empty() & trail
    }

    pub(crate) fn take_up(&mut self, mut edit: Edit) {
        if !self.tabs.iter().any(|tab| tab.path == edit.path) {
            self.tabs.push(OpenFile {
                path: edit.path.clone(),
                oid: edit.base.clone(),
                pinned: true,
            });
        }
        let held = self.end_edit(&edit.key());
        edit.commit = held.and_then(|held| held.commit);
        self.edits.push(edit);
    }

    pub(crate) fn edit(&self, key: &EditKey) -> Option<&Edit> {
        self.edits.iter().find(|edit| edit.key() == *key)
    }

    pub(crate) fn edit_mut(&mut self, key: &EditKey) -> Option<&mut Edit> {
        self.edits.iter_mut().find(|edit| edit.key() == *key)
    }

    pub(crate) fn end_edit(&mut self, key: &EditKey) -> Option<Edit> {
        let at = self.edits.iter().position(|edit| edit.key() == *key)?;
        Some(self.edits.remove(at))
    }

    pub(crate) fn open_in_tab(&mut self, path: &[u8], oid: &str, pinned: bool) {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.path == path) {
            tab.oid = oid.to_owned();
            tab.pinned |= pinned;
            return;
        }
        let opened = OpenFile {
            path: path.to_vec(),
            oid: oid.to_owned(),
            pinned,
        };
        match self.tabs.iter().position(|tab| !tab.pinned) {
            Some(preview) => self.tabs[preview] = opened,
            None => self.tabs.push(opened),
        }
    }

    pub(crate) fn open_find(&mut self, cx: &mut Context<Self>) {
        self.find.get_or_insert_with(TextField::default);
        self.found_at = 0;
        cx.notify();
    }

    pub(crate) fn close_find(&mut self, cx: &mut Context<Self>) {
        self.find = None;
        cx.notify();
    }

    pub(crate) fn find_step(&mut self, forward: bool, lines: &[usize], cx: &mut Context<Self>) {
        let count = lines.len();
        if count == 0 {
            return;
        }
        let at = self.found_at % count;
        self.found_at = match forward {
            true => (at + 1) % count,
            false => (at + count - 1) % count,
        };
        self.scroll
            .scroll_to_item(lines[self.found_at], ScrollStrategy::Center);
        cx.notify();
    }

    pub(crate) fn stands_in(&self, oid: &str) -> usize {
        let walked = self.stands.as_ref().filter(|(of, _)| of == oid);
        walked.map(|(_, line)| *line).or(self.line).unwrap_or(1)
    }

    pub(crate) fn stand(&mut self, oid: &str, line: usize, cx: &mut Context<Self>) {
        self.stands = Some((oid.to_owned(), line));
        self.follow_when_found = false;
        self.target = None;
        self.pointed = None;
        cx.notify();
    }

    pub(crate) fn name_on(&self, line: usize, names: &[Range<usize>]) -> usize {
        let on = self.pointed.as_ref().filter(|pointed| pointed.line == line);
        let at = on.and_then(|on| names.iter().position(|word| *word == on.word));
        at.map_or(0, |at| at + 1)
    }

    pub(crate) fn leave_find(&mut self, oid: &str, lines: &[usize], cx: &mut Context<Self>) {
        let at = self.found_at % lines.len().max(1);
        if let Some(line) = lines.get(at) {
            self.stand(oid, line + 1, cx);
        }
        self.close_find(cx);
    }

    pub(crate) fn choice_at(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(choices) = &mut self.choices {
            choices.active = index;
            cx.notify();
        }
    }

    pub(crate) fn close_choices(&mut self, cx: &mut Context<Self>) {
        self.choices = None;
        cx.notify();
    }

    fn dismiss_layer(&mut self, cx: &mut Context<Self>) {
        if self.choices.is_some() {
            return self.close_choices(cx);
        }
        if self.find.is_some() {
            return self.close_find(cx);
        }
        self.pointed = None;
        self.target = None;
        cx.notify();
    }

    /// The reader left the page: what the pointer was on is no longer asked for.
    pub(crate) fn lay_down(&mut self, cx: &mut Context<Self>) {
        self.follow_when_found = false;
        self.target = None;
        let is_drawn = self.pointed.take().is_some() | self.choices.take().is_some();
        if is_drawn {
            cx.notify();
        }
    }

    pub(crate) fn point(&mut self, pointed: Option<Pointed>, cx: &mut Context<Self>) {
        let kept = match (&self.pointed, &pointed) {
            (Some(was), Some(now)) => was.names(now),
            (was, now) => was.is_none() && now.is_none(),
        };
        if !kept {
            self.pointed = pointed;
            cx.notify();
        }
    }

    pub(crate) fn go_to(
        &mut self,
        definitions: Vec<Definition>,
        at: (f32, f32),
        name: &str,
        cx: &mut Context<Self>,
    ) {
        match definitions.as_slice() {
            [] => {}
            [one] => cx.emit(Told::Found(one.clone())),
            _ => {
                self.choices = Some(Choices {
                    name: name.to_owned(),
                    at,
                    active: 0,
                    definitions,
                });
                cx.notify();
            }
        }
    }

    fn spot(&self, (path, oid): (Vec<u8>, String)) -> Spot {
        let line = self.stands_in(&oid);
        Spot { path, oid, line }
    }

    fn step(&mut self, is_back: bool, here: Option<(Vec<u8>, String)>) -> Option<Spot> {
        let here = here.map(|here| self.spot(here));
        let (from, to) = match is_back {
            true => (&mut self.back, &mut self.forward),
            false => (&mut self.forward, &mut self.back),
        };
        let spot = from.pop()?;
        to.extend(here);
        Some(spot)
    }

    pub(crate) fn mark(&mut self, line: usize, at: ScrollStrategy) {
        self.line = Some(line);
        self.stands = None;
        self.scroll.scroll_to_item(line.saturating_sub(1), at);
    }
}

pub(crate) fn definitions(
    path: &[u8],
    oid: &str,
    lines: &Lines,
    items: &[Item],
    name: &str,
    by_last_part: bool,
) -> Vec<Definition> {
    let found = match symbols::lookup(items, name) {
        Lookup::Named(found) => found,
        Lookup::Ending(found) if by_last_part => found,
        Lookup::Ending(_) | Lookup::Unnamed => Vec::new(),
    };
    found
        .into_iter()
        .filter(|item| item.kind != Kind::Impl)
        .map(|item| Definition {
            path: path.to_vec(),
            oid: oid.to_owned(),
            line: item.keyword_line as usize,
            kind: item.kind,
            name: item.name.clone(),
            signature: signature(lines, item),
            doc: doc(lines, item),
        })
        .collect()
}

fn signature(lines: &Lines, item: &Item) -> String {
    let row = lines
        .rows
        .get(item.keyword_line as usize - 1)
        .map(String::as_str)
        .unwrap_or_default();
    row.trim()
        .trim_end_matches('{')
        .trim_end_matches(';')
        .trim_end()
        .to_owned()
}

fn doc(lines: &Lines, item: &Item) -> Option<String> {
    let rows = &lines.rows[item.first as usize - 1..item.keyword_line as usize - 1];
    rows.iter()
        .map(|row| row.trim_start())
        .find_map(|row| row.strip_prefix("///"))
        .map(|said| said.trim().to_owned())
}

pub(crate) fn found(rows: &[String], wanted: &str) -> Vec<(usize, Range<usize>)> {
    if wanted.is_empty() {
        return Vec::new();
    }
    let wanted = wanted.to_lowercase();
    rows.iter()
        .enumerate()
        .flat_map(|(index, row)| {
            let lower = row.to_lowercase();
            let wanted = wanted.clone();
            let starts: Vec<usize> = match lower.len() == row.len() {
                true => lower.match_indices(&wanted).map(|(at, _)| at).collect(),
                false => Vec::new(),
            };
            starts
                .into_iter()
                .map(move |at| (index, at..at + wanted.len()))
        })
        .collect()
}

impl Forge {
    pub(crate) fn draws_lines(&self) -> bool {
        let open = self.nav().blob.as_ref().zip(self.open_text_blob());
        let Some(((path, oid), blob)) = open else {
            return false;
        };
        let name = words::path_text(path);
        let is_record = self.blob_cache.record(oid, &name, &blob.bytes).is_some();
        let is_drawn = is_record | crate::ui::code::is_markdown(&name);
        !is_drawn & self.edit_here(path).is_none()
    }

    pub(crate) fn open_blob_query(&self) -> Option<forge_contract::Query> {
        let (_, oid) = self.nav().blob.clone()?;
        Some(forge_contract::Query::Blob {
            repo: self.repo_name(),
            oid,
            range: None,
        })
    }

    fn open_text_blob(&self) -> Option<&forge_contract::BlobView> {
        match self.stage(&self.open_blob_query()?) {
            crate::Stage::Ready(forge_contract::Reply::Blob { blob, .. })
                if blob.content == forge_contract::Content::Text =>
            {
                Some(blob)
            }
            _ => None,
        }
    }

    pub(crate) fn open_is_text(&self) -> bool {
        self.open_text_blob().is_some()
    }

    pub(crate) fn open_text(&self) -> Option<String> {
        let blob = self.open_text_blob()?;
        Some(String::from_utf8_lossy(&blob.bytes).into_owned())
    }

    /// The open repository's editor.
    pub(crate) fn editor_here(&self) -> Option<&Entity<Editor>> {
        self.editors.get(self.nav.repo.as_ref()?)
    }

    pub(crate) fn editor(&self) -> Option<Ref<'_, Editor>> {
        self.editor_here().map(Entity::get)
    }

    pub(crate) fn in_editor(
        &mut self,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Editor, &mut Context<Editor>),
    ) {
        if let Some(editor) = self.editor_here().cloned() {
            editor.update(cx, act);
        }
    }

    pub(crate) fn follow_editors(&mut self, cx: &mut Context<Self>) {
        for editor in self.editors.values() {
            Self::follow_editor(editor, cx);
        }
    }

    fn follow_editor(editor: &Entity<Editor>, cx: &mut Context<Self>) {
        cx.observe(editor, |_, _, cx| cx.notify()).detach();
        cx.subscribe(editor, |forge, editor, told: &Told, cx| {
            forge.editor_told(&editor, told.clone(), cx);
        })
        .detach();
    }

    /// The editor of `repo`, made if the reader was not there before.
    pub(crate) fn editor_of(&mut self, repo: &str, cx: &mut Context<Self>) -> Entity<Editor> {
        if let Some(editor) = self.editors.get(repo) {
            return editor.clone();
        }
        let editor = cx.new(|_| Editor::of(repo.to_owned()));
        Self::follow_editor(&editor, cx);
        self.editors.insert(repo.to_owned(), editor.clone());
        editor
    }

    pub(crate) fn seat_editor(&mut self, cx: &mut Context<Self>) {
        let open = self.nav.repo.clone();
        self.editors
            .retain(|repo, editor| open.as_ref() == Some(repo) || !editor.get().holds_nothing());
        if let Some(repo) = open {
            self.editor_of(&repo, cx);
        }
    }

    fn editor_told(&mut self, editor: &Entity<Editor>, told: Told, cx: &mut Context<Self>) {
        let is_here = self.editor_here() == Some(editor);
        let repo = editor.get().repo.clone();
        match told {
            Told::Found(found) if is_here => {
                let owed = self.turned.to();
                self.jump(found.path, found.oid, found.line, cx);
                if let Some(turned) = owed {
                    self.turns(turned, cx);
                }
            }
            Told::Found(_) => {}
            Told::NotCommitted { edit, path, why } => {
                let open = self.open_edit().map(|open| open.key());
                let says_it = is_here & (open.as_ref() == Some(&edit));
                let is_mine = edit.0 == self.whose.account();
                if is_mine & !says_it {
                    self.notice = format!("{} · {why}", words::committing(&path, &repo));
                    cx.notify();
                }
            }
            Told::Committed { by, .. } if by != self.whose.account() => {}
            Told::Committed {
                path, blob, sent, ..
            } => {
                let open = self.nav.blob.as_ref().map(|(path, _)| path);
                let on_the_file = open.is_some() & (open == path.as_ref());
                let is_there = is_here & on_the_file & self.nav.change.is_none();
                self.committed(repo, path.filter(|_| is_there), blob, sent, cx);
            }
        }
    }

    /// `path` is the file the commit was of, while the reader still has it open.
    fn committed(
        &mut self,
        repo: String,
        path: Option<Vec<u8>>,
        blob: String,
        sent: Sent,
        cx: &mut Context<Self>,
    ) {
        let Sent {
            target,
            browsed,
            message,
        } = sent;
        if target == browsed {
            let shown = path.filter(|_| self.head_name() == browsed);
            if let Some(path) = shown {
                self.nav.blob = Some((path, blob));
                self.sync(cx);
                cx.notify();
            }
            return;
        }
        let title = message.lines().next().unwrap_or_default().to_owned();
        let label = format!("Opening “{title}”");
        self.submit(
            forge_contract::Op::ChangeOpen {
                repo: repo.clone(),
                from: forge_contract::Revision::Ref(target),
                into: browsed,
                title,
                body: String::new(),
                reviewers: Vec::new(),
            },
            Scope::Changes(repo),
            &label,
            cx,
        );
        if path.is_some() {
            self.open_tab(RepoTab::Changes, cx);
        }
    }

    pub(crate) fn is_edited(&self, path: &[u8]) -> bool {
        self.edited_on(path).is_some()
    }

    /// The ref `path` is being edited on.
    pub(crate) fn edited_on(&self, path: &[u8]) -> Option<Vec<u8>> {
        let editor = self.editor()?;
        let by = self.my_account();
        let mut edits = editor.edits.iter();
        let edit = edits.find(|edit| (edit.by == by) & (edit.path == path))?;
        Some(edit.rev.clone())
    }

    pub(crate) fn edit_here(&self, path: &[u8]) -> Option<Ref<'_, Edit>> {
        let (by, browsed) = (self.my_account(), self.head_name());
        let is_it = |edit: &&Edit| (edit.by == by) & (edit.path == path) & (edit.rev == browsed);
        Ref::filter_map(self.editor()?, |editor| editor.edits.iter().find(is_it)).ok()
    }

    pub(crate) fn open_edit(&self) -> Option<Ref<'_, Edit>> {
        let (path, _) = self.nav().blob.as_ref()?;
        self.edit_here(path)
    }

    pub(crate) fn editor_tabs(&self) -> Vec<OpenFile> {
        self.editor()
            .map(|editor| editor.tabs.clone())
            .unwrap_or_default()
    }

    pub(crate) fn pick_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.editor_tabs().get(index).cloned() else {
            return;
        };
        let showing = self
            .nav()
            .blob
            .as_ref()
            .is_some_and(|(path, _)| *path == tab.path);
        if !showing {
            self.open_file(tab.path, tab.oid, cx);
            return;
        }
        self.in_editor(cx, |editor, cx| {
            if let Some(tab) = editor.tabs.get_mut(index) {
                tab.pinned = true;
            }
            cx.notify();
        });
        cx.notify();
    }

    pub(crate) fn close_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(closed) = self.editor_tabs().get(index).cloned() else {
            return;
        };
        if self.is_edited(&closed.path) {
            return;
        }
        self.in_editor(cx, |editor, cx| {
            editor.tabs.remove(index);
            cx.notify();
        });
        let tabs = self.editor_tabs();
        let next = tabs.get(index.min(tabs.len().saturating_sub(1))).cloned();
        let showing = self
            .nav()
            .blob
            .as_ref()
            .is_some_and(|(path, _)| *path == closed.path);
        match (showing, next) {
            (true, Some(next)) => self.open_file(next.path, next.oid, cx),
            (true, None) => self.nav_close_blob(cx),
            (false, _) => cx.notify(),
        }
    }

    pub(crate) fn find_in_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.in_editor(cx, Editor::open_find);
        if self.draws_lines() {
            window.focus(crate::id("forge-find-field"));
        }
    }

    pub(crate) fn toggle_outline(&mut self, cx: &mut Context<Self>) {
        self.layout.outline = !self.layout.outline;
        cx.notify();
    }

    fn showing_tab(&self) -> Option<usize> {
        let (path, _) = self.nav().blob.as_ref()?;
        self.editor_tabs().iter().position(|tab| tab.path == *path)
    }

    fn cycle_tab(&mut self, forward: bool, cx: &mut Context<Self>) {
        let count = self.editor_tabs().len();
        if count == 0 {
            return;
        }
        let at = self.showing_tab().unwrap_or_default();
        let next = match forward {
            true => (at + 1) % count,
            false => (at + count - 1) % count,
        };
        self.pick_tab(next, cx);
    }

    pub(crate) fn hears_its_keys(
        &self,
        file: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let escape = cx.listener(|forge: &mut Self, event: &KeyDownEvent, _, cx| {
            if event.keystroke.key.as_str() == "escape" {
                forge.in_editor(cx, Editor::dismiss_layer);
            }
        });
        let find = cx.listener(|forge: &mut Self, _: &KeyDownEvent, window, cx| {
            forge.find_in_file(window, cx);
        });
        let close = cx.listener(|forge: &mut Self, _: &KeyDownEvent, _, cx| {
            if let Some(index) = forge.showing_tab() {
                forge.close_tab(index, cx);
            }
        });
        let trail = |is_back| {
            cx.listener(move |forge: &mut Self, _: &KeyDownEvent, _, cx| {
                forge.step_trail(is_back, cx)
            })
        };
        let tab = |is_next| {
            cx.listener(move |forge: &mut Self, _: &KeyDownEvent, _, cx| {
                forge.cycle_tab(is_next, cx)
            })
        };
        file.on_key_down(escape)
            .on_shortcut(Shortcut::FIND, find)
            .on_shortcut(BACK, trail(true))
            .on_shortcut(FORWARD, trail(false))
            .on_shortcut(CLOSE, close)
            .on_shortcut(NEXT, tab(true))
            .on_shortcut(PREVIOUS, tab(false))
    }

    pub(crate) fn jump(&mut self, path: Vec<u8>, oid: String, line: usize, cx: &mut Context<Self>) {
        let here = self.nav.blob.clone();
        self.in_editor(cx, |editor, cx| {
            let left = here.map(|here| editor.spot(here));
            editor.back.extend(left);
            editor.forward.clear();
            cx.notify();
        });
        self.land(Spot { path, oid, line }, cx);
    }

    pub(crate) fn step_trail(&mut self, is_back: bool, cx: &mut Context<Self>) {
        let here = self.nav.blob.clone();
        let editor = self.editor_here().cloned();
        let spot = editor.and_then(|editor| {
            editor.update(cx, |editor, cx| {
                cx.notify();
                editor.step(is_back, here)
            })
        });
        if let Some(spot) = spot {
            self.land(spot, cx);
        }
    }

    fn land(&mut self, spot: Spot, cx: &mut Context<Self>) {
        self.in_editor(cx, |editor, cx| {
            editor.lay_down(cx);
            editor.mark(spot.line, ScrollStrategy::Center);
            cx.notify();
        });
        let moved = self
            .nav()
            .blob
            .as_ref()
            .is_none_or(|(path, _)| *path != spot.path);
        match moved {
            true => self.open_file(spot.path, spot.oid, cx),
            false => cx.notify(),
        }
    }

    pub(crate) fn edit_file(&mut self, cx: &mut Context<Self>) {
        let (Some((path, oid)), Some(head), Some(text)) =
            (self.nav().blob.clone(), self.head_oid(), self.open_text())
        else {
            return;
        };
        if self.is_edited(&path) {
            return;
        }
        let edit = Edit {
            by: self.my_account(),
            repo: self.repo_name(),
            path: path.clone(),
            rev: self.head_name(),
            head,
            base: oid.clone(),
            text: TextField::new(text),
            kept: false,
            commit: None,
        };
        self.in_editor(cx, |editor, cx| {
            editor.open_in_tab(&path, &oid, true);
            editor.edits.push(edit);
            cx.notify();
        });
        cx.notify();
    }

    pub(crate) fn cancel_edit(&mut self, cx: &mut Context<Self>) {
        let by = self.my_account();
        let path = (self.nav().blob.clone()).map_or_else(Vec::new, |(path, _)| path);
        let here = self.open_edit().map(|edit| edit.key());
        self.in_editor(cx, |editor, cx| {
            let mut edits = editor.edits.iter();
            let elsewhere = || {
                let edit = edits.find(|edit| (edit.by == by) & (edit.path == path));
                edit.map(Edit::key)
            };
            if let Some(key) = here.or_else(elsewhere) {
                editor.end_edit(&key);
            }
            cx.notify();
        });
        cx.notify();
    }

    /// The open edit's commit dialog, as `act` leaves it.
    fn in_open_edit(&mut self, cx: &mut Context<Self>, act: impl FnOnce(&mut Edit)) {
        let Some(key) = self.open_edit().map(|edit| edit.key()) else {
            return;
        };
        self.in_editor(cx, |editor, cx| {
            if let Some(edit) = editor.edit_mut(&key) {
                act(edit);
            }
            cx.notify();
        });
    }

    pub(crate) fn open_commit_form(&mut self, cx: &mut Context<Self>) {
        self.in_open_edit(cx, |edit| {
            let name = words::path_text(&edit.path);
            let file = name.rsplit('/').next().unwrap_or(&name).to_owned();
            edit.commit = Some(CommitForm {
                message: TextField::new(format!("Update {file}")),
                branch: TextField::new(format!("edit/{}", file.replace('.', "-"))),
                destination: Destination::NewBranch,
                saving: None,
            });
        });
    }

    pub(crate) fn close_commit_form(&mut self, cx: &mut Context<Self>) {
        self.in_open_edit(cx, |edit| {
            let is_working = |form: &mut CommitForm| form.saving == Some(Saving::Working);
            edit.commit.take_if(|form| !is_working(form));
        });
    }

    pub(crate) fn pick_destination(&mut self, destination: Destination, cx: &mut Context<Self>) {
        self.in_open_edit(cx, |edit| {
            if let Some(form) = &mut edit.commit {
                form.destination = destination;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rust_files_names_are_its_identifiers_outside_strings_comments_and_keywords() {
        let row = "let s = \"in string\"; call(2x, _y, _) // note";
        let cache = crate::blob::BlobCache::default();
        let symbols = cache.symbols("0", "a.rs", row.as_bytes());
        let named: Vec<&str> = symbols.names[0]
            .iter()
            .map(|range| &row[range.clone()])
            .collect();
        assert_eq!(named, ["s", "call", "_y"]);
        assert!(cache.symbols("1", "a.md", row.as_bytes()).names.is_empty());
    }

    #[test]
    fn a_name_finds_its_definitions_with_signature_and_doc() {
        let text = "/// The config.\n#[derive(Debug)]\npub struct Config {\n}\nimpl Config {\n    /// Makes one.\n    pub fn new() -> Config {\n        Config {}\n    }\n}\n";
        let rows: Vec<String> = text.split('\n').map(str::to_owned).collect();
        let lines = Lines { rows };
        let items = symbols::items(text);
        let config = definitions(b"a.rs", "0", &lines, &items, "Config", true);
        assert_eq!(config.len(), 1);
        assert_eq!(
            (
                config[0].line,
                config[0].signature.as_str(),
                config[0].doc.as_deref()
            ),
            (3, "pub struct Config", Some("The config."))
        );
        let new = definitions(b"a.rs", "0", &lines, &items, "new", true);
        assert!(definitions(b"a.rs", "0", &lines, &items, "Other::new", false).is_empty());
        assert_eq!(
            (
                new[0].line,
                new[0].signature.as_str(),
                new[0].doc.as_deref()
            ),
            (7, "pub fn new() -> Config", Some("Makes one."))
        );
    }

    #[test]
    fn find_matches_every_place_regardless_of_case() {
        let rows = vec!["Config new".to_owned(), "config".to_owned()];
        assert_eq!(found(&rows, "CONFIG"), [(0, 0..6), (1, 0..6)]);
        assert!(found(&rows, "").is_empty());
    }
}
