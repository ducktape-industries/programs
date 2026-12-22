//! A page's blocks between the pages program and the editor: the rows the blocks heard make, the
//! blocks the rows want, the markdown nodes a paste reads and a copy writes, and each mark and
//! mention in either's terms.
use pages_contract::markdown::Node;
use pages_contract::text::set_style;
use pages_contract::{BlockId, Marked, Style, TITLE};
use view::wire::{Mark, TextMark, TextRange, TextToken};

use crate::block::{Block, Kind, Shape};
use crate::doc::{Lines, Row};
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

fn block_of(tree: &Tree, id: BlockId) -> Option<(Block, Lines)> {
    let node = tree.nodes.get(&id)?;
    let kind = standing_kind(&node.kind);
    let mut block = Block::new(kind.clone(), words_of(&kind, &node.text, &node.marks));
    block.checked = node.checked;
    let mut lines = Vec::new();
    if node.kind.is_table() {
        for line in tree.children(Some(id)) {
            let cells = tree.children(Some(line));
            let inlines = cells
                .iter()
                .filter_map(|cell| tree.nodes.get(cell))
                .map(|cell| inline_in(&cell.text, &cell.marks))
                .collect();
            block.rows.push(inlines);
            lines.push((line, cells));
        }
    }
    Some((block, lines))
}

pub(crate) fn lone_row_of(tree: &Tree, id: BlockId) -> Option<Row> {
    let (block, lines) = block_of(tree, id)?;
    let mut row = Row::at(id, block, Vec::new());
    row.lines = lines;
    Some(row)
}

pub(crate) fn row_of(tree: &Tree, id: BlockId) -> Option<Row> {
    let mut row = lone_row_of(tree, id)?;
    let is_a_table = row.block.kind.is_table();
    if !is_a_table {
        row.children = rows_under(tree, Some(id));
    }
    Some(row)
}

fn rows_under(tree: &Tree, parent: Option<BlockId>) -> Vec<Row> {
    tree.children(parent)
        .into_iter()
        .filter_map(|id| row_of(tree, id))
        .collect()
}

pub(crate) fn rows_of(tree: &Tree) -> Vec<Row> {
    let title = row_of(tree, TITLE).unwrap_or_else(|| {
        Row::at(
            TITLE,
            Block::new(Kind::Title, Inline::default()),
            Vec::new(),
        )
    });
    let mut rows = vec![title];
    rows.extend(rows_under(tree, None));
    rows
}

fn mint(next: &mut u64) -> BlockId {
    *next += 1;
    *next
}

pub(crate) fn name(rows: &mut [Row], next: &mut u64) {
    for row in rows.iter_mut() {
        if row.block.kind == Kind::Title {
            row.id = TITLE;
        }
        if row.block.kind.is_table() {
            name_table(row, next);
        }
        name(&mut row.children, next);
    }
}

fn name_table(row: &mut Row, next: &mut u64) {
    let lines = row.block.rows.len();
    row.lines.truncate(lines);
    while row.lines.len() < lines {
        let line = mint(next);
        row.lines.push((line, Vec::new()));
    }
    for (cells, (_, ids)) in row.block.rows.iter().zip(&mut row.lines) {
        ids.truncate(cells.len());
        while ids.len() < cells.len() {
            ids.push(mint(next));
        }
    }
}

fn want_table(row: &Row, out: &mut Vec<Want>) {
    let mut after_line = None;
    for (cells, (line, ids)) in row.block.rows.iter().zip(&row.lines) {
        out.push(Want {
            id: *line,
            parent: Some(row.id),
            after: after_line,
            kind: Kind::Row,
            text: String::new(),
            marks: Vec::new(),
            checked: false,
        });
        after_line = Some(*line);
        let mut after_cell = None;
        for (cell, id) in cells.iter().zip(ids) {
            out.push(Want {
                id: *id,
                parent: Some(*line),
                after: after_cell,
                kind: Kind::Cell,
                text: cell.text.clone(),
                marks: marks_out(cell),
                checked: false,
            });
            after_cell = Some(*id);
        }
    }
}

fn want_rows(rows: &[Row], parent: Option<BlockId>, out: &mut Vec<Want>) {
    let mut after = None;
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
        if is_the_title {
            continue;
        }
        after = Some(row.id);
        if row.block.kind.is_table() {
            want_table(row, out);
        }
        want_rows(&row.children, Some(row.id), out);
    }
}

pub(crate) fn wanted(rows: &[Row]) -> Vec<Want> {
    let mut out = Vec::new();
    want_rows(rows, None, &mut out);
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
