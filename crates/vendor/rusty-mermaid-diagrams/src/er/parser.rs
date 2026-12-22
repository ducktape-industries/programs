use winnow::combinator::{delimited, opt};
use winnow::prelude::*;
use winnow::token::take_while;

use rusty_mermaid_core::Direction;

use crate::common::error::{ParseError, ParseErrorKind};
use crate::common::styling::{class_apply_body, class_def_body, style_stmt_body};
use crate::common::tokens::{
    at_end, attempt, direction, ignored_line, keyword, quoted_string, read_or_stop, rest_of_line,
    skip, style_class, unclosed, unfit, ws,
};

use super::ir::*;

/// Parse a mermaid ER diagram string into IR.
pub fn parse(input: &str) -> Result<ErDiagram, ParseError> {
    let mut rest = input;
    parse_er_diagram(&mut rest).map_err(|_| {
        let offset = input.len() - rest.len();
        ParseError::new(ParseErrorKind::UnexpectedToken, offset..offset, input)
    })
}

fn parse_er_diagram(input: &mut &str) -> ModalResult<ErDiagram> {
    skip.parse_next(input)?;
    "erDiagram".parse_next(input)?;
    skip.parse_next(input)?;

    let mut diagram = ErDiagram::new(Direction::TB);
    parse_statements(input, &mut diagram)?;
    Ok(diagram)
}

fn parse_statements(input: &mut &str, diagram: &mut ErDiagram) -> ModalResult<()> {
    loop {
        skip.parse_next(input)?;
        if input.is_empty() {
            break;
        }
        read_or_stop(input, |input| try_parse_statement(input, diagram))?;
    }
    Ok(())
}

fn try_parse_statement(input: &mut &str, diagram: &mut ErDiagram) -> ModalResult<bool> {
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
        for id in applied.ids {
            let mut entity = Entity::new(id);
            entity.css_classes.push(applied.class_name.clone());
            upsert_entity(&mut diagram.entities, entity);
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

    // Relationship first (entity CARD -- CARD entity : label)
    if let Some((rel, ends)) = attempt(input, parse_relationship)? {
        for end in ends {
            upsert_entity(&mut diagram.entities, end);
        }
        diagram.relationships.push(rel);
        return Ok(true);
    }

    if let Some(entity) = attempt(input, parse_entity)? {
        upsert_entity(&mut diagram.entities, entity);
        return Ok(true);
    }

    Ok(attempt(input, |input| ignored_line(input, &["title"]))?.is_some())
}

// ── Entity block ──

/// Parse `ENTITY`, `ENTITY[Display Name]` or `ENTITY:::class`, with or without its attributes in
/// `{ … }`.
fn parse_entity(input: &mut &str) -> ModalResult<Entity> {
    let mut entity = Entity::new(entity_identifier(input)?);

    skip_horizontal_ws(input);
    if input.starts_with('[') {
        *input = &input[1..];
        let alias = take_while(0.., |c: char| c != ']').parse_next(input)?;
        ']'.parse_next(input)?;
        entity.alias = Some(strip_quotes(alias));
    }

    skip_horizontal_ws(input);
    if let Some(class) = attempt(input, style_class)? {
        entity.css_classes.push(class.to_string());
    }

    skip_horizontal_ws(input);
    if !input.starts_with('{') {
        return if at_end(input) { Ok(entity) } else { unfit() };
    }
    *input = &input[1..];

    let opened = *input;

    // Attributes, each on its own line or several on one
    loop {
        skip.parse_next(input)?;
        if input.is_empty() {
            return unclosed(input, opened);
        }
        if opt('}').parse_next(input)?.is_some() {
            return Ok(entity);
        }
        read_or_stop(input, |input| {
            entity.attributes.push(parse_attribute(input)?);
            while !at_end(input) {
                let next = parse_attribute(input)?;
                if next.name.is_empty() {
                    return Ok(false);
                }
                entity.attributes.push(next);
            }
            Ok(true)
        })?;
    }
}

/// Parse `type name PK, FK "comment"`: all but the type may be left out.
fn parse_attribute(input: &mut &str) -> ModalResult<Attribute> {
    skip_horizontal_ws(input);
    let attr_type = attribute_word(input)?.to_string();
    skip_horizontal_ws(input);
    let name = if at_end(input) {
        ""
    } else {
        attempt(input, attribute_word)?.unwrap_or_default()
    };

    let mut keys = Vec::new();
    skip_horizontal_ws(input);
    while let Some(key) = attempt(input, parse_key)? {
        keys.push(key);
        skip_horizontal_ws(input);
        if opt(',').parse_next(input)?.is_none() {
            break;
        }
        skip_horizontal_ws(input);
        if attempt(&mut { *input }, parse_key)?.is_none() {
            return unfit();
        }
    }

    let comment = if input.starts_with('"') {
        Some(quoted_string(input)?.to_string())
    } else {
        None
    };
    Ok(Attribute {
        attr_type,
        name: name.to_string(),
        keys,
        comment,
    })
}

fn attribute_word<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    take_while(1.., |c: char| !c.is_whitespace() && !"{}\"".contains(c)).parse_next(input)
}

