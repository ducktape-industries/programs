//! The page being edited: its blocks as rows, each over a host field, and the edits made between
//! blocks (split, join, turn into, paste). It answers the asks the view sends the host; it never
//! sends one itself.
use std::collections::BTreeMap;

use files::BlobId;
use view::TextField;
use view::wire::{Mark, TextChange, TextMark, WidgetCommand, carry_marks};

use crate::inline::{self, Inline, Names};
use crate::md::{self, Block, Kind, Page};

/// One block on screen: its kind, its field, its table's cells and a toggle's blocks.
pub(crate) struct Row {
    pub(crate) id: u64,
    pub(crate) block: Block,
    pub(crate) field: TextField,
    pub(crate) cells: Vec<Vec<TextField>>,
    pub(crate) children: Vec<Row>,
    pub(crate) comments: Vec<TextMark>,
}

/// The file a page was read from, and what it was when read.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Opened {
    pub(crate) path: String,
    pub(crate) snapshot: Option<BlobId>,
    pub(crate) file: Option<BlobId>,
    pub(crate) text: String,
    pub(crate) exec: bool,
    pub(crate) meta: BTreeMap<String, String>,
}

/// A page open in the editor.
pub(crate) struct Doc {
    pub(crate) opened: Opened,
    pub(crate) lead: String,
    pub(crate) tail: String,
    pub(crate) rows: Vec<Row>,
    pub(crate) next: u64,
    pub(crate) sending: Option<String>,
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
        let field = seeded(&block.inline, &[]);
        let cells = block
            .rows
            .iter()
            .map(|line| line.iter().map(|cell| seeded(cell, &[])).collect())
            .collect();
        let children = block
            .children
            .iter()
            .cloned()
            .map(|child| Row::new(id, child))
            .collect();
        Row {
            id: me,
            block,
            field,
            cells,
            children,
            comments: Vec::new(),
        }
    }

    pub(crate) fn block(&self) -> Block {
        let mut block = self.block.clone();
        block.children = self.children.iter().map(Row::block).collect();
        block
    }

    pub(crate) fn takes_text(&self) -> bool {
        !matches!(self.block.kind, Kind::Divider | Kind::Table { .. })
    }

    pub(crate) fn set_comments(&mut self, comments: Vec<TextMark>) {
        if comments == self.comments {
            return;
        }
        self.comments = comments;
        self.field
            .set_marks(shown(&self.block.inline, &self.comments));
    }

    fn reseed(&mut self, inline: Inline) {
        self.block.inline = inline;
        self.field = seeded(&self.block.inline, &self.comments);
    }
}

fn seeded(inline: &Inline, comments: &[TextMark]) -> TextField {
    let mut field = TextField::default();
    field.reset_with(
        inline.text.clone(),
        inline.tokens.clone(),
        shown(inline, comments),
    );
    field
}

fn shown(inline: &Inline, comments: &[TextMark]) -> Vec<TextMark> {
    let mut marks = inline.marks.clone();
    marks.extend(comments.iter().cloned());
    marks
}

fn is_comment(mark: &TextMark) -> bool {
    matches!(mark.mark, Mark::Comment { .. })
}

fn caret(field: &TextField, row: u64, at: usize) -> WidgetCommand {
    field.replace(field_id(row), at..at, "", None, at)
}

impl Doc {
    pub(crate) fn open(opened: Opened, names: &Names) -> Self {
        let page = md::parse(&opened.text, names);
        let mut next = 0;
        let mut rows: Vec<Row> = page
            .blocks
            .into_iter()
            .map(|block| Row::new(&mut next, block))
            .collect();
        if rows.is_empty() {
            rows.push(Row::new(
                &mut next,
                Block::new(Kind::Paragraph, Inline::default()),
            ));
        }
        Doc {
            opened,
            lead: page.lead,
            tail: page.tail,
            rows,
            next,
            sending: None,
        }
    }

    pub(crate) fn page(&self) -> Page {
        Page {
            lead: self.lead.clone(),
            blocks: self.rows.iter().map(Row::block).collect(),
            tail: self.tail.clone(),
        }
    }

    pub(crate) fn markdown(&self) -> String {
        md::write(&self.page())
    }

    pub(crate) fn edited(&self) -> bool {
        self.markdown() != self.opened.text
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
        let list = self.list_mut(above);
        list.get_mut(*last)
    }

