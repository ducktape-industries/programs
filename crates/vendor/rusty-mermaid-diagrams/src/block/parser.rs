use winnow::prelude::*;
use winnow::token::take_while;

use super::ir::*;
use crate::common::error::{ParseError, ParseErrorKind};
use crate::common::tokens::{
    attempt, id_of, keyword, quoted_string, read_or_stop, rest_of_line, skip, unfit, ws,
};
use rusty_mermaid_core::MarkerType;

pub fn parse(input: &str) -> Result<BlockDiagram, ParseError> {
    let mut rest = input;
    parse_blocks(&mut rest).map_err(|_| {
        let offset = input.len() - rest.len();
        ParseError::new(ParseErrorKind::UnexpectedToken, offset..offset, input)
    })
}

fn parse_blocks(input: &mut &str) -> ModalResult<BlockDiagram> {
    skip.parse_next(input)?;
    if attempt(input, |input| keyword(input, "block-beta"))?.is_none() {
        keyword(input, "block")?;
    }

    let mut diagram = BlockDiagram::default();
    let mut groups = 0usize;
    loop {
        skip.parse_next(input)?;
        if input.is_empty() {
            break;
        }
        read_or_stop(input, |input| {
            parse_statement(input, &mut diagram, &mut groups).map(|()| true)
        })?;
    }

    // Default columns if not specified
    if diagram.columns == 0 {
        let cells = diagram.blocks.iter().map(|block| match block.shape {
            BlockShape::Space => block.span,
            _ => 1,
        });
        diagram.columns = cells.fold(0, usize::saturating_add).clamp(1, 4);
    }

    Ok(diagram)
}

/// Read one statement; several may stand on a line. `groups` counts the `block` groups open: what
/// they hold is drawn in the one grid, the group itself and its own columns are not.
fn parse_statement(
    input: &mut &str,
    diagram: &mut BlockDiagram,
    groups: &mut usize,
) -> ModalResult<()> {
    for word in ["classDef", "class", "style"] {
        let styles = attempt(input, |input| {
            keyword(input, word)?;
            take_while(1.., |c: char| c == ' ' || c == '\t').parse_next(input)
        })?;
        if styles.is_some() {
            rest_of_line(input);
            return Ok(());
        }
    }

    if attempt(input, |input| keyword(input, "columns"))?.is_some() {
        ws.parse_next(input)?;
        let columns = match attempt(input, |input| keyword(input, "auto"))? {
            Some(_) => 0,
            None => count(input)?,
        };
        if *groups == 0 {
            diagram.columns = columns;
        }
        return Ok(());
    }

    if attempt(input, |input| keyword(input, "space"))?.is_some() {
        let span = parse_span(input)?.unwrap_or(1);
        diagram.blocks.push(Block {
            id: format!("__space_{}", diagram.blocks.len()),
            label: String::new(),
            shape: BlockShape::Space,
            children: Vec::new(),
            span,
        });
        return Ok(());
    }

    if let Some(rest) = input.strip_prefix("block:") {
        *input = rest;
        parse_node(input)?;
        parse_span(input)?;
        *groups += 1;
        return Ok(());
    }
    if attempt(input, |input| keyword(input, "block"))?.is_some() {
        *groups += 1;
        return Ok(());
    }
    if attempt(input, |input| keyword(input, "end"))?.is_some() {
        let Some(outer) = groups.checked_sub(1) else {
            return unfit();
        };
        *groups = outer;
        return Ok(());
    }

    // `a`, `a["Label"]:2` or `a --> b -- "label" --> c`
    let mut from = add_node(input, diagram)?;
    if let Some(span) = parse_span(input)? {
        if let Some(block) = diagram.blocks.iter_mut().find(|block| block.id == from) {
            block.span = span;
        }
        return Ok(());
    }
    while let Some(link) = attempt(input, parse_link)? {
        ws.parse_next(input)?;
        let to = add_node(input, diagram)?;
        if let Some((style, head)) = link.line {
            diagram.edges.push(BlockEdge {
                from,
                to: to.clone(),
                label: link.label,
                style,
                head,
            });
        }
        from = to;
    }
    Ok(())
}

fn count(input: &mut &str) -> ModalResult<usize> {
    let digits = take_while(1.., |c: char| c.is_ascii_digit()).parse_next(input)?;
    if input.starts_with(char::is_alphanumeric) {
        return unfit();
    }
    digits.parse().or_else(|_| unfit())
}

/// Parse `:N`, the columns a block is wide.
fn parse_span(input: &mut &str) -> ModalResult<Option<usize>> {
    match input.strip_prefix(':') {
        Some(rest) => {
            *input = rest;
            Ok(Some(count(input)?.max(1)))
        }
        None => Ok(None),
    }
}

