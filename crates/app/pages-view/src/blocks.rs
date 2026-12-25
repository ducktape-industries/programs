//! A page's blocks between the pages program and the editor: the rows the blocks heard make, the
//! blocks the rows want, the markdown nodes a paste reads and a copy writes, and each mark and
//! mention in either's terms.
use std::collections::{BTreeMap, BTreeSet};

use pages_contract::markdown::Node;
use pages_contract::text::set_style;
use pages_contract::{BlockId, Marked, Splice, Style, TITLE};
use view::wire::{Mark, TextMark, TextRange, TextToken, WidgetCommand};

use crate::block::{Block, Kind, Shape};
use crate::doc::{Cell, Drawn, Row, TableLine};
use crate::hand::{self, Hand};
use crate::inline::Inline;
use crate::sync::{Tree, Want};

fn style_of(mark: &Mark) -> Option<Style> {
    match mark {
        Mark::Strong => Some(Style::Strong),
        Mark::Emphasis => Some(Style::Emphasis),
        Mark::Code => Some(Style::Code),
        Mark::Strikethrough => Some(Style::Strikethrough),
        Mark::Link(url) => Some(Style::Link(url.clone())),
        Mark::Comment { .. } | Mark::Found { .. } => None,
    }
}

pub(crate) fn marks_out(inline: &Inline) -> Vec<Marked> {
    let mut marks = Vec::new();
    for mark in &inline.marks {
        if let Some(style) = style_of(&mark.mark) {
            set_style(&mut marks, mark.range.start, mark.range.end, &style, true);
        }
    }
    for token in &inline.tokens {
        let style = Style::Mention(token.id.clone());
        set_style(&mut marks, token.range.start, token.range.end, &style, true);
    }
    marks
}

pub(crate) fn inline_in(text: &str, marks: &[Marked]) -> Inline {
    let range = |marked: &Marked| TextRange {
        start: marked.start,
        end: marked.end,
    };
    let mut inline = Inline::plain(text);
    for marked in marks {
        let mark = match &marked.style {
            Style::Strong => Mark::Strong,
            Style::Emphasis => Mark::Emphasis,
            Style::Code => Mark::Code,
            Style::Strikethrough => Mark::Strikethrough,
            Style::Link(url) => Mark::Link(url.clone()),
            Style::Mention(id) => {
                inline.tokens.push(TextToken {
                    range: range(marked),
                    id: id.clone(),
                });
                continue;
            }
        };
        inline.marks.push(TextMark {
            range: range(marked),
            mark,
        });
    }
    inline.tokens.sort_by_key(|token| token.range.start);
    inline.tidy()
}

pub(crate) fn standing_kind(kind: &Kind) -> Kind {
    match kind {
        Kind::Row | Kind::Cell => Kind::Paragraph,
        other => other.clone(),
    }
}

fn words_of(kind: &Kind, text: &str, marks: &[Marked]) -> Inline {
    match kind.has_inline() {
        true => inline_in(text, marks),
        false => Inline::plain(text),
    }
}

pub(crate) fn block_of_node(node: &Node) -> Block {
    let kind = standing_kind(&node.kind);
    let mut block = Block::new(kind.clone(), words_of(&kind, &node.text, &node.marks));
    block.checked = node.checked;
    match kind {
        Kind::Table { .. } | Kind::SizedTable { .. } => {
            block.rows = (node.children.iter())
                .map(|row| {
                    (row.children.iter())
                        .map(|cell| inline_in(&cell.text, &cell.marks))
                        .collect()
                })
                .collect();
        }
        _ => block.children = node.children.iter().map(block_of_node).collect(),
    }
    block
}

pub(crate) fn node_of(block: &Block) -> Node {
    let marks = match block.kind.has_inline() {
        true => marks_out(&block.inline),
        false => Vec::new(),
    };
    let mut node = Node::new(block.kind.clone(), (block.inline.text.clone(), marks));
    node.checked = block.checked;
    node.children = match block.kind {
        Kind::Table { .. } | Kind::SizedTable { .. } => (block.rows.iter())
            .map(|cells| {
                let mut row = Node::empty(Kind::Row);
                row.children = (cells.iter())
                    .map(|cell| Node::new(Kind::Cell, (cell.text.clone(), marks_out(cell))))
                    .collect();
                row
            })
            .collect(),
        _ => block.children.iter().map(node_of).collect(),
    };
    node
}

