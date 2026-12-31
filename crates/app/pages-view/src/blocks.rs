//! A page's blocks between the pages program and the editor: the rows the blocks heard make, the
//! blocks the rows want, the markdown nodes a paste reads and a copy writes, and each mark and
//! mention in either's terms.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use pages_contract::markdown::Node;
use pages_contract::text::set_style;
use pages_contract::{BlockId, Marked, Splice, Style, TITLE};
use view::renamed::Renames;
use view::wire::{Mark, TextMark, TextRange, TextToken, WidgetCommand};

use crate::block::{Block, Kind, Shape};
use crate::doc::{Cell, Drawn, Row, TableLine};
use crate::hand::{self, Hand};
use crate::inline::Inline;
use crate::sync::{Node as Standing, Says, Tree, Want, Wants};

fn style_of(mark: &Mark) -> Option<Style> {
    match mark {
        Mark::Strong => Some(Style::Strong),
        Mark::Emphasis => Some(Style::Emphasis),
        Mark::Code => Some(Style::Code),
        Mark::Strikethrough => Some(Style::Strikethrough),
        Mark::Link(url) => Some(Style::Link(url.clone())),
        Mark::Comment { .. } | Mark::Found { .. } | Mark::CodeBlock { .. } => None,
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

/// What a paste reads as a node. An address outside is a line in it: the link its card shows is not known yet.
pub(crate) fn block_of_node(node: &Node) -> Block {
    let outside = match &node.kind {
        Kind::Embed { link, .. } => Some(link).filter(|link| outside_view::is_typed(link)),
        _ => None,
    };
    if let Some(address) = outside {
        return Block::new(Kind::Paragraph, line_of(address));
    }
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

fn line_of(address: &str) -> Inline {
    let mut line = Inline::plain(address);
    line.marks.push(TextMark {
        range: TextRange::from(0..address.len()),
        mark: Mark::Link(address.to_owned()),
    });
    line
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

    /// Whether the host surely has the field of `row` where the page draws one: it is in hand or was
    /// typed in. A block drawn as its picture surely has one only in hand.
    fn knows(&self, row: &Row) -> bool {
        let kind = &row.block.kind;
        let is_typed = row.field.is_typed() & !kind.is_a_picture();
        kind.has_field() & (self.holds(row.id) | is_typed)
    }

    fn knows_a_cell(&self, line: BlockId, cell: &Cell) -> bool {
        self.holds(line) | cell.field.is_typed()
    }
}

/// The page as it stands now, the edits that took each block's words there and what the writer has in
/// hand: what a block already on the screen is brought to. A field the host surely has, drawn where it
/// was, is asked for its new words, so whoever types in it goes on and may undo; any other is made
/// anew over them.
#[derive(Clone, Copy)]
pub(crate) struct Rewording<'a> {
    pub(crate) stands: &'a Tree,
    pub(crate) edits: &'a BTreeMap<BlockId, Vec<Splice>>,
    pub(crate) in_hand: InHand,
}

impl Rewording<'_> {
    /// Whether `row` says something else now, and what its field is asked for it.
    pub(crate) fn row(
        &self,
        row: &mut Row,
        node: &Standing,
        is_drawn: bool,
    ) -> (bool, Option<WidgetCommand>) {
        let is_held = is_drawn & self.in_hand.knows(row);
        let waits_unheard = row.is_answering() & !is_held;
        if row.says_just(&node.says) & !waits_unheard {
            return (false, None);
        }
        let words = words_of(&row.block.kind, &node.text, &node.marks);
        let reworded = self.reword(row.hand(), words, is_held);
        row.now_says(&node.says);
        reworded
    }

    /// Whether a cell on `line` says something else now, and what its field is asked for it.
    pub(crate) fn cell(
        &self,
        line: BlockId,
        (cell, words): (&mut Cell, &mut Inline),
        node: &Standing,
        is_drawn: bool,
    ) -> (bool, Option<WidgetCommand>) {
        let is_held = is_drawn & self.in_hand.knows_a_cell(line, cell);
        let waits_unheard = cell.is_answering() & !is_held;
        if cell.says_just(&node.says) & !waits_unheard {
            return (false, None);
        }
        let now = inline_in(&node.text, &node.marks);
        let reworded = self.reword(cell.hand(words), now, is_held);
        cell.now_says(&node.says);
        reworded
    }

    fn reword(
        &self,
        mut hand: Hand,
        words: Inline,
        is_held: bool,
    ) -> (bool, Option<WidgetCommand>) {
        let is_the_same = words == *hand.inline;
        let waits_unheard = hand.asked.is_some() & !is_held;
        if is_the_same & !waits_unheard {
            return (false, None);
        }
        if !is_held {
            hand.reseed(words);
            return (true, None);
        }
        let edits = self.edits.get(&hand.id).cloned().unwrap_or_default();
        (true, hand.hear(words, edits, self.in_hand.host_takes_in))
    }
}

/// The page's rows as its blocks stand, each made of the row or cell already on the screen for its
/// block where there is one, and counted as moved by `now` where it is to be drawn otherwise.
pub(crate) struct Drawing<'a> {
    rewording: Rewording<'a>,
    now: u64,
    rows: BTreeMap<BlockId, Row>,
    cells: BTreeMap<BlockId, (Inline, Cell)>,
    held: BTreeMap<BlockId, Vec<BlockId>>,
    lines_moved: BTreeMap<BlockId, u64>,
    drawn_in: BTreeMap<BlockId, Option<BlockId>>,
    heads: BTreeSet<BlockId>,
    pub(crate) asks: Vec<(BlockId, WidgetCommand)>,
    pub(crate) moved: BTreeSet<BlockId>,
}

