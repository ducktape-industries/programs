use rusty_mermaid_core::{Direction, Shape};
use winnow::combinator::{alt, eof, opt, peek};
use winnow::prelude::*;
use winnow::token::{one_of, take_while};

use crate::common::error::{ParseError, ParseErrorKind};
use crate::common::styling::{class_apply_body, class_def_body, style_properties, style_stmt_body};
use crate::common::tokens::{
    at_end, attempt, direction, keyword, node_id, quoted_string, read_or_stop, skip, style_class,
    rest_of_line, text_until, unescape_unicode, unfit, ws,
};

use super::ir::*;

/// Parse a complete flowchart from mermaid text.
pub fn parse(input: &str) -> Result<FlowDiagram, ParseError> {
    let mut rest = input;
    let diagram = parse_flowchart(&mut rest).map_err(|_| {
        let offset = input.len() - rest.len();
        ParseError::new(ParseErrorKind::UnexpectedToken, offset..offset, input)
    })?;
    if let Some(id) = diagram.holds_itself() {
        let opens = |line: &str| {
            let mut header = line.trim_start().strip_prefix("subgraph")?.trim_start();
            parse_subgraph_header(&mut header).ok()
        };
        let line = input
            .lines()
            .position(|line| opens(line).is_some_and(|(opened, _)| opened == id));
        let mut error = ParseError::on_line(input, line.unwrap_or(0));
        error.kind = ParseErrorKind::HoldsItself { id: id.to_string() };
        return Err(error);
    }
    Ok(diagram)
}

/// Top-level: `graph DIR` or `flowchart DIR`, then statements.
fn parse_flowchart(input: &mut &str) -> ModalResult<FlowDiagram> {
    skip.parse_next(input)?;
    let dir = header(input)?;
    let mut diagram = FlowDiagram::new(dir);

    skip.parse_next(input)?;
    parse_statements(input, &mut diagram, None)?;

    Ok(diagram)
}

/// Parse the header: `graph TD` or `flowchart LR`.
fn header(input: &mut &str) -> ModalResult<Direction> {
    let _keyword = alt(("flowchart", "graph")).parse_next(input)?;
    ws.parse_next(input)?;
    direction(input)
}

/// Parse statements until EOF or `end` keyword.
/// If `subgraph_id` is Some, we're inside a subgraph and stop at `end`.
fn parse_statements(
    input: &mut &str,
    diagram: &mut FlowDiagram,
    subgraph_id: Option<&str>,
) -> ModalResult<()> {
    loop {
        skip.parse_next(input)?;
        if input.is_empty() {
            return Ok(());
        }

        // `end` closes the subgraph
        if subgraph_id.is_some()
            && attempt(input, |input| {
                keyword(input, "end")?;
                peek(alt((
                    eof.void(),
                    one_of(char::is_whitespace).void(),
                    ";".void(),
                    "%%".void(),
                )))
                .parse_next(input)
            })?
            .is_some()
        {
            return Ok(());
        }

        read_or_stop(input, |input| {
            parse_statement(input, diagram, subgraph_id).map(|()| true)
        })?;
    }
}

fn parse_statement(
    input: &mut &str,
    diagram: &mut FlowDiagram,
    subgraph_id: Option<&str>,
) -> ModalResult<()> {
    if input.starts_with("subgraph") {
        parse_subgraph(input, diagram, subgraph_id)?;
    } else if input.starts_with("classDef") {
        *input = &input[8..];
        diagram.class_defs.extend(class_def_body.parse_next(input)?);
    } else if input.starts_with("style ") {
        *input = &input[5..];
        let ss = style_stmt_body.parse_next(input)?;
        diagram.style_stmts.push(FlowStyleStmt {
            ids: ss.ids,
            styles: ss.styles,
        });
    } else if input.starts_with("class ") {
        *input = &input[5..];
        let ca = class_apply_body.parse_next(input)?;
        // Apply classes to vertices
        for id in &ca.ids {
            if let Some(v) = diagram.vertices.iter_mut().find(|v| v.id == *id) {
                v.classes.push(ca.class_name.clone());
            }
        }
    } else if attempt(input, click_line)?.is_some() {
        rest_of_line(input);
    } else if input.starts_with("linkStyle") {
        *input = &input[9..];
        ws.parse_next(input)?;
        let ls = parse_link_style_body(input)?;
        diagram.link_styles.push(ls);
    } else if let Some(dir) = attempt(input, |input| {
        keyword(input, "direction")?;
        ws.parse_next(input)?;
        direction(input)
    })? {
        if let Some(sg_id) = subgraph_id
            && let Some(sg) = diagram.subgraphs.iter_mut().find(|s| s.id == sg_id)
        {
            sg.direction = Some(dir);
        }
    } else {
        // Must be a node/edge statement, and all of it: words left over are no edge
        parse_node_edge_statement(input, diagram, subgraph_id)?;
        if !at_end(input) {
            return unfit();
        }
    }
    Ok(())
}

