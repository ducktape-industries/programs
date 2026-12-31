//! What a page's blocks do as they are edited: each change the host tells, the keys and menus a
//! block runs, the block in hand, the blocks selected and moved, and the page's pictures
//! and links.
use std::collections::BTreeMap;

use file_reads::picked::only_names;
use pages_contract::{TITLE, markdown, text};
use serde::{Deserialize, Serialize};
use view::accounts::{Found, Names, Principal};
use view::methods::{ClipboardFiles, ClipboardWrite, Pasted};
use view::prelude::*;
use view::renamed::Renames;
use view::wire::{self, ChangedBy, Mark, TextChange, TextMark, TextRange, WidgetCommand};

use crate::block::{Kind, Shape};
use crate::blocks::opens_at_first;
use crate::columns::Sizing;
use crate::doc::{Ask, Caret, Drawn, Row, taken};
use crate::find::Place;
use crate::focus::Focus;
use crate::inline::Inline;
use crate::open_page::Picture;
use crate::page_lines;
use crate::pictures::{Held, To, look_at};
use crate::pointer::{Pointer, Selection};
use crate::things::Wants;
use crate::unsent::Key;
use crate::{Menu, MenuKind, Pages, Side, words};

fn is_put_in_by_the_view(change: &TextChange) -> bool {
    change.by == Some(ChangedBy::View)
}

impl Pages {
    pub(crate) fn changed(
        &mut self,
        id: u64,
        change: &TextChange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.is_told_by_its_field(id, change) {
            return;
        }
        let answers = (self.doc.as_ref())
            .and_then(|doc| doc.row(id))
            .is_some_and(Row::is_answering);
        let by_the_view = is_put_in_by_the_view(change);
        if !answers & !by_the_view & !self.open_page.pointer.across() {
            self.open_page.focus.types_in(Place::Block(id), id);
            self.open_page.selected.clear();
        }
        let Some(doc) = &mut self.doc else { return };
        let (moved, ask) = doc.changed(id, change);
        self.open_page.pending.extend(ask.map(|ask| (id, ask)));
        if moved {
            self.open_page.struck.remove(&id);
            self.edited(cx);
        }
        let is_in_hand = self.open_page.focus.row() == Some(id);
        if by_the_view & !is_in_hand {
            return cx.notify();
        }
        if let Some((caret, commands)) = self.doc.as_mut().and_then(|doc| doc.shortcut(id, change))
        {
            self.edited(cx);
            self.land(caret, commands, window);
            self.open_page.menu = None;
            return cx.notify();
        }
        self.typed(id, change);
        let caret = Some(change.cursor.range()).filter(|chosen| chosen.is_empty());
        let row = self.doc.as_ref().and_then(|doc| doc.row(id));
        let worded = row.filter(|row| row.block.kind.has_inline());
        let link = (worded.zip(caret)).and_then(|(row, caret)| row.block.inline.link_over(&caret));
        let under = link.map(|(_, leads)| (id, leads));
        if self.open_page.link_under != under {
            self.open_page.link_under = under;
            self.settle_labels(cx);
        }
        cx.notify();
    }

    pub(crate) fn cell_changed(
        &mut self,
        table: u64,
        cell: u64,
        change: &TextChange,
        cx: &mut Context<Self>,
    ) {
        if !self.is_told_by_its_field(cell, change) {
            return;
        }
        let answers = (self.doc.as_ref())
            .and_then(|doc| doc.row(table))
            .is_some_and(|row| row.is_answering_in(cell));
        if !answers & !is_put_in_by_the_view(change) {
            let place = Place::Cell(table, cell);
            let line = self.line_block(place);
            self.open_page.focus.types_in(place, line);
            self.shows_the_cell(place);
        }
        let Some(doc) = &mut self.doc else { return };
        let (moved, ask) = doc.cell_changed(table, cell, change);
        self.open_page.pending.extend(ask.map(|ask| (cell, ask)));
        if moved {
            self.edited(cx);
        }
        cx.notify();
    }

    fn is_told_by_its_field(&self, block: u64, change: &TextChange) -> bool {
        (self.doc.as_ref()).is_some_and(|doc| doc.is_told_by_its_field(block, change))
    }

    fn typed(&mut self, id: u64, change: &TextChange) {
        let Some(row) = self.doc.as_ref().and_then(|doc| doc.row(id)) else {
            return;
        };
        let caret = row.selection().start;
        let is_typed_now = change.preedit.is_none() & (change.by != Some(ChangedBy::History));
        let text = &row.block.inline.text;
        if let Some(menu) = &mut self.open_page.menu {
            let is_its_line = menu.row == id;
            let still_searches = is_its_line & menu.search(text, caret).is_some();
            if still_searches & change.edit.is_some() {
                menu.highlight.restart();
            }
            let still_waits_for_a_press =
                is_its_line & !menu.searches() & is_put_in_by_the_view(change);
            if still_searches | still_waits_for_a_press {
                return;
            }
            self.open_page.menu = None;
        }
        let inserted = crate::doc::inserted(change);
        let before = |n: usize| caret.checked_sub(n).and_then(|at| text.get(at..caret));
        let at_word = |n: usize| {
            caret
                .checked_sub(n)
                .is_some_and(|at| (at == 0) || text[..at].ends_with([' ', '\n']))
        };
        let kind = match inserted {
            Some("/") if (before(1) == inserted) && at_word(1) => Some((MenuKind::Blocks, 1)),
            Some("@") if (before(1) == inserted) && at_word(1) => Some((MenuKind::People, 1)),
            Some("[") if before(2) == Some("[[") => Some((MenuKind::Pages, 2)),
            _ => None,
        };
        if let Some((kind, len)) = kind.filter(|_| is_typed_now) {
            self.open_page.menu = Some(Menu {
                row: id,
                kind,
                from: caret - len,
                highlight: Default::default(),
            });
        }
    }