fn ids_under(row: &Row) -> Vec<BlockId> {
    let lines = row.lines.iter().map(|line| line.id);
    lines
        .chain(row.children.iter().map(|child| child.id))
        .collect()
}

impl<'a> Drawing<'a> {
    pub(crate) fn over(rewording: Rewording<'a>, rows: Vec<Row>, now: u64) -> Self {
        let mut drawing = Drawing {
            rewording,
            now,
            rows: BTreeMap::new(),
            cells: BTreeMap::new(),
            held: BTreeMap::new(),
            lines_moved: BTreeMap::new(),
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
            self.held.insert(row.id, ids_under(&row));
            let children = std::mem::take(&mut row.children);
            self.take_apart(children, Some(row.id), is_drawn & !row.is_folded());
            let words = std::mem::take(&mut row.block.rows);
            let lines = std::mem::take(&mut row.lines);
            for (words, line) in words.into_iter().zip(lines) {
                let cells = line.cells.iter().map(|cell| cell.id);
                self.held.insert(line.id, cells.collect());
                self.lines_moved.insert(line.id, line.moved);
                let cells = words.into_iter().zip(line.cells);
                self.cells
                    .extend(cells.map(|(words, cell)| (cell.id, (words, cell))));
            }
            self.rows.insert(row.id, row);
        }
    }

    pub(crate) fn rows(&mut self) -> Vec<Row> {
        let mut untitled = Row::at(TITLE, Block::new(Kind::Title, Inline::default()));
        untitled.moved = self.now;
        let mut rows = vec![self.row(TITLE, None, true).unwrap_or(untitled)];
        rows.extend(self.under(None, true, |_| true));
        rows
    }

    fn under(
        &mut self,
        parent: Option<BlockId>,
        stays: bool,
        is_a_row: impl Fn(&BlockId) -> bool,
    ) -> Vec<Row> {
        let children = self.rewording.stands.children(parent).iter();
        (children.filter(|id| is_a_row(id)))
            .filter_map(|id| self.row(*id, parent, stays))
            .collect()
    }

    fn row(&mut self, id: BlockId, parent: Option<BlockId>, stays: bool) -> Option<Row> {
        let node = self.rewording.stands.nodes().get(&id)?;
        let kind = standing_kind(&node.kind);
        let stays = stays && self.drawn_in.get(&id) == Some(&parent);
        let mut row = match self.rows.remove(&id) {
            Some(row) => self.brought_to(row, kind, node, stays),
            None => {
                let words = words_of(&kind, &node.text, &node.marks);
                let mut row = Row::at(id, Block::new(kind, words));
                row.block.checked = node.checked;
                row.now_says(&node.says);
                row.moved = self.now;
                row
            }
        };
        let stands = self.rewording.stands;
        let is_a_table = row.block.kind.is_table();
        let is_a_line = |each: &BlockId| {
            let node = stands.nodes().get(each);
            is_a_table && node.is_some_and(|node| node.kind == Kind::Row)
        };
        let lines = stands.children(Some(id)).iter().filter(|id| is_a_line(id));
        for (at, line) in lines.enumerate() {
            let stays = stays & (self.heads.contains(line) == (at == 0));
            let (words, line) = self.line(id, *line, stays);
            row.block.rows.push(words);
            row.lines.push(line);
        }
        let shows_them = stays & !row.is_folded();
        row.children = self.under(Some(id), shows_them, |id| !is_a_line(id));
        let is_moved_within = row.children.iter().any(|child| child.moved == self.now);
        let held = self.held.remove(&id).unwrap_or_default();
        if is_moved_within | (held != ids_under(&row)) {
            row.moved = self.now;
        }
        Some(row)
    }

