use winnow::combinator::{delimited, opt};
use winnow::prelude::*;
use winnow::token::take_while;

use rusty_mermaid_core::Direction;

use crate::common::error::{ParseError, ParseErrorKind};
use crate::common::styling::{class_apply_body, class_def_body, style_stmt_body};
use crate::common::tokens::{
    at_end, attempt, direction, ignored_line, keyword, read_or_stop, rest_of_line, skip,
    style_class, unfit, ws,
};

use super::ir::*;

/// Parse a mermaid requirement diagram string into IR.
pub fn parse(input: &str) -> Result<RequirementDiagram, ParseError> {
    let mut rest = input;
    parse_req_diagram(&mut rest).map_err(|_| {
        let offset = input.len() - rest.len();
        ParseError::new(ParseErrorKind::UnexpectedToken, offset..offset, input)
    })
}

fn parse_req_diagram(input: &mut &str) -> ModalResult<RequirementDiagram> {
    skip.parse_next(input)?;
    "requirementDiagram".parse_next(input)?;
    skip.parse_next(input)?;

    let mut diagram = RequirementDiagram::new(Direction::TB);
    parse_statements(input, &mut diagram)?;
    Ok(diagram)
}

fn parse_statements(input: &mut &str, diagram: &mut RequirementDiagram) -> ModalResult<()> {
    loop {
        skip.parse_next(input)?;
        if input.is_empty() {
            break;
        }
        read_or_stop(input, |input| try_parse_statement(input, diagram))?;
    }
    Ok(())
}

fn try_parse_statement(input: &mut &str, diagram: &mut RequirementDiagram) -> ModalResult<bool> {
    if let Some(defs) = attempt(input, |input| {
        keyword(input, "classDef")?;
        class_def_body(input)
    })? {
        diagram.class_defs.extend(defs);
        return Ok(true);
    }

    if let Some(style) = attempt(input, |input| {
        keyword(input, "style")?;
        style_stmt_body(input)
    })? {
        diagram.style_stmts.push(style);
        return Ok(true);
    }

    if let Some(applied) = attempt(input, |input| {
        keyword(input, "class")?;
        class_apply_body(input)
    })? {
        for id in &applied.ids {
            apply_class(diagram, id, &applied.class_name);
        }
        return Ok(true);
    }

    if let Some(dir) = attempt(input, |input| {
        keyword(input, "direction")?;
        ws.parse_next(input)?;
        direction(input)
    })? {
        diagram.direction = dir;
        return Ok(true);
    }

    if let Some(req) = attempt(input, parse_requirement_block)? {
        diagram.requirements.push(req);
        return Ok(true);
    }

    if let Some(elem) = attempt(input, parse_element_block)? {
        diagram.elements.push(elem);
        return Ok(true);
    }

    // relationship: A - type -> B  or  B <- type - A
    if let Some(rel) = attempt(input, parse_relationship)? {
        diagram.relationships.push(rel);
        return Ok(true);
    }

    // class on a block already named: A:::cssClass
    if let Some((id, class)) = attempt(input, |input| {
        Ok((req_identifier(input)?, style_class.parse_next(input)?))
    })? {
        apply_class(diagram, id, class);
        return Ok(true);
    }

    Ok(attempt(input, |input| ignored_line(input, &["title"]))?.is_some())
}

fn apply_class(diagram: &mut RequirementDiagram, id: &str, class: &str) {
    for req in diagram.requirements.iter_mut().filter(|r| r.name == id) {
        req.css_classes.push(class.to_string());
    }
    for elem in diagram.elements.iter_mut().filter(|e| e.name == id) {
        elem.css_classes.push(class.to_string());
    }
}

const TYPES: [(&str, RequirementType); 6] = [
    (
        "functionalRequirement",
        RequirementType::FunctionalRequirement,
    ),
    (
        "interfaceRequirement",
        RequirementType::InterfaceRequirement,
    ),
    (
        "performanceRequirement",
        RequirementType::PerformanceRequirement,
    ),
    ("physicalRequirement", RequirementType::PhysicalRequirement),
    ("designConstraint", RequirementType::DesignConstraint),
    ("requirement", RequirementType::Requirement),
];

fn parse_req_type(input: &mut &str) -> ModalResult<RequirementType> {
    for (word, kind) in TYPES {
        if attempt(input, |input| keyword(input, word))?.is_some() {
            return Ok(kind);
        }
    }
    unfit()
}

/// Parse a block's `Name:::class {`, and answer the two.
fn parse_block_head(input: &mut &str) -> ModalResult<(String, Option<String>)> {
    ws.parse_next(input)?;
    let name = req_identifier(input)?.to_string();
    skip_horizontal_ws(input);
    let class = attempt(input, style_class)?.map(str::to_string);
    skip.parse_next(input)?;
    '{'.parse_next(input)?;
    // What the block holds starts on the next line, so a `}` after a value would be of the value
    if !at_end(input) {
        return unfit();
    }
    Ok((name, class))
}

/// Read a block's `key: value` lines up to its `}`, each key as mermaid knows it, in any case.
fn parse_block_lines(
    input: &mut &str,
    mut take: impl FnMut(&str, &str) -> bool,
) -> ModalResult<()> {
    loop {
        skip.parse_next(input)?;
        if input.is_empty() || opt('}').parse_next(input)?.is_some() {
            return Ok(());
        }
        read_or_stop(input, |input| {
            let line = rest_of_line(input);
            Ok(parse_kv(line).is_some_and(|(key, val)| take(&key.to_ascii_lowercase(), val)))
        })?;
    }
}