/// What a `click` line opens with: the word, a node, and what a click on it does. The line is read
/// past; a statement about a node named `click` is not one.
fn click_line(input: &mut &str) -> ModalResult<()> {
    keyword(input, "click")?;
    let space = |c: char| c == ' ' || c == '\t';
    take_while(1.., space).parse_next(input)?;
    node_id(input)?;
    take_while(1.., space).parse_next(input)?;
    if at_end(input) {
        return unfit();
    }
    Ok(())
}

/// Parse `subgraph id[Label] ... end` or `subgraph Title ... end`.
fn parse_subgraph(
    input: &mut &str,
    diagram: &mut FlowDiagram,
    parent_sg: Option<&str>,
) -> ModalResult<()> {
    // Consume "subgraph"
    "subgraph".parse_next(input)?;
    ws.parse_next(input)?;

    // Parse subgraph ID and optional label
    let (sg_id, sg_label) = parse_subgraph_header(input)?;

    let sg = FlowSubGraph {
        id: sg_id.clone(),
        label: sg_label,
        direction: None,
        node_ids: Vec::new(),
        subgraph_ids: Vec::new(),
    };
    diagram.subgraphs.push(sg);

    // Register this subgraph as a child of parent
    if let Some(parent) = parent_sg
        && let Some(p) = diagram.subgraphs.iter_mut().find(|s| s.id == parent)
    {
        p.subgraph_ids.push(sg_id.clone());
    }

    // Parse inner statements
    parse_statements(input, diagram, Some(&sg_id))?;

    Ok(())
}

/// Parse subgraph header: `id[Label]`, `id["Label"]`, or just `Title Text`.
fn parse_subgraph_header(input: &mut &str) -> ModalResult<(String, Option<String>)> {
    // Try: identifier followed by [label]
    let checkpoint = *input;
    if let Ok(id) = node_id.parse_next(input) {
        // Check for [label]
        if input.starts_with('[') {
            *input = &input[1..];
            let label = text_until(']', input)?;
            ']'.parse_next(input)?;
            return Ok((id.to_string(), Some(unquoted(label).to_string())));
        }
        // No bracket — could be `subgraph Title Text`
        // Check if the rest of the line (before newline) is more text
        let remaining = take_while(0.., |c: char| c != '\n' && c != '\r').parse_next(input)?;
        let full_title = format!("{}{}", id, remaining).trim().to_string();
        // Use a sanitized version as ID
        let sg_id = full_title.replace(' ', "_");
        return Ok((sg_id, Some(full_title)));
    }

    // Fallback: quoted string as title
    *input = checkpoint;
    if let Ok(title) = quoted_string(input) {
        let sg_id = title.replace(' ', "_");
        return Ok((sg_id, Some(title.to_string())));
    }

    Err(winnow::error::ErrMode::Backtrack(
        winnow::error::ContextError::new(),
    ))
}

/// Parse a node/edge statement like `A[Label] --> B[Label]` or `A --> B --> C`.
fn parse_node_edge_statement(
    input: &mut &str,
    diagram: &mut FlowDiagram,
    subgraph_id: Option<&str>,
) -> ModalResult<()> {
    // Parse first node group: `A` or `A & B`
    let mut prev_ids = parse_node_group(input, diagram, subgraph_id)?;

    // Check for chained edges: `A --> B --> C`, each side a group
    loop {
        ws.parse_next(input)?;

        // Try to parse an edge operator
        let checkpoint = *input;
        if let Ok((label, stroke, start_arrow, end_arrow, minlen)) = parse_edge_operator(input) {
            ws.parse_next(input)?;
            let next_ids = parse_node_group(input, diagram, subgraph_id)?;

            for src in &prev_ids {
                for dst in &next_ids {
                    diagram.edges.push(FlowEdge {
                        src: src.clone(),
                        dst: dst.clone(),
                        label: label.clone(),
                        stroke,
                        start_arrow,
                        end_arrow,
                        minlen,
                    });
                }
            }

            prev_ids = next_ids;
        } else {
            *input = checkpoint;
            break;
        }
    }

    Ok(())
}