    fn list_mut(&mut self, above: &[usize]) -> &mut Vec<Row> {
        let mut rows = &mut self.rows;
        for index in above {
            rows = &mut rows[*index].children;
        }
        rows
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

    pub(crate) fn landed(&mut self, submitted: &str, written: String, names: &Names) -> Merged {
        if written == submitted {
            self.opened.text = written;
            return Merged { conflicts: 0 };
        }
        self.opened.text = submitted.to_owned();
        let now = Opened {
            text: written,
            ..self.opened.clone()
        };
        self.rebase(now, names)
    }

    pub(crate) fn read_back(&mut self, now: Opened, names: &Names) -> Option<Merged> {
        let ours =
            (now.text == self.opened.text) | (self.sending.as_deref() == Some(now.text.as_str()));
        if ours {
            self.opened = now;
            return None;
        }
        Some(self.rebase(now, names))
    }

    pub(crate) fn changed(&mut self, id: u64, change: &TextChange) -> bool {
        let Some(row) = self.row_mut(id) else {
            return false;
        };
        let marks = match &change.marks {
            Some(marks) => marks.clone(),
            None => {
                let held: Vec<TextMark> = row
                    .block
                    .inline
                    .marks
                    .iter()
                    .chain(&row.comments)
                    .cloned()
                    .collect();
                carry_marks(&held, change.edit)
            }
        };
        let (comments, marks): (Vec<TextMark>, Vec<TextMark>) =
            marks.into_iter().partition(is_comment);
        let inline = Inline {
            text: change.text.clone(),
            marks,
            tokens: change.tokens.clone(),
        }
        .tidy();
        row.comments = comments;
        let moved = inline != row.block.inline;
        row.block.inline = inline;
        moved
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
        let row = self.row(id)?;
        let kind = row.block.kind.clone();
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
                continued(&kind)
            }
            Kind::Numbered { indent, number } => Kind::Numbered {
                indent: *indent,
                number: number + 1,
            },
            _ => Kind::Paragraph,
        };
        let tail = inline.slice(at..inline.text.len());
        let mut commands = Vec::new();
        if at < inline.text.len() {
            let row = self.row(id)?;
            commands.push(
                row.field
                    .replace(field_id(id), at..inline.text.len(), "", None, at),
            );
            let kept = inline.slice(0..at);
            self.row_mut(id)?.block.inline = kept;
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
        let Some(row) = self.row_mut(id) else {
            return;
        };
        let was_inline = row.block.kind.has_inline();
        let inline = match (was_inline, kind.has_inline()) {
            (true, false) => Inline::plain(inline::write(&row.block.inline)),
            (false, true) => Inline::plain(row.block.inline.text.clone()),
            _ => row.block.inline.clone(),
        };
        let table = matches!(kind, Kind::Table { .. }) & row.block.rows.is_empty();
        row.block.kind = kind;
        if table {
            let blank = || vec![Inline::default(), Inline::default()];
            row.block.rows = vec![blank(), blank()];
            row.cells = row
                .block
                .rows
                .iter()
                .map(|line| line.iter().map(|cell| seeded(cell, &[])).collect())
                .collect();
        }
        if inline != row.block.inline {
            row.reseed(inline);
        }
    }