fn parse_key(input: &mut &str) -> ModalResult<KeyType> {
    for (word, key) in [
        ("PK", KeyType::PrimaryKey),
        ("FK", KeyType::ForeignKey),
        ("UK", KeyType::UniqueKey),
    ] {
        if attempt(input, |input| keyword(input, word))?.is_some() {
            return Ok(key);
        }
    }
    unfit()
}

// ── Relationship ──

/// The entity at one end of a relationship: `ENTITY` or `ENTITY:::class`.
fn parse_end(input: &mut &str) -> ModalResult<Entity> {
    let mut entity = Entity::new(entity_identifier(input)?);
    if let Some(class) = attempt(input, style_class)? {
        entity.css_classes.push(class.to_string());
    }
    Ok(entity)
}

fn parse_relationship(input: &mut &str) -> ModalResult<(ErRelation, [Entity; 2])> {
    let entity_a = parse_end(input)?;
    skip_horizontal_ws(input);

    let cardinality_a = parse_cardinality_left(input)?;
    let identification = parse_identification(input)?;
    let cardinality_b = parse_cardinality_right(input)?;

    skip_horizontal_ws(input);
    let entity_b = parse_end(input)?;

    // Optional label after colon
    skip_horizontal_ws(input);
    let label = if input.starts_with(':') {
        *input = &input[1..];
        skip_horizontal_ws(input);
        let text = rest_of_line(input);
        if text.is_empty() {
            None
        } else {
            Some(strip_quotes(text))
        }
    } else {
        None
    };

    let relation = ErRelation {
        entity_a: entity_a.id.clone(),
        entity_b: entity_b.id.clone(),
        cardinality_a,
        cardinality_b,
        identification,
        label,
    };
    Ok((relation, [entity_a, entity_b]))
}

fn parse_cardinality_left(input: &mut &str) -> ModalResult<Cardinality> {
    // Text aliases (must check before symbols)
    if let Some(card) = try_text_cardinality(input) {
        return Ok(card);
    }
    // Symbol syntax (left side): }|, }o, ||, |o, o|
    if input.starts_with("}|") {
        *input = &input[2..];
        Ok(Cardinality::OneOrMore)
    } else if input.starts_with("}o") {
        *input = &input[2..];
        Ok(Cardinality::ZeroOrMore)
    } else if input.starts_with("||") {
        *input = &input[2..];
        Ok(Cardinality::ExactlyOne)
    } else if input.starts_with("|o") || input.starts_with("o|") {
        *input = &input[2..];
        Ok(Cardinality::ZeroOrOne)
    } else {
        Err(winnow::error::ErrMode::Backtrack(
            winnow::error::ContextError::new(),
        ))
    }
}