/// Parse nodes joined by `&`: `A`, `A & B[Label] & C`. Returns their IDs in order.
fn parse_node_group(
    input: &mut &str,
    diagram: &mut FlowDiagram,
    subgraph_id: Option<&str>,
) -> ModalResult<Vec<String>> {
    let mut ids = vec![parse_node_ref(input, diagram, subgraph_id)?];
    loop {
        let checkpoint = *input;
        ws.parse_next(input)?;
        if !input.starts_with('&') {
            *input = checkpoint;
            return Ok(ids);
        }
        *input = &input[1..];
        ws.parse_next(input)?;
        ids.push(parse_node_ref(input, diagram, subgraph_id)?);
    }
}

/// Parse a node reference: `A`, `A[Label]`, `A{Label}`, `A[(Label)]`, etc.
/// Adds/updates the vertex in the diagram and returns the node ID.
fn parse_node_ref(
    input: &mut &str,
    diagram: &mut FlowDiagram,
    subgraph_id: Option<&str>,
) -> ModalResult<String> {
    let id = node_id(input)?;
    let id_str = id.to_string();

    // A shape and its label, whole: one left open is no node
    let shape_label = if input.starts_with(['[', '(', '{', '>']) {
        Some(parse_node_shape(input)?)
    } else {
        None
    };

    // Parse optional :::className
    let class = opt(style_class).parse_next(input)?;

    if let Some((shape, raw_label)) = shape_label {
        let label = unescape_unicode(unquoted(&raw_label));
        // Add or update vertex
        if let Some(v) = diagram.vertices.iter_mut().find(|v| v.id == id_str) {
            // Update label/shape if redefined
            v.label = label.clone();
            v.shape = shape;
        } else {
            let mut v = FlowVertex::new(&id_str, &label, shape);
            if let Some(c) = class {
                v.classes.push(c.to_string());
            }
            diagram.vertices.push(v);
        }
    } else if diagram.vertex(&id_str).is_none() {
        // Node referenced without shape — default to Rect with ID as label
        let mut v = FlowVertex::new(&id_str, &id_str, Shape::Rect);
        if let Some(c) = class {
            v.classes.push(c.to_string());
        }
        diagram.vertices.push(v);
    }

    // Register in subgraph
    if let Some(sg_id) = subgraph_id
        && let Some(sg) = diagram.subgraphs.iter_mut().find(|s| s.id == sg_id)
        && !sg.node_ids.contains(&id_str)
    {
        sg.node_ids.push(id_str.clone());
    }

    Ok(id_str)
}