    pub(crate) fn add_after(&mut self, id: u64, kind: Kind) -> Option<u64> {
        let mut block = Block::new(kind.clone(), Inline::default());
        if let Kind::Table { .. } = kind {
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
        row.field.set_marks(shown(&row.block.inline, &row.comments));
    }

    pub(crate) fn toggle_open(&mut self, id: u64) {
        let kind = self.row_mut(id).map(|row| &mut row.block.kind);
        if let Some(Kind::Toggle { open }) = kind {
            *open = !*open;
        }
    }

    pub(crate) fn check(&mut self, id: u64) {
        let kind = self.row_mut(id).map(|row| &mut row.block.kind);
        if let Some(Kind::Todo { done, .. }) = kind {
            *done = !*done;
        }
    }

    pub(crate) fn copy(&self, ids: &[u64]) -> String {
        let blocks: Vec<Block> = ids
            .iter()
            .filter_map(|id| self.row(*id))
            .map(|row| {
                let mut block = row.block();
                block.read = None;
                block.gap = None;
                block
            })
            .collect();
        md::write(&Page {
            blocks,
            ..Page::default()
        })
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
            true => Some(inline::write(&row.block.inline.slice(range))),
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
        let mut pasted = md::parse(&text, names);
        for block in &mut pasted.blocks {
            if block.kind == Kind::Title {
                block.kind = Kind::Heading(1);
            }
        }
        let one_line = !text.trim_end().contains('\n');
        let inline = row.block.inline.clone();
        let start = range.start.min(inline.text.len());
        let end = range.end.min(inline.text.len()).max(start);
        if one_line {
            let words = inline::parse(text.trim_end(), names);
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
        let mut blocks = pasted.blocks.into_iter();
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
        for mut block in rest {
            block.read = None;
            block.gap = None;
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

    pub(crate) fn rebase(&mut self, opened: Opened, names: &Names) -> Merged {
        let base = md::parse(&self.opened.text, names);
        let theirs = md::parse(&opened.text, names);
        let sources = |blocks: &[Block]| blocks.iter().map(Block::markdown).collect::<Vec<_>>();
        let ours_blocks: Vec<Block> = self.rows.iter().map(Row::block).collect();
        let pieces = crate::merge::merge(
            &sources(&base.blocks),
            &sources(&ours_blocks),
            &sources(&theirs.blocks),
        );
        let mut ours: Vec<Option<Row>> = std::mem::take(&mut self.rows)
            .into_iter()
            .map(Some)
            .collect();
        let mut rows = Vec::new();
        let mut conflicts = 0;
        for piece in pieces {
            match piece {
                crate::merge::Piece::Ours(index) => rows.extend(ours[index].take()),
                crate::merge::Piece::Theirs(index) => {
                    rows.push(self.fresh(theirs.blocks[index].clone()));
                }
                crate::merge::Piece::Conflict {
                    ours: mine,
                    theirs: their,
                } => {
                    conflicts += 1;
                    rows.extend(mine.into_iter().filter_map(|index| ours[index].take()));
                    for index in their {
                        rows.push(self.fresh(theirs.blocks[index].clone()));
                    }
                }
            }
        }
        self.rows = rows;
        if self.rows.is_empty() {
            let blank = self.fresh(Block::new(Kind::Paragraph, Inline::default()));
            self.rows.push(blank);
        }
        self.lead = theirs.lead;
        self.tail = theirs.tail;
        self.opened = opened;
        Merged { conflicts }
    }
}

pub(crate) fn merge_text(base: &str, ours: &str, theirs: &str, names: &Names) -> (String, usize) {
    let (base, ours_page, theirs_page) = (
        md::parse(base, names),
        md::parse(ours, names),
        md::parse(theirs, names),
    );
    let sources = |blocks: &[Block]| blocks.iter().map(Block::markdown).collect::<Vec<_>>();
    let pieces = crate::merge::merge(
        &sources(&base.blocks),
        &sources(&ours_page.blocks),
        &sources(&theirs_page.blocks),
    );
    let mut blocks = Vec::new();
    let mut conflicts = 0;
    for piece in pieces {
        match piece {
            crate::merge::Piece::Ours(index) => blocks.push(ours_page.blocks[index].clone()),
            crate::merge::Piece::Theirs(index) => blocks.push(theirs_page.blocks[index].clone()),
            crate::merge::Piece::Conflict { ours, theirs } => {
                conflicts += 1;
                blocks.extend(
                    ours.into_iter()
                        .map(|index| ours_page.blocks[index].clone()),
                );
                blocks.extend(
                    theirs
                        .into_iter()
                        .map(|index| theirs_page.blocks[index].clone()),
                );
            }
        }
    }
    let page = Page {
        lead: theirs_page.lead,
        blocks,
        tail: theirs_page.tail,
    };
    (md::write(&page), conflicts)
}

/// What a merge with the file as it is now left: how many runs both sides changed, kept both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Merged {
    pub(crate) conflicts: usize,
}

pub(crate) fn inserted(change: &TextChange) -> Option<&str> {
    let edit = change.edit?;
    let start = edit.range.start as usize;
    change.text.get(start..start + edit.len as usize)
}

fn continued(kind: &Kind) -> Kind {
    match kind {
        Kind::Todo { indent, .. } => Kind::Todo {
            indent: *indent,
            done: false,
        },
        other => other.clone(),
    }
}

pub(crate) fn with_indent(kind: &Kind, indent: u8) -> Kind {
    match kind {
        Kind::Bullet { .. } => Kind::Bullet { indent },
        Kind::Numbered { number, .. } => Kind::Numbered {
            indent,
            number: *number,
        },
        Kind::Todo { done, .. } => Kind::Todo {
            indent,
            done: *done,
        },
        other => other.clone(),
    }
}

pub(crate) fn marker(typed: &str) -> Option<Kind> {
    let kind = match typed {
        "# " => Kind::Heading(1),
        "## " => Kind::Heading(2),
        "### " => Kind::Heading(3),
        "- " | "* " | "+ " => Kind::Bullet { indent: 0 },
        "[] " | "[ ] " => Kind::Todo {
            indent: 0,
            done: false,
        },
        "[x] " => Kind::Todo {
            indent: 0,
            done: true,
        },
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

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(text: &str) -> Doc {
        let opened = Opened {
            path: "/shared/pages/a.md".into(),
            text: text.into(),
            ..Opened::default()
        };
        Doc::open(opened, &Names::new())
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
        assert_eq!(
            marker("[] "),
            Some(Kind::Todo {
                indent: 0,
                done: false
            })
        );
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
        assert!(page.changed(id, &change));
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
    fn a_save_that_merged_another_writer_in_brings_their_blocks_into_the_page() {
        let mut page = doc("# T\n\none\n");
        let submitted = page.markdown();
        let written = "# T\n\none\n\ntheirs\n".to_owned();
        let merged = page.landed(&submitted, written.clone(), &Names::new());
        assert_eq!(merged.conflicts, 0);
        assert_eq!(page.opened.text, written);
        assert_eq!(page.markdown(), written);
    }

    #[test]
    fn a_save_made_while_the_first_lands_merges_over_what_the_first_wrote() {
        let opened = Opened {
            path: "/shared/pages/untitled.md".into(),
            text: "# Untitled\n".into(),
            ..Opened::default()
        };
        let mut page = Doc::open(opened, &Names::new());
        page.opened.text = String::new();
        let first = page.markdown();
        page.landed(&first, first.clone(), &Names::new());
        let id = page.rows[0].id;
        let change = TextChange {
            generation: 0,
            revision: 1,
            edit: Some(view::wire::Edit {
                range: view::wire::TextRange::from(0..8),
                len: 5,
            }),
            text: "Hello".into(),
            cursor: view::wire::TextRange::caret(5),
            preedit: None,
            tokens: Vec::new(),
            marks: Some(Vec::new()),
        };
        page.changed(id, &change);
        let ours = page.markdown();
        let (merged, conflicts) = merge_text(&page.opened.text, &ours, &first, &Names::new());
        assert_eq!((merged.as_str(), conflicts), (ours.as_str(), 0));
        assert!(!merged.contains("Untitled"));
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

    #[test]
    fn a_save_over_a_file_that_moved_keeps_both_sides_blocks() {
        let base = "# T\n\none\n\ntwo\n";
        let ours = "# T\n\nONE\n\ntwo\n";
        let theirs = "# T\n\none\n\nTWO\n";
        let (merged, conflicts) = merge_text(base, ours, theirs, &Names::new());
        assert_eq!((merged.as_str(), conflicts), ("# T\n\nONE\n\nTWO\n", 0));
        let (both, conflicts) = merge_text(base, ours, "# T\n\nUno\n\ntwo\n", &Names::new());
        assert_eq!(
            (both.as_str(), conflicts),
            ("# T\n\nONE\n\nUno\n\ntwo\n", 1)
        );
    }

    #[test]
    fn a_rebase_keeps_the_fields_of_blocks_only_we_hold() {
        let mut page = doc("one\n\ntwo\n");
        let kept = page.rows[0].field.generation();
        let now = Opened {
            text: "one\n\nTWO\n".into(),
            ..page.opened.clone()
        };
        let merged = page.rebase(now, &Names::new());
        assert_eq!(merged.conflicts, 0);
        assert_eq!(page.rows[0].field.generation(), kept);
        assert_eq!(page.markdown(), "one\n\nTWO\n");
        assert!(!page.edited());
    }

    #[test]
    fn a_read_holding_our_save_still_in_flight_is_ours_and_another_writers_is_merged() {
        let mut page = doc("# T\n\none\n\ntwo more\n");
        page.opened.text = "# T\n\none\n".into();
        let sent = "# T\n\none\n\ntwo\n".to_owned();
        page.sending = Some(sent.clone());
        let now = Opened {
            text: sent.clone(),
            ..page.opened.clone()
        };
        assert!(page.read_back(now, &Names::new()).is_none());
        assert_eq!(page.opened.text, sent);
        assert_eq!(page.markdown(), "# T\n\none\n\ntwo more\n");
        let theirs = Opened {
            text: "# T\n\nONE\n\ntwo\n".into(),
            ..page.opened.clone()
        };
        let merged = page.read_back(theirs, &Names::new()).expect("their change");
        assert_eq!(merged.conflicts, 0);
        assert_eq!(page.markdown(), "# T\n\nONE\n\ntwo more\n");
    }
}
