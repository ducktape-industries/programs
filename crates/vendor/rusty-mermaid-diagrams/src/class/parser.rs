use winnow::combinator::{alt, delimited, opt};
use winnow::prelude::*;
use winnow::token::take_while;

use rusty_mermaid_core::Direction;

use crate::common::error::{ParseError, ParseErrorKind};
use crate::common::styling::{class_apply_body, class_def_body, style_stmt_body};
use crate::common::tokens::{
    at_end, attempt, direction, id_of, ignored_line, keyword, read_or_stop, skip, style_class,
    unclosed, unfit, ws,
};

use super::ir::*;
use super::parse_relations::parse_relationship;

/// Parse a mermaid class diagram string into IR.
pub fn parse(input: &str) -> Result<ClassDiagram, ParseError> {
    let mut rest = input;
    parse_class_diagram(&mut rest).map_err(|_| {
        let offset = input.len() - rest.len();
        ParseError::new(ParseErrorKind::UnexpectedToken, offset..offset, input)
    })
}

fn parse_class_diagram(input: &mut &str) -> ModalResult<ClassDiagram> {
    skip.parse_next(input)?;
    header(input)?;
    skip.parse_next(input)?;

    let mut diagram = ClassDiagram::new(Direction::TB);
    parse_statements(input, &mut diagram, None)?;
    if !input.is_empty() {
        return unfit();
    }
    Ok(diagram)
}

fn header(input: &mut &str) -> ModalResult<()> {
    alt(("classDiagram-v2", "classDiagram")).parse_next(input)?;
    Ok(())
}

fn parse_statements(
    input: &mut &str,
    diagram: &mut ClassDiagram,
    namespace: Option<&str>,
) -> ModalResult<()> {
    loop {
        skip.parse_next(input)?;
        if input.is_empty() || input.starts_with('}') {
            break;
        }
        read_or_stop(input, |input| {
            try_parse_statement(input, diagram, namespace)
        })?;
    }
    Ok(())
}

/// Lines a drawing has no use for: what a click on a class does, and the page's CSS.
const IGNORED: [&str; 4] = ["click", "callback", "link", "cssClass"];

