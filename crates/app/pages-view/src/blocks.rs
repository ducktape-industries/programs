//! A page's blocks between the pages program and the editor: the rows the blocks heard make, the
//! blocks the rows want, and each kind, mark and mention in either's terms.
use pages::text::set_style;
use pages::{BlockId, Marked, Style, TITLE};
use view::wire::{Mark, TextMark, TextRange, TextToken};

use crate::doc::{Lines, Row};
use crate::inline::Inline;
use crate::md::{Block, Kind};
use crate::sync::{Tree, Want};

pub(crate) fn kind_out(kind: &Kind) -> (pages::Kind, bool) {
    let out = match kind {
        Kind::Title => pages::Kind::Title,
        Kind::Paragraph => pages::Kind::Paragraph,
        Kind::Heading(level) => pages::Kind::Heading(*level),
        Kind::Bullet { indent } => pages::Kind::Bullet { indent: *indent },
        Kind::Numbered { indent, number } => pages::Kind::Numbered {
            indent: *indent,
            number: *number,
        },
        Kind::Todo { indent, done } => return (pages::Kind::Todo { indent: *indent }, *done),
        Kind::Quote => pages::Kind::Quote,
        Kind::Callout(of) => pages::Kind::Callout(of.clone()),
        Kind::Toggle { open } => pages::Kind::Toggle { open: *open },
        Kind::Code { lang } => pages::Kind::Code { lang: lang.clone() },
        Kind::Divider => pages::Kind::Divider,
        Kind::Table { aligns } => pages::Kind::Table {
            aligns: aligns.clone(),
        },
        Kind::Image { url } => pages::Kind::Image { url: url.clone() },
        Kind::Raw => pages::Kind::Raw,
        Kind::Embed { link, show } => pages::Kind::Embed {
            link: link.clone(),
            show: *show,
        },
    };
    (out, false)
}

pub(crate) fn kind_in(kind: &pages::Kind, checked: bool) -> Kind {
    match kind {
        pages::Kind::Title => Kind::Title,
        pages::Kind::Heading(level) => Kind::Heading(*level),
        pages::Kind::Bullet { indent } => Kind::Bullet { indent: *indent },
        pages::Kind::Numbered { indent, number } => Kind::Numbered {
            indent: *indent,
            number: *number,
        },
        pages::Kind::Todo { indent } => Kind::Todo {
            indent: *indent,
            done: checked,
        },
        pages::Kind::Quote => Kind::Quote,
        pages::Kind::Callout(of) => Kind::Callout(of.clone()),
        pages::Kind::Toggle { open } => Kind::Toggle { open: *open },
        pages::Kind::Code { lang } => Kind::Code { lang: lang.clone() },
        pages::Kind::Divider => Kind::Divider,
        pages::Kind::Table { aligns } => Kind::Table {
            aligns: aligns.clone(),
        },
        pages::Kind::Image { url } => Kind::Image { url: url.clone() },
        pages::Kind::Raw => Kind::Raw,
        pages::Kind::Embed { link, show } => Kind::Embed {
            link: link.clone(),
            show: *show,
        },
        pages::Kind::Paragraph | pages::Kind::Row | pages::Kind::Cell => Kind::Paragraph,
    }
}

fn style_of(mark: &Mark) -> Option<Style> {
    match mark {
        Mark::Strong => Some(Style::Strong),
        Mark::Emphasis => Some(Style::Emphasis),
        Mark::Code => Some(Style::Code),
        Mark::Strikethrough => Some(Style::Strikethrough),
        Mark::Link(url) => Some(Style::Link(url.clone())),
        Mark::Comment { .. } => None,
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

fn block_of(tree: &Tree, id: BlockId) -> Option<(Block, Lines)> {
    let node = tree.nodes.get(&id)?;
    let kind = kind_in(&node.kind, node.checked);
    let inline = match kind.has_inline() {
        true => inline_in(&node.text, &node.marks),
        false => Inline::plain(node.text.clone()),
    };
    let mut block = Block::new(kind, inline);
    let mut lines = Vec::new();
    if let pages::Kind::Table { .. } = node.kind {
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
    let is_a_table = matches!(row.block.kind, Kind::Table { .. });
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

fn want_table(row: &mut Row, next: &mut u64, out: &mut Vec<Want>) {
    let lines = row.block.rows.len();
    row.lines.truncate(lines);
    while row.lines.len() < lines {
        let line = mint(next);
        row.lines.push((line, Vec::new()));
    }
    let mut after_line = None;
    for (index, cells) in row.block.rows.iter().enumerate() {
        let (line, ids) = &mut row.lines[index];
        ids.truncate(cells.len());
        while ids.len() < cells.len() {
            ids.push(mint(next));
        }
        out.push(Want {
            id: *line,
            parent: Some(row.id),
            after: after_line,
            kind: pages::Kind::Row,
            text: String::new(),
            marks: Vec::new(),
            checked: false,
        });
        after_line = Some(*line);
        let mut after_cell = None;
        for (cell, id) in cells.iter().zip(ids.iter()) {
            out.push(Want {
                id: *id,
                parent: Some(*line),
                after: after_cell,
                kind: pages::Kind::Cell,
                text: cell.text.clone(),
                marks: marks_out(cell),
                checked: false,
            });
            after_cell = Some(*id);
        }
    }
}

fn want_rows(rows: &mut [Row], parent: Option<BlockId>, next: &mut u64, out: &mut Vec<Want>) {
    let mut after = None;
    for row in rows.iter_mut() {
        let (kind, checked) = kind_out(&row.block.kind);
        let marks = match row.block.kind.has_inline() {
            true => marks_out(&row.block.inline),
            false => Vec::new(),
        };
        let is_the_title = row.block.kind == Kind::Title;
        if is_the_title {
            row.id = TITLE;
        }
        out.push(Want {
            id: row.id,
            parent: parent.filter(|_| !is_the_title),
            after: after.filter(|_| !is_the_title),
            kind,
            text: row.block.inline.text.clone(),
            marks,
            checked,
        });
        if is_the_title {
            continue;
        }
        after = Some(row.id);
        if let Kind::Table { .. } = row.block.kind {
            want_table(row, next, out);
        }
        want_rows(&mut row.children, Some(row.id), next, out);
    }
}

pub(crate) fn wanted(rows: &mut [Row], next: &mut u64) -> Vec<Want> {
    let mut out = Vec::new();
    want_rows(rows, None, next, &mut out);
    out
}

pub(crate) fn shows_of(stills: bool) -> Vec<pages::Show> {
    match stills {
        true => vec![pages::Show::Card, pages::Show::Picture, pages::Show::Live],
        false => vec![pages::Show::Card, pages::Show::Live],
    }
}

pub(crate) fn first_shown(stills: bool) -> pages::Show {
    match stills {
        true => pages::Show::Picture,
        false => pages::Show::Card,
    }
}