    fn brought_to(&mut self, mut row: Row, kind: Kind, node: &Standing, stays: bool) -> Row {
        let is_so = (row.block.kind == kind) & (row.block.checked == node.checked);
        row.block.kind = kind;
        row.block.checked = node.checked;
        let (is_reworded, ask) = self.rewording.row(&mut row, node, stays);
        self.asks.extend(ask.map(|ask| (row.id, ask)));
        if is_reworded {
            self.moved.insert(row.id);
        }
        if is_reworded | !is_so {
            row.moved = self.now;
        }
        row
    }

    fn line(&mut self, table: BlockId, id: BlockId, stays: bool) -> (Vec<Inline>, TableLine) {
        let mut is_reworded = false;
        let held = self.rewording.stands.children(Some(id)).iter();
        let (words, cells): (Vec<Inline>, Vec<Cell>) = held
            .filter_map(|cell| {
                let (is_this_one, words, cell) = self.cell(id, *cell, stays)?;
                is_reworded |= is_this_one;
                Some((words, cell))
            })
            .unzip();
        if is_reworded {
            self.moved.insert(table);
        }
        let held = self.held.remove(&id).unwrap_or_default();
        let stays_so = !is_reworded & held.iter().eq(cells.iter().map(|cell| &cell.id));
        let moved = self.lines_moved.get(&id).copied().filter(|_| stays_so);
        let line = TableLine {
            id,
            cells,
            moved: moved.unwrap_or(self.now),
        };
        (words, line)
    }

    fn cell(&mut self, line: BlockId, id: BlockId, stays: bool) -> Option<(bool, Inline, Cell)> {
        let node = self.rewording.stands.nodes().get(&id)?;
        let Some((mut words, mut cell)) = self.cells.remove(&id) else {
            let words = inline_in(&node.text, &node.marks);
            let mut cell = Cell::of(id, &words);
            cell.now_says(&node.says);
            return Some((true, words, cell));
        };
        let held = (&mut cell, &mut words);
        let (is_reworded, ask) = self.rewording.cell(line, held, node, stays);
        self.asks.extend(ask.map(|ask| (id, ask)));
        Some((is_reworded, words, cell))
    }
}

pub(crate) fn rows_of(tree: &Tree) -> Vec<Row> {
    let nothing_landed = BTreeMap::new();
    let rewording = Rewording {
        stands: tree,
        edits: &nothing_landed,
        in_hand: InHand::default(),
    };
    Drawing::over(rewording, Vec::new(), 0).rows()
}

