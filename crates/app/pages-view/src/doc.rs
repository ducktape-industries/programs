//! The page being edited: its blocks as rows, each over a host field, and the edits made between
//! blocks (split, join, turn into, paste). It answers the asks the view sends the host; it never
//! sends one itself.
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use pages_contract::markdown;
use pages_contract::text::{self as splices, transform};
use pages_contract::{BlockEdit, BlockId, Change, Event, Marked, Splice, Style};
use view::TextField;
use view::wire::{Mark, TextChange, WidgetCommand, carry_marks};

use crate::block::{Block, Kind, Shape};
use crate::blocks;
use crate::inline::{Inline, Names};
use crate::page_lines::{self, Laid};
use crate::sync::{Gap, Shown, Sync, Tree, splice_between};
use crate::todos;
use crate::unsent::{Key, Saving};

/// One block on screen: its kind, its field, its table's cells and a toggle's blocks.
pub(crate) struct Row {
    pub(crate) id: u64,
    pub(crate) block: Block,
    pub(crate) field: TextField,
    pub(crate) cells: Vec<Vec<TextField>>,
    pub(crate) lines: Lines,
    pub(crate) children: Vec<Row>,
    pub(crate) asked: Option<Asked>,
    typing: Option<usize>,
}

/// A table's rows and each row's cells, by block id.
pub(crate) type Lines = Vec<(BlockId, Vec<BlockId>)>;

/// An edit of the field asked of the host and not yet heard back: the host's text it was asked
/// of, the ask carried over what was typed since, and what was heard from others after it.
pub(crate) struct Asked {
    host: String,
    sent: Vec<Splice>,
    rest: Vec<Splice>,
}

/// A page open in the editor.
pub(crate) struct Doc {
    pub(crate) page: pages_contract::Page,
    pub(crate) rows: Vec<Row>,
    pub(crate) next: u64,
    pub(crate) sync: Sync,
    /// The account that writes in it: its words are never sent as another's.
    pub(crate) by: Option<u64>,
    pub(crate) saving: Saving,
    /// The feed no longer tells how the page moved: it is to be read whole.
    pub(crate) stale: bool,
    pub(crate) is_recorded: bool,
    moved: Moved,
    laid: OnceCell<Rc<Laid>>,
    todos: OnceCell<Todos>,
    stood_before: BTreeMap<BlockId, BlockId>,
}

/// How many of a page's to-dos are done, of how many.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Todos {
    pub(crate) done: usize,
    pub(crate) of: usize,
}

impl Todos {
    pub(crate) fn share(self) -> f32 {
        self.done as f32 / self.of.max(1) as f32
    }

    fn count(&mut self, rows: &[Row]) {
        for row in rows {
            if let Kind::Todo { .. } = row.block.kind {
                self.of += 1;
                self.done += usize::from(row.block.checked);
            }
            self.count(&row.children);
        }
    }
}

#[derive(Default)]
pub(crate) struct Moved {
    pub(crate) rows: BTreeSet<u64>,
    pub(crate) shape: bool,
}

/// Where the caret goes once an edit lands: the row and the offset in its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Caret {
    pub(crate) row: u64,
    pub(crate) at: usize,
}

pub(crate) fn field_id(row: u64) -> String {
    format!("pages-block-{row}")
}

pub(crate) fn cell_id(row: u64, line: usize, column: usize) -> String {
    format!("pages-cell-{row}-{line}-{column}")
}

impl Row {
    fn new(id: &mut u64, block: Block) -> Self {
        *id += 1;
        let me = *id;
        let children = block
            .children
            .iter()
            .cloned()
            .map(|child| Row::new(id, child))
            .collect();
        Row::at(me, block, children)
    }

    pub(crate) fn at(id: BlockId, block: Block, children: Vec<Row>) -> Self {
        let field = seeded(&block.inline);
        let cells = block
            .rows
            .iter()
            .map(|line| line.iter().map(seeded).collect())
            .collect();
        Row {
            id,
            block,
            field,
            cells,
            lines: Vec::new(),
            children,
            asked: None,
            typing: None,
        }
    }

    pub(crate) fn block(&self) -> Block {
        let mut block = self.block.clone();
        block.children = self.children.iter().map(Row::block).collect();
        block
    }

    fn holds_any_of(&self, blocks: &BTreeSet<BlockId>) -> bool {
        let in_a_cell = |(_, cells): &(_, Vec<BlockId>)| cells.iter().any(|id| blocks.contains(id));
        let is_here = blocks.contains(&self.id) | self.lines.iter().any(in_a_cell);
        is_here || (self.children.iter()).any(|row| row.holds_any_of(blocks))
    }

    pub(crate) fn takes_text(&self) -> bool {
        !matches!(
            self.block.kind,
            Kind::Divider | Kind::Table { .. } | Kind::SizedTable { .. } | Kind::Embed { .. }
        )
    }

    fn reseed(&mut self, inline: Inline) {
        self.block.inline = inline;
        self.asked = None;
        self.typing = None;
        self.field = seeded(&self.block.inline);
    }

    fn take(&mut self, edits: &[Splice]) {
        let inline = &self.block.inline;
        let mut text = inline.text.clone();
        if splices::apply(&mut text, edits).is_err() {
            return;
        }
        let mut marks = blocks::marks_out(inline);
        splices::carry_marks(&mut marks, edits);
        self.block.inline = blocks::inline_in(&text, &marks);
    }

    fn heard_text(&mut self, edits: &[Splice]) -> Option<WidgetCommand> {
        self.take(edits);
        match &mut self.asked {
            Some(asked) => {
                asked.rest.extend(edits.iter().cloned());
                None
            }
            None => self.ask(None),
        }
    }

    fn heard_mark(
        &mut self,
        start: u32,
        end: u32,
        style: &Style,
        on: bool,
    ) -> Option<WidgetCommand> {
        let mut marks = blocks::marks_out(&self.block.inline);
        splices::set_style(&mut marks, start, end, style, on);
        self.block.inline = blocks::inline_in(&self.block.inline.text, &marks);
        if self.asked.is_some() {
            return None;
        }
        let Style::Mention(id) = style else {
            self.field.set_marks(self.block.inline.marks.clone());
            return None;
        };
        let words = self.block.inline.text.get(start as usize..end as usize)?;
        let splice = Splice {
            at: start,
            delete: end - start,
            insert: words.to_owned(),
        };
        on.then(|| self.ask_for(splice, Some(id.clone())))
    }

    fn heard_marks(&mut self, marks: &[Marked]) {
        self.block.inline = blocks::inline_in(&self.block.inline.text, marks);
        if self.asked.is_none() {
            self.field.set_marks(self.block.inline.marks.clone());
        }
    }

    fn ask(&mut self, token: Option<String>) -> Option<WidgetCommand> {
        let splice = splice_between(&self.field.text(), &self.block.inline.text)?;
        Some(self.ask_for(splice, token))
    }

    fn ask_for(&mut self, splice: Splice, token: Option<String>) -> WidgetCommand {
        let (at, delete) = (splice.at as usize, splice.delete as usize);
        let caret = self.field.selection().start;
        let caret = match (caret <= at, caret >= at + delete) {
            (true, _) => caret,
            (false, true) => caret - delete + splice.insert.len(),
            (false, false) => at + splice.insert.len(),
        };
        let command = self.field.replace(
            field_id(self.id),
            at..at + delete,
            splice.insert.clone(),
            token,
            caret,
        );
        self.asked = Some(Asked {
            host: self.field.text(),
            sent: vec![splice],
            rest: Vec::new(),
        });
        command
    }