/// Parse node shape delimiter and label text. Returns (Shape, label).
fn parse_node_shape(input: &mut &str) -> ModalResult<(Shape, String)> {
    let c = input
        .chars()
        .next()
        .ok_or_else(|| winnow::error::ErrMode::Backtrack(winnow::error::ContextError::new()))?;

    match c {
        '[' => {
            *input = &input[1..];
            // Check for special multi-char openers: [( )] cylinder, [[ ]] subroutine
            if input.starts_with('(') {
                *input = &input[1..];
                let label = text_until(')', input)?;
                ")]".parse_next(input)?;
                Ok((Shape::Cylinder, label.to_string()))
            } else if input.starts_with('[') {
                *input = &input[1..];
                let label = text_until(']', input)?;
                "]]".parse_next(input)?;
                Ok((Shape::Subroutine, label.to_string()))
            } else if input.starts_with('/') {
                // Trapezoid [/text\] or lean right [/text/]
                *input = &input[1..];
                let label = text_until_trap(input)?;
                Ok((Shape::Trapezoid, label))
            } else if input.starts_with('\\') {
                // Inv trapezoid [\text/] or lean left [\text\]
                *input = &input[1..];
                let label = text_until_trap(input)?;
                Ok((Shape::TrapezoidAlt, label))
            } else {
                // Regular rect [text] or quoted ["text"]
                let label = if input.starts_with('"') {
                    let s = quoted_string(input)?;
                    ']'.parse_next(input)?;
                    s.to_string()
                } else {
                    let s = text_until(']', input)?;
                    ']'.parse_next(input)?;
                    s.to_string()
                };
                Ok((Shape::Rect, label))
            }
        }
        '(' => {
            *input = &input[1..];
            if input.starts_with('[') {
                // Stadium ([text])
                *input = &input[1..];
                let label = text_until(']', input)?;
                "])".parse_next(input)?;
                Ok((Shape::Stadium, label.to_string()))
            } else if input.starts_with('(') {
                // Circle ((text)) or double circle (((text)))
                *input = &input[1..];
                if input.starts_with('(') {
                    *input = &input[1..];
                    let label = text_until(')', input)?;
                    ")))".parse_next(input)?;
                    Ok((Shape::DoubleCircle, label.to_string()))
                } else {
                    let label = text_until(')', input)?;
                    "))".parse_next(input)?;
                    Ok((Shape::Circle, label.to_string()))
                }
            } else {
                // Rounded rect (text)
                let label = text_until(')', input)?;
                ')'.parse_next(input)?;
                Ok((Shape::RoundedRect, label.to_string()))
            }
        }
        '{' => {
            *input = &input[1..];
            if input.starts_with('{') {
                // Hexagon {{text}}
                *input = &input[1..];
                let label = text_until('}', input)?;
                "}}".parse_next(input)?;
                Ok((Shape::Hexagon, label.to_string()))
            } else {
                // Diamond {text}
                let label = text_until('}', input)?;
                '}'.parse_next(input)?;
                Ok((Shape::Diamond, label.to_string()))
            }
        }
        '>' => {
            // Odd shape >text]
            *input = &input[1..];
            let label = text_until(']', input)?;
            ']'.parse_next(input)?;
            Ok((Shape::Asymmetric, label.to_string()))
        }
        _ => Err(winnow::error::ErrMode::Backtrack(
            winnow::error::ContextError::new(),
        )),
    }
}

/// Parse trapezoid label text, between quotes or up to the first `\]` or `/]`, and that closing.
fn text_until_trap(input: &mut &str) -> ModalResult<String> {
    ws.parse_next(input)?;
    let content = if input.starts_with('"') {
        quoted_string(input)?
    } else {
        let ends = [input.find("/]"), input.find("\\]")];
        let Some(end) = ends.into_iter().flatten().min() else {
            return unfit();
        };
        let (content, rest) = input.split_at(end);
        if content.contains(['[', ']', '(', ')', '{', '}']) {
            return unfit();
        }
        *input = rest;
        content
    };
    ws.parse_next(input)?;
    alt(("/]", "\\]")).parse_next(input)?;
    Ok(content.to_string())
}

/// Parse an edge operator and optional label.
/// Returns (label, stroke, start_arrow, end_arrow, minlen).
fn parse_edge_operator(
    input: &mut &str,
) -> ModalResult<(Option<String>, StrokeType, ArrowEnd, ArrowEnd, i32)> {
    // Detect start arrow: `<`, `o`, `x`
    let start_arrow = parse_start_arrow(input);

    // Detect stroke type from first chars and compute minlen.
    // Extra dashes/dots/equals beyond the base arrow increase minlen:
    //   Normal: `-->` = 1, `--->` = 2, `---->` = 3
    //   Thick:  `==>` = 1, `===>` = 2, `====>` = 3
    //   Dotted: `-.->` = 1, `-..->` = 2, `-...->` = 3
    let (stroke, label, minlen) = if input.starts_with("-.") {
        // Dotted: `-.->` or `-. text .->`
        *input = &input[2..];
        let label = parse_inline_edge_label(input, ".-")?;
        let tail: &str = take_while(0.., |c: char| c == '.' || c == '-').parse_next(input)?;
        let extra_dots = tail.chars().filter(|&c| c == '.').count() as i32;
        let minlen = if label.is_some() {
            // Labeled: closing `.-` has 1 dot, extras beyond that add length
            1 + extra_dots.saturating_sub(1)
        } else {
            // No label: prefix `-.` has 1 dot, extras in tail add length
            1 + extra_dots
        };
        (StrokeType::Dotted, label, minlen)
    } else if input.starts_with("==") {
        // Thick: `==>` or `== text ==>`
        *input = &input[2..];
        let label = parse_inline_edge_label(input, "==")?;
        let tail: &str = take_while(0.., |c: char| c == '=').parse_next(input)?;
        let minlen = if label.is_some() {
            1 + (tail.len() as i32 - 2).max(0)
        } else {
            1 + tail.len() as i32
        };
        (StrokeType::Thick, label, minlen)
    } else if input.starts_with("--") {
        // Normal: `-->` or `-- text -->` or `---`
        *input = &input[2..];
        let label = parse_inline_edge_label(input, "--")?;
        let tail: &str = take_while(0.., |c: char| c == '-').parse_next(input)?;
        let minlen = if label.is_some() {
            // Labeled: closing `--` is 2 chars, extras add length
            1 + (tail.len() as i32 - 2).max(0)
        } else {
            1 + tail.len() as i32
        };
        (StrokeType::Normal, label, minlen)
    } else {
        return Err(winnow::error::ErrMode::Backtrack(
            winnow::error::ContextError::new(),
        ));
    };

    // End arrow
    let end_arrow = parse_end_arrow(input);

    // Pipe-delimited label: `-->|text|`
    let label = if label.is_some() {
        label
    } else if input.starts_with('|') {
        *input = &input[1..];
        let text = text_until('|', input)?;
        '|'.parse_next(input)?;
        Some(text.to_string())
    } else {
        None
    };

    let label = label.map(|l| unescape_unicode(unquoted(&l)));

    Ok((label, stroke, start_arrow, end_arrow, minlen))
}