    pub(crate) fn land(&mut self, caret: Caret, commands: Vec<WidgetCommand>, window: &mut Window) {
        for command in commands {
            window.dispatch(command);
        }
        self.focus_row(caret.row, window);
    }

    pub(crate) fn keyed(
        &mut self,
        id: u64,
        key: &wire::keyboard::KeyState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let asked = crate::keys::asked_by(key, cx);
        let Some(act) = asked.or_else(|| crate::keys::act(key, self.menu_keys(id))) else {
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
            .map(Row::selection)
        else {
            return;
        };
        let comes_to = match act {
            Act::JoinBack | Act::JoinForward => {
                (self.doc.as_ref()).and_then(|doc| doc.picture_beside(id, act == Act::JoinForward))
            }
            _ => None,
        };
        if let Some(picture) = comes_to {
            return self.comes_to_a_picture(id, picture, window, cx);
        }
        let Some(doc) = &mut self.doc else { return };
        let landed = match act {
            Act::Split if id == TITLE => doc.split(id, selection.end..selection.end),
            Act::Split => doc.split(id, selection),
            Act::JoinBack => doc.join_back(id),
            Act::JoinForward => doc.join_forward(id),
            Act::Indent => doc.indent(id, selection.start),
            Act::Outdent => doc.outdent(id, selection.start),
            Act::Up | Act::Down => {
                self.open_page.menu = None;
                return self.step_words(Place::Block(id), act == Act::Down, window, cx);
            }
            Act::Mark(mark) => {
                doc.toggle_mark(id, mark, selection);
                self.edited(cx);
                None
            }
            Act::Link => return self.link_words(id, window, cx),
            Act::Save => {
                self.save(cx);
                return cx.notify();
            }
            Act::Paste => return self.paste_clipboard(id, cx),
            Act::Copy => {
                let words = doc.copy_words(id, selection);
                if let Some(words) = words.filter(|words| !words.is_empty()) {
                    self.take_to_clipboard(words, cx);
                }
                return;
            }
            Act::Comment => {
                self.open_page.menu = None;
                return self.open_comments(id, cx);
            }
            Act::Escape if self.open_page.talk.open == Some(id) => return self.close_comments(cx),
            Act::Escape => {
                self.open_page.menu = None;
                self.open_page.selected = Selection::new(id, id, vec![id]).by_keys();
                self.focus_off("pages-paper", window);
                return cx.notify();
            }
            Act::MenuUp | Act::MenuDown => {
                let step = match act {
                    Act::MenuUp => mention_view::Step::Previous,
                    _ => mention_view::Step::Next,
                };
                let choices = self.menu_choices().len();
                let rows = mention_view::menu_rows(std::iter::repeat_n(None, choices));
                if let Some(menu) = &mut self.open_page.menu {
                    menu.highlight.step(step, &rows);
                }
                return cx.notify();
            }
            Act::MenuPick => {
                let choices = self.menu_choices().len();
                let picked =
                    (self.open_page.menu.as_ref()).and_then(|menu| menu.highlight.picked(choices));
                let Some(index) = picked else {
                    self.open_page.menu = None;
                    return cx.notify();
                };
                return self.pick(index, window, cx);
            }
            Act::MenuClose => {
                self.open_page.menu = None;
                return cx.notify();
            }
        };
        if let Some((caret, commands)) = landed {
            self.edited(cx);
            self.land(caret, commands, window);
        }
        self.open_page.menu = None;
        cx.notify();
    }

    /// The keys come to a picture as to a block, and take the line they left with them if it was empty.
    fn comes_to_a_picture(
        &mut self,
        from: u64,
        picture: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = &mut self.doc else { return };
        if doc.gives_its_place(from) {
            doc.remove_row(from);
            self.edited(cx);
        }
        self.select_by_keys(picture, picture, window, cx);
    }

    fn step_words(&mut self, from: Place, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        let next = (self.doc.as_ref()).and_then(|doc| doc.words_beside(from, down));
        if let Some(next) = next {
            self.brings_to_words(next, window);
        }
        cx.notify();
    }

    pub(crate) fn cell_keyed(
        &mut self,
        cell: Place,
        key: &wire::keyboard::KeyState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::keys::{Act, MenuKeys};
        let asked = crate::keys::asked_by(key, cx);
        match asked.or_else(|| crate::keys::act(key, MenuKeys::Shut)) {
            Some(act @ (Act::Up | Act::Down)) => {
                self.step_words(cell, act == Act::Down, window, cx)
            }
            Some(Act::Split) => self.next_row(cell, window, cx),
            Some(Act::JoinBack) => self.rub_out_row(cell, window, cx),
            Some(Act::Escape) if self.open_page.talk.open == Some(cell.words()) => {
                self.close_comments(cx)
            }
            Some(act @ (Act::Escape | Act::Comment)) => self.act(cell.row(), act, window, cx),
            _ => {}
        }
    }

    fn next_row(&mut self, from: Place, window: &mut Window, cx: &mut Context<Self>) {
        let (Place::Cell(table, cell), Some(doc)) = (from, &mut self.doc) else {
            return;
        };
        if let Some(below) = doc.cell_below(table, cell) {
            self.brings_to_words(below, window);
            return cx.notify();
        }
        let new = doc.reshape(table, cell, Ask::AddRow);
        self.lands_in(new, window, cx);
    }

    pub(crate) fn cell_in_hand(&self) -> Option<Place> {
        let at = self.open_page.focus.cell()?;
        let table = self.doc.as_ref()?.row(at.row())?;
        table.line_holding(at.words())?;
        Some(at)
    }

    pub(crate) fn reshape(&mut self, ask: Ask, window: &mut Window, cx: &mut Context<Self>) {
        let held = self.cell_in_hand().zip(self.doc.as_mut());
        let Some((Place::Cell(table, cell), doc)) = held else {
            return;
        };
        let lands = doc.reshape(table, cell, ask);
        self.lands_in(lands, window, cx);
    }

    fn rub_out_row(&mut self, from: Place, window: &mut Window, cx: &mut Context<Self>) {
        let (Place::Cell(table, cell), Some(doc)) = (from, &mut self.doc) else {
            return;
        };
        let above = doc.rub_out(table, cell);
        self.lands_in(above, window, cx);
    }

    fn lands_in(&mut self, place: Option<Place>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(place) = place else { return };
        self.edited(cx);
        self.brings_to_words(place, window);
        cx.notify();
    }

    fn paste_clipboard(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(here) = self.open_key() else { return };
        let ask = cx.host().ask::<ClipboardFiles>(());
        cx.land(ask, move |view, clip, cx| {
            match clip {
                Ok(clip) => view.takes_clip(here, id, clip, cx),
                Err(refusal) if view.is_open(here) => {
                    view.note = Some(view::design::sentence(&refusal));
                }
                Err(_) => {}
            }
            cx.notify();
        })
        .detach();
    }

    /// Words win over a picture that came with them, but for those that only name the files.
    fn takes_clip(&mut self, here: Key, id: u64, clip: Pasted, cx: &mut Context<Self>) {
        let files = Held::each(&cx.host(), clip.files);
        let text = clip.text;
        if !self.is_open(here) {
            return;
        }
        if files.is_empty() & text.is_empty() {
            self.says_of_the_page(words::NOTHING_TO_PASTE.to_owned());
            return;
        }
        (self.open_page.said).take_if(|said| *said == words::NOTHING_TO_PASTE);
        self.open_page.menu.take_if(|menu| !menu.searches());
        let names: Vec<&str> = files.iter().map(Held::name).collect();
        let is_words = files.is_empty() | !only_names(&text, &names);
        if is_words {
            return self.pasted(id, text, cx);
        }
        let looked = look_at(cx.host(), here.1, files);
        cx.hear(looked, move |view, seen, cx| {
            let is_words = seen.is_no_picture() & !text.is_empty();
            match (is_words, view.is_open(here)) {
                (true, true) => view.pasted(id, text, cx),
                (true, false) => {}
                (false, _) => view.puts(here, To::Caret(id), seen, cx),
            }
        })
        .detach();
    }

    fn pasted(&mut self, id: u64, text: String, cx: &mut Context<Self>) {
        let mentioned = pages_contract::markdown::mentioned(&text);
        let names = self.accounts.names();
        let are_known = mentioned.iter().all(|account| names.holds(*account));
        if are_known {
            let names = names.clone();
            return self.paste(id, &text, &names, cx);
        }
        let (host, here) = (cx.host(), self.open_key());
        let read = async move { view::accounts::named(&host, mentioned).await };
        cx.land(read, move |view, names, cx| {
            if view.open_key() == here {
                view.paste(id, &text, &names.unwrap_or_default(), cx);
            }
        })
        .detach();
    }

    fn paste(&mut self, id: u64, text: &str, names: &Names, cx: &mut Context<Self>) {
        let mentioned = pages_contract::markdown::mentioned(text).into_iter();
        let called = |account| {
            let name = names.name(&Principal::Account(account))?;
            Some((account, name.to_owned()))
        };
        let names = mentioned.filter_map(called).collect();
        let Some(doc) = &mut self.doc else { return };
        let Some(range) = doc.row(id).map(Row::selection) else {
            return;
        };
        if let Some((caret, commands)) = doc.paste(id, range, text, &names) {
            self.edited(cx);
            self.open_page.focus = Focus::on(Some(caret.row));
            let asks = commands.into_iter().map(|command| (caret.row, command));
            self.open_page.pending.extend(asks);
            self.open_page.pending_focus = Some(Place::Block(caret.row));
            if outside_view::is_typed(text) {
                self.makes_a_card(caret.row, text.trim(), Wants::Pasted, cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn menu_keys(&self, row: u64) -> crate::keys::MenuKeys {
        use crate::keys::MenuKeys;
        let open_here = self
            .open_page
            .menu
            .as_ref()
            .is_some_and(|menu| menu.row == row);
        if !open_here {
            return MenuKeys::Shut;
        }
        match self.menu_choices().is_empty() {
            true => MenuKeys::Empty,
            false => MenuKeys::Choosing,
        }
    }

    fn menu_asked(&self) -> Option<(&Menu, String)> {
        let menu = self.open_page.menu.as_ref()?;
        let row = self.doc.as_ref().and_then(|doc| doc.row(menu.row))?;
        let search = menu.search(&row.block.inline.text, row.selection().start);
        Some((menu, search.unwrap_or_default().to_lowercase()))
    }

    fn embed_asked(&self, menu: &Menu) -> Option<String> {
        let row = self.doc.as_ref().and_then(|doc| doc.row(menu.row))?;
        let text = &row.block.inline.text;
        let typed = menu.sign_and_search(text, row.selection().start);
        let before = text.get(..typed.start).unwrap_or_default();
        let after = text.get(typed.end..).unwrap_or_default();
        let line = format!("{before}{after}");
        let outside = Some(line.trim()).filter(|line| outside_view::is_typed(line));
        let outside = outside.filter(|_| self.keeps_things());
        embed_link(&line).or_else(|| outside.map(str::to_owned))
    }

    pub(crate) fn settle_menu(&mut self, cx: &mut Context<Self>) {
        let asked = self.menu_asked().map(|(menu, typed)| (menu.kind, typed));
        let (person, page) = match asked {
            Some((MenuKind::People, typed)) => (Some(typed), None),
            Some((MenuKind::Pages, typed)) => (None, Some(typed)),
            _ => (None, None),
        };
        self.look_for_pages(page, cx);
        let Some(person) = person else {
            return self.people.close();
        };
        Found::look(
            self,
            &person,
            cx,
            |view| &mut view.people,
            |view| &mut view.accounts,
        );
    }

    pub(crate) fn menu_choices(&self) -> Vec<Choice> {
        let Some((menu, query)) = self.menu_asked() else {
            return Vec::new();
        };
        let hit = |label: Words| {
            let is_said = |said: &str| said.to_lowercase().contains(&query);
            is_said(&label) | label.in_each().any(|(_, said)| is_said(said))
        };
        match menu.kind {
            MenuKind::Blocks | MenuKind::TurnInto => {
                let mut kinds: Vec<Choice> = crate::keys::KINDS
                    .iter()
                    .filter(|(label, _, _)| hit(*label))
                    .map(|(label, icon, kind)| Choice::Block(*label, icon, kind()))
                    .collect();
                let sub_page = (menu.kind == MenuKind::Blocks) & hit(words::SUB_PAGE);
                if sub_page {
                    kinds.push(Choice::SubPage);
                }
                let embedded = self.embed_asked(menu);
                kinds.extend(embedded.filter(|_| hit(words::EMBED)).map(Choice::Embed));
                kinds
            }
            MenuKind::Pages => (self.linkable.choices(&query))
                .map(|(page, title)| Choice::Page(*page, title.clone()))
                .collect(),
            MenuKind::People => {
                let people = self.people();
                mention_view::matching_choices(&people, '@', &query)
                    .into_iter()
                    .cloned()
                    .map(Choice::Person)
                    .collect()
            }
        }
    }

    pub(crate) fn pick(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let choice = self.menu_choices().into_iter().nth(index);
        let Some(menu) = self.open_page.menu.take() else {
            return;
        };
        cx.notify();
        let Some(choice) = choice else { return };
        let chain = self.chain.clone();
        let Some(doc) = &mut self.doc else { return };
        let Some(row) = doc.row(menu.row) else { return };
        let inline = row.block.inline.clone();
        let end = inline.text.len();
        let typed = menu.sign_and_search(&inline.text, row.selection().start);
        let (head, tail) = (inline.slice(0..typed.start), inline.slice(typed.end..end));
        let mut joined = head;
        match choice {
            Choice::SubPage | Choice::Block(_, _, Kind::Image { .. }) => {
                let makes_a_page = choice == Choice::SubPage;
                joined.append(&tail);
                let at = typed.start;
                let row = doc.row_mut(menu.row).expect("the menu's row");
                let ask = row.hand().put(joined, taken(at, typed.end), Some(at));
                self.notes_the_step();
                self.land(Caret { row: menu.row, at }, Vec::from_iter(ask), window);
                if makes_a_page {
                    return self.sub_page_from(menu.row, cx);
                }
                self.picks_pictures(To::Caret(menu.row), cx);
            }
            Choice::Block(_, _, kind) => {
                joined.append(&tail);
                let at = typed.start;
                let row = doc.row_mut(menu.row).expect("the menu's row");
                let ask = row.hand().put(joined, taken(at, typed.end), Some(at));
                let set_down = match kind {
                    Kind::Divider | Kind::Table { .. } => doc.set_down(menu.row, kind),
                    kind => {
                        doc.turn_into(menu.row, kind);
                        None
                    }
                };
                let has_field = |row: &Row| row.block.kind.has_field();
                let is_written_in = doc.row(menu.row).is_some_and(has_field);
                if let Some(ask) = ask.filter(|_| is_written_in) {
                    window.dispatch(ask);
                }
                self.focus_words(set_down.unwrap_or(Place::Block(menu.row)), window);
            }
            Choice::Embed(address) if outside_view::is_typed(&address) => {
                joined.append(&tail);
                let at = joined.text.len();
                let row = doc.row_mut(menu.row).expect("the menu's row");
                let ask = row
                    .hand()
                    .put(joined, taken(typed.start, typed.end), Some(at));
                self.land(Caret { row: menu.row, at }, Vec::from_iter(ask), window);
                self.makes_a_card(menu.row, &address, Wants::Asked, cx);
            }
            Choice::Embed(link) => {
                let show = pages_contract::Show::Live;
                doc.turn_into(menu.row, Kind::Embed { link, show });
                let landing = doc.add_after(menu.row, Kind::Paragraph);
                let row = landing.unwrap_or(menu.row);
                self.land(Caret { row, at: 0 }, Vec::new(), window);
            }
            Choice::Page(page, title) => {
                let Some(url) =
                    ducklink::mint(&chain, pages_contract::PROGRAM, &[&page.to_string()])
                else {
                    return;
                };
                let start = joined.text.len();
                joined.append(&Inline::plain(pages_contract::called(&title)));
                let end = joined.text.len();
                joined.marks.push(TextMark {
                    range: TextRange::from(start..end),
                    mark: Mark::Link(url),
                });
                joined.append(&Inline::plain(" "));
                let at = joined.text.len();
                joined.append(&tail);
                self.reseed(menu.row, joined, at, window);
            }
            Choice::Person(person) => {
                let shown = person.shown();
                let mention = Inline {
                    marks: Vec::new(),
                    tokens: vec![wire::TextToken {
                        range: TextRange::from(0..shown.len()),
                        id: person.token.clone(),
                    }],
                    text: shown,
                };
                joined.append(&mention);
                joined.append(&Inline::plain(" "));
                let at = joined.text.len();
                joined.append(&tail);
                self.reseed(menu.row, joined, at, window);
            }
        }
        self.edited(cx);
    }

    fn reseed(&mut self, id: u64, inline: Inline, at: usize, window: &mut Window) {
        let Some(doc) = &mut self.doc else { return };
        let Some(row) = doc.row_mut(id) else { return };
        row.reseed(inline);
        let (caret, goes_there) = row.caret(at);
        self.land(caret, vec![goes_there], window);
    }

    /// What someone else did is on the page: the fields take in its words, an open menu keeps its
    /// place in them, and the keyboard goes where the words it was in went.
    pub(crate) fn shows(&mut self, drawn: Drawn) {
        if let Some(menu) = &mut self.open_page.menu {
            let edits = drawn.edits.get(&menu.row).map_or(&[][..], Vec::as_slice);
            let from = menu.from as u32;
            menu.from = text::carry_range(from, from, edits).0 as usize;
        }
        self.open_page.pending.extend(drawn.asks);
        if let Some(caret) = drawn.lands {
            self.focus_follows(caret.row);
        }
    }

    pub(crate) fn turn(&mut self, id: u64, kind: Kind, cx: &mut Context<Self>) {
        let Some(doc) = &mut self.doc else { return };
        doc.turn_into(id, kind);
        self.edited(cx);
        self.open_page.menu = None;
        cx.notify();
    }

    pub(crate) fn mark_selection(
        &mut self,
        mark: Mark,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.open_page.focus.row() else {
            return;
        };
        let act = match mark {
            Mark::Link(_) => crate::keys::Act::Link,
            mark => crate::keys::Act::Mark(mark),
        };
        self.act(id, act, window, cx);
        if self.open_page.linking.is_none() {
            self.focus_row(id, window);
        }
    }

    pub(crate) fn copy_selected(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        if self.open_page.selected.is_empty() {
            return;
        }
        let words = doc.copy(self.open_page.selected.ids());
        self.take_to_clipboard(words, cx);
    }

    fn take_to_clipboard(&mut self, words: String, cx: &mut Context<Self>) {
        let written = cx.host().ask::<ClipboardWrite>(words);
        let landed = cx.land(written, |view, written, cx| {
            let refused = written.err();
            view.note = refused.map(|refusal| view::design::sentence(&refusal));
            cx.notify();
        });
        landed.detach();
    }

    pub(crate) fn copy_code(&mut self, id: u64, cx: &mut Context<Self>) {
        let row = self.doc.as_ref().and_then(|doc| doc.row(id));
        let Some(code) = row.map(|row| row.block.inline.text.clone()) else {
            return;
        };
        self.open_page.copied = Some(id);
        view::design::copies(code, code_copy(id), |view| &mut view.open_page.answers, cx);
    }

    pub(crate) fn delete_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = &mut self.doc else { return };
        let mut landing = None;
        for id in doc.outermost(&self.open_page.selected.take()) {
            landing = doc.remove_row(id);
        }
        let landing = landing.and_then(|id| doc.row(id)).map(|row| {
            let (caret, goes_there) = row.caret_at_the_end();
            let is_written_in = doc.draws_a_field_of(row.id, Some(row.id));
            (caret, Vec::from_iter(is_written_in.then_some(goes_there)))
        });
        self.edited(cx);
        if let Some((caret, commands)) = landing {
            self.land(caret, commands, window);
        }
        cx.notify();
    }

    pub(crate) fn move_selected(&mut self, down: bool, cx: &mut Context<Self>) {
        let Some(doc) = &mut self.doc else { return };
        if !doc.shift(self.open_page.selected.ids(), down) {
            return;
        }
        self.edited(cx);
        let above = self.above_the_selected();
        let above = above.map(|above| self.block_called(above));
        let selected = &mut self.open_page.selected;
        selected.lands(words::moved_under(above.as_deref()));
        self.aim_at_selected();
        cx.notify();
    }

    fn above_the_selected(&self) -> Option<u64> {
        let doc = self.doc.as_ref()?;
        let order = doc.order();
        let selected = &self.open_page.selected;
        let first = order.iter().position(|id| selected.contains(id))?;
        order[..first].last().copied()
    }

    pub(crate) fn aim_at_selected(&mut self) {
        let Some(head) = self.open_page.selected.head() else {
            return;
        };
        let line = (self.doc.as_ref()).and_then(|doc| doc.line_of(head));
        self.open_page.reveal = None;
        if let Some(line) = line {
            self.open_page.listed.aim(line);
        }
    }

    pub(crate) fn block_called(&self, id: u64) -> String {
        let row = self.doc.as_ref().and_then(|doc| doc.row(id));
        let Some(row) = row else {
            return self.called_in_its_table(id).unwrap_or_default();
        };
        let kind = &row.block.kind;
        let text = match kind {
            Kind::Embed { link, .. } => self.labels.shown(link),
            Kind::Image { .. } => row.block.inline.text.clone(),
            picture if picture.is_a_picture() => String::new(),
            _ => row.field.text(),
        };
        words::block(&words::kind(kind), &text)
    }

    fn called_in_its_table(&self, block: u64) -> Option<String> {
        let doc = self.doc.as_ref()?;
        let (table, line) = page_lines::drawn_at(doc.around(block), block)?;
        let table = doc.row(table)?;
        let Some(column) = table.column_of(block) else {
            return Some(words::table_row(line, table.lines.len()));
        };
        let says = |line: usize| {
            let cell = table.lines.get(line)?.cells.get(column)?;
            Some(cell.field.text())
        };
        let cell = words::cell(line, column, &says(0).unwrap_or_default());
        Some(words::block(&cell, &says(line)?))
    }

    pub(crate) fn step_selected(
        &mut self,
        down: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = &self.doc else { return };
        let next = match self.open_page.selected.head() {
            Some(head) => doc.beside(head, down),
            None => {
                let in_hand = self.open_page.focus.row();
                let in_hand = in_hand.filter(|id| doc.row(*id).is_some());
                in_hand.or_else(|| doc.order().first().copied())
            }
        };
        if let Some(next) = next {
            self.select_by_keys(next, next, window, cx);
        }
    }

    fn select_by_keys(&mut self, from: u64, to: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let stretch = Selection::new(from, to, doc.stretch(from, to)).by_keys();
        self.selects(stretch, window, cx);
        self.aim_at_selected();
        cx.notify();
    }

    pub(crate) fn enter_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let Some(row) = (self.open_page.selected.head()).and_then(|head| doc.row(head)) else {
            return;
        };
        if let Kind::Embed { link, .. } = &row.block.kind {
            return self.follow(link.clone(), cx);
        }
        let Some(words) = doc.words_of(row.id, true) else {
            return;
        };
        self.open_page.selected.clear();
        self.brings_to_words(words, window);
        cx.notify();
    }

    pub(crate) fn select_more(&mut self, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let (Some(anchor), Some(head)) = (
            self.open_page.selected.anchor(),
            self.open_page.selected.head(),
        ) else {
            return;
        };
        if let Some(next) = doc.beside(head, down) {
            self.select_by_keys(anchor, next, window, cx);
        }
    }

    pub(crate) fn page_pressed(&mut self) {
        self.open_page.pointer = Pointer::on_the_page();
    }

    pub(crate) fn page_released(&mut self, cx: &mut Context<Self>) {
        if self.open_page.pointer.is_on_no_block() {
            self.open_page.pointer = Pointer::Up;
            self.press_lands(None, cx);
            self.open_page.linking = None;
            self.holds(None, cx);
        }
    }

    fn holds(&mut self, row: Option<u64>, cx: &mut Context<Self>) {
        if self.open_page.in_hand != row {
            self.open_page.in_hand = row;
            cx.notify();
        }
    }

    pub(crate) fn pressed(
        &mut self,
        row: u64,
        shift: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let anchor = self
            .open_page
            .selected
            .anchor()
            .or(self.open_page.focus.row());
        self.press_lands(Some(row), cx);
        self.open_page.linking = None;
        let (pointer, span) = self.open_page.pointer.press(row, shift, anchor);
        self.open_page.pointer = pointer;
        self.holds(Some(row), cx);
        if let Some((from, to)) = span {
            self.select_span(from, to, window, cx);
        }
    }

    /// A press on a link with the key held is the app's to place, a link to another page's too: this one is
    /// what the person reads, and it stays.
    pub(crate) fn clicked(&mut self, row: u64, opens: bool, cx: &mut Context<Self>) {
        let under = self
            .open_page
            .link_under
            .clone()
            .filter(|(at, _)| opens & (*at == row));
        if let Some((_, url)) = under {
            cx.host().open_link(&self.leads_to(&url));
        }
    }

    pub(crate) fn moved(
        &mut self,
        row: u64,
        held: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (pointer, span) = self.open_page.pointer.moved(row, held);
        self.open_page.pointer = pointer;
        if let Some((from, to)) = span {
            self.select_span(from, to, window, cx);
        }
    }

    fn select_span(&mut self, from: u64, to: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let span = Selection::new(from, to, doc.stretch(from, to));
        self.selects(span, window, cx);
    }

    pub(crate) fn selects(
        &mut self,
        chosen: Selection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if chosen == self.open_page.selected {
            return;
        }
        self.open_page.selected = chosen;
        self.open_page.menu = None;
        self.focus_off("pages-paper", window);
        cx.notify();
    }

    pub(crate) fn toggle(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(doc) = &mut self.doc {
            doc.toggle(id);
        }
        self.forget_undrawn();
        self.open_page.folding = Some(id);
        cx.notify();
    }

    pub(crate) fn check(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(is_done) = self.doc.as_mut().and_then(|doc| doc.check(id)) {
            self.shows_tick(id, is_done);
            if is_done {
                cx.haptic(Haptic::Done);
            }
        }
        self.edited(cx);
        cx.notify();
    }

    pub(crate) fn drag_column(&mut self, begun: Sizing, moved: f32, cx: &mut Context<Self>) {
        self.open_page.pointer = Pointer::Up;
        let sizing = match self.open_page.sizing.take() {
            Some(sizing) if sizing.drags(&begun) => sizing,
            _ => begun,
        };
        self.open_page.sizing = Some(Sizing {
            moved: sizing.moved + moved,
            ..sizing
        });
        cx.notify();
    }

    pub(crate) fn release_column(&mut self, cx: &mut Context<Self>) {
        let Some(sizing) = self.open_page.sizing.take() else {
            return;
        };
        if let Some(doc) = &mut self.doc {
            doc.size_columns(sizing.table, sizing.kept());
        }
        self.edited(cx);
        cx.notify();
    }

    pub(crate) fn step_column(&mut self, begun: Sizing, moved: f32, cx: &mut Context<Self>) {
        self.drag_column(begun, moved, cx);
        self.release_column(cx);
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
        self.notes_the_step();
        self.land(Caret { row, at: 0 }, Vec::new(), window);
        cx.notify();
    }

    pub(crate) fn add_block(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(doc) = &mut self.doc else { return };
        let after = self
            .open_page
            .focus
            .row()
            .or_else(|| doc.rows.last().map(|row| row.id));
        let Some(after) = after else { return };
        let Some(new) = doc.add_after(after, Kind::Paragraph) else {
            return;
        };
        self.notes_the_step();
        self.open_page.menu = Some(Menu {
            row: new,
            kind: MenuKind::TurnInto,
            from: 0,
            highlight: Default::default(),
        });
        self.land(Caret { row: new, at: 0 }, Vec::new(), window);
        cx.notify();
    }

    pub(crate) fn turn_into_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.open_page.focus.row() else {
            return;
        };
        let caret =
            (self.doc.as_ref().and_then(|doc| doc.row(row))).map_or(0, |row| row.selection().start);
        self.open_page.menu = Some(Menu {
            row,
            kind: MenuKind::TurnInto,
            from: caret,
            highlight: Default::default(),
        });
        self.focus_row(row, window);
        cx.notify();
    }

    pub(crate) fn show_side(&mut self, side: Side, cx: &mut Context<Self>) {
        self.open_page.talk.cancel_jump();
        self.asks_in_words_no_more();
        self.side = match self.side == side {
            true => Side::None,
            false => side,
        };
        cx.notify();
    }

    pub(crate) fn settle_pictures(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let wanted: BTreeMap<String, String> = (doc.drawn().into_iter())
            .filter_map(|row| match &row.block.kind {
                Kind::Image { url } => Some((url.clone(), self.picture_path(url)?)),
                _ => None,
            })
            .collect();
        let pictures = &mut self.open_page.pictures;
        pictures.retain(|url, _| wanted.contains_key(url));
        for (url, path) in wanted {
            let of = url.clone();
            let read = || Picture::read(of, path, cx);
            pictures.entry(url).or_insert_with(read);
        }
    }

    /// Where in files the picture written at `url` stands.
    pub(crate) fn picture_path(&self, url: &str) -> Option<String> {
        picture_path(&self.chain, url, &self.renames(), self.files.program())
    }

    pub(crate) fn follow(&mut self, url: String, cx: &mut Context<Self>) {
        let target = link_target(&url, &self.renames());
        match target.filter(|_| !self.in_a_card) {
            Some(target) => self.go(target, cx),
            None => cx.host().open_link(&self.leads_to(&url)),
        }
    }

    /// The address a link written in a page leads to: a path of files is written without one.
    pub(crate) fn leads_to(&self, url: &str) -> String {
        leads_to(&self.chain, self.files.program(), url)
    }

    pub(crate) fn embed_open(&self, row: u64, link: &str) -> bool {
        let page = self.doc.as_ref().map(|doc| doc.page.id);
        let chosen = page.and_then(|page| self.embeds.get(&(page, row)).copied());
        let at_first = || opens_at_first(link, &self.renames(), self.files.program());
        chosen.unwrap_or_else(at_first)
    }

    pub(crate) fn toggle_embed(&mut self, row: u64, link: &str, cx: &mut Context<Self>) {
        let Some(page) = self.doc.as_ref().map(|doc| doc.page.id) else {
            return;
        };
        let open = !self.embed_open(row, link);
        self.embeds.insert((page, row), open);
        cx.notify();
    }

    pub(crate) fn go(&mut self, target: Target, cx: &mut Context<Self>) {
        let returned = None;
        self.reach(Landing { target, returned }, cx);
    }

    pub(crate) fn reach(&mut self, landing: Landing, cx: &mut Context<Self>) {
        let page = landing.target.page();
        match self.shown_page() == Some(page) {
            true => {
                self.opening = None;
                self.begin_visit(page, Some(landing));
                self.land_at(landing, cx);
            }
            false => self.visit(page, Some(landing), cx),
        }
    }

    pub(crate) fn arrive(&mut self, target: Target, cx: &mut Context<Self>) {
        self.open_page.talk.cancel_jump();
        match target {
            Target::Page(_) => {}
            Target::Block(_, block) => self.reveal_block(block, cx),
            Target::Comments(_, block) => {
                self.reveal_block(block, cx);
                self.show_comments(block);
            }
            Target::Message(page, block, seq) => self.open_message(page, block, seq, cx),
            Target::Version(_, n) => {
                self.side = Side::History;
                self.open_history(cx);
                if self.open_page.history.since != Some(n) {
                    self.compare_with(n, cx);
                }
            }
            Target::Run(_, run) => {
                self.side = Side::History;
                self.open_history(cx);
                if self.open_page.history.opened_run() != Some(run) {
                    self.open_run(run, cx);
                }
            }
            Target::Outside(page) => self.leads_to_its_links(page, cx),
        }
        cx.notify();
    }
}

/// Where a pages link points: a page, one of its blocks, one of its versions, one of its runs or the sheet of
/// the links that show it outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Target {
    Page(pages_contract::PageId),
    Block(pages_contract::PageId, pages_contract::BlockId),
    Comments(pages_contract::PageId, pages_contract::BlockId),
    Message(pages_contract::PageId, Option<pages_contract::BlockId>, u64),
    Version(pages_contract::PageId, u64),
    Run(pages_contract::PageId, u64),
    Outside(pages_contract::PageId),
}

/// A page a link or a route asked for, or the visit the window's history returned the reader to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Landing {
    pub(crate) target: Target,
    pub(crate) returned: Option<u64>,
}