    fn settle(&mut self, change: &TextChange) -> (bool, Option<WidgetCommand>) {
        let Some(asked) = self.asked.take() else {
            return (false, None);
        };
        let Some(edit) = change.edit else {
            self.asked = Some(asked);
            return (false, None);
        };
        let start = edit.range.start as usize;
        let typed = Splice {
            at: edit.range.start,
            delete: edit.range.end - edit.range.start,
            insert: change
                .text
                .get(start..start + edit.len as usize)
                .unwrap_or_default()
                .to_owned(),
        };
        let mut echo = asked.host.clone();
        let fits = splices::apply(&mut echo, &asked.sent).is_ok();
        if fits & (echo == change.text) {
            let command = self.ask(None);
            let mut linked = false;
            if self.asked.is_none() {
                let caret = Some(change.cursor.start as usize);
                let typing = self.typing.filter(|_| self.block.kind.has_inline());
                linked = typing.is_some() && self.block.inline.link_bare(0..0, typing, caret);
                self.typing = typing.filter(|at| self.block.inline.typing_in(*at));
                self.field.set_marks(self.block.inline.marks.clone());
            }
            return (linked, command);
        }
        let typed_end = start + edit.len as usize;
        let in_link = (markdown::bare_links(&change.text).iter())
            .any(|link| (link.start < typed_end) & (typed_end <= link.end));
        if self.block.kind.has_inline() & in_link & (edit.len > 0) {
            self.typing = Some(typed_end);
        }
        let (over_sent, sent) = transform(std::slice::from_ref(&typed), &asked.sent);
        let (rest, landed) = transform(&asked.rest, &over_sent);
        self.take(&landed);
        self.asked = Some(Asked {
            host: change.text.clone(),
            sent,
            rest,
        });
        (true, None)
    }
}

fn seeded(inline: &Inline) -> TextField {
    let mut field = TextField::default();
    field.reset_with(
        inline.text.clone(),
        inline.tokens.clone(),
        inline.marks.clone(),
    );
    field
}

fn caret(field: &TextField, row: u64, at: usize) -> WidgetCommand {
    field.replace(field_id(row), at..at, "", None, at)
}

impl Doc {
    pub(crate) fn of(page: pages_contract::Page, sync: Sync, mut next: u64) -> Self {
        let mut rows = blocks::rows_of(&sync.heard);
        if rows.len() == 1 {
            let blank = Block::new(Kind::Paragraph, Inline::default());
            rows.push(Row::new(&mut next, blank));
        }
        Doc {
            page,
            rows,
            next,
            sync,
            by: None,
            saving: Saving::Saved,
            stale: false,
            is_recorded: false,
            moved: Moved {
                rows: BTreeSet::new(),
                shape: true,
            },
            laid: OnceCell::new(),
            todos: OnceCell::new(),
            stood_before: BTreeMap::new(),
        }
    }

    pub(crate) fn markdown(&self) -> String {
        let nodes: Vec<_> = (self.rows.iter())
            .map(|row| blocks::node_of(&row.block()))
            .collect();
        format!("{}\n", markdown::write(&nodes))
    }

    pub(crate) fn send(&mut self, tag: u64) -> Option<Vec<BlockEdit>> {
        blocks::name(&mut self.rows, &mut self.next);
        self.sync.send(&blocks::wanted(&self.rows), tag)
    }

    pub(crate) fn key(&self) -> Key {
        (self.by, self.page.id)
    }

    pub(crate) fn next_edit(&mut self, seated: bool) -> Option<(u64, Vec<BlockEdit>)> {
        if self.saving == Saving::Saved {
            return None;
        }
        if self.sync.flight.is_some() {
            blocks::name(&mut self.rows, &mut self.next);
            self.saving = Saving::Sending;
            return None;
        }
        self.next += 1;
        let tag = self.next;
        let edits = self.send(tag);
        self.saving = match (&edits, seated) {
            (None, _) => Saving::Saved,
            (Some(_), true) => Saving::Sending,
            (Some(_), false) => Saving::Edited,
        };
        if !seated {
            self.sync.lost();
            return None;
        }
        edits.map(|edits| (tag, edits))
    }

    pub(crate) fn refused(&mut self, why: String) {
        self.sync.lost();
        self.saving = Saving::Refused(why);
    }

    pub(crate) fn unheard(&mut self, why: String) {
        self.sync.set_unheard(true);
        self.saving = Saving::Refused(why);
    }

    pub(crate) fn reseed(&mut self) {
        fn walk(rows: &mut [Row]) {
            for row in rows {
                row.reseed(row.block.inline.clone());
                let lines = row.block.rows.iter();
                row.cells = lines
                    .map(|line| line.iter().map(seeded).collect())
                    .collect();
                walk(&mut row.children);
            }
        }
        walk(&mut self.rows);
        self.reshaped();
    }

    pub(crate) fn hear(
        &mut self,
        event: &Event,
        me: Option<u64>,
    ) -> Result<Vec<WidgetCommand>, Gap> {
        let texts = self.shown_texts();
        let written = written(&texts, &self.sync.heard);
        let heard = self.sync.hear(event, me, texts)?;
        let mut commands = Vec::new();
        for shown in heard {
            commands.extend(self.apply_heard(shown, &written));
        }
        Ok(commands)
    }

    fn shown_texts(&self) -> BTreeMap<BlockId, String> {
        fn walk(rows: &[Row], out: &mut BTreeMap<BlockId, String>) {
            for row in rows {
                out.insert(row.id, row.block.inline.text.clone());
                for ((_, cells), line) in row.lines.iter().zip(&row.block.rows) {
                    for (cell, inline) in cells.iter().zip(line) {
                        out.insert(*cell, inline.text.clone());
                    }
                }
                walk(&row.children, out);
            }
        }
        let mut out = BTreeMap::new();
        walk(&self.rows, &mut out);
        out
    }

    fn cell(&self, id: BlockId) -> Option<(BlockId, usize, usize)> {
        fn walk(rows: &[Row], id: BlockId) -> Option<(BlockId, usize, usize)> {
            rows.iter().find_map(|row| {
                let held = row.lines.iter().enumerate().find_map(|(line, (_, cells))| {
                    let column = cells.iter().position(|cell| *cell == id)?;
                    Some((row.id, line, column))
                });
                held.or_else(|| walk(&row.children, id))
            })
        }
        walk(&self.rows, id)
    }

    fn table_holding(&self, id: BlockId) -> Option<BlockId> {
        fn walk(rows: &[Row], id: BlockId) -> Option<BlockId> {
            rows.iter().find_map(|row| {
                let held = row
                    .lines
                    .iter()
                    .any(|(line, cells)| (*line == id) | cells.contains(&id));
                held.then_some(row.id).or_else(|| walk(&row.children, id))
            })
        }
        walk(&self.rows, id)
    }

    fn apply_heard(&mut self, shown: Shown, written: &BTreeSet<BlockId>) -> Option<WidgetCommand> {
        match shown {
            Shown::Text { block, edits } => match self.row_mut(block) {
                Some(row) => row.heard_text(&edits),
                None => self.heard_cell(block, &edits, None),
            },
            Shown::Marked {
                block,
                start,
                end,
                style,
                on,
            } => match self.row_mut(block) {
                Some(row) => row.heard_mark(start, end, &style, on),
                None => self.heard_cell(block, &[], Some((start, end, style, on))),
            },
            Shown::Placed(change) => {
                self.placed(&change, written);
                None
            }
        }
    }