fn parse_start_arrow(input: &mut &str) -> ArrowEnd {
    if input.starts_with('<') {
        *input = &input[1..];
        ArrowEnd::Arrow
    } else if input.starts_with("o-") || input.starts_with("o=") || input.starts_with("o.") {
        *input = &input[1..];
        ArrowEnd::Circle
    } else if input.starts_with("x-") || input.starts_with("x=") || input.starts_with("x.") {
        *input = &input[1..];
        ArrowEnd::Cross
    } else {
        ArrowEnd::None
    }
}

fn parse_end_arrow(input: &mut &str) -> ArrowEnd {
    if input.starts_with('>') {
        *input = &input[1..];
        ArrowEnd::Arrow
    } else if input.starts_with('x') {
        *input = &input[1..];
        ArrowEnd::Cross
    } else if input.starts_with('o') {
        *input = &input[1..];
        ArrowEnd::Circle
    } else {
        ArrowEnd::None
    }
}

/// Try to parse an inline edge label: `-- text -->`, up to `close`, which the edge goes on with.
/// A single `-` is of the text, and anything is between quotes. Answers None if there's no label
/// (just more dashes/dots/equals).
fn parse_inline_edge_label(input: &mut &str, close: &str) -> ModalResult<Option<String>> {
    let Some(next) = input.chars().next() else {
        return Ok(None);
    };
    if close.contains(next) || matches!(next, '>' | 'x' | 'o') {
        return Ok(None);
    }

    ws.parse_next(input)?;
    let label = if input.starts_with('"') {
        quoted_string(input)?
    } else {
        let (label, rest) = input.split_at(input.find(close).unwrap_or(input.len()));
        *input = rest;
        label.trim()
    };
    ws.parse_next(input)?;
    if !input.starts_with(close) {
        return unfit();
    }
    Ok((!label.is_empty()).then(|| label.to_string()))
}

/// A label as it is drawn: the quotes mermaid lets it stand between are not of it.
fn unquoted(label: &str) -> &str {
    let inner = label.trim().strip_prefix('"');
    inner.and_then(|label| label.strip_suffix('"')).unwrap_or(label)
}

/// Parse `linkStyle` body: `default stroke:green` or `0,1,2 stroke:#f00`.
/// The `linkStyle` keyword and leading whitespace are already consumed.
fn parse_link_style_body(input: &mut &str) -> ModalResult<FlowLinkStyle> {
    if input.starts_with("default") {
        *input = &input[7..];
        ws.parse_next(input)?;
        let styles = style_properties(input)?;
        Ok(FlowLinkStyle {
            indices: Vec::new(),
            is_default: true,
            styles,
        })
    } else {
        // Parse comma-separated indices
        let idx_str: &str =
            take_while(1.., |c: char| c.is_ascii_digit() || c == ',').parse_next(input)?;
        let Ok(indices) = idx_str.split(',').map(str::parse).collect() else {
            return unfit();
        };
        ws.parse_next(input)?;
        let styles = style_properties(input)?;
        Ok(FlowLinkStyle {
            indices,
            is_default: false,
            styles,
        })
    }
}

#[cfg(test)]
#[path = "parser_tests.rs"]
mod parser_tests;