fn try_parse_statement(
    input: &mut &str,
    diagram: &mut ClassDiagram,
    namespace: Option<&str>,
) -> ModalResult<bool> {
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

    // class apply (cssClass)
    if !peek_class_declaration(input)
        && let Some(applied) = attempt(input, |input| {
            keyword(input, "class")?;
            class_apply_body(input)
        })?
    {
        for id in &applied.ids {
            named_class(diagram, ClassNode::new(id), namespace)
                .css_classes
                .push(applied.class_name.clone());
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

    if attempt(input, |input| parse_namespace(input, diagram))?.is_some() {
        return Ok(true);
    }

    if let Some(note) = attempt(input, parse_note)? {
        diagram.notes.push(note);
        return Ok(true);
    }

    // annotation: <<interface>> ClassName
    if let Some((annotation, class)) = attempt(input, parse_annotation)? {
        named_class(diagram, class, namespace)
            .annotations
            .push(annotation);
        return Ok(true);
    }

    // class declaration: `class Name ...`
    if let Some(mut node) = attempt(input, parse_class_declaration)? {
        node.namespace = namespace.map(String::from);
        upsert_class(&mut diagram.classes, node);
        return Ok(true);
    }

    // relationship: A <|-- B : label
    if let Some((rel, ends)) = attempt(input, parse_relationship)? {
        for end in ends {
            named_class(diagram, end, namespace);
        }
        diagram.relationships.push(rel);
        return Ok(true);
    }

    // colon member: ClassName : member
    if let Some((class, member)) = attempt(input, parse_colon_member)? {
        let class = named_class(diagram, class, namespace);
        if member.is_method() {
            class.methods.push(member);
        } else {
            class.members.push(member);
        }
        return Ok(true);
    }

    if attempt(input, |input| ignored_line(input, &IGNORED))?.is_some() {
        return Ok(true);
    }

    // A class named alone on its line
    let class = class_ref(input)?;
    if !at_end(input) {
        return Ok(false);
    }
    named_class(diagram, class, namespace);
    Ok(true)
}

/// Peek: is this `class Name` (declaration) vs `class id1,id2 className` (apply)?
fn peek_class_declaration(input: &str) -> bool {
    let rest = input.strip_prefix("class ").unwrap_or("");
    let rest = rest.trim_start();
    // Declaration starts with identifier optionally followed by ~, [, {, <<, or newline
    // Apply starts with identifier(s) followed by a class name (no special chars)
    // Heuristic: if after first identifier there's ~, [, {, <<, newline, or EOF → declaration
    let end = rest
        .find(|c: char| !c.is_alphanumeric() && c != '_' && c != '-' && c != '`')
        .unwrap_or(rest.len());
    if end >= rest.len() {
        return true;
    }
    let next = rest[end..].trim_start();
    next.is_empty()
        || next.starts_with('~')
        || next.starts_with('[')
        || next.starts_with('{')
        || next.starts_with("<<")
        || next.starts_with('\n')
        || next.starts_with('\r')
        || next.starts_with(":::")
}

// ── Class declaration ──

fn parse_class_declaration(input: &mut &str) -> ModalResult<ClassNode> {
    keyword(input, "class")?;
    ws.parse_next(input)?;

    // Optional generic: ~T~ or ~KeyType, ValueType~
    let mut node = class_ref(input)?;

    // Optional label: ["Display Label"]
    skip_horizontal_ws(input);
    if input.starts_with("[\"") {
        "[\"".parse_next(input)?;
        let label = take_while(0.., |c: char| c != '"').parse_next(input)?;
        "\"]".parse_next(input)?;
        node.label = Some(label.to_string());
    }

    // Optional inline annotation: <<interface>>
    skip_horizontal_ws(input);
    if input.starts_with("<<") {
        "<<".parse_next(input)?;
        let ann = take_while(1.., |c: char| c != '>').parse_next(input)?;
        ">>".parse_next(input)?;
        node.annotations.push(ann.to_string());
    }

    // Optional :::cssClass
    skip_horizontal_ws(input);
    if let Some(class) = attempt(input, style_class)? {
        node.css_classes.push(class.to_string());
    }

    // Optional body block: { ... }
    skip_horizontal_ws(input);
    if input.starts_with('{') {
        '{'.parse_next(input)?;
        parse_class_body(input, &mut node)?;
    }

    Ok(node)
}

/// Read a class's members up to the `}` that closes it. Each ends at its line's end or at that `}`.
fn parse_class_body(input: &mut &str, node: &mut ClassNode) -> ModalResult<()> {
    let opened = *input;
    loop {
        skip.parse_next(input)?;
        if input.is_empty() {
            return unclosed(input, opened);
        }
        if opt('}').parse_next(input)?.is_some() {
            return Ok(());
        }
        read_or_stop(input, |input| parse_body_line(input, node))?;
    }
}

fn parse_body_line(input: &mut &str, node: &mut ClassNode) -> ModalResult<bool> {
    // Annotation inside body
    if input.starts_with("<<") {
        "<<".parse_next(input)?;
        let ann = take_while(1.., |c: char| c != '>').parse_next(input)?;
        ">>".parse_next(input)?;
        node.annotations.push(ann.to_string());
        return Ok(true);
    }

    let line = take_while(1.., |c: char| !"{}\r\n".contains(c)).parse_next(input)?;
    if input.starts_with('{') {
        return Ok(false);
    }

    // Separator lines: --, .., ==, __
    if is_separator_line(line) {
        return Ok(true);
    }

    let member = parse_member_string(line);
    if member.is_method() {
        node.methods.push(member);
    } else {
        node.members.push(member);
    }
    Ok(true)
}

fn is_separator_line(input: &str) -> bool {
    input.starts_with("--") && !input.starts_with("-->")
        || input.starts_with("..")
        || input.starts_with("==")
        || input.starts_with("__")
}

// ── Member parsing ──

/// Parse a member string like `+getName(id int) String` or `-count int`.
pub fn parse_member_string(raw: &str) -> ClassMember {
    let s = raw.trim();
    if s.is_empty() {
        return ClassMember::attribute("");
    }

    let mut chars = s.chars().peekable();

    // Visibility prefix
    let visibility = chars
        .peek()
        .and_then(|&c| Visibility::from_char(c))
        .unwrap_or(Visibility::None);
    if visibility != Visibility::None {
        chars.next();
    }

    let rest: String = chars.collect();
    let rest = rest.trim();

    // Classifier suffix
    let (rest, classifier) = if rest.ends_with('$') {
        (&rest[..rest.len() - 1], Classifier::Static)
    } else if rest.ends_with('*') {
        (&rest[..rest.len() - 1], Classifier::Abstract)
    } else {
        (rest, Classifier::None)
    };

    // Method: has parentheses
    if let Some(paren_start) = rest.find('(') {
        if let Some(paren_end) = rest[paren_start..].find(')') {
            let name = rest[..paren_start].trim().to_string();
            let params = rest[paren_start + 1..paren_start + paren_end]
                .trim()
                .to_string();
            let after = rest[paren_start + paren_end + 1..].trim();
            let return_type = if after.is_empty() {
                None
            } else {
                Some(after.to_string())
            };
            return ClassMember {
                name,
                visibility,
                classifier,
                return_type,
                parameters: Some(params),
            };
        }
    }

    // Attribute: may have type before or after name
    // Patterns: `type name`, `name`, `name type`
    // Mermaid convention: last word-like token is the name if there are spaces
    let name = rest.trim().to_string();
    ClassMember {
        name,
        visibility,
        classifier,
        return_type: None,
        parameters: None,
    }
}

// ── Colon member ──

fn parse_colon_member(input: &mut &str) -> ModalResult<(ClassNode, ClassMember)> {
    let class = class_ref(input)?;
    skip_horizontal_ws(input);
    ':'.parse_next(input)?;
    skip_horizontal_ws(input);
    let line = take_to_eol(input);
    if line.is_empty() {
        return Err(winnow::error::ErrMode::Backtrack(
            winnow::error::ContextError::new(),
        ));
    }
    let member = parse_member_string(line);
    Ok((class, member))
}

// ── Annotation ──

fn parse_annotation(input: &mut &str) -> ModalResult<(String, ClassNode)> {
    "<<".parse_next(input)?;
    let ann = take_while(1.., |c: char| c != '>').parse_next(input)?;
    ">>".parse_next(input)?;
    skip_horizontal_ws(input);
    Ok((ann.to_string(), class_ref(input)?))
}

// ── Namespace ──

fn parse_namespace(input: &mut &str, diagram: &mut ClassDiagram) -> ModalResult<()> {
    keyword(input, "namespace")?;
    ws.parse_next(input)?;
    let ns_id = take_while(1.., |c: char| {
        c.is_alphanumeric() || c == '_' || c == '-' || c == '.'
    })
    .parse_next(input)?;
    let ns_id = ns_id.to_string();
    skip.parse_next(input)?;
    '{'.parse_next(input)?;

    let class_count_before = diagram.classes.len();
    parse_statements(input, diagram, Some(&ns_id))?;
    skip.parse_next(input)?;
    opt('}').parse_next(input)?;

    // Collect class IDs that were added inside this namespace
    let class_ids: Vec<String> = diagram.classes[class_count_before..]
        .iter()
        .map(|c| c.id.clone())
        .collect();

    diagram.namespaces.push(Namespace {
        id: ns_id,
        parent: None,
        class_ids,
    });

    Ok(())
}

// ── Note ──

fn parse_note(input: &mut &str) -> ModalResult<ClassNote> {
    keyword(input, "note")?;
    ws.parse_next(input)?;

    let class_id = if input.starts_with("for ") {
        "for".parse_next(input)?;
        ws.parse_next(input)?;
        let id = class_identifier(input)?;
        skip_horizontal_ws(input);
        Some(id.to_string())
    } else {
        None
    };

    '"'.parse_next(input)?;
    let text = take_while(0.., |c: char| c != '"').parse_next(input)?;
    '"'.parse_next(input)?;

    Ok(ClassNote {
        text: text.to_string(),
        class_id,
    })
}

// ── Helpers ──

/// Parse a class's name: letters and digits of any script, `_` and `-`, or anything between
/// backticks.
pub(super) fn class_identifier<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    if input.starts_with('`') {
        return delimited('`', take_while(1.., |c: char| c != '`' && c != '\n'), '`')
            .parse_next(input);
    }
    id_of(input, |c| c.is_alphanumeric() || c == '_')
}

/// Parse a class where a statement names it: `Name` or `Name~Type~`.
pub(super) fn class_ref(input: &mut &str) -> ModalResult<ClassNode> {
    let mut node = ClassNode::new(class_identifier(input)?);
    if input.starts_with('~') {
        let generic = delimited('~', take_while(1.., |c: char| c != '~' && c != '\n'), '~')
            .parse_next(input)?;
        node.generic_type = Some(generic.to_string());
    }
    Ok(node)
}

pub(super) fn skip_horizontal_ws(input: &mut &str) {
    *input = input.trim_start_matches(|c: char| c == ' ' || c == '\t');
}

pub(super) fn take_to_eol<'i>(input: &mut &'i str) -> &'i str {
    let end = input.find('\n').unwrap_or(input.len());
    let line = &input[..end];
    *input = &input[end..];
    line.trim()
}