    fn heard_cell(
        &mut self,
        block: BlockId,
        edits: &[Splice],
        mark: Option<(u32, u32, Style, bool)>,
    ) -> Option<WidgetCommand> {
        let (table, line, column) = self.cell(block)?;
        let row = self.row_mut(table)?;
        let cell = row.block.rows.get_mut(line)?.get_mut(column)?;
        let mut text = cell.text.clone();
        splices::apply(&mut text, edits).ok()?;
        let mut marks = blocks::marks_out(cell);
        splices::carry_marks(&mut marks, edits);
        if let Some((start, end, style, on)) = mark {
            splices::set_style(&mut marks, start, end, &style, on);
        }
        *cell = blocks::inline_in(&text, &marks);
        let field = seeded(cell);
        *row.cells.get_mut(line)?.get_mut(column)? = field;
        None
    }

    pub(crate) fn reread(&mut self, page: pages_contract::Page, sync: Sync) -> Vec<WidgetCommand> {
        self.reshaped();
        let shown = self.shown_texts();
        let before = std::mem::replace(&mut self.sync, sync).shadow;
        let written = written(&shown, &before);
        self.page = page;
        let gone: Vec<BlockId> = before
            .nodes
            .keys()
            .filter(|id| !self.sync.heard.nodes.contains_key(id))
            .copied()
            .collect();
        for id in gone {
            self.removed(id, &written);
        }
        let mut commands = Vec::new();
        for id in reading_order(&self.sync.heard) {
            let Some(now) = self.sync.heard.nodes.get(&id).cloned() else {
                continue;
            };
            let Some(was) = before.nodes.get(&id) else {
                self.place(id, None);
                continue;
            };
            let is_moved = (was.parent, &was.pos) != (now.parent, &now.pos);
            if is_moved {
                self.moved(id);
            }
            let is_rekinded = (was.kind != now.kind) | (was.checked != now.checked);
            if is_rekinded {
                self.rekind(id);
            }
            let typed: Vec<Splice> = shown
                .get(&id)
                .and_then(|text| splice_between(&was.text, text))
                .into_iter()
                .collect();
            let missed: Vec<Splice> = splice_between(&was.text, &now.text).into_iter().collect();
            let (typed, landed) = transform(&typed, &missed);
            if !landed.is_empty() {
                let edits = landed;
                commands.extend(self.apply_heard(Shown::Text { block: id, edits }, &written));
            }
            if was.marks != now.marks {
                let mut marks = now.marks.clone();
                splices::carry_marks(&mut marks, &typed);
                if let Some(row) = self.row_mut(id) {
                    row.heard_marks(&marks);
                }
            }
        }
        commands
    }

    fn placed(&mut self, change: &Change, written: &BTreeSet<BlockId>) {
        match change {
            Change::Inserted(block) => self.place(block.id, None),
            Change::Moved { block, .. } => self.moved(*block),
            Change::Removed { block } => self.removed(*block, written),
            Change::Kind { block, .. } | Change::Checked { block, .. } => self.rekind(*block),
            Change::Text { .. } | Change::Marked { .. } => {}
        }
    }

    fn moved(&mut self, id: BlockId) {
        if let Some(table) = self.table_holding(id) {
            self.rebuild(table);
        }
        let row = self.remove(id);
        self.place(id, row);
    }

    fn removed(&mut self, id: BlockId, written: &BTreeSet<BlockId>) {
        let holds_words = self.row(id).is_some_and(|row| row.holds_any_of(written));
        match self.table_holding(id) {
            Some(table) => self.rebuild(table),
            None if holds_words => {}
            None => {
                self.remove(id);
            }
        }
    }

    fn place(&mut self, id: BlockId, row: Option<Row>) {
        if let Some(table) = self.table_above(id) {
            return self.rebuild(table);
        }
        if self.locate(id).is_some() {
            return;
        }
        if let Some(row) = row.or_else(|| blocks::lone_row_of(&self.sync.shadow, id)) {
            self.put(row);
        }
    }

    fn table_above(&self, id: BlockId) -> Option<BlockId> {
        let tree = &self.sync.shadow;
        let mut above = tree.nodes.get(&id)?.parent;
        while let Some(parent) = above {
            let node = tree.nodes.get(&parent)?;
            if node.kind.is_table() {
                return Some(parent);
            }
            above = node.parent;
        }
        None
    }

    fn put(&mut self, row: Row) {
        self.reshaped();
        let tree = &self.sync.shadow;
        let Some(parent) = tree.nodes.get(&row.id).map(|node| node.parent) else {
            return;
        };
        let siblings = tree.children(parent);
        let at = siblings
            .iter()
            .position(|each| *each == row.id)
            .unwrap_or(siblings.len());
        let after = siblings[..at]
            .iter()
            .rev()
            .find(|each| self.locate(**each).is_some())
            .copied();
        if let Some(after) = after {
            self.insert_after(after, row);
            return;
        }
        match parent {
            None => {
                let titled = self
                    .rows
                    .first()
                    .is_some_and(|first| first.block.kind == Kind::Title);
                self.rows.insert(usize::from(titled), row);
            }
            Some(parent) => {
                if let Some(holder) = self.row_mut(parent) {
                    holder.children.insert(0, row);
                }
            }
        }
    }

    fn rebuild(&mut self, id: BlockId) {
        self.reshaped();
        let Some(fresh) = blocks::row_of(&self.sync.shadow, id) else {
            return;
        };
        match self.row_mut(id) {
            Some(row) => *row = fresh,
            None => self.place(id, Some(fresh)),
        }
    }

    fn rekind(&mut self, id: BlockId) {
        self.reshaped();
        let Some(node) = self.sync.shadow.nodes.get(&id) else {
            return;
        };
        let kind = blocks::standing_kind(&node.kind);
        let checked = node.checked;
        let Some(row) = self.row_mut(id) else {
            return;
        };
        let turned_to_or_from_a_table = kind.is_table() != row.block.kind.is_table();
        match turned_to_or_from_a_table {
            true => self.rebuild(id),
            false => {
                row.block.kind = kind;
                row.block.checked = checked;
            }
        }
    }

    pub(crate) fn title(&self) -> Option<String> {
        self.rows
            .iter()
            .find(|row| row.block.kind == Kind::Title)
            .map(|row| row.block.inline.text.clone())
    }

    pub(crate) fn locate(&self, id: u64) -> Option<Vec<usize>> {
        fn find(rows: &[Row], id: u64, at: &mut Vec<usize>) -> bool {
            for (index, row) in rows.iter().enumerate() {
                at.push(index);
                if (row.id == id) | find(&row.children, id, at) {
                    return true;
                }
                at.pop();
            }
            false
        }
        let mut at = Vec::new();
        find(&self.rows, id, &mut at).then_some(at)
    }

    pub(crate) fn row(&self, id: u64) -> Option<&Row> {
        let at = self.locate(id)?;
        let mut rows = &self.rows;
        let (last, above) = at.split_last()?;
        for index in above {
            rows = &rows[*index].children;
        }
        rows.get(*last)
    }

    pub(crate) fn row_mut(&mut self, id: u64) -> Option<&mut Row> {
        let at = self.locate(id)?;
        let (last, above) = at.split_last()?;
        self.moved.rows.insert(id);
        self.rows_under(above).get_mut(*last)
    }

    fn list_mut(&mut self, above: &[usize]) -> &mut Vec<Row> {
        self.reshaped();
        self.rows_under(above)
    }

    fn rows_under(&mut self, above: &[usize]) -> &mut Vec<Row> {
        let mut rows = &mut self.rows;
        for index in above {
            rows = &mut rows[*index].children;
        }
        rows
    }

    /// The lines the page's list draws, laid once each time the rows' shape changes.
    pub(crate) fn laid(&self) -> Rc<Laid> {
        let lay = || Rc::new(page_lines::laid(&self.rows));
        Rc::clone(self.laid.get_or_init(lay))
    }