impl Target {
    pub(crate) fn page(self) -> pages_contract::PageId {
        match self {
            Target::Page(page)
            | Target::Block(page, _)
            | Target::Comments(page, _)
            | Target::Message(page, ..)
            | Target::Version(page, _)
            | Target::Run(page, _)
            | Target::Outside(page) => page,
        }
    }

    pub(crate) fn landing_within_its_page(self) -> Option<String> {
        let is_the_page = matches!(self, Target::Page(_));
        (!is_the_page).then(|| format!("{self:?}"))
    }
}

/// One row of a block's menu.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Choice {
    Block(Words, &'static str, Kind),
    SubPage,
    Embed(String),
    Page(pages_contract::PageId, String),
    Person(mention_view::MentionChoice),
}

fn embed_link(text: &str) -> Option<String> {
    let typed = text.trim();
    let is_one_link = markdown::bare_links(typed).contains(&(0..typed.len()));
    let link = is_one_link.then(|| markdown::address(typed))?;
    ducklink::Link::parse(&link).is_ok().then_some(link)
}

pub(crate) fn target_of(tail: &[&str]) -> Option<Target> {
    match tail {
        [page] => Some(Target::Page(ducklink::number(page)?)),
        [page, "v", n] => Some(Target::Version(
            ducklink::number(page)?,
            ducklink::number(n)?,
        )),
        [page, "run", run] => Some(Target::Run(ducklink::number(page)?, ducklink::number(run)?)),
        [page, shareable_view::SHEET] => Some(Target::Outside(ducklink::number(page)?)),
        [page, block, comments] if *comments == pages_contract::discussed::COMMENTS => Some(
            Target::Comments(ducklink::number(page)?, ducklink::number(block)?),
        ),
        [page, block] => Some(Target::Block(
            ducklink::number(page)?,
            ducklink::number(block)?,
        )),
        _ => None,
    }
}