/// Read a block where a statement names it: made if the diagram does not hold it yet, and drawn with
/// the label and the shape it was given last.
fn add_node(input: &mut &str, diagram: &mut BlockDiagram) -> ModalResult<String> {
    let (id, shaped) = parse_node(input)?;
    let at = diagram.blocks.iter().position(|block| block.id == id);
    let at = at.unwrap_or_else(|| {
        diagram.blocks.push(Block {
            id: id.clone(),
            label: id.clone(),
            shape: BlockShape::Rect,
            children: Vec::new(),
            span: 1,
        });
        diagram.blocks.len() - 1
    });
    if let Some((label, shape)) = shaped {
        diagram.blocks[at].label = label;
        diagram.blocks[at].shape = shape;
    }
    Ok(id)
}

type Shaped = Option<(String, BlockShape)>;

/// Each shape's opening and what may close it, the longer openings first.
const SHAPES: &[(&str, &[&str], BlockShape)] = &[
    ("(((", &[")))"], BlockShape::Circle),
    ("((", &["))"], BlockShape::Circle),
    ("([", &["])"], BlockShape::Stadium),
    ("(", &[")"], BlockShape::Round),
    ("[[", &["]]"], BlockShape::Rect),
    ("[(", &[")]"], BlockShape::Cylinder),
    ("[/", &["/]", "\\]"], BlockShape::Rect),
    ("[\\", &["/]", "\\]"], BlockShape::Rect),
    ("[", &["]"], BlockShape::Rect),
    ("{{", &["}}"], BlockShape::Hexagon),
    ("{", &["}"], BlockShape::Diamond),
    (">", &["]"], BlockShape::Rect),
];

fn parse_node(input: &mut &str) -> ModalResult<(String, Shaped)> {
    let id = id_of(input, |c| {
        !c.is_whitespace() && !"()[]{}<>:;~\"-".contains(c)
    })?;
    let id = id.to_string();

    // An arrow of a block: `id<["Label"]>(right, down)`, drawn as a box
    if let Some(rest) = input.strip_prefix("<[") {
        *input = rest;
        let label = parse_label(input, &["]>"])?;
        ws.parse_next(input)?;
        ('(', take_while(1.., |c: char| c != ')' && c != '\n'), ')').parse_next(input)?;
        return Ok((id, Some((label, BlockShape::Rect))));
    }

    for (open, closes, shape) in SHAPES {
        if let Some(rest) = input.strip_prefix(open) {
            *input = rest;
            let label = parse_label(input, closes)?;
            return Ok((id, Some((label, *shape))));
        }
    }
    Ok((id, None))
}

/// Read a label, between quotes or up to the first of `closes` on its line, and what closes it.
fn parse_label(input: &mut &str, closes: &[&str]) -> ModalResult<String> {
    ws.parse_next(input)?;
    let label = if input.starts_with('"') {
        quoted_string(input)?
    } else {
        let line = input.lines().next().unwrap_or_default();
        let Some(end) = closes.iter().filter_map(|close| line.find(close)).min() else {
            return unfit();
        };
        let (label, rest) = input.split_at(end);
        *input = rest;
        label.trim().trim_matches('\'')
    };
    ws.parse_next(input)?;
    let Some(rest) = closes.iter().find_map(|close| input.strip_prefix(close)) else {
        return unfit();
    };
    *input = rest;
    Ok(label.to_string())
}

struct Link {
    label: Option<String>,
    /// How its line and its head are drawn; `None` for `~~~`, which only orders its blocks.
    line: Option<(EdgeStyle, Option<MarkerType>)>,
}

/// Parse `-->`, `---`, `==>`, `-.->`, `~~~`, or `-- "label" -->` in any of the three lines.
fn parse_link(input: &mut &str) -> ModalResult<Link> {
    ws.parse_next(input)?;
    if input.starts_with("~~~") {
        take_while(3.., '~').parse_next(input)?;
        return Ok(Link {
            label: None,
            line: None,
        });
    }

    // Mermaid draws no head where a link starts
    if let Some(rest) = input.strip_prefix(['x', 'o', '<']) {
        *input = rest;
    }
    let (style, start, part, close) = if input.starts_with("--") {
        (EdgeStyle::Arrow, "--", "-", "--")
    } else if input.starts_with("==") {
        (EdgeStyle::Thick, "==", "=", "==")
    } else if input.starts_with("-.") {
        (EdgeStyle::Dotted, "-.", "-.", ".-")
    } else {
        return unfit();
    };

    let line = take_while(2.., |c| part.contains(c)).parse_next(input)?;
    if let Some(head) = parse_head(input) {
        return Ok(Link {
            label: None,
            line: Some((style, Some(head))),
        });
    }
    if line != start {
        return Ok(Link {
            label: None,
            line: Some((style, None)),
        });
    }

    ws.parse_next(input)?;
    let label = if input.starts_with('"') {
        quoted_string(input)?.to_string()
    } else {
        let line = input.lines().next().unwrap_or_default();
        let Some(end) = line.find(close) else {
            return unfit();
        };
        let (label, rest) = input.split_at(end);
        *input = rest;
        label.trim().to_string()
    };
    ws.parse_next(input)?;
    if !input.starts_with(close) {
        return unfit();
    }
    take_while(2.., |c| part.contains(c)).parse_next(input)?;
    Ok(Link {
        label: (!label.is_empty()).then_some(label),
        line: Some((style, parse_head(input))),
    })
}