fn parse_requirement_block(input: &mut &str) -> ModalResult<Requirement> {
    let req_type = parse_req_type(input)?;
    let (name, class) = parse_block_head(input)?;
    let mut req = Requirement::new(name, req_type);
    req.css_classes.extend(class);
    parse_block_lines(input, |key, val| {
        match key {
            "id" => req.id = Some(strip_quotes(val)),
            "text" => req.text = Some(strip_quotes(val)),
            "risk" => {
                req.risk = parse_risk(val);
                return req.risk.is_some();
            }
            "verifymethod" => {
                req.verify_method = parse_verify(val);
                return req.verify_method.is_some();
            }
            _ => return false,
        }
        true
    })?;
    Ok(req)
}

fn parse_element_block(input: &mut &str) -> ModalResult<DesignElement> {
    keyword(input, "element")?;
    let (name, class) = parse_block_head(input)?;
    let mut elem = DesignElement::new(name);
    elem.css_classes.extend(class);
    parse_block_lines(input, |key, val| {
        match key {
            "type" => elem.elem_type = Some(strip_quotes(val)),
            "docref" => elem.docref = Some(strip_quotes(val)),
            _ => return false,
        }
        true
    })?;
    Ok(elem)
}

fn parse_relationship(input: &mut &str) -> ModalResult<ReqRelation> {
    let first = req_identifier(input)?;
    skip_horizontal_ws(input);

    // Forward: A - type -> B
    if input.starts_with('-') {
        '-'.parse_next(input)?;
        skip_horizontal_ws(input);
        let rel_type = parse_rel_type(input)?;
        skip_horizontal_ws(input);
        "->".parse_next(input)?;
        skip_horizontal_ws(input);
        let second = req_identifier(input)?;
        return Ok(ReqRelation {
            src: first.to_string(),
            dst: second.to_string(),
            rel_type,
        });
    }

    // Reverse: B <- type - A
    if input.starts_with("<-") {
        "<-".parse_next(input)?;
        skip_horizontal_ws(input);
        let rel_type = parse_rel_type(input)?;
        skip_horizontal_ws(input);
        '-'.parse_next(input)?;
        skip_horizontal_ws(input);
        let second = req_identifier(input)?;
        return Ok(ReqRelation {
            src: second.to_string(),
            dst: first.to_string(),
            rel_type,
        });
    }

    Err(winnow::error::ErrMode::Backtrack(
        winnow::error::ContextError::new(),
    ))
}

fn parse_rel_type(input: &mut &str) -> ModalResult<RelationshipType> {
    for (word, rt) in [
        ("contains", RelationshipType::Contains),
        ("copies", RelationshipType::Copies),
        ("derives", RelationshipType::Derives),
        ("satisfies", RelationshipType::Satisfies),
        ("verifies", RelationshipType::Verifies),
        ("refines", RelationshipType::Refines),
        ("traces", RelationshipType::Traces),
    ] {
        if attempt(input, |input| keyword(input, word))?.is_some() {
            return Ok(rt);
        }
    }
    Err(winnow::error::ErrMode::Backtrack(
        winnow::error::ContextError::new(),
    ))
}

// ── Helpers ──

fn parse_kv(line: &str) -> Option<(&str, &str)> {
    let (key, rest) = line.split_once(':')?;
    Some((key.trim(), rest.trim()))
}

fn parse_risk(s: &str) -> Option<RiskLevel> {
    match s.trim().to_ascii_lowercase().as_str() {
        "low" => Some(RiskLevel::Low),
        "medium" => Some(RiskLevel::Medium),
        "high" => Some(RiskLevel::High),
        _ => None,
    }
}

fn parse_verify(s: &str) -> Option<VerifyMethod> {
    match s.trim().to_ascii_lowercase().as_str() {
        "analysis" => Some(VerifyMethod::Analysis),
        "demonstration" => Some(VerifyMethod::Demonstration),
        "inspection" => Some(VerifyMethod::Inspection),
        "test" => Some(VerifyMethod::Test),
        _ => None,
    }
}

fn strip_quotes(s: &str) -> String {
    s.trim().trim_matches('"').to_string()
}

/// Parse a requirement's or an element's name: between quotes, or as mermaid reads one bare, words
/// and spaces up to the next `:`, `,`, `{`, `<`, `>`, `=` or ` -`.
fn req_identifier<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    if input.starts_with('"') {
        return delimited('"', take_while(1.., |c: char| c != '"' && c != '\n'), '"')
            .parse_next(input);
    }
    let mut end = 0;
    let mut spaced = true;
    for (at, c) in input.char_indices() {
        if ":,{}<>=;\"\r\n".contains(c) || (c == '-' && spaced) {
            break;
        }
        spaced = c.is_whitespace();
        end = at + c.len_utf8();
    }
    let name = input[..end].trim();
    if name.is_empty() {
        return unfit();
    }
    *input = &input[end..];
    Ok(name)
}

fn skip_horizontal_ws(input: &mut &str) {
    *input = input.trim_start_matches(|c: char| c == ' ' || c == '\t');
}

#[cfg(test)]
#[path = "parser_tests.rs"]
mod parser_tests;