/// What the writer has in hand: the row and in a table the line of it, where in its words the caret
/// was sent if the field has not said so yet, and whether the host takes in what somebody else writes
/// there as theirs.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct InHand {
    pub(crate) row: Option<BlockId>,
    pub(crate) words: Option<BlockId>,
    pub(crate) sent_to: Option<usize>,
    pub(crate) host_takes_in: bool,
}

impl InHand {
    pub(crate) fn holds(&self, id: BlockId) -> bool {
        [self.row, self.words].contains(&Some(id))
    }

    /// What is in hand for the event after the one just drawn, before any field answers.
    pub(crate) fn follow(&mut self, drawn: &Drawn) {
        if let Some(caret) = drawn.lands {
            self.row = Some(caret.row);
            self.words = Some(caret.row);
            self.sent_to = Some(caret.at);
            return;
        }
        let edits = self.row.and_then(|row| drawn.edits.get(&row));
        let over = |at| hand::carried(at, edits.into_iter().flatten());
        self.sent_to = self.sent_to.map(over);
    }
}

/// The page's rows as its blocks stand, each made of the row or cell already on the screen for its
/// block where there is one. A field the host surely has, being in hand or typed in and drawn where
/// it was, is asked for its new words, so whoever types in it goes on and may undo; any other is
/// made anew over them. A block drawn as its picture surely has one only in hand.
pub(crate) struct Drawing<'a> {
    stands: &'a Tree,
    edits: &'a BTreeMap<BlockId, Vec<Splice>>,
    in_hand: InHand,
    families: BTreeMap<Option<BlockId>, Vec<BlockId>>,
    rows: BTreeMap<BlockId, Row>,
    cells: BTreeMap<BlockId, (Inline, Cell)>,
    drawn_in: BTreeMap<BlockId, Option<BlockId>>,
    heads: BTreeSet<BlockId>,
    pub(crate) asks: Vec<(BlockId, WidgetCommand)>,
    pub(crate) moved: BTreeSet<BlockId>,
}

impl<'a> Drawing<'a> {
    pub(crate) fn over(
        stands: &'a Tree,
        edits: &'a BTreeMap<BlockId, Vec<Splice>>,
        in_hand: InHand,
        rows: Vec<Row>,
    ) -> Self {
        let mut drawing = Drawing {
            stands,
            edits,
            in_hand,
            families: stands.families(),
            rows: BTreeMap::new(),
            cells: BTreeMap::new(),
            drawn_in: BTreeMap::new(),
            heads: BTreeSet::new(),
            asks: Vec::new(),
            moved: BTreeSet::new(),
        };
        drawing.take_apart(rows, None, true);
        drawing
    }

    fn take_apart(&mut self, rows: Vec<Row>, parent: Option<BlockId>, is_drawn: bool) {
        for mut row in rows {
            if is_drawn {
                self.drawn_in.insert(row.id, parent);
            }
            self.heads.extend(row.lines.first().map(|line| line.id));
            let children = std::mem::take(&mut row.children);
            self.take_apart(children, Some(row.id), is_drawn & !row.is_folded());
            let words = std::mem::take(&mut row.block.rows);
            let lines = std::mem::take(&mut row.lines);
            for (words, line) in words.into_iter().zip(lines) {
                let cells = words.into_iter().zip(line.cells);
                self.cells
                    .extend(cells.map(|(words, cell)| (cell.id, (words, cell))));
            }
            self.rows.insert(row.id, row);
        }
    }

    pub(crate) fn rows(&mut self) -> Vec<Row> {
        let untitled = || Row::at(TITLE, Block::new(Kind::Title, Inline::default()));
        let mut rows = vec![self.row(TITLE, None, true).unwrap_or_else(untitled)];
        rows.extend(self.under(None, true));
        rows
    }