pub(crate) fn link_target(url: &str, renames: &Renames) -> Option<Target> {
    let link = ducklink::Link::parse(url).ok()?;
    if renames.now(&link.program) != pages_contract::PROGRAM {
        return None;
    }
    let tail: Vec<&str> = link.tail.iter().map(|part| part.as_str()).collect();
    target_of(&tail)
}

pub(crate) fn code_copy(id: u64) -> String {
    format!("pages-code-{id}-copy")
}

pub(crate) fn leads_to(chain: &str, files: Option<&str>, url: &str) -> String {
    let link = files.and_then(|files| file_link(chain, files, url));
    link.unwrap_or_else(|| url.to_owned())
}

fn file_link(chain: &str, files: &str, url: &str) -> Option<String> {
    let path = url.strip_prefix('/')?;
    let tail: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    ducklink::mint(chain, files, &tail)
}

fn picture_path(chain: &str, url: &str, renames: &Renames, files: Option<&str>) -> Option<String> {
    if url.starts_with('/') {
        return Some(url.to_owned());
    }
    let link = ducklink::Link::parse(url).ok()?;
    let here = chain.parse::<ducklink::ChainId>();
    let is_here = here.is_ok_and(|here| here == link.chain);
    let is_a_file = Some(renames.now(&link.program)) == files;
    (is_here & is_a_file).then(|| format!("/{}", link.tail.join("/")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_link_names_its_page_and_any_other_link_opens_outside() {
        let link = ducklink::mint("duckpond-725bcad1", pages::PROGRAM, &["42"]).expect("a link");
        let renames = Renames::default();
        assert_eq!(link_target(&link, &renames), Some(Target::Page(42)));
        let former = ducklink::mint("duckpond-725bcad1", "pages", &["42"]).expect("a link");
        assert_eq!(link_target(&former, &renames), None);
        let renamed = Renames::from_iter([("pages".to_owned(), pages::PROGRAM.to_owned())]);
        assert_eq!(link_target(&former, &renamed), Some(Target::Page(42)));
        let block =
            ducklink::mint("duckpond-725bcad1", pages::PROGRAM, &["42", "7"]).expect("a link");
        assert_eq!(link_target(&block, &renames), Some(Target::Block(42, 7)));
        let version =
            ducklink::mint("duckpond-725bcad1", pages::PROGRAM, &["42", "v", "3"]).expect("a link");
        assert_eq!(
            link_target(&version, &renames),
            Some(Target::Version(42, 3))
        );
        let run = ducklink::mint("duckpond-725bcad1", pages::PROGRAM, &["42", "run", "5"])
            .expect("a link");
        assert_eq!(link_target(&run, &renames), Some(Target::Run(42, 5)));
        let comments = ducklink::mint(
            "duckpond-725bcad1",
            pages::PROGRAM,
            &["42", "7", "comments"],
        )
        .expect("a link");
        assert_eq!(
            link_target(&comments, &renames),
            Some(Target::Comments(42, 7))
        );
        assert_eq!(link_target("https://x.y", &renames), None);
    }

    #[test]
    fn a_picture_is_named_by_its_path_or_by_its_files_link_on_this_network() {
        let renames = Renames::default();
        let named = |url: &str| picture_path("duckpond-725bcad1", url, &renames, Some("acme/disk"));
        let tail = ["shared", "pages", "a b.png"];
        let link = |chain, program| ducklink::mint(chain, program, &tail).expect("a link");
        let path = Some("/shared/pages/a b.png".to_owned());
        assert_eq!(named("/shared/pages/a b.png"), path);
        assert_eq!(named(&link("duckpond-725bcad1", "acme/disk")), path);
        assert_eq!(named(&link("dognet-b5b6ea90", "acme/disk")), None);
        assert_eq!(named(&link("duckpond-725bcad1", pages::PROGRAM)), None);
        assert_eq!(named("a.png"), None);
    }
}
