//! A page read as a document, as a version of it is and as it stands in a link's card: its blocks as the
//! `markdown` crate draws them for every view, each link in them asked for its label as the page's own are.
use std::collections::BTreeSet;

use markdown::{Block, Marker, Marks, Text};
use pages_contract::{BlockId, Kind, Marked, Style};

use crate::sync::{Node, Tree};

/// One block of the document, with the page's block it says.
pub(crate) type Line = (BlockId, Block);

pub(crate) fn document(tree: &Tree) -> Vec<Block> {
    alone(lines(tree))
}

pub(crate) fn lines(tree: &Tree) -> Vec<Line> {
    under(tree, None)
}

/// Which of `lines`, read from `tree`, holds `block`: its own, that of the item before it, which holds an
/// item set in under it, or that of what it stands in.
pub(crate) fn line_with(block: BlockId, tree: &Tree, lines: &[Line]) -> Option<usize> {
    let line = |id: &BlockId| lines.iter().position(|(said, _)| said == id);
    let mut held = block;
    loop {
        let parent = tree.nodes().get(&held)?.parent;
        let beside = tree.children(parent);
        let at = beside.iter().position(|id| *id == held)?;
        if let Some(found) = beside[..=at].iter().rev().find_map(line) {
            return Some(found);
        }
        held = parent?;
    }
}

fn alone(lines: Vec<Line>) -> Vec<Block> {
    lines.into_iter().map(|(_, block)| block).collect()
}

fn under(tree: &Tree, parent: Option<BlockId>) -> Vec<Line> {
    let mut read = Vec::new();
    for (id, node) in nodes(tree, parent) {
        let below = under(tree, Some(id));
        match list_item(node) {
            Some((indent, marker)) => {
                let mut body = vec![Block::Paragraph(words(node))];
                body.extend(alone(below));
                let item = Block::Item(marker, body);
                match read.last_mut() {
                    Some((_, Block::Item(_, body))) if indent > 0 => put(body, indent - 1, item),
                    _ => read.push((id, item)),
                }
            }
            None => read.extend(block(tree, id, node, below)),
        }
    }
    read
}

fn nodes(tree: &Tree, parent: Option<BlockId>) -> impl Iterator<Item = (BlockId, &Node)> {
    let children = tree.children(parent).iter();
    children.filter_map(|id| Some((*id, &**tree.nodes().get(id)?)))
}

fn list_item(node: &Node) -> Option<(u8, Marker)> {
    let sign = |sign: String| Marker::Sign(sign);
    Some(match node.kind {
        Kind::Bullet { indent } => (indent, sign("•".to_owned())),
        Kind::Numbered { indent, number } => (indent, sign(format!("{number}."))),
        Kind::Todo { indent } => (indent, Marker::Task { done: node.checked }),
        Kind::Toggle { .. } => (0, sign("•".to_owned())),
        _ => return None,
    })
}

fn put(into: &mut Vec<Block>, indent: u8, item: Block) {
    match into.last_mut() {
        Some(Block::Item(_, body)) if indent > 0 => put(body, indent - 1, item),
        _ => into.push(item),
    }
}

fn block(tree: &Tree, id: BlockId, node: &Node, below: Vec<Line>) -> Vec<Line> {
    let said = match &node.kind {
        Kind::Title => return Vec::new(),
        Kind::Quote | Kind::Callout(_) => {
            let mut body = vec![Block::Paragraph(words(node))];
            body.extend(alone(below));
            return vec![(id, Block::Quote(body))];
        }
        Kind::Table { .. } | Kind::SizedTable { .. } => {
            let cells = |(row, _)| {
                nodes(tree, Some(row))
                    .map(|(_, cell)| words(cell))
                    .collect()
            };
            let rows = nodes(tree, Some(id)).map(cells).collect();
            return vec![(id, Block::Table(rows))];
        }
        Kind::Heading(level) => Block::Heading(usize::from(*level), words(node)),
        Kind::Code { lang } => Block::Code(lang.clone(), node.text.clone()),
        Kind::Raw => Block::Code(String::new(), node.text.clone()),
        Kind::Divider => Block::Rule,
        Kind::Image { url } if !url.is_empty() => Block::Paragraph(link(&node.text, url)),
        Kind::Embed { link: to, .. } => Block::Paragraph(link("", to)),
        _ => Block::Paragraph(words(node)),
    };
    let mut read = vec![(id, said)];
    read.extend(below);
    read
}

fn link(name: &str, to: &str) -> Text {
    let shown = match name.trim() {
        "" => to,
        name => name,
    };
    let marks = Marks {
        link: Some(to.to_owned()),
        ..Marks::default()
    };
    let mut text = Text::default();
    text.push(shown, marks);
    text
}

fn words(node: &Node) -> Text {
    let ends = (node.marks.iter()).flat_map(|mark| [mark.start as usize, mark.end as usize]);
    let cuts: BTreeSet<usize> = ends.chain([0, node.text.len()]).collect();
    let cuts = Vec::from_iter(cuts);
    let mut text = Text::default();
    for part in cuts.windows(2) {
        let over =
            |mark: &&Marked| (mark.start as usize <= part[0]) & (part[1] <= mark.end as usize);
        let marks = (node.marks.iter().filter(over)).fold(Marks::default(), with);
        text.push(node.text.get(part[0]..part[1]).unwrap_or_default(), marks);
    }
    text
}

fn with(marks: Marks, mark: &Marked) -> Marks {
    match &mark.style {
        Style::Strong => Marks {
            bold: true,
            ..marks
        },
        Style::Emphasis => Marks {
            italic: true,
            ..marks
        },
        Style::Code => Marks {
            code: true,
            ..marks
        },
        Style::Strikethrough => Marks {
            strike: true,
            ..marks
        },
        Style::Link(to) => Marks {
            link: Some(to.clone()),
            ..marks
        },
        Style::Mention(_) => marks,
    }
}