    fn under(&mut self, parent: Option<BlockId>, stays: bool) -> Vec<Row> {
        let children = self.families.remove(&parent).unwrap_or_default();
        (children.into_iter())
            .filter_map(|id| self.row(id, parent, stays))
            .collect()
    }

    fn row(&mut self, id: BlockId, parent: Option<BlockId>, stays: bool) -> Option<Row> {
        let node = self.stands.nodes.get(&id)?;
        let kind = standing_kind(&node.kind);
        let words = words_of(&kind, &node.text, &node.marks);
        let stays = stays && self.drawn_in.get(&id) == Some(&parent);
        let mut row = match self.rows.remove(&id) {
            Some(mut row) => {
                let is_typed = row.field.is_typed() & !kind.is_a_picture();
                let is_known = self.in_hand.holds(id) | is_typed;
                let is_held = stays & kind.has_field() & is_known;
                row.block.kind = kind;
                self.reword(id, row.hand(), words, is_held);
                row
            }
            None => Row::at(id, Block::new(kind, words)),
        };
        row.block.checked = node.checked;
        if row.block.kind.is_table() {
            self.draw_lines(&mut row, stays);
        }
        let shows_them = stays & !row.is_folded();
        row.children = self.under(Some(id), shows_them);
        Some(row)
    }

    fn draw_lines(&mut self, table: &mut Row, stays: bool) {
        let held = self.families.remove(&Some(table.id)).unwrap_or_default();
        let is_a_line = |id: &BlockId| {
            let node = self.stands.nodes.get(id);
            node.is_some_and(|node| node.kind == Kind::Row)
        };
        let (lines, others): (Vec<_>, Vec<_>) = held.into_iter().partition(is_a_line);
        self.families.insert(Some(table.id), others);
        for (at, line) in lines.into_iter().enumerate() {
            let stays = stays & (self.heads.contains(&line) == (at == 0));
            let held = self.families.remove(&Some(line)).unwrap_or_default();
            let (words, cells) = (held.into_iter())
                .filter_map(|cell| self.cell(table.id, line, cell, stays))
                .unzip();
            table.block.rows.push(words);
            table.lines.push(TableLine { id: line, cells });
        }
    }

    fn cell(
        &mut self,
        table: BlockId,
        line: BlockId,
        id: BlockId,
        stays: bool,
    ) -> Option<(Inline, Cell)> {
        let node = self.stands.nodes.get(&id)?;
        let words = inline_in(&node.text, &node.marks);
        match self.cells.remove(&id) {
            Some((mut held, mut cell)) => {
                let is_known = self.in_hand.holds(line) | cell.field.is_typed();
                self.reword(table, cell.hand(&mut held), words, stays & is_known);
                Some((held, cell))
            }
            None => {
                let cell = Cell::of(id, &words);
                Some((words, cell))
            }
        }
    }

    fn reword(&mut self, row: BlockId, mut hand: Hand, words: Inline, is_held: bool) {
        let is_the_same = words == *hand.inline;
        let waits_unheard = hand.asked.is_some() & !is_held;
        if is_the_same & !waits_unheard {
            return;
        }
        self.moved.insert(row);
        if !is_held {
            return hand.reseed(words);
        }
        let edits = self.edits.get(&hand.id).cloned().unwrap_or_default();
        let ask = hand.hear(words, edits, self.in_hand.host_takes_in);
        self.asks.extend(ask.map(|ask| (hand.id, ask)));
    }
}

pub(crate) fn rows_of(tree: &Tree) -> Vec<Row> {
    Drawing::over(tree, &BTreeMap::new(), InHand::default(), Vec::new()).rows()
}