fn parse_head(input: &mut &str) -> Option<MarkerType> {
    let head = match input.chars().next()? {
        '>' => MarkerType::ArrowPoint,
        'x' => MarkerType::Cross,
        'o' => MarkerType::Circle,
        _ => return None,
    };
    *input = &input[1..];
    Some(head)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_basic() {
        let d = parse("block-beta\n  columns 2\n  a[\"A\"]\n  b[\"B\"]\n  c[\"C\"]\n  d[\"D\"]")
            .unwrap();
        assert_eq!(d.columns, 2);
        assert_eq!(d.blocks.len(), 4);
    }

    #[test]
    fn parse_shapes() {
        let d =
            parse("block-beta\n  a[\"Rect\"]\n  b(\"Round\")\n  c{\"Diamond\"}\n  d((\"Circle\"))")
                .unwrap();
        assert_eq!(d.blocks[0].shape, BlockShape::Rect);
        assert_eq!(d.blocks[1].shape, BlockShape::Round);
        assert_eq!(d.blocks[2].shape, BlockShape::Diamond);
        assert_eq!(d.blocks[3].shape, BlockShape::Circle);
    }

    #[test]
    fn parse_edges() {
        let d = parse("block-beta\n  a[\"A\"]\n  b[\"B\"]\n  a --> b").unwrap();
        assert_eq!(d.edges.len(), 1);
        assert_eq!(d.edges[0].from, "a");
        assert_eq!(d.edges[0].to, "b");
    }

    #[test]
    fn parse_space() {
        let d = parse("block-beta\n  columns 3\n  a[\"A\"]\n  space\n  b[\"B\"]").unwrap();
        assert_eq!(d.blocks.len(), 3);
        assert_eq!(d.blocks[1].shape, BlockShape::Space);
    }

    #[test]
    fn parse_auto_columns() {
        let d = parse("block-beta\n  a\n  b\n  c").unwrap();
        assert_eq!(d.columns, 3);
    }

    #[test]
    fn parse_column_span() {
        let d = parse("block-beta\n  columns 3\n  a[\"Wide\"]:2\n  b[\"Normal\"]").unwrap();
        assert_eq!(d.blocks[0].span, 2);
        assert_eq!(d.blocks[0].label, "Wide");
        assert_eq!(d.blocks[1].span, 1);
    }

    #[test]
    fn reject_no_header() {
        assert!(parse("a[\"A\"]").is_err());
    }

    #[test]
    fn reject_wrong_header() {
        assert!(parse("flowchart TD\n  a[\"A\"]").is_err());
    }

    #[test]
    fn empty_block_ok() {
        let d = parse("block-beta").unwrap();
        assert!(d.blocks.is_empty());
    }

    #[test]
    fn plain_id_becomes_rect() {
        let d = parse("block-beta\n  mynode").unwrap();
        assert_eq!(d.blocks[0].id, "mynode");
        assert_eq!(d.blocks[0].shape, BlockShape::Rect);
    }

    #[test]
    fn several_blocks_and_links_on_one_line() {
        let d = parse("block-beta columns 3\n  a b[\"B\"]:2 space:2 c((\"C\"))\n  a -- \"to\" --> b ~~~ c --- d").unwrap();
        assert_eq!(d.columns, 3);
        let drawn: Vec<(&str, usize)> = d.blocks.iter().map(|b| (b.id.as_str(), b.span)).collect();
        assert_eq!(
            drawn,
            [("a", 1), ("b", 2), ("__space_2", 2), ("c", 1), ("d", 1)]
        );
        assert_eq!(d.blocks[3].shape, BlockShape::Circle);
        assert_eq!(d.edges.len(), 2);
        assert_eq!(d.edges[0].label.as_deref(), Some("to"));
        assert_eq!(d.edges[0].head, Some(MarkerType::ArrowPoint));
        assert_eq!((d.edges[1].from.as_str(), d.edges[1].head), ("c", None));
    }

    #[test]
    fn what_a_group_holds_is_in_the_one_grid() {
        let d =
            parse("block-beta\n  columns 2\n  a\n  block:g:2\n    columns 1\n    b\n  end\n  c")
                .unwrap();
        let ids: Vec<&str> = d.blocks.iter().map(|b| b.id.as_str()).collect();
        assert_eq!((d.columns, ids), (2, vec!["a", "b", "c"]));
        assert!(parse("block-beta\n  a\n  end").is_err());
    }

    #[test]
    fn a_count_that_is_no_number_is_an_error() {
        for line in ["columns two", "space:many", "a:wide", "columns 2x"] {
            assert!(parse(&format!("block-beta\n  {line}")).is_err(), "{line}");
        }
    }
}
