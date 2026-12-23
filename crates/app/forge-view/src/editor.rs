//! The Code tab as an editor: the files open in tabs, the trail a jump to a
//! definition leaves, the open file's outline and find, and an edit on its
//! way to a commit.
use std::collections::BTreeMap;
use std::ops::Range;

use serde::{Deserialize, Serialize};
use view::prelude::*;

use crate::Forge;
use crate::blob::Lines;
use symbols::{Item, Kind, Lookup};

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
    pub(crate) definitions: Vec<Definition>,
}

/// Where a lookup of a name in the repository's other files has got to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Found {
    Asking,
    Defined(Vec<Definition>),
    Failed(String),
}

/// A file being edited: who edits it and where, the ref and commit it began at, its first blob and
/// its text so far.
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
}

impl Edit {
    pub(crate) fn name(&self) -> String {
        let (rev, path) = (abi::hex(&self.rev), abi::hex(&self.path));
        format!("edit/{rev}/{path}/{}", self.repo)
    }

    pub(crate) fn is_written(&self) -> bool {
        self.kept | self.text.is_typed()
    }

    pub(crate) fn still(&self) -> Self {
        Self {
            text: self.text.still(),
            kept: true,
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

/// The commit dialog's fields.
pub(crate) struct CommitForm {
    pub(crate) message: TextField,
    pub(crate) branch: TextField,
    pub(crate) destination: Destination,
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Editor {
    pub(crate) tabs: BTreeMap<String, Vec<OpenFile>>,
    pub(crate) outline: bool,
    pub(crate) back: Vec<Spot>,
    pub(crate) forward: Vec<Spot>,
    pub(crate) find: Option<TextField>,
    #[serde(default)]
    pub(crate) edits: Vec<Edit>,
    /// the one edit a snapshot held before each file had its own
    #[serde(default, rename = "edit", skip_serializing)]
    pub(crate) before: Option<Edit>,
    #[serde(skip)]
    pub(crate) found_at: usize,
    #[serde(skip)]
    pub(crate) line: Option<usize>,
    #[serde(skip)]
    pub(crate) pointed: Option<Pointed>,
    #[serde(skip)]
    pub(crate) choices: Option<Choices>,
    #[serde(skip)]
    pub(crate) commit: Option<CommitForm>,
    #[serde(skip)]
    pub(crate) saving: Option<Saving>,
    #[serde(skip)]
    pub(crate) target: Option<crate::resolve::Aim>,
    #[serde(skip)]
    pub(crate) resolved: BTreeMap<String, Found>,
    #[serde(skip)]
    pub(crate) follow_when_found: bool,
    #[serde(skip)]
    pub(crate) scroll: UniformListScrollHandle,
}

impl Editor {
    pub(crate) fn take_up(&mut self, edit: Edit) {
        let tabs = self.tabs.entry(edit.repo.clone()).or_default();
        if !tabs.iter().any(|tab| tab.path == edit.path) {
            tabs.push(OpenFile {
                path: edit.path.clone(),
                oid: edit.base.clone(),
                pinned: true,
            });
        }
        let is_it = |held: &Edit| (held.by == edit.by) & (held.name() == edit.name());
        self.edits.retain(|held| !is_it(held));
        self.edits.push(edit);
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
    fn open_text_blob(&self) -> Option<&forge_contract::BlobView> {
        let (_, oid) = self.nav().blob.clone()?;
        let query = forge_contract::Query::Blob {
            repo: self.repo_name(),
            oid,
            range: None,
        };
        match self.stage(&query) {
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

    pub(crate) fn seat_edit(&mut self) {
        let by = self.my_account();
        let Some(edit) = self.editor.before.take_if(|_| by.is_some()) else {
            return;
        };
        self.editor.edits.push(Edit {
            by,
            repo: self.repo_name(),
            ..edit
        });
    }

    pub(crate) fn edits_of(&self, path: &[u8]) -> impl Iterator<Item = &Edit> {
        let (by, repo) = (self.my_account(), self.repo_name());
        let edits = self.editor.edits.iter();
        edits.filter(move |edit| (edit.by == by) & (edit.repo == repo) & (edit.path == path))
    }

    pub(crate) fn edit_here(&self, path: &[u8]) -> Option<&Edit> {
        let browsed = self.head_name();
        self.edits_of(path).find(|edit| edit.rev == browsed)
    }

    pub(crate) fn open_edit(&self) -> Option<&Edit> {
        let (path, _) = self.nav().blob.as_ref()?;
        self.edit_here(path)
    }

    pub(crate) fn end_edit(&mut self, name: &str) -> Option<Edit> {
        let by = self.my_account();
        let is_it = |edit: &Edit| (edit.by == by) & (edit.name() == name);
        let at = self.editor.edits.iter().position(is_it)?;
        Some(self.editor.edits.remove(at))
    }

    pub(crate) fn editor_tabs(&self) -> &[OpenFile] {
        let repo = self.nav().repo.clone().unwrap_or_default();
        self.editor
            .tabs
            .get(&repo)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    pub(crate) fn open_in_tab(&mut self, path: &[u8], oid: &str, pinned: bool) {
        let repo = self.nav().repo.clone().unwrap_or_default();
        let tabs = self.editor.tabs.entry(repo).or_default();
        if let Some(tab) = tabs.iter_mut().find(|tab| tab.path == path) {
            tab.oid = oid.to_owned();
            tab.pinned |= pinned;
            return;
        }
        let opened = OpenFile {
            path: path.to_vec(),
            oid: oid.to_owned(),
            pinned,
        };
        match tabs.iter().position(|tab| !tab.pinned) {
            Some(preview) => tabs[preview] = opened,
            None => tabs.push(opened),
        }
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
        let repo = self.nav().repo.clone().unwrap_or_default();
        if let Some(tab) = self.editor.tabs.entry(repo).or_default().get_mut(index) {
            tab.pinned = true;
        }
        cx.notify();
    }

    pub(crate) fn close_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        let repo = self.nav().repo.clone().unwrap_or_default();
        let closing = self.editor_tabs().get(index);
        let is_edited = closing.is_none_or(|tab| self.edits_of(&tab.path).next().is_some());
        if is_edited {
            return;
        }
        let tabs = self.editor.tabs.entry(repo).or_default();
        let closed = tabs.remove(index);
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

    pub(crate) fn toggle_outline(&mut self, cx: &mut Context<Self>) {
        self.editor.outline = !self.editor.outline;
        cx.notify();
    }

    pub(crate) fn open_find(&mut self, cx: &mut Context<Self>) {
        self.editor.find.get_or_insert_with(TextField::default);
        self.editor.found_at = 0;
        cx.notify();
    }

    pub(crate) fn close_find(&mut self, cx: &mut Context<Self>) {
        self.editor.find = None;
        cx.notify();
    }

    pub(crate) fn find_step(&mut self, forward: bool, lines: &[usize], cx: &mut Context<Self>) {
        let count = lines.len();
        if count == 0 {
            return;
        }
        let at = self.editor.found_at % count;
        self.editor.found_at = match forward {
            true => (at + 1) % count,
            false => (at + count - 1) % count,
        };
        self.editor
            .scroll
            .scroll_to_item(lines[self.editor.found_at], ScrollStrategy::Center);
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

    fn dismiss_layer(&mut self, cx: &mut Context<Self>) {
        if self.editor.choices.is_some() {
            return self.close_choices(cx);
        }
        if self.editor.find.is_some() {
            return self.close_find(cx);
        }
        self.editor.pointed = None;
        self.editor.target = None;
        cx.notify();
    }

    pub(crate) fn editor_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let modifiers = event.keystroke.modifiers;
        match (
            event.keystroke.key.as_str(),
            modifiers.control || modifiers.platform,
        ) {
            ("f", true) => {
                self.open_find(cx);
                window.focus(crate::id("forge-find-field"));
            }
            ("w", true) => {
                if let Some(index) = self.showing_tab() {
                    self.close_tab(index, cx);
                }
            }
            ("[", true) => self.step_trail(true, cx),
            ("]", true) => self.step_trail(false, cx),
            ("tab", _) if modifiers.control => self.cycle_tab(!modifiers.shift, cx),
            ("escape", _) => self.dismiss_layer(cx),
            _ => {}
        }
    }

    pub(crate) fn point(&mut self, pointed: Option<Pointed>, cx: &mut Context<Self>) {
        let kept = match (&self.editor.pointed, &pointed) {
            (Some(was), Some(now)) => was.names(now),
            (was, now) => was.is_none() && now.is_none(),
        };
        if !kept {
            self.editor.pointed = pointed;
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
            [one] => self.jump(one.path.clone(), one.oid.clone(), one.line, cx),
            _ => {
                self.editor.choices = Some(Choices {
                    name: name.to_owned(),
                    at,
                    definitions,
                });
                cx.notify();
            }
        }
    }

    pub(crate) fn close_choices(&mut self, cx: &mut Context<Self>) {
        self.editor.choices = None;
        cx.notify();
    }

    pub(crate) fn jump(&mut self, path: Vec<u8>, oid: String, line: usize, cx: &mut Context<Self>) {
        if let Some((from_path, from_oid)) = self.nav().blob.clone() {
            self.editor.back.push(Spot {
                path: from_path,
                oid: from_oid,
                line: self.editor.line.unwrap_or(1),
            });
        }
        self.editor.forward.clear();
        self.land(Spot { path, oid, line }, cx);
    }

    pub(crate) fn step_trail(&mut self, back: bool, cx: &mut Context<Self>) {
        let (from, to) = match back {
            true => (&mut self.editor.back, &mut self.editor.forward),
            false => (&mut self.editor.forward, &mut self.editor.back),
        };
        let Some(spot) = from.pop() else {
            return;
        };
        if let Some((path, oid)) = self.nav.blob.clone() {
            to.push(Spot {
                path,
                oid,
                line: self.editor.line.unwrap_or(1),
            });
        }
        self.land(spot, cx);
    }

    fn land(&mut self, spot: Spot, cx: &mut Context<Self>) {
        self.editor.choices = None;
        self.editor.pointed = None;
        self.editor.target = None;
        let moved = self
            .nav()
            .blob
            .as_ref()
            .is_none_or(|(path, _)| *path != spot.path);
        self.editor.line = Some(spot.line);
        self.editor
            .scroll
            .scroll_to_item(spot.line.saturating_sub(1), ScrollStrategy::Center);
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
        if self.edits_of(&path).next().is_some() {
            return;
        }
        self.open_in_tab(&path, &oid, true);
        self.editor.edits.push(Edit {
            by: self.my_account(),
            repo: self.repo_name(),
            path,
            rev: self.head_name(),
            head,
            base: oid,
            text: TextField::new(text),
            kept: false,
        });
        cx.notify();
    }

    pub(crate) fn cancel_edit(&mut self, cx: &mut Context<Self>) {
        let path = (self.nav().blob.clone()).map_or_else(Vec::new, |(path, _)| path);
        let edit = self.open_edit().or_else(|| self.edits_of(&path).next());
        if let Some(name) = edit.map(Edit::name) {
            self.end_edit(&name);
        }
        self.editor.commit = None;
        cx.notify();
    }

    pub(crate) fn open_commit_form(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.open_edit() else {
            return;
        };
        let name = crate::words::path_text(&edit.path);
        let file = name.rsplit('/').next().unwrap_or(&name).to_owned();
        self.editor.commit = Some(CommitForm {
            message: TextField::new(format!("Update {file}")),
            branch: TextField::new(format!("edit/{}", file.replace('.', "-"))),
            destination: Destination::NewBranch,
        });
        cx.notify();
    }

    pub(crate) fn close_commit_form(&mut self, cx: &mut Context<Self>) {
        if self.editor.saving == Some(Saving::Working) {
            return;
        }
        self.editor.commit = None;
        self.editor.saving = None;
        cx.notify();
    }

    pub(crate) fn pick_destination(&mut self, destination: Destination, cx: &mut Context<Self>) {
        if let Some(form) = &mut self.editor.commit {
            form.destination = destination;
        }
        cx.notify();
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
