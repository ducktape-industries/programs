//! What Pages does: follows the session, links and duckfs; reads the trees, names and pages; opens
//! a page and saves it on the events that end an edit; and runs what a block's keys and menus ask.
use view::methods::{ClipboardRead, ClipboardWrite, HostId, Submit};
use view::prelude::*;
use view::wire::{self, Mark, TextChange, TextMark, TextRange, WidgetCommand};

use crate::comments;
use crate::doc::{Caret, Doc, Merged, Opened, field_id};
use crate::inline::Inline;
use crate::md::Kind;
use crate::store::{self, Found};
use crate::{Draft, Menu, MenuKind, Pages, Saving, Side, words};

impl Pages {
    pub(crate) fn watch(&mut self, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.session_changed(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => view.open_link(&route, cx),
            Err(refusal) => cx.log_refused("the route", &refusal),
        })
        .detach();
        cx.follow::<Changes<files::Files>>((), |view, change, cx| match change {
            Ok(_) => view.files_moved(cx),
            Err(refusal) => cx.log_refused("files' live heads", &refusal),
        })
        .detach();
    }

    fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        self.chain = session.chain_id;
        if session.account == self.me {
            return cx.notify();
        }
        self.me = session.account;
        self.my_name = None;
        if let Some(me) = self.me {
            let read = store::name(cx.host(), me);
            cx.land(read, |view, name, cx| {
                view.my_name = name.ok().flatten();
                view.read_tree(cx);
                cx.notify();
            })
            .detach();
        }
        self.read_notes(cx);
        cx.notify();
    }

    pub(crate) fn home(&self) -> Option<String> {
        self.my_name.as_deref().map(store::home)
    }

    pub(crate) fn read_tree(&mut self, cx: &mut Context<Self>) {
        let read = store::tree(cx.host(), store::SHARED.to_owned());
        cx.load(self, read, |view| &mut view.shared);
        if let Some(home) = self.home() {
            let read = store::tree(cx.host(), home);
            cx.load(self, read, |view| &mut view.mine);
        }
    }

    pub(crate) fn read_names(&mut self, cx: &mut Context<Self>) {
        let read = store::names(cx.host());
        cx.land(read, |view, names, cx| {
            if let Ok(names) = names {
                view.names = names;
                cx.notify();
            }
        })
        .detach();
    }

    pub(crate) fn found(&self) -> Vec<Found> {
        let listed = |tree: &Loadable<Vec<Found>>| tree.ready().cloned().unwrap_or_default();
        let mut found = listed(&self.shared);
        found.extend(listed(&self.mine));
        found
    }

    fn open_link(&mut self, route: &str, cx: &mut Context<Self>) {
        let path = format!("/{}", route.trim_start_matches('/'));
        if store::is_page(&path) {
            self.open(path, cx);
        }
    }

    pub(crate) fn open(&mut self, path: String, cx: &mut Context<Self>) {
        let same = self.doc.as_ref().is_some_and(|doc| doc.opened.path == path);
        if same {
            return;
        }
        self.save(cx);
        self.reading = Some(path.clone());
        self.menu = None;
        self.selected.clear();
        self.talk = Default::default();
        let read = store::read(cx.host(), path.clone());
        cx.land(read, move |view, read, cx| {
            if view.reading.as_deref() != Some(path.as_str()) {
                return;
            }
            view.reading = None;
            match read {
                Ok(Some(opened)) => view.show(opened, cx),
                Ok(None) => {
                    let opened = Opened {
                        path,
                        ..Opened::default()
                    };
                    view.show(opened, cx);
                }
                Err(refusal) => view.note = Some(design::sentence(&refusal)),
            }
            cx.notify();
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
        self.save(cx);
        self.doc = None;
        self.kept = None;
        self.focus = None;
        self.menu = None;
        self.side = Side::None;
        self.talk = Default::default();
        cx.notify();
    }

    fn show(&mut self, opened: Opened, cx: &mut Context<Self>) {
        self.kept = Some(opened.path.clone());
        let doc = Doc::open(opened, &self.names);
        self.focus = doc.rows.first().map(|row| row.id);
        self.doc = Some(doc);
        self.saving = Saving::Saved;
        self.read_notes(cx);
    }

    pub(crate) fn new_page(&mut self, folder: String, cx: &mut Context<Self>) {
        let taken: Vec<String> = self.found().into_iter().map(|found| found.path).collect();
        let path = store::new_page(&folder, &taken);
        self.save(cx);
        let opened = Opened {
            path,
            text: format!("# {}\n", words::UNTITLED),
            ..Opened::default()
        };
        self.kept = Some(opened.path.clone());
        let mut doc = Doc::open(opened, &self.names);
        doc.opened.text = String::new();
        self.focus = doc.rows.first().map(|row| row.id);
        self.doc = Some(doc);
        self.talk = Default::default();
        self.saving = Saving::Edited;
        self.save(cx);
        cx.notify();
    }

    pub(crate) fn sub_page(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let page = doc.opened.path.clone();
        let Some(last) = self.focus.or_else(|| doc.rows.last().map(|row| row.id)) else {
            return;
        };
        self.sub_page_from(last, &page, cx);
    }

    fn sub_page_from(&mut self, after: u64, page: &str, cx: &mut Context<Self>) {
        let folder = store::sub_folder(page);
        let taken: Vec<String> = self.found().into_iter().map(|found| found.path).collect();
        let path = store::new_page(&folder, &taken);
        let Some(doc) = &mut self.doc else { return };
        let Some(row) = doc.add_after(after, Kind::Paragraph) else {
            return;
        };
        let name = words::page_name(&path);
        let mut link = Inline::plain(name.clone());
        link.marks.push(TextMark {
            range: TextRange::from(0..name.len()),
            mark: Mark::Link(relative(page, &path)),
        });
        if let Some(row) = doc.row_mut(row) {
            row.block.inline = link.clone();
            let mut field = view::TextField::default();
            field.reset_with(link.text, link.tokens, link.marks);
            row.field = field;
        }
        self.saving = Saving::Edited;
        self.save(cx);
        self.new_page(folder, cx);
    }

    fn files_moved(&mut self, cx: &mut Context<Self>) {
        self.read_tree(cx);
        let Some(doc) = &self.doc else { return };
        let path = doc.opened.path.clone();
        let stat = store::file_at(cx.host(), path.clone());
        cx.land(stat, move |view, stat, cx| {
            let Ok((snapshot, file)) = stat else { return };
            let Some(doc) = &mut view.doc else { return };
            if doc.opened.path != path {
                return;
            }
            match file == doc.opened.file {
                true => doc.opened.snapshot = snapshot,
                false => view.read_theirs(path, cx),
            }
        })
        .detach();
    }

    fn read_theirs(&mut self, path: String, cx: &mut Context<Self>) {
        let read = store::read(cx.host(), path.clone());
        cx.land(read, move |view, read, cx| {
            let Ok(Some(now)) = read else { return };
            let Some(doc) = &mut view.doc else { return };
            if doc.opened.path != path {
                return;
            }
            let Some(merged) = doc.read_back(now, &view.names) else {
                return;
            };
            view.merged(merged);
            view.saving = match doc_edited(view) {
                true => Saving::Edited,
                false => Saving::Saved,
            };
            cx.notify();
        })
        .detach();
    }

    fn merged(&mut self, merged: Merged) {
        if merged.conflicts > 0 {
            self.note = Some(words::CONFLICT.into());
        }
        let focus_gone = self
            .focus
            .is_some_and(|focus| self.doc.as_ref().and_then(|doc| doc.row(focus)).is_none());
        if focus_gone {
            self.focus = None;
        }
    }

    pub(crate) fn save(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        if self.saving == Saving::Sending {
            self.save_again = true;
            return;
        }
        if !doc.edited() {
            self.saving = Saving::Saved;
            return;
        }
        let text = doc.markdown();
        let opened = doc.opened.clone();
        let path = opened.path.clone();
        let message = format!("Pages: {}", words::page_name(&path));
        self.saving = Saving::Sending;
        let submitted = text.clone();
        if let Some(doc) = &mut self.doc {
            doc.sending = Some(text.clone());
        }
        let work = store::save_merging(cx.host(), opened, text, message, self.names.clone());
        cx.land(work, move |view, answer, cx| {
            let here = view.doc.as_ref().is_some_and(|doc| doc.opened.path == path);
            if let Some(doc) = view.doc.as_mut().filter(|_| here) {
                doc.sending = None;
            }
            if let (Ok((_, sent)), true) = (&answer, here) {
                let names = view.names.clone();
                let landed = view
                    .doc
                    .as_mut()
                    .map(|doc| doc.landed(&submitted, sent.clone(), &names));
                if let Some(merged) = landed {
                    view.merged(merged);
                }
            }
            view.saving = edited_or(view);
            match (answer, here) {
                (Ok((conflicts, sent)), true) => view.saved(sent, conflicts, cx),
                (Err(refusal), true) => view.saving = Saving::Refused(design::sentence(&refusal)),
                (Err(refusal), false) => view.note = Some(design::sentence(&refusal)),
                (Ok(_), false) => {}
            }
            if std::mem::take(&mut view.save_again) {
                view.save(cx);
            }
            cx.notify();
        })
        .detach();
        cx.notify();
    }

    fn saved(&mut self, sent: String, conflicts: usize, cx: &mut Context<Self>) {
        let Some(doc) = &mut self.doc else { return };
        let path = doc.opened.path.clone();
        let read = store::read(cx.host(), path.clone());
        cx.land(read, move |view, read, cx| {
            let Ok(Some(now)) = read else { return };
            let Some(doc) = &mut view.doc else { return };
            if doc.opened.path != path {
                return;
            }
            let merged = match doc.opened.text == sent {
                true => doc.read_back(now, &view.names),
                false => None,
            };
            if let Some(merged) = merged {
                view.merged(merged);
            }
            view.saving = match (conflicts, doc_edited(view)) {
                (0, true) => Saving::Edited,
                (0, false) => Saving::Saved,
                (both, _) => Saving::Merged(both),
            };
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn changed(
        &mut self,
        id: u64,
        change: &TextChange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let left = self.focus.is_some_and(|focus| focus != id);
        self.focus = Some(id);
        self.selected.clear();
        let Some(doc) = &mut self.doc else { return };
        let moved = doc.changed(id, change);
        if moved {
            self.saving = Saving::Edited;
        }
        if left {
            self.save(cx);
        }
        if let Some((caret, commands)) = self.doc.as_mut().and_then(|doc| doc.shortcut(id, change))
        {
            self.land(caret, commands, window);
            self.menu = None;
            return cx.notify();
        }
        self.typed(id, change);
        self.open_comment_under(id, change);
        self.link_under = link_under(change).map(|url| (id, url));
        cx.notify();
    }

    pub(crate) fn cell_changed(
        &mut self,
        id: u64,
        line: usize,
        column: usize,
        cx: &mut Context<Self>,
    ) {
        let left = self.focus.is_some_and(|focus| focus != id);
        self.focus = Some(id);
        let moved = self
            .doc
            .as_mut()
            .is_some_and(|doc| doc.cell_changed(id, line, column));
        if moved {
            self.saving = Saving::Edited;
        }
        if left {
            self.save(cx);
        }
        cx.notify();
    }

    fn typed(&mut self, id: u64, change: &TextChange) {
        let caret = change.cursor.start as usize;
        let composing = change.preedit.is_some();
        let text = &change.text;
        if let Some(menu) = &self.menu {
            let still = (menu.row == id) & (caret > menu.from);
            if !still | (menu.from > text.len()) {
                self.menu = None;
            }
            return;
        }
        let inserted = crate::doc::inserted(change);
        let before = |n: usize| caret.checked_sub(n).and_then(|at| text.get(at..caret));
        let at_word = |n: usize| {
            caret
                .checked_sub(n)
                .is_some_and(|at| (at == 0) || text[..at].ends_with([' ', '\n']))
        };
        let kind = match inserted {
            Some("/") if at_word(1) => Some((MenuKind::Blocks, 1)),
            Some("@") if at_word(1) => Some((MenuKind::People, 1)),
            Some("[") if before(2) == Some("[[") => Some((MenuKind::Pages, 2)),
            _ => None,
        };
        if let Some((kind, len)) = kind.filter(|_| !composing) {
            self.menu = Some(Menu {
                row: id,
                kind,
                from: caret - len,
                active: 0,
            });
        }
    }

    fn open_comment_under(&mut self, id: u64, change: &TextChange) {
        let caret = change.cursor.start;
        let on = change.marks.iter().flatten().find(|mark| {
            matches!(mark.mark, Mark::Comment { .. })
                & (mark.range.start <= caret)
                & (caret < mark.range.end)
        });
        let Some(on) = on else { return };
        let words = change
            .text
            .get(on.range.start as usize..on.range.end as usize);
        let notes = self.talk.notes.ready().cloned().unwrap_or_default();
        let note = notes
            .iter()
            .find(|note| !note.resolved & (Some(note.quote.as_str()) == words));
        if let Some(note) = note {
            self.talk.open = Some(note.seq);
            self.side = Side::Comments;
            let _ = id;
        }
    }

    pub(crate) fn land(&mut self, caret: Caret, commands: Vec<WidgetCommand>, window: &mut Window) {
        self.focus = Some(caret.row);
        for command in commands {
            window.dispatch(command);
        }
        window.focus(ElementId::Name(field_id(caret.row).into()));
    }

    pub(crate) fn keyed(
        &mut self,
        id: u64,
        key: &wire::keyboard::KeyState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(act) =
            crate::keys::act(key, self.menu.as_ref().is_some_and(|menu| menu.row == id))
        else {
            return;
        };
        self.act(id, act, window, cx);
    }

    pub(crate) fn act(
        &mut self,
        id: u64,
        act: crate::keys::Act,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::keys::Act;
        let Some(selection) = self
            .doc
            .as_ref()
            .and_then(|doc| doc.row(id))
            .map(|row| row.field.selection())
        else {
            return;
        };
        let menu_count = self.menu_choices().len().max(1);
        let Some(doc) = &mut self.doc else { return };
        let landed = match act {
            Act::Split => doc.split(id, selection.start),
            Act::JoinBack => doc.join_back(id),
            Act::JoinForward => doc.join_forward(id),
            Act::Up => doc.above(id).map(|above| {
                let at = doc.row(above).map_or(0, |row| row.field.text().len());
                (Caret { row: above, at }, Vec::new())
            }),
            Act::Down => doc
                .below(id)
                .map(|below| (Caret { row: below, at: 0 }, Vec::new())),
            Act::Mark(mark) => {
                doc.toggle_mark(id, mark, selection);
                None
            }
            Act::Link => {
                let url = doc.copy_words(id, selection.clone()).unwrap_or_default();
                let url = match url.contains("://") | url.starts_with('/') {
                    true => url,
                    false => String::from("https://"),
                };
                doc.toggle_mark(id, Mark::Link(url), selection);
                None
            }
            Act::Save => {
                self.save(cx);
                return cx.notify();
            }
            Act::Paste => {
                let ask = cx.host().ask::<ClipboardRead>(());
                cx.land(ask, move |view, clip, cx| {
                    let Ok(clip) = clip else { return };
                    view.pasted(id, selection, clip.text, cx);
                })
                .detach();
                return;
            }
            Act::Copy => {
                let words = doc.copy_words(id, selection);
                if let Some(words) = words.filter(|words| !words.is_empty()) {
                    cx.host().notify::<ClipboardWrite>(words);
                }
                return;
            }
            Act::Escape => {
                self.menu = None;
                self.selected = vec![id];
                window.focus("pages-paper");
                return cx.notify();
            }
            Act::MenuUp | Act::MenuDown => {
                let count = menu_count;
                if let Some(menu) = &mut self.menu {
                    menu.active = match act {
                        Act::MenuUp => (menu.active + count - 1) % count,
                        _ => (menu.active + 1) % count,
                    };
                }
                return cx.notify();
            }
            Act::MenuPick => {
                let active = self.menu.as_ref().map_or(0, |menu| menu.active);
                return self.pick(active, window, cx);
            }
            Act::MenuClose => {
                self.menu = None;
                return cx.notify();
            }
        };
        if let Some((caret, commands)) = landed {
            self.saving = edited_or(self);
            self.land(caret, commands, window);
        }
        self.menu = None;
        cx.notify();
    }

    fn pasted(
        &mut self,
        id: u64,
        range: std::ops::Range<usize>,
        text: String,
        cx: &mut Context<Self>,
    ) {
        let names = self.names.clone();
        let Some(doc) = &mut self.doc else { return };
        if let Some((caret, commands)) = doc.paste(id, range, &text, &names) {
            self.saving = Saving::Edited;
            self.focus = Some(caret.row);
            self.pending.extend(commands);
            self.pending_focus = Some(caret.row);
        }
        cx.notify();
    }

    pub(crate) fn menu_choices(&self) -> Vec<Choice> {
        let Some(menu) = &self.menu else {
            return Vec::new();
        };
        let Some(row) = self.doc.as_ref().and_then(|doc| doc.row(menu.row)) else {
            return Vec::new();
        };
        let text = row.field.text();
        let caret = row.field.selection().start;
        let skip = match menu.kind {
            MenuKind::Blocks | MenuKind::People => 1,
            MenuKind::Pages => 2,
            MenuKind::TurnInto => 0,
        };
        let query = text
            .get((menu.from + skip).min(caret)..caret)
            .unwrap_or_default()
            .to_lowercase();
        let hit = |label: &str| label.to_lowercase().contains(&query);
        match menu.kind {
            MenuKind::Blocks | MenuKind::TurnInto => {
                let mut kinds: Vec<Choice> = crate::keys::KINDS
                    .iter()
                    .filter(|(label, _, _)| hit(label))
                    .map(|(label, icon, kind)| Choice::Block(label, icon, kind()))
                    .collect();
                let sub_page = (menu.kind == MenuKind::Blocks) & hit(words::SUB_PAGE);
                if sub_page {
                    kinds.push(Choice::SubPage);
                }
                kinds
            }
            MenuKind::Pages => self
                .found()
                .into_iter()
                .filter(|found| !found.folder)
                .filter(|found| hit(&words::page_name(&found.path)))
                .map(|found| Choice::Page(found.path))
                .collect(),
            MenuKind::People => self
                .names
                .iter()
                .filter(|(_, name)| hit(name))
                .map(|(number, name)| Choice::Person(*number, name.clone()))
                .collect(),
        }
    }

    pub(crate) fn pick(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let choice = self.menu_choices().into_iter().nth(index);
        let Some(menu) = self.menu.take() else { return };
        let Some(choice) = choice else {
            return cx.notify();
        };
        let page = self
            .doc
            .as_ref()
            .map(|doc| doc.opened.path.clone())
            .unwrap_or_default();
        let Some(doc) = &mut self.doc else { return };
        let Some(row) = doc.row(menu.row) else { return };
        let caret = row.field.selection().start.max(menu.from);
        let mut inline = row.block.inline.clone();
        let typed = menu.from..caret.min(inline.text.len());
        let (head, tail) = (
            inline.slice(0..typed.start),
            inline.slice(typed.end..inline.text.len()),
        );
        let mut joined = head;
        match choice {
            Choice::SubPage => {
                joined.append(&tail);
                let at = typed.start;
                let row = doc.row_mut(menu.row).expect("the menu's row");
                row.block.inline = joined;
                let command = row
                    .field
                    .replace(field_id(menu.row), typed.clone(), "", None, at);
                self.land(Caret { row: menu.row, at }, vec![command], window);
                return self.sub_page_from(menu.row, &page, cx);
            }
            Choice::Block(_, _, kind) => {
                joined.append(&tail);
                inline = joined;
                let at = typed.start;
                let row = doc.row_mut(menu.row).expect("the menu's row");
                row.block.inline = inline.clone();
                let commands =
                    vec![
                        row.field
                            .replace(field_id(menu.row), typed.clone(), "", None, at),
                    ];
                match kind {
                    Kind::Divider | Kind::Table { .. } | Kind::Image { .. } => {
                        let next = doc.add_after(menu.row, kind);
                        self.land(Caret { row: menu.row, at }, commands, window);
                        let _ = next;
                    }
                    kind => {
                        doc.turn_into(menu.row, kind);
                        self.land(Caret { row: menu.row, at }, commands, window);
                    }
                }
            }
            Choice::Page(path) => {
                let name = words::page_name(&path);
                let start = joined.text.len();
                joined.append(&Inline::plain(name));
                let end = joined.text.len();
                joined.marks.push(TextMark {
                    range: TextRange::from(start..end),
                    mark: Mark::Link(relative(&page, &path)),
                });
                joined.append(&Inline::plain(" "));
                let at = joined.text.len();
                joined.append(&tail);
                self.reseed(menu.row, joined, at, window);
            }
            Choice::Person(number, name) => {
                let start = joined.text.len();
                let mention = Inline {
                    text: format!("@{name}"),
                    marks: Vec::new(),
                    tokens: vec![wire::TextToken {
                        range: TextRange::from(0..name.len() + 1),
                        id: format!("<@{number}>"),
                    }],
                };
                joined.append(&mention);
                joined.append(&Inline::plain(" "));
                let _ = start;
                let at = joined.text.len();
                joined.append(&tail);
                self.reseed(menu.row, joined, at, window);
            }
        }
        self.saving = Saving::Edited;
        cx.notify();
    }

    fn reseed(&mut self, id: u64, inline: Inline, at: usize, window: &mut Window) {
        let Some(doc) = &mut self.doc else { return };
        let Some(row) = doc.row_mut(id) else { return };
        row.block.inline = inline.clone();
        let mut field = view::TextField::default();
        let comments: Vec<TextMark> = row.comments.clone();
        let mut marks = inline.marks.clone();
        marks.extend(comments);
        field.reset_with(inline.text.clone(), inline.tokens.clone(), marks);
        let command = field.replace(field_id(id), at..at, "", None, at);
        row.field = field;
        self.land(Caret { row: id, at }, vec![command], window);
    }

    pub(crate) fn turn(&mut self, id: u64, kind: Kind, cx: &mut Context<Self>) {
        let Some(doc) = &mut self.doc else { return };
        doc.turn_into(id, kind);
        self.saving = Saving::Edited;
        self.menu = None;
        cx.notify();
    }

    pub(crate) fn mark_selection(
        &mut self,
        mark: Mark,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.focus else { return };
        let act = match mark {
            Mark::Link(_) => crate::keys::Act::Link,
            mark => crate::keys::Act::Mark(mark),
        };
        self.act(id, act, window, cx);
        window.focus(ElementId::Name(field_id(id).into()));
    }

    pub(crate) fn copy_selected(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        if self.selected.is_empty() {
            return;
        }
        cx.host().notify::<ClipboardWrite>(doc.copy(&self.selected));
    }

    pub(crate) fn delete_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = &mut self.doc else { return };
        let mut landing = None;
        for id in std::mem::take(&mut self.selected) {
            landing = doc.remove_row(id);
        }
        self.saving = edited_or(self);
        if let Some(row) = landing {
            self.land(Caret { row, at: 0 }, Vec::new(), window);
        }
        cx.notify();
    }

    pub(crate) fn select_more(&mut self, down: bool, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let Some(last) = self.selected.last().copied() else {
            return;
        };
        let next = match down {
            true => doc.below(last),
            false => doc.above(last),
        };
        if let Some(next) = next.filter(|next| !self.selected.contains(next)) {
            self.selected.push(next);
        }
        cx.notify();
    }

    pub(crate) fn toggle(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(doc) = &mut self.doc {
            doc.toggle_open(id);
        }
        cx.notify();
    }

    pub(crate) fn check(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(doc) = &mut self.doc {
            doc.check(id);
        }
        self.saving = Saving::Edited;
        self.save(cx);
        cx.notify();
    }

    pub(crate) fn end_of_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = &mut self.doc else { return };
        let Some(last) = doc.rows.last() else { return };
        let last_id = last.id;
        let blank = (last.block.kind == Kind::Paragraph) & last.block.inline.text.is_empty();
        let row = match blank {
            true => Some(last_id),
            false => doc.add_after(last_id, Kind::Paragraph),
        };
        let Some(row) = row else { return };
        self.land(Caret { row, at: 0 }, Vec::new(), window);
        cx.notify();
    }

    pub(crate) fn add_block(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = &mut self.doc else { return };
        let after = self.focus.or_else(|| doc.rows.last().map(|row| row.id));
        let Some(after) = after else { return };
        let Some(new) = doc.add_after(after, Kind::Paragraph) else {
            return;
        };
        self.menu = Some(Menu {
            row: new,
            kind: MenuKind::TurnInto,
            from: 0,
            active: 0,
        });
        self.land(Caret { row: new, at: 0 }, Vec::new(), window);
        cx.notify();
    }

    pub(crate) fn turn_into_menu(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.focus else { return };
        self.menu = Some(Menu {
            row,
            kind: MenuKind::TurnInto,
            from: 0,
            active: 0,
        });
        cx.notify();
    }

    pub(crate) fn show_side(&mut self, side: Side, cx: &mut Context<Self>) {
        self.side = match self.side == side {
            true => Side::None,
            false => side,
        };
        cx.notify();
    }

    pub(crate) fn stand_notes(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else {
            self.talk.standing = None;
            return;
        };
        let path = doc.opened.path.clone();
        let me = self.me;
        let held = self
            .talk
            .standing
            .as_ref()
            .is_some_and(|held| held.asks(comments::roots(&path, me, None)));
        if held {
            return;
        }
        let standing = cx.watch(
            comments::roots(&path, me, None),
            |view, pushed, cx| match pushed {
                Pushed::Answer(page) => match page.next {
                    Some(_) => view.read_notes(cx),
                    None => {
                        view.talk.notes = Loadable::Ready(comments::notes_of(&page.items));
                        if let Some(open) = view.talk.open {
                            view.read_thread(open, cx);
                        }
                        cx.notify();
                    }
                },
                Pushed::Refused(refusal) if comments::is_missing_room(&refusal) => {
                    view.talk.notes = Loadable::Ready(Vec::new());
                    cx.notify();
                }
                Pushed::Refused(refusal) => cx.log_refused("the page's comments", &refusal),
                Pushed::Moved | Pushed::Ended(_) => view.read_notes(cx),
            },
        );
        self.talk.standing = Some(standing);
    }

    pub(crate) fn read_notes(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let read = comments::notes(cx.host(), doc.opened.path.clone(), self.me);
        cx.load(self, read, |view| &mut view.talk.notes);
        if let Some(open) = self.talk.open {
            self.read_thread(open, cx);
        }
    }

    fn read_thread(&mut self, root: u64, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let read = comments::thread(cx.host(), doc.opened.path.clone(), root);
        cx.load(self, read, |view| &mut view.talk.said);
    }

    pub(crate) fn open_note(&mut self, seq: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.talk.open = Some(seq);
        self.side = Side::Comments;
        self.talk.said = Loadable::Idle;
        self.read_thread(seq, cx);
        let notes = self.talk.notes.ready().cloned().unwrap_or_default();
        let found = notes
            .iter()
            .find(|note| note.seq == seq)
            .and_then(|note| self.anchor(&note.quote));
        if let Some((row, range)) = found {
            self.reveals += 1;
            self.reveal = Some((row, self.reveals));
            self.focus = Some(row);
            window.focus(ElementId::Name(field_id(row).into()));
            window.dispatch(WidgetCommand::Select {
                target: vec![wire::ElementIdWire::Name(field_id(row).into())],
                start: range.start as u32,
                end: range.end as u32,
            });
        }
        cx.notify();
    }

    pub(crate) fn anchor(&self, quote: &str) -> Option<(u64, std::ops::Range<usize>)> {
        let doc = self.doc.as_ref()?;
        if quote.is_empty() {
            return None;
        }
        doc.order().into_iter().find_map(|id| {
            let text = &doc.row(id)?.block.inline.text;
            let at = text.find(quote)?;
            Some((id, at..at + quote.len()))
        })
    }

    pub(crate) fn settle_comments(&mut self) {
        let notes = self.talk.notes.ready().cloned().unwrap_or_default();
        let open = self.talk.open;
        let mut marks: std::collections::BTreeMap<u64, Vec<TextMark>> = Default::default();
        for note in notes.iter().filter(|note| !note.resolved) {
            if let Some((row, range)) = self.anchor(&note.quote) {
                marks.entry(row).or_default().push(TextMark {
                    range: TextRange::from(range),
                    mark: Mark::Comment {
                        chosen: open == Some(note.seq),
                    },
                });
            }
        }
        let Some(doc) = &mut self.doc else { return };
        for id in doc.order() {
            let mine = marks.remove(&id).unwrap_or_default();
            if let Some(row) = doc.row_mut(id) {
                row.set_comments(mine);
            }
        }
    }

    pub(crate) fn start_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.focus else { return };
        let Some(doc) = &self.doc else { return };
        let Some(row) = doc.row(id) else { return };
        let range = row.field.selection();
        let quote = row
            .block
            .inline
            .text
            .get(range)
            .unwrap_or_default()
            .trim()
            .to_owned();
        if quote.is_empty() {
            return;
        }
        self.talk.draft = Some(Draft {
            quote,
            field: view::TextField::default(),
        });
        self.talk.open = None;
        self.side = Side::Comments;
        window.focus("pages-comment-draft");
        cx.notify();
    }

    pub(crate) fn send_comment(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let Some(draft) = &self.talk.draft else {
            return;
        };
        let text = draft.field.text().trim().to_owned();
        if text.is_empty() | self.talk.sending {
            return;
        }
        let path = doc.opened.path.clone();
        let quote = draft.quote.clone();
        self.talk.sending = true;
        let host = cx.host();
        let work = async move {
            let id = host.ask::<HostId>("comment".into()).await?;
            let op = comments::comment(&path, id.clone(), &quote, &text);
            match host.ask::<Submit<chat::Chat>>(op.clone()).await {
                Err(refusal) if comments::is_missing_room(&refusal) => {
                    host.ask::<Submit<chat::Chat>>(comments::opening(&path))
                        .await?;
                    host.ask::<Submit<chat::Chat>>(op).await
                }
                other => other,
            }
        };
        cx.land(work, |view, answer, cx| {
            view.talk.sending = false;
            match answer {
                Ok(_) => view.talk.draft = None,
                Err(refusal) => view.note = Some(design::sentence(&refusal)),
            }
            view.read_notes(cx);
            cx.notify();
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn send_reply(&mut self, cx: &mut Context<Self>) {
        let (Some(doc), Some(root)) = (&self.doc, self.talk.open) else {
            return;
        };
        let text = self.talk.reply.text().trim().to_owned();
        if text.is_empty() | self.talk.sending {
            return;
        }
        let path = doc.opened.path.clone();
        self.talk.sending = true;
        let host = cx.host();
        let work = async move {
            let id = host.ask::<HostId>("reply".into()).await?;
            host.ask::<Submit<chat::Chat>>(comments::reply(&path, id, root, &text))
                .await
        };
        cx.land(work, |view, answer, cx| {
            view.talk.sending = false;
            match answer {
                Ok(_) => view.talk.reply.reset(""),
                Err(refusal) => view.note = Some(design::sentence(&refusal)),
            }
            view.read_notes(cx);
            cx.notify();
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn resolve(&mut self, seq: u64, resolved: bool, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let op = comments::resolve(&doc.opened.path, seq, resolved);
        let ask = cx.host().ask::<Submit<chat::Chat>>(op);
        cx.land(ask, |view, answer, cx| {
            if let Err(refusal) = answer {
                view.note = Some(design::sentence(&refusal));
            }
            view.read_notes(cx);
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn settle_pictures(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let page = doc.opened.path.clone();
        let wanted: Vec<String> = doc
            .order()
            .into_iter()
            .filter_map(|id| match &doc.row(id)?.block.kind {
                Kind::Image { url } => link_target(&page, url),
                _ => None,
            })
            .filter(|path| !self.pictures.contains_key(path))
            .collect();
        for path in wanted {
            self.pictures.insert(path.clone(), Loadable::Idle);
            let read = store::picture(cx.host(), path.clone());
            cx.land(read, move |view, picture, cx| {
                view.pictures.insert(path, Loadable::from(picture));
                cx.notify();
            })
            .detach();
        }
    }

    pub(crate) fn follow(&mut self, url: String, cx: &mut Context<Self>) {
        let page = self
            .doc
            .as_ref()
            .map(|doc| doc.opened.path.clone())
            .unwrap_or_default();
        match link_target(&page, &url).filter(|path| store::is_page(path)) {
            Some(path) => self.open(path, cx),
            None => cx.host().open_link(&url),
        }
    }

    pub(crate) fn room_link(&self) -> Option<String> {
        let doc = self.doc.as_ref()?;
        ducklink::mint(&self.chain, "chat", &[&comments::room_id(&doc.opened.path)])
    }

    pub(crate) fn open_in_chat(&self, cx: &mut Context<Self>) {
        if let Some(link) = self.room_link() {
            cx.host().open_link(&link);
        }
    }
}

/// One row of a block's menu.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Choice {
    Block(&'static str, &'static str, Kind),
    SubPage,
    Page(String),
    Person(u64, String),
}

fn link_under(change: &TextChange) -> Option<String> {
    let caret = change.cursor.start;
    let collapsed = change.cursor.start == change.cursor.end;
    change
        .marks
        .iter()
        .flatten()
        .find_map(|mark| match &mark.mark {
            Mark::Link(url)
                if collapsed & (mark.range.start < caret) & (caret < mark.range.end) =>
            {
                Some(url.clone())
            }
            _ => None,
        })
}

fn doc_edited(view: &Pages) -> bool {
    view.doc.as_ref().is_some_and(Doc::edited)
}

fn edited_or(view: &Pages) -> Saving {
    match doc_edited(view) {
        true => Saving::Edited,
        false => Saving::Saved,
    }
}

pub(crate) fn relative(from: &str, to: &str) -> String {
    let from_dir: Vec<&str> = from.split('/').filter(|part| !part.is_empty()).collect();
    let from_dir = &from_dir[..from_dir.len().saturating_sub(1)];
    let target: Vec<&str> = to.split('/').filter(|part| !part.is_empty()).collect();
    let common = from_dir
        .iter()
        .zip(&target)
        .take_while(|(a, b)| a == b)
        .count();
    let mut parts: Vec<String> = vec!["..".into(); from_dir.len() - common];
    parts.extend(target[common..].iter().map(|part| (*part).to_owned()));
    let joined = parts.join("/");
    match joined.contains(' ') {
        true => format!("<{joined}>"),
        false => joined,
    }
}

pub(crate) fn resolve_link(from: &str, link: &str) -> String {
    let link = link.trim_start_matches('<').trim_end_matches('>');
    if link.starts_with('/') {
        return link.to_owned();
    }
    let mut parts: Vec<&str> = from.split('/').filter(|part| !part.is_empty()).collect();
    parts.pop();
    for part in link.split('/') {
        match part {
            ".." => {
                parts.pop();
            }
            "." | "" => {}
            part => parts.push(part),
        }
    }
    format!("/{}", parts.join("/"))
}

pub(crate) fn link_target(page: &str, url: &str) -> Option<String> {
    let web = url.contains("://");
    match web {
        true => None,
        false => Some(resolve_link(page, url)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_links_its_neighbours_relatively_and_reads_them_back() {
        let from = "/shared/pages/design/a.md";
        assert_eq!(relative(from, "/shared/pages/design/b.md"), "b.md");
        assert_eq!(relative(from, "/shared/pages/c.md"), "../c.md");
        assert_eq!(relative(from, "/shared/pages/design/a/d.md"), "a/d.md");
        for to in [
            "/shared/pages/design/b.md",
            "/shared/pages/c.md",
            "/shared/pages/design/a/d.md",
        ] {
            assert_eq!(resolve_link(from, &relative(from, to)), to);
        }
        assert_eq!(link_target(from, "https://x.y"), None);
    }
}