    pub(crate) fn todos(&self) -> Todos {
        *self.todos.get_or_init(|| {
            let mut todos = Todos::default();
            todos.count(&self.rows);
            todos
        })
    }

    fn reshaped(&mut self) {
        self.moved.shape = true;
        self.laid = OnceCell::new();
        self.todos = OnceCell::new();
    }

    pub(crate) fn take_moved(&mut self) -> Option<Moved> {
        let moved = std::mem::take(&mut self.moved);
        (moved.shape | !moved.rows.is_empty()).then_some(moved)
    }

    pub(crate) fn order(&self) -> Vec<u64> {
        fn walk(rows: &[Row], out: &mut Vec<u64>) {
            for row in rows {
                out.push(row.id);
                let open = matches!(row.block.kind, Kind::Toggle { open: true });
                if open {
                    walk(&row.children, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.rows, &mut out);
        out
    }

    fn neighbour(&self, id: u64, after: bool) -> Option<u64> {
        let order = self.order();
        let at = order.iter().position(|each| *each == id)?;
        let mut steps: Box<dyn Iterator<Item = &u64>> = match after {
            true => Box::new(order[at + 1..].iter()),
            false => Box::new(order[..at].iter().rev()),
        };
        steps
            .find(|each| self.row(**each).is_some_and(Row::takes_text))
            .copied()
    }

    pub(crate) fn above(&self, id: u64) -> Option<u64> {
        self.neighbour(id, false)
    }

    pub(crate) fn below(&self, id: u64) -> Option<u64> {
        self.neighbour(id, true)
    }

    pub(crate) fn changed(
        &mut self,
        id: u64,
        change: &TextChange,
    ) -> (bool, Option<WidgetCommand>) {
        let Some(row) = self.row_mut(id) else {
            return (false, None);
        };
        row.typing = row.typing.map(|at| caret_over(at, change.edit));
        if row.asked.is_some() {
            return row.settle(change);
        }
        let marks = match &change.marks {
            Some(marks) => marks.clone(),
            None => carry_marks(&row.block.inline.marks, change.edit),
        };
        let mut inline = Inline {
            text: change.text.clone(),
            marks,
            tokens: change.tokens.clone(),
        };
        let inserted = change.edit.map_or(0..0, |edit| {
            let start = edit.range.start as usize;
            start..start + edit.len as usize
        });
        let settles = row.block.kind.has_inline() & change.preedit.is_none();
        let caret = Some(change.cursor.start as usize);
        let linked = settles && inline.link_bare(inserted, row.typing, caret);
        if settles {
            row.typing = typed_at(&inline, change.edit, row.typing);
        }
        let inline = inline.tidy();
        let moved = inline != row.block.inline;
        row.block.inline = inline;
        if linked {
            row.field.set_marks(row.block.inline.marks.clone());
        }
        (moved, None)
    }

    pub(crate) fn cell_changed(&mut self, id: u64, line: usize, column: usize) -> bool {
        let Some(row) = self.row_mut(id) else {
            return false;
        };
        let Some(field) = row.cells.get(line).and_then(|cells| cells.get(column)) else {
            return false;
        };
        let inline = Inline {
            text: field.text().replace('\n', " "),
            marks: field.marks(),
            tokens: field.tokens(),
        }
        .tidy();
        let cell = &mut row.block.rows[line][column];
        let moved = *cell != inline;
        *cell = inline;
        moved
    }

    fn fresh(&mut self, block: Block) -> Row {
        Row::new(&mut self.next, block)
    }

    fn insert_after(&mut self, id: u64, row: Row) -> Option<u64> {
        let at = self.locate(id)?;
        let (last, above) = at.split_last()?;
        let new = row.id;
        self.list_mut(above).insert(last + 1, row);
        Some(new)
    }

    fn remove(&mut self, id: u64) -> Option<Row> {
        let at = self.locate(id)?;
        let (last, above) = at.split_last()?;
        let list = self.list_mut(above);
        let row = list.remove(*last);
        if self.rows.is_empty() {
            let blank = self.fresh(Block::new(Kind::Paragraph, Inline::default()));
            self.rows.push(blank);
        }
        Some(row)
    }

    pub(crate) fn split(&mut self, id: u64, at: usize) -> Option<(Caret, Vec<WidgetCommand>)> {
        self.reshaped();
        let row = self.row(id)?;
        let kind = row.block.kind.clone();
        let (typing, pending) = (row.typing, row.asked.is_some());
        let inline = row.block.inline.clone();
        let at = at.min(inline.text.len());
        let empty = inline.text.is_empty();
        let leaves = empty & (kind.is_list() | matches!(kind, Kind::Quote | Kind::Callout(_)));
        if leaves {
            let outdented = match kind.indent() {
                0 => Kind::Paragraph,
                indent => with_indent(&kind, indent - 1),
            };
            self.turn_into(id, outdented);
            return Some((Caret { row: id, at: 0 }, Vec::new()));
        }
        let into_toggle = matches!(kind, Kind::Toggle { open: true }) & (at == inline.text.len());
        let next = match &kind {
            Kind::Bullet { .. } | Kind::Todo { .. } | Kind::Quote | Kind::Callout(_) => {
                kind.clone()
            }
            Kind::Numbered { indent, number } => Kind::Numbered {
                indent: *indent,
                number: number + 1,
            },
            _ => Kind::Paragraph,
        };
        let tail = inline.slice(at..inline.text.len());
        let mut kept = inline.slice(0..at);
        let linked = kind.has_inline() & !pending && kept.link_bare(0..0, typing, None);
        let mut commands = Vec::new();
        if at < inline.text.len() {
            let row = self.row(id)?;
            commands.push(
                row.field
                    .replace(field_id(id), at..inline.text.len(), "", None, at),
            );
        }
        if (at < inline.text.len()) | linked {
            let row = self.row_mut(id)?;
            row.block.inline = kept;
            row.typing = None;
            if linked {
                row.field.set_marks(row.block.inline.marks.clone());
            }
        }
        let new = self.fresh(Block::new(next, tail));
        let new_id = new.id;
        match into_toggle {
            true => self.row_mut(id)?.children.insert(0, new),
            false => {
                self.insert_after(id, new)?;
            }
        }
        Some((Caret { row: new_id, at: 0 }, commands))
    }

    pub(crate) fn join_back(&mut self, id: u64) -> Option<(Caret, Vec<WidgetCommand>)> {
        self.reshaped();
        let row = self.row(id)?;
        let kind = row.block.kind.clone();
        if !matches!(kind, Kind::Paragraph | Kind::Title) {
            let plain = match kind.indent() {
                0 => Kind::Paragraph,
                indent => with_indent(&kind, indent - 1),
            };
            self.turn_into(id, plain);
            return Some((Caret { row: id, at: 0 }, Vec::new()));
        }
        let at = self.locate(id)?;
        let first_in_list = *at.last()? == 0;
        if first_in_list & (at.len() > 1) {
            let moved = self.remove(id)?;
            let parent = self.parent_of(&at)?;
            let new = moved.id;
            self.insert_after(parent, moved)?;
            return Some((Caret { row: new, at: 0 }, Vec::new()));
        }
        let previous = self.above(id)?;
        let previous_row = self.row(previous)?;
        if matches!(previous_row.block.kind, Kind::Code { .. } | Kind::Raw) {
            let end = previous_row.block.inline.text.len();
            return Some((
                Caret {
                    row: previous,
                    at: end,
                },
                Vec::new(),
            ));
        }
        let gone = self.remove(id)?;
        let target = self.row_mut(previous)?;
        let end = target.block.inline.text.len();
        let mut joined = target.block.inline.clone();
        joined.append(&gone.block.inline);
        target.reseed(joined);
        let command = caret(&target.field, previous, end);
        Some((
            Caret {
                row: previous,
                at: end,
            },
            vec![command],
        ))
    }

    pub(crate) fn join_forward(&mut self, id: u64) -> Option<(Caret, Vec<WidgetCommand>)> {
        self.reshaped();
        let next = self.below(id)?;
        let next_row = self.row(next)?;
        if !next_row.block.kind.has_inline() {
            return None;
        }
        let gone = self.remove(next)?;
        let target = self.row_mut(id)?;
        let end = target.block.inline.text.len();
        let mut joined = target.block.inline.clone();
        joined.append(&gone.block.inline);
        target.reseed(joined);
        target.children.extend(gone.children);
        let command = caret(&target.field, id, end);
        Some((Caret { row: id, at: end }, vec![command]))
    }

    fn parent_of(&self, at: &[usize]) -> Option<u64> {
        let (_, above) = at.split_last()?;
        let mut rows = &self.rows;
        let mut parent = None;
        for index in above {
            let row = rows.get(*index)?;
            parent = Some(row.id);
            rows = &row.children;
        }
        parent
    }

    pub(crate) fn turn_into(&mut self, id: u64, kind: Kind) {
        self.reshaped();
        let Some(row) = self.row_mut(id) else {
            return;
        };
        let was_inline = row.block.kind.has_inline();
        let inline = match (was_inline, kind.has_inline(), &kind) {
            (_, _, Kind::Embed { .. }) => Inline::default(),
            (true, false, _) => Inline::plain(markdown::write_inline(
                &row.block.inline.text,
                &blocks::marks_out(&row.block.inline),
            )),
            (false, true, _) => Inline::plain(row.block.inline.text.clone()),
            _ => row.block.inline.clone(),
        };
        let table = kind.is_table() & row.block.rows.is_empty();
        row.block.kind = kind;
        if table {
            let blank = || vec![Inline::default(), Inline::default()];
            row.block.rows = vec![blank(), blank()];
            row.cells = row
                .block
                .rows
                .iter()
                .map(|line| line.iter().map(seeded).collect())
                .collect();
        }
        if inline != row.block.inline {
            row.reseed(inline);
        }
    }

    pub(crate) fn add_after(&mut self, id: u64, kind: Kind) -> Option<u64> {
        let mut block = Block::new(kind.clone(), Inline::default());
        if kind.is_table() {
            block.rows = vec![vec![Inline::default(); 2]; 2];
        }
        let row = self.fresh(block);
        self.insert_after(id, row)
    }

    pub(crate) fn remove_row(&mut self, id: u64) -> Option<u64> {
        let landing = self.above(id).or_else(|| self.below(id));
        self.remove(id)?;
        landing.or_else(|| self.rows.first().map(|row| row.id))
    }

    pub(crate) fn span(&self, from: u64, to: u64) -> Vec<u64> {
        for down in [true, false] {
            let mut ids = vec![from];
            let mut at = from;
            while at != to {
                let next = match down {
                    true => self.below(at),
                    false => self.above(at),
                };
                let Some(next) = next else { break };
                ids.push(next);
                at = next;
            }
            if at == to {
                if !down {
                    ids.reverse();
                }
                return ids;
            }
        }
        vec![to]
    }

    pub(crate) fn shift(&mut self, ids: &[u64], down: bool) -> bool {
        let mut order: Vec<(Vec<usize>, u64)> = ids
            .iter()
            .filter_map(|id| Some((self.locate(*id)?, *id)))
            .collect();
        order.sort();
        if down {
            order.reverse();
        }
        let mut moved = false;
        for (_, id) in order {
            let Some(at) = self.locate(id) else { continue };
            let Some((last, above)) = at.split_last() else {
                continue;
            };
            let list = self.list_mut(above);
            let other = match down {
                true => last + 1,
                false => match last.checked_sub(1) {
                    Some(other) => other,
                    None => continue,
                },
            };
            let free = list
                .get(other)
                .is_some_and(|row| !ids.contains(&row.id) & (row.block.kind != Kind::Title));
            if free & (list[*last].block.kind != Kind::Title) {
                list.swap(*last, other);
                moved = true;
            }
        }
        moved
    }

    pub(crate) fn toggle_mark(&mut self, id: u64, mark: Mark, range: std::ops::Range<usize>) {
        let Some(row) = self.row_mut(id) else {
            return;
        };
        if !row.block.kind.has_inline() {
            return;
        }
        let mut inline = row.block.inline.clone();
        inline.toggle(mark, range);
        row.block.inline = inline;
        row.field.set_marks(row.block.inline.marks.clone());
    }

    pub(crate) fn toggle_open(&mut self, id: u64) {
        self.reshaped();
        let kind = self.row_mut(id).map(|row| &mut row.block.kind);
        if let Some(Kind::Toggle { open }) = kind {
            *open = !*open;
        }
    }

    pub(crate) fn check(&mut self, id: u64) -> Option<bool> {
        let at = self.locate(id)?;
        let (at, above) = at.split_last()?;
        let row = self.row_mut(id)?;
        if !matches!(row.block.kind, Kind::Todo { .. }) {
            return None;
        }
        row.block.checked = !row.block.checked;
        let is_done = row.block.checked;
        let stood_before = self.stood_before.remove(&id);
        let rows = self.list_mut(above);
        let held = todos::held(rows, *at);
        match is_done {
            true => {
                let end = todos::sinks(rows, &held);
                let next = rows.get(held.end).map(|row| row.id);
                rows[held.start..end].rotate_left(held.len());
                self.stood_before.extend(next.map(|next| (id, next)));
            }
            false => {
                let start = todos::rises(rows, &held, stood_before);
                rows[start..held.end].rotate_right(held.len());
            }
        }
        Some(is_done)
    }

    pub(crate) fn ticks_in(&self, event: &Event) -> Vec<(BlockId, bool)> {
        let news = |change: &Change| {
            let Change::Checked { block, checked, .. } = change else {
                return None;
            };
            let row = self.row(*block)?;
            (row.block.checked != *checked).then_some((*block, *checked))
        };
        event.changes.iter().filter_map(news).collect()
    }

    pub(crate) fn size_columns(&mut self, id: u64, widths: Vec<u32>) {
        let Some(row) = self.row_mut(id) else {
            return;
        };
        if let Some(sized) = row.block.kind.sized(widths) {
            row.block.kind = sized;
        }
    }

    pub(crate) fn copy(&self, ids: &[u64]) -> String {
        let nodes: Vec<_> = ids
            .iter()
            .filter_map(|id| self.row(*id))
            .map(|row| blocks::node_of(&row.block()))
            .collect();
        markdown::write(&nodes)
    }

    pub(crate) fn copy_words(&self, id: u64, range: std::ops::Range<usize>) -> Option<String> {
        let row = self.row(id)?;
        let text = &row.block.inline.text;
        let inside = (range.start <= range.end)
            & (range.end <= text.len())
            & text.is_char_boundary(range.start)
            & text.is_char_boundary(range.end);
        if !inside {
            return None;
        }
        match row.block.kind.has_inline() {
            true => {
                let words = row.block.inline.slice(range);
                let marks = blocks::marks_out(&words);
                Some(markdown::write_inline(&words.text, &marks))
            }
            false => Some(text[range].to_owned()),
        }
    }

    pub(crate) fn paste(
        &mut self,
        id: u64,
        range: std::ops::Range<usize>,
        text: &str,
        names: &Names,
    ) -> Option<(Caret, Vec<WidgetCommand>)> {
        self.reshaped();
        let text = text.replace("\r\n", "\n");
        let row = self.row(id)?;
        if !row.block.kind.has_inline() {
            let command = row.field.replace(
                field_id(id),
                range.clone(),
                &text,
                None,
                range.start + text.len(),
            );
            return Some((
                Caret {
                    row: id,
                    at: range.start + text.len(),
                },
                vec![command],
            ));
        }
        let pasted: Vec<Block> = (markdown::read(&text, names).iter())
            .map(blocks::block_of_node)
            .collect();
        let one_line = !text.trim_end().contains('\n');
        let inline = row.block.inline.clone();
        let start = range.start.min(inline.text.len());
        let end = range.end.min(inline.text.len()).max(start);
        if one_line {
            let (words, marks) = markdown::read_inline(text.trim_end(), names);
            let words = blocks::inline_in(&words, &marks);
            let mut joined = inline.slice(0..start);
            joined.append(&words);
            let at = joined.text.len();
            joined.append(&inline.slice(end..inline.text.len()));
            let row = self.row_mut(id)?;
            row.reseed(joined);
            let command = caret(&row.field, id, at);
            return Some((Caret { row: id, at }, vec![command]));
        }
        let tail = inline.slice(end..inline.text.len());
        let mut head = inline.slice(0..start);
        let mut blocks = pasted.into_iter();
        let first = blocks.next()?;
        let mut last_id = id;
        let mut rest: Vec<Block> = Vec::new();
        match first.kind.has_inline() & (head.text.is_empty() | (first.kind == Kind::Paragraph)) {
            true => {
                head.append(&first.inline);
                let row = self.row_mut(id)?;
                if row.block.inline.text.is_empty() {
                    row.block.kind = first.kind.clone();
                }
                row.reseed(head);
            }
            false => {
                let row = self.row_mut(id)?;
                row.reseed(head);
                rest.push(first);
            }
        }
        rest.extend(blocks);
        for block in rest {
            let row = self.fresh(block);
            last_id = self.insert_after(last_id, row)?;
        }
        let landing = self.row_mut(last_id)?;
        let at = landing.block.inline.text.len();
        if !tail.text.is_empty() {
            let mut joined = landing.block.inline.clone();
            joined.append(&tail);
            landing.reseed(joined);
        }
        let landing = self.row(last_id)?;
        let command = caret(&landing.field, last_id, at);
        Some((Caret { row: last_id, at }, vec![command]))
    }

    pub(crate) fn shortcut(
        &mut self,
        id: u64,
        change: &TextChange,
    ) -> Option<(Caret, Vec<WidgetCommand>)> {
        let typed_space = inserted(change) == Some(" ");
        let composing = change.preedit.is_some();
        let row = self.row(id)?;
        let plain = row.block.kind == Kind::Paragraph;
        if !(typed_space & !composing & plain) {
            return None;
        }
        let caret_at = change.cursor.start as usize;
        let typed = change.text.get(..caret_at)?;
        let kind = marker(typed)?;
        let field = row.field.clone();
        let command = field.replace(field_id(id), 0..caret_at, "", None, 0);
        let row = self.row_mut(id)?;
        let words = row
            .block
            .inline
            .slice(caret_at..row.block.inline.text.len());
        row.block.inline = words;
        row.block.kind = kind.clone();
        row.block.checked = typed == "[x] ";
        self.reshaped();
        let mut commands = vec![command];
        if kind == Kind::Divider {
            commands.clear();
            let row = self.row_mut(id)?;
            row.reseed(Inline::default());
            let next = self.add_after(id, Kind::Paragraph)?;
            return Some((Caret { row: next, at: 0 }, commands));
        }
        Some((Caret { row: id, at: 0 }, commands))
    }
}

fn written(shown: &BTreeMap<BlockId, String>, heard: &Tree) -> BTreeSet<BlockId> {
    let ours = shown.iter().filter(|(id, text)| match heard.nodes.get(id) {
        Some(node) => node.text != **text,
        None => !text.is_empty(),
    });
    ours.map(|(id, _)| *id).collect()
}

fn reading_order(tree: &Tree) -> Vec<BlockId> {
    let mut out = vec![pages_contract::TITLE];
    let mut stack: Vec<BlockId> = tree.children(None).into_iter().rev().collect();
    while let Some(id) = stack.pop() {
        out.push(id);
        stack.extend(tree.children(Some(id)).into_iter().rev());
    }
    out
}

pub(crate) fn inserted(change: &TextChange) -> Option<&str> {
    let edit = change.edit?;
    let start = edit.range.start as usize;
    change.text.get(start..start + edit.len as usize)
}

pub(crate) fn with_indent(kind: &Kind, indent: u8) -> Kind {
    match kind {
        Kind::Bullet { .. } => Kind::Bullet { indent },
        Kind::Numbered { number, .. } => Kind::Numbered {
            indent,
            number: *number,
        },
        Kind::Todo { .. } => Kind::Todo { indent },
        other => other.clone(),
    }
}

pub(crate) fn marker(typed: &str) -> Option<Kind> {
    let kind = match typed {
        "# " => Kind::Heading(1),
        "## " => Kind::Heading(2),
        "### " => Kind::Heading(3),
        "- " | "* " | "+ " => Kind::Bullet { indent: 0 },
        "[] " | "[ ] " | "[x] " => Kind::Todo { indent: 0 },
        "> " => Kind::Quote,
        "``` " => Kind::Code {
            lang: String::new(),
        },
        "--- " => Kind::Divider,
        _ => {
            let number = typed.strip_suffix(". ")?;
            let number: u32 = number.parse().ok()?;
            Kind::Numbered { indent: 0, number }
        }
    };
    Some(kind)
}

fn typed_at(inline: &Inline, edit: Option<view::wire::Edit>, old: Option<usize>) -> Option<usize> {
    let typed = edit.filter(|edit| edit.len > 0);
    let new = typed.map(|edit| (edit.range.start + edit.len) as usize);
    let open = |at: &usize| inline.typing_in(*at);
    new.filter(open).or(old.filter(open))
}

fn caret_over(at: usize, edit: Option<view::wire::Edit>) -> usize {
    let Some(edit) = edit else { return at };
    let (start, end) = (edit.range.start as usize, edit.range.end as usize);
    match (at <= start, at >= end) {
        (true, _) => at,
        (false, true) => at - (end - start) + edit.len as usize,
        (false, false) => start,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use view::wire::{Edit, TextRange};

    fn page() -> pages::Page {
        pages::Page {
            id: 1,
            place: pages::Place::Shared,
            parent: None,
            by: 1,
            made: 0,
            seq: 0,
        }
    }

    fn doc(text: &str) -> Doc {
        let mut next = 0;
        let mut nodes = markdown::read(text, &Names::new());
        if let Some(Kind::Heading(1)) = nodes.first().map(|node| &node.kind) {
            nodes[0].kind = Kind::Title;
        }
        let rows = (nodes.iter())
            .map(blocks::block_of_node)
            .map(|block| Row::new(&mut next, block))
            .collect();
        Doc {
            page: page(),
            rows,
            next,
            sync: Sync::default(),
            by: None,
            saving: Saving::Saved,
            stale: false,
            is_recorded: false,
            moved: Moved::default(),
            laid: std::cell::OnceCell::new(),
            todos: std::cell::OnceCell::new(),
            stood_before: BTreeMap::new(),
        }
    }

    fn tree(text: &str) -> Tree {
        let block = |id, kind, text: &str, pos| pages::PageBlock {
            id,
            parent: None,
            pos: vec![pos],
            kind,
            text: text.into(),
            marks: Vec::new(),
            checked: false,
            rev: 1,
            by: 1,
        };
        Tree::of(vec![
            block(pages::TITLE, pages::Kind::Title, "T", 1),
            block(5, pages::Kind::Paragraph, text, 2),
        ])
    }

    fn heard(text: &str) -> Doc {
        Doc::of(page(), Sync::of(1, 0, tree(text)), 100)
    }

    fn typed(field: &TextField, at: u32, cut: u32, text: &str, put: u32) -> TextChange {
        TextChange {
            generation: field.generation(),
            revision: 1,
            edit: Some(Edit {
                range: TextRange {
                    start: at,
                    end: at + cut,
                },
                len: put,
            }),
            text: text.into(),
            cursor: TextRange::caret(text.len()),
            preedit: None,
            tokens: Vec::new(),
            marks: None,
        }
    }

    fn landed(seq: u64, by: u64, tag: u64, edits: Vec<Splice>) -> Event {
        Event {
            seq,
            height: seq,
            by,
            tag,
            changes: vec![Change::Text {
                block: 5,
                rev: seq + 1,
                edits,
            }],
        }
    }

    fn put(at: u32, insert: &str) -> Splice {
        Splice {
            at,
            delete: 0,
            insert: insert.into(),
        }
    }

    #[test]
    fn anothers_words_reach_the_field_and_what_was_typed_before_they_showed_is_kept() {
        let mut page = heard("hello");
        let commands = page.hear(&landed(1, 2, 9, vec![put(0, "A ")]), Some(1));
        assert_eq!(commands.map(|commands| commands.len()), Ok(1));
        assert_eq!(page.rows[1].block.inline.text, "A hello");
        let field = page.rows[1].field.clone();
        let typing = typed(&field, 5, 0, "hello!", 1);
        field.apply(&typing);
        assert_eq!(page.changed(5, &typing), (true, None));
        assert_eq!(page.rows[1].block.inline.text, "A hello!");
        let echo = typed(&field, 0, 0, "A hello!", 2);
        field.apply(&echo);
        assert_eq!(page.changed(5, &echo), (false, None));
        assert!(page.rows[1].asked.is_none());
        let sent = page.send(7).expect("the typing is sent");
        let [BlockEdit::EditText { block, edits, .. }] = sent.as_slice() else {
            panic!("one text edit: {sent:?}");
        };
        let mut text = "A hello".to_owned();
        splices::apply(&mut text, edits).expect("fits");
        assert_eq!((*block, text.as_str()), (5, "A hello!"));
    }

    #[test]
    fn a_link_typed_past_in_a_block_is_linked_in_its_field_and_one_being_typed_waits() {
        let mut doc = heard("see https://x.y/");
        let field = doc.rows[1].field.clone();
        let typing = typed(&field, 16, 0, "see https://x.y/a", 1);
        field.apply(&typing);
        doc.changed(5, &typing);
        assert!(doc.rows[1].block.inline.marks.is_empty());
        let past = typed(&field, 17, 0, "see https://x.y/a ", 1);
        field.apply(&past);
        assert_eq!(doc.changed(5, &past), (true, None));
        let link = Mark::Link("https://x.y/a".into());
        let marked: Vec<(u32, u32, Mark)> = (doc.rows[1].block.inline.marks.iter())
            .map(|mark| (mark.range.start, mark.range.end, mark.mark.clone()))
            .collect();
        assert_eq!(marked, [(4, 17, link.clone())]);
        assert!(field.marks().iter().any(|mark| mark.mark == link));
    }

    fn linked_at(doc: &Doc, id: u64, (start, end): (u32, u32)) -> bool {
        let link = Mark::Link("https://x.y/a".into());
        let row = doc.row(id).expect("the block");
        let at = |mark: &view::wire::TextMark| {
            (mark.mark == link) & ((mark.range.start, mark.range.end) == (start, end))
        };
        row.block.inline.marks.iter().any(at) & row.field.marks().iter().any(at)
    }

    #[test]
    fn a_link_typed_then_left_by_enter_or_by_the_caret_is_linked() {
        for enter in [true, false] {
            let mut doc = heard("see https://x.y/");
            let field = doc.rows[1].field.clone();
            let typing = typed(&field, 16, 0, "see https://x.y/a", 1);
            field.apply(&typing);
            doc.changed(5, &typing);
            assert!(!linked_at(&doc, 5, (4, 17)));
            match enter {
                true => {
                    doc.split(5, 17).expect("a split");
                }
                false => {
                    let away = TextChange {
                        edit: None,
                        cursor: TextRange::caret(0),
                        ..typed(&field, 0, 0, "see https://x.y/a", 0)
                    };
                    assert_eq!(doc.changed(5, &away), (true, None));
                }
            }
            assert!(linked_at(&doc, 5, (4, 17)), "enter {enter}");
        }
    }

    #[test]
    fn anothers_half_typed_link_is_not_linked_by_my_caret_moving_elsewhere() {
        let mut doc = heard("see  and more");
        let field = doc.rows[1].field.clone();
        let at = |text: &str, caret: usize| TextChange {
            edit: None,
            cursor: TextRange::caret(caret),
            ..typed(&field, 0, 0, text, 0)
        };
        let here = at("see  and more", 12);
        field.apply(&here);
        doc.changed(5, &here);
        let heard = doc.hear(&landed(1, 2, 9, vec![put(4, "https://exa")]), Some(1));
        assert_eq!(heard.map(|commands| commands.len()), Ok(1));
        let echo = TextChange {
            cursor: TextRange::caret(23),
            ..typed(&field, 4, 0, "see https://exa and more", 11)
        };
        field.apply(&echo);
        doc.changed(5, &echo);
        assert_eq!(doc.rows[1].typing, None);
        let away = at("see https://exa and more", 0);
        field.apply(&away);
        doc.changed(5, &away);
        assert!(doc.rows[1].block.inline.marks.is_empty());
        assert!(field.marks().is_empty());
    }

    #[test]
    fn anothers_link_put_over_my_caret_is_not_linked_when_i_move_away() {
        let mut doc = heard("see abcdef and more");
        let field = doc.rows[1].field.clone();
        let at = |text: &str, caret: usize| TextChange {
            edit: None,
            cursor: TextRange::caret(caret),
            ..typed(&field, 0, 0, text, 0)
        };
        let here = at("see abcdef and more", 7);
        field.apply(&here);
        doc.changed(5, &here);
        let over = Splice {
            at: 4,
            delete: 6,
            insert: "https://exa".into(),
        };
        let heard = doc.hear(&landed(1, 2, 9, vec![over]), Some(1));
        assert_eq!(heard.map(|commands| commands.len()), Ok(1));
        let echo = TextChange {
            cursor: TextRange::caret(15),
            ..typed(&field, 4, 6, "see https://exa and more", 11)
        };
        field.apply(&echo);
        doc.changed(5, &echo);
        let away = at("see https://exa and more", 0);
        field.apply(&away);
        doc.changed(5, &away);
        assert!(doc.rows[1].block.inline.marks.is_empty());
        assert!(field.marks().is_empty());
    }

    #[test]
    fn a_link_typed_past_while_anothers_words_land_is_linked_once_they_settle() {
        let mut doc = heard("see https://x.y/");
        let field = doc.rows[1].field.clone();
        let typing = typed(&field, 16, 0, "see https://x.y/a", 1);
        field.apply(&typing);
        doc.changed(5, &typing);
        let heard = doc.hear(&landed(1, 2, 9, vec![put(0, "A ")]), Some(1));
        assert_eq!(heard.map(|commands| commands.len()), Ok(1));
        let past = typed(&field, 17, 0, "see https://x.y/a ", 1);
        field.apply(&past);
        doc.changed(5, &past);
        assert!(!linked_at(&doc, 5, (4, 17)));
        let echo = TextChange {
            cursor: TextRange::caret(20),
            ..typed(&field, 0, 0, "A see https://x.y/a ", 2)
        };
        field.apply(&echo);
        assert!(doc.changed(5, &echo).0);
        assert!(linked_at(&doc, 5, (6, 19)));
    }

    #[test]
    fn a_code_block_draws_no_link_its_save_would_drop() {
        let mut code = doc("```\nsee https://x.y/a\n```\n");
        assert!(matches!(code.rows[0].block.kind, Kind::Code { .. }));
        let (id, field) = (code.rows[0].id, code.rows[0].field.clone());
        let text = code.rows[0].block.inline.text.clone();
        let away = TextChange {
            edit: None,
            cursor: TextRange::caret(0),
            ..typed(&field, 0, 0, &text, 0)
        };
        code.changed(id, &away);
        assert!(code.rows[0].block.inline.marks.is_empty());
    }

    #[test]
    fn a_read_again_keeps_what_was_typed_and_not_yet_sent() {
        let mut doc = heard("hello");
        let field = doc.rows[1].field.clone();
        let typing = typed(&field, 5, 0, "hello!", 1);
        field.apply(&typing);
        doc.changed(5, &typing);
        assert!(doc.send(7).is_some());
        let more = typed(&field, 6, 0, "hello!?", 1);
        field.apply(&more);
        doc.changed(5, &more);
        doc.reread(page(), Sync::of(1, 3, tree("X hello!")));
        assert_eq!(doc.rows[1].block.inline.text, "X hello!?");
        let sent = doc.send(8).expect("what was typed after the flight");
        let [BlockEdit::EditText { edits, .. }] = sent.as_slice() else {
            panic!("one text edit: {sent:?}");
        };
        assert_eq!(edits.as_slice(), [put(8, "?")]);
    }

    #[test]
    fn one_edit_is_in_flight_and_its_landing_frees_the_next() {
        let mut page = heard("hello");
        let field = page.rows[1].field.clone();
        let typing = typed(&field, 5, 0, "hello!", 1);
        field.apply(&typing);
        assert!(page.changed(5, &typing).0);
        assert!(page.send(7).is_some());
        let more = typed(&field, 6, 0, "hello!?", 1);
        field.apply(&more);
        page.changed(5, &more);
        assert_eq!(page.send(8), None);
        let mine = landed(1, 1, 7, vec![put(5, "!")]);
        assert_eq!(page.hear(&mine, Some(1)), Ok(Vec::new()));
        let sent = page.send(8).expect("the rest goes once the first landed");
        let [BlockEdit::EditText { edits, .. }] = sent.as_slice() else {
            panic!("one text edit: {sent:?}");
        };
        assert_eq!(edits.as_slice(), [put(6, "?")]);
    }

    fn kinds(doc: &Doc) -> Vec<Kind> {
        doc.rows.iter().map(|row| row.block.kind.clone()).collect()
    }

    #[test]
    fn enter_splits_a_block_and_a_list_item_goes_on_as_one() {
        let mut page = doc("- one two\n");
        let first = page.rows[0].id;
        let (caret, _) = page.split(first, 3).expect("a split");
        assert_eq!(
            kinds(&page),
            [Kind::Bullet { indent: 0 }, Kind::Bullet { indent: 0 }]
        );
        assert_eq!(page.row(caret.row).unwrap().block.inline.text, " two");
        assert_eq!(page.markdown(), "- one\n-  two\n");
        let (_, _) = page.split(caret.row, 0).expect("a split");
        let empty = page.rows[1].id;
        page.split(empty, 0).expect("an empty item leaves the list");
        assert_eq!(page.rows[1].block.kind, Kind::Paragraph);
    }

    #[test]
    fn selected_blocks_move_together_past_their_neighbour_and_stop_at_the_ends() {
        let mut page = doc("one\n\ntwo\n\nthree\n\nfour\n");
        let texts = |page: &Doc| -> Vec<String> {
            page.rows
                .iter()
                .map(|row| row.block.inline.text.clone())
                .collect()
        };
        let picked = [page.rows[1].id, page.rows[2].id];
        assert!(page.shift(&picked, true));
        assert_eq!(texts(&page), ["one", "four", "two", "three"]);
        assert!(!page.shift(&picked, true));
        assert!(page.shift(&picked, false));
        assert!(page.shift(&picked, false));
        assert_eq!(texts(&page), ["two", "three", "one", "four"]);
        assert!(!page.shift(&picked, false));
    }

    #[test]
    fn a_span_dragged_upward_lists_and_copies_its_blocks_in_page_order() {
        let page = doc("one\n\ntwo\n\nthree\n");
        let ids: Vec<u64> = page.rows.iter().map(|row| row.id).collect();
        assert_eq!(page.span(ids[2], ids[0]), ids);
        assert_eq!(page.span(ids[0], ids[2]), ids);
        assert_eq!(page.copy(&page.span(ids[2], ids[0])), "one\n\ntwo\n\nthree");
    }

    #[test]
    fn backspace_at_the_start_joins_into_the_block_above() {
        let mut page = doc("one\n\ntwo\n");
        let second = page.rows[1].id;
        let (caret, _) = page.join_back(second).expect("a join");
        assert_eq!(page.rows.len(), 1);
        assert_eq!((caret.at, page.markdown().as_str()), (3, "onetwo\n"));
        let mut list = doc("- item\n");
        let item = list.rows[0].id;
        list.join_back(item)
            .expect("a list item turns back into text");
        assert_eq!(list.markdown(), "item\n");
    }

    #[test]
    fn a_marker_and_a_space_turn_a_paragraph_into_its_block() {
        assert_eq!(marker("## "), Some(Kind::Heading(2)));
        assert_eq!(marker("[] "), Some(Kind::Todo { indent: 0 }));
        assert_eq!(
            marker("3. "),
            Some(Kind::Numbered {
                indent: 0,
                number: 3
            })
        );
        assert_eq!(marker("#"), None);
    }

    #[test]
    fn a_host_that_sends_no_marks_leaves_the_blocks_own_where_the_edit_moved_them() {
        let mut page = doc("say **this** now\n");
        let id = page.rows[0].id;
        let change = TextChange {
            generation: 0,
            revision: 1,
            edit: Some(view::wire::Edit {
                range: view::wire::TextRange::caret(0),
                len: 2,
            }),
            text: "X say this now".into(),
            cursor: view::wire::TextRange::caret(2),
            preedit: None,
            tokens: Vec::new(),
            marks: None,
        };
        assert!(page.changed(id, &change).0);
        let ranges: Vec<(u32, u32)> = page.rows[0]
            .block
            .inline
            .marks
            .iter()
            .map(|mark| (mark.range.start, mark.range.end))
            .collect();
        assert_eq!(ranges, [(6, 10)]);
    }

    #[test]
    fn pasted_markdown_lands_as_blocks_after_the_caret() {
        let mut page = doc("start end\n");
        let id = page.rows[0].id;
        page.paste(id, 6..6, "# Head\n\n- a\n- b\n", &Names::new())
            .expect("pasted");
        assert_eq!(
            kinds(&page),
            [
                Kind::Paragraph,
                Kind::Heading(1),
                Kind::Bullet { indent: 0 },
                Kind::Bullet { indent: 0 }
            ]
        );
        assert_eq!(page.rows[3].block.inline.text, "bend");
        let copied = page.copy(&[page.rows[1].id, page.rows[2].id]);
        assert_eq!(copied, "# Head\n\n- a");
    }
}