/// The class a statement names, made if the diagram does not hold it yet.
fn named_class<'d>(
    diagram: &'d mut ClassDiagram,
    class: ClassNode,
    namespace: Option<&str>,
) -> &'d mut ClassNode {
    let at = diagram.classes.iter().position(|c| c.id == class.id);
    let at = at.unwrap_or_else(|| {
        let mut node = ClassNode::new(&class.id);
        node.namespace = namespace.map(String::from);
        diagram.classes.push(node);
        diagram.classes.len() - 1
    });
    let held = &mut diagram.classes[at];
    if class.generic_type.is_some() {
        held.generic_type = class.generic_type;
    }
    held
}

fn upsert_class(classes: &mut Vec<ClassNode>, node: ClassNode) {
    if let Some(existing) = classes.iter_mut().find(|c| c.id == node.id) {
        if node.label.is_some() {
            existing.label = node.label;
        }
        if node.generic_type.is_some() {
            existing.generic_type = node.generic_type;
        }
        if !node.annotations.is_empty() {
            existing.annotations.extend(node.annotations);
        }
        if !node.css_classes.is_empty() {
            existing.css_classes.extend(node.css_classes);
        }
        if node.namespace.is_some() {
            existing.namespace = node.namespace;
        }
        existing.members.extend(node.members);
        existing.methods.extend(node.methods);
    } else {
        classes.push(node);
    }
}

#[cfg(test)]
#[path = "parser_tests.rs"]
mod parser_tests;