/// What a page's list is laid from: each block's place, kind and tick, in reading order.
pub(crate) fn shape(rows: &[Row]) -> Vec<(BlockId, Option<BlockId>, Kind, bool)> {
    fn walk(
        rows: &[Row],
        parent: Option<BlockId>,
        out: &mut Vec<(BlockId, Option<BlockId>, Kind, bool)>,
    ) {
        for row in rows {
            out.push((row.id, parent, row.block.kind.clone(), row.block.checked));
            let lines = row.lines.iter();
            out.extend(lines.map(|line| (line.id, Some(row.id), Kind::Row, false)));
            walk(&row.children, Some(row.id), out);
        }
    }
    let mut out = Vec::with_capacity(rows.len());
    walk(rows, None, &mut out);
    out
}

/// Apart enough that a number another writer counts up from the highest one it reads is none of
/// ours.
const STRIDE: u64 = 0x9E37_79B9_7F4A_7C15;

pub(crate) fn mint(next: &mut u64) -> BlockId {
    *next = next.wrapping_add(STRIDE) & (u64::MAX >> 1);
    *next
}

fn want_lines(table: &Row, out: &mut Vec<Want>) -> Option<BlockId> {
    let mut last_line = None;
    for (words, line) in table.block.rows.iter().zip(&table.lines) {
        out.push(Want {
            id: line.id,
            parent: Some(table.id),
            after: last_line,
            kind: Kind::Row,
            text: String::new(),
            marks: Vec::new(),
            checked: false,
        });
        last_line = Some(line.id);
        let mut after = None;
        for (words, cell) in words.iter().zip(&line.cells) {
            out.push(Want {
                id: cell.id,
                parent: Some(line.id),
                after,
                kind: Kind::Cell,
                text: words.text.clone(),
                marks: marks_out(words),
                checked: false,
            });
            after = Some(cell.id);
        }
    }
    last_line
}

fn want_rows(
    rows: &[Row],
    parent: Option<BlockId>,
    mut after: Option<BlockId>,
    out: &mut Vec<Want>,
) {
    for row in rows {
        let marks = match row.block.kind.has_inline() {
            true => marks_out(&row.block.inline),
            false => Vec::new(),
        };
        let is_the_title = row.block.kind == Kind::Title;
        let is_a_todo = matches!(row.block.kind, Kind::Todo { .. });
        out.push(Want {
            id: row.id,
            parent: parent.filter(|_| !is_the_title),
            after: after.filter(|_| !is_the_title),
            kind: row.block.kind.clone(),
            text: row.block.inline.text.clone(),
            marks,
            checked: row.block.checked & is_a_todo,
        });
        let last_line = match row.block.kind.is_table() {
            true => want_lines(row, out),
            false => None,
        };
        want_rows(&row.children, Some(row.id), last_line, out);
        if !is_the_title {
            after = Some(row.id);
        }
    }
}

pub(crate) fn wanted(rows: &[Row]) -> Vec<Want> {
    let mut out = Vec::new();
    want_rows(rows, None, None, &mut out);
    out
}

pub(crate) fn opens_at_first(link: &str, stored: &conversations_contract::view::Stored) -> bool {
    let Ok(link) = ducklink::Link::parse(link) else {
        return false;
    };
    let canvas = |name: &String| {
        let extension = name.rsplit_once('.').map(|(_, extension)| extension);
        extension == Some(canvas_files::EXTENSION)
    };
    (stored.current_program(&link.program) == files_contract::PROGRAM)
        & link.tail.iter().any(canvas)
}

#[cfg(test)]
mod tests {
    use conversations::view::Stored;

    #[test]
    fn a_canvas_embed_opens_at_first_under_any_name_files_ran_under() {
        let canvas = ["shared", "design", "x.grida", "frame-1"];
        let link = |program: &str| ducklink::mint("dognet#b5b6ea90", program, &canvas).unwrap();
        let unknown = Stored::default();
        let renamed = Stored::of(vec![(
            "files".to_owned(),
            conversations::Name::Now(files::PROGRAM.to_owned()),
        )]);
        assert!(super::opens_at_first(&link(files::PROGRAM), &unknown));
        assert!(!super::opens_at_first(&link("files"), &unknown));
        assert!(super::opens_at_first(&link("files"), &renamed));
    }
}