fn parse_cardinality_right(input: &mut &str) -> ModalResult<Cardinality> {
    // Text aliases
    if let Some(card) = try_text_cardinality(input) {
        return Ok(card);
    }
    // Symbol syntax (right side): |{, o{, ||, o|
    if input.starts_with("|{") {
        *input = &input[2..];
        Ok(Cardinality::OneOrMore)
    } else if input.starts_with("o{") {
        *input = &input[2..];
        Ok(Cardinality::ZeroOrMore)
    } else if input.starts_with("||") {
        *input = &input[2..];
        Ok(Cardinality::ExactlyOne)
    } else if input.starts_with("o|") {
        *input = &input[2..];
        Ok(Cardinality::ZeroOrOne)
    } else {
        Err(winnow::error::ErrMode::Backtrack(
            winnow::error::ContextError::new(),
        ))
    }
}

fn try_text_cardinality(input: &mut &str) -> Option<Cardinality> {
    let trimmed = input.trim_start();
    for (prefix, card) in [
        ("one or zero", Cardinality::ZeroOrOne),
        ("zero or one", Cardinality::ZeroOrOne),
        ("one or more", Cardinality::OneOrMore),
        ("one or many", Cardinality::OneOrMore),
        ("zero or more", Cardinality::ZeroOrMore),
        ("zero or many", Cardinality::ZeroOrMore),
        ("only one", Cardinality::ExactlyOne),
        ("many(1)", Cardinality::OneOrMore),
        ("many(0)", Cardinality::ZeroOrMore),
        ("many", Cardinality::ZeroOrMore),
        ("one", Cardinality::ExactlyOne),
        ("1+", Cardinality::OneOrMore),
        ("0+", Cardinality::ZeroOrMore),
        ("1", Cardinality::ExactlyOne),
    ] {
        if trimmed.starts_with(prefix) {
            let after = &trimmed[prefix.len()..];
            if after.is_empty()
                || after.starts_with(|c: char| c == ' ' || c == '\t' || c == '-' || c == '.')
            {
                let consumed = input.len() - trimmed.len() + prefix.len();
                *input = &input[consumed..];
                return Some(card);
            }
        }
    }
    None
}

fn parse_identification(input: &mut &str) -> ModalResult<Identification> {
    // Text aliases
    let trimmed = input.trim_start();
    if trimmed.starts_with("optionally to") {
        let consumed = input.len() - trimmed.len() + "optionally to".len();
        *input = &input[consumed..];
        return Ok(Identification::NonIdentifying);
    }
    if trimmed.starts_with("to") {
        let consumed = input.len() - trimmed.len() + "to".len();
        *input = &input[consumed..];
        return Ok(Identification::Identifying);
    }
    // Symbol syntax
    if input.starts_with("--") {
        *input = &input[2..];
        Ok(Identification::Identifying)
    } else if input.starts_with("..") || input.starts_with(".-") || input.starts_with("-.") {
        *input = &input[2..];
        Ok(Identification::NonIdentifying)
    } else {
        Err(winnow::error::ErrMode::Backtrack(
            winnow::error::ContextError::new(),
        ))
    }
}

// ── Helpers ──

/// Parse an entity's name as mermaid reads one: word characters, `-`, `*` and any letter past
/// ASCII, or anything between quotes.
fn entity_identifier<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    if input.starts_with('"') {
        return delimited('"', take_while(1.., |c: char| c != '"' && c != '\n'), '"')
            .parse_next(input);
    }
    take_while(1.., |c: char| {
        c.is_ascii_alphanumeric() || "_-*".contains(c) || (!c.is_ascii() && !c.is_whitespace())
    })
    .parse_next(input)
}

fn skip_horizontal_ws(input: &mut &str) {
    *input = input.trim_start_matches(|c: char| c == ' ' || c == '\t');
}

fn strip_quotes(s: &str) -> String {
    s.trim_matches('"').to_string()
}

fn upsert_entity(entities: &mut Vec<Entity>, entity: Entity) {
    if let Some(existing) = entities.iter_mut().find(|e| e.id == entity.id) {
        if entity.alias.is_some() {
            existing.alias = entity.alias;
        }
        if !entity.css_classes.is_empty() {
            existing.css_classes.extend(entity.css_classes);
        }
        existing.attributes.extend(entity.attributes);
    } else {
        entities.push(entity);
    }
}

#[cfg(test)]
#[path = "parser_tests.rs"]
mod parser_tests;