/// What a page is laid from: each block's place, kind and tick, in reading order.
pub(crate) fn shape(rows: &[Row]) -> Vec<(BlockId, Option<BlockId>, Kind, bool)> {
    fn walk(
        rows: &[Row],
        parent: Option<BlockId>,
        out: &mut Vec<(BlockId, Option<BlockId>, Kind, bool)>,
    ) {
        for row in rows {
            out.push((row.id, parent, row.block.kind.clone(), row.block.checked));
            for line in &row.lines {
                out.push((line.id, Some(row.id), Kind::Row, false));
                let cells = line.cells.iter();
                out.extend(cells.map(|cell| (cell.id, Some(line.id), Kind::Cell, false)));
            }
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

pub(crate) fn says_of(block: &Block) -> Says {
    let is_a_todo = matches!(block.kind, Kind::Todo { .. });
    let marks = match block.kind.has_inline() {
        true => marks_out(&block.inline),
        false => Vec::new(),
    };
    Says {
        kind: block.kind.clone(),
        text: block.inline.text.clone(),
        marks,
        checked: block.checked & is_a_todo,
    }
}

pub(crate) fn a_cell_says(words: &Inline) -> Says {
    Says {
        kind: Kind::Cell,
        text: words.text.clone(),
        marks: marks_out(words),
        checked: false,
    }
}

/// The blocks a page shows, in reading order, each with its place: all of them, or only some.
struct Shown<'a> {
    only: Option<&'a BTreeSet<BlockId>>,
    blocks: Vec<Want>,
}

impl Shown<'_> {
    fn block(
        &mut self,
        id: BlockId,
        (parent, after): (Option<BlockId>, Option<BlockId>),
        says: impl FnOnce() -> Rc<Says>,
    ) {
        if self.only.is_none_or(|only| only.contains(&id)) {
            self.blocks.push(Want {
                id,
                parent,
                after,
                says: says(),
            });
        }
    }

    fn lines(&mut self, table: &Row) -> Option<BlockId> {
        let a_line_says = || Says {
            kind: Kind::Row,
            text: String::new(),
            marks: Vec::new(),
            checked: false,
        };
        let mut last_line = None;
        for (words, line) in table.block.rows.iter().zip(&table.lines) {
            self.block(line.id, (Some(table.id), last_line), || {
                Rc::new(a_line_says())
            });
            last_line = Some(line.id);
            let mut after = None;
            for (words, cell) in words.iter().zip(&line.cells) {
                self.block(cell.id, (Some(line.id), after), || cell.says(words));
                after = Some(cell.id);
            }
        }
        last_line
    }

    fn rows(&mut self, rows: &[Row], parent: Option<BlockId>, mut after: Option<BlockId>) {
        for row in rows {
            let is_the_title = row.block.kind == Kind::Title;
            let place = match is_the_title {
                true => (None, None),
                false => (parent, after),
            };
            self.block(row.id, place, || row.says());
            let last_line = match row.block.kind.is_table() {
                true => self.lines(row),
                false => None,
            };
            self.rows(&row.children, Some(row.id), last_line);
            if !is_the_title {
                after = Some(row.id);
            }
        }
    }
}

pub(crate) fn wanted(rows: &[Row]) -> Vec<Want> {
    let mut shown = Shown {
        only: None,
        blocks: Vec::new(),
    };
    shown.rows(rows, None, None);
    shown.blocks
}

/// What `rows` show: the blocks in `apart` alone, or every one where no such are known.
pub(crate) fn wants(rows: &[Row], apart: Option<&BTreeSet<BlockId>>) -> Wants {
    let Some(only) = apart else {
        return Wants::Page(wanted(rows));
    };
    let mut shown = Shown {
        only: Some(only),
        blocks: Vec::new(),
    };
    if !only.is_empty() {
        shown.rows(rows, None, None);
    }
    Wants::Words(shown.blocks)
}

pub(crate) fn names_a_page(link: &str, renames: &Renames) -> bool {
    let names = ducklink::Link::parse(link);
    names.is_ok_and(|link| renames.now(&link.program) == ::pages_contract::PROGRAM)
}

/// Whether an embed is a canvas in `files`, the program that keeps this network's files.
pub(crate) fn opens_at_first(link: &str, renames: &Renames, files: Option<&str>) -> bool {
    let Ok(link) = ducklink::Link::parse(link) else {
        return false;
    };
    let canvas = |name: &String| {
        let extension = name.rsplit_once('.').map(|(_, extension)| extension);
        extension == Some(canvas_files::EXTENSION)
    };
    (Some(renames.now(&link.program)) == files) & link.tail.iter().any(canvas)
}

#[cfg(test)]
mod tests {
    use view::renamed::Renames;

    #[test]
    fn a_canvas_embed_opens_at_first_under_any_name_files_ran_under() {
        let canvas = ["shared", "design", "x.grida", "frame-1"];
        let link = |program: &str| ducklink::mint("dognet#b5b6ea90", program, &canvas).unwrap();
        let unknown = Renames::default();
        let renamed = Renames::from_iter([("files".to_owned(), "acme/disk".to_owned())]);
        let opens =
            |program, renames| super::opens_at_first(&link(program), renames, Some("acme/disk"));
        assert!(opens("acme/disk", &unknown));
        assert!(!opens("files", &unknown));
        assert!(opens("files", &renamed));
    }
}
