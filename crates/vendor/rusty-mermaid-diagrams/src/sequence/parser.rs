use winnow::ascii::Caseless;
use winnow::combinator::{alt, opt};
use winnow::prelude::*;
use winnow::token::take_while;

use crate::common::error::{ParseError, ParseErrorKind};
use crate::common::tokens::{
    attempt, ignored_line, keyword, read_or_stop, rest_of_line, skip, unfit, ws,
};

use super::ir::*;

/// Parse a mermaid sequence diagram string into IR.
pub fn parse(input: &str) -> Result<SequenceDiagram, ParseError> {
    let mut rest = input;
    parse_sequence_diagram(&mut rest).map_err(|_| {
        let offset = input.len() - rest.len();
        ParseError::new(ParseErrorKind::UnexpectedToken, offset..offset, input)
    })
}

/// Shared state accumulated during parsing (participants, title, autonumber).
/// Items are returned from `parse_items` rather than accumulated here,
/// because different scopes (top-level vs fragment sections) own their items.
#[derive(Default)]
struct ParseContext {
    participants: Vec<Participant>,
    title: Option<String>,
    autonumber: Option<AutoNumber>,
}

fn parse_sequence_diagram(input: &mut &str) -> ModalResult<SequenceDiagram> {
    skip.parse_next(input)?;
    "sequenceDiagram".parse_next(input)?;

    let mut ctx = ParseContext::default();
    let items = parse_items(input, &mut ctx, &[])?;

    Ok(SequenceDiagram {
        title: ctx.title,
        participants: ctx.participants,
        items,
        autonumber: ctx.autonumber,
    })
}

// ── Body / item parsing ────────────────────────────────────

/// Parse items until EOF or a stop keyword is reached.
/// Stop keywords are NOT consumed — the caller handles them.
fn parse_items(
    input: &mut &str,
    ctx: &mut ParseContext,
    stop_keywords: &[&str],
) -> ModalResult<Vec<SequenceItem>> {
    let mut items = Vec::new();
    loop {
        skip.parse_next(input)?;
        if input.is_empty()
            || stop_keywords
                .iter()
                .any(|stop| at_block_keyword(input, stop))
        {
            return Ok(items);
        }
        read_or_stop(input, |input| try_parse_statement(input, ctx, &mut items))?;
    }
}

/// Whether a keyword that opens, divides or closes a block stands here, and not a participant of
/// its name sending a message.
fn at_block_keyword(input: &str, word: &str) -> bool {
    let mut rest = input;
    keyword(&mut rest, word).is_ok()
        && (rest.is_empty()
            || rest.starts_with(char::is_whitespace)
            || rest.starts_with([';', '%']))
        && !at_arrow(rest)
}

fn at_arrow(input: &str) -> bool {
    let mut rest = input.trim_start_matches([' ', '\t']);
    parse_arrow(&mut rest).is_ok()
}

/// Take a block's keyword and the label after it on its line.
fn block_keyword(input: &mut &str, word: &str) -> ModalResult<Option<String>> {
    if !at_block_keyword(input, word) {
        return unfit();
    }
    keyword(input, word)?;
    let label = rest_of_line(input);
    Ok((!label.is_empty()).then(|| label.to_string()))
}

/// Lines a drawing has no use for: a participant's end and the menu mermaid hangs on its box.
const IGNORED: [&str; 5] = ["destroy", "links", "link", "properties", "details"];

fn try_parse_statement(
    input: &mut &str,
    ctx: &mut ParseContext,
    items: &mut Vec<SequenceItem>,
) -> ModalResult<bool> {
    // A participant may be named as a keyword is
    let word_end = input
        .find(|c: char| !c.is_alphanumeric())
        .unwrap_or(input.len());
    if at_arrow(&input[word_end..]) {
        items.push(SequenceItem::Message(parse_message(
            input,
            &mut ctx.participants,
        )?));
        return Ok(true);
    }
    if let Some(title) = attempt(input, parse_title)? {
        ctx.title = Some(title);
        return Ok(true);
    }
    if let Some(numbered) = attempt(input, parse_autonumber)? {
        ctx.autonumber = numbered;
        return Ok(true);
    }
    if let Some(p) = attempt(input, parse_participant_decl)? {
        if !ctx.participants.iter().any(|existing| existing.id == p.id) {
            ctx.participants.push(p);
        }
        return Ok(true);
    }
    if let Some(activation) = attempt(input, parse_activation)? {
        items.push(SequenceItem::Activation(activation));
        return Ok(true);
    }
    if let Some(note) = attempt(input, parse_note)? {
        items.push(SequenceItem::Note(note));
        return Ok(true);
    }
    if let Some(fragment) = attempt(input, |input| parse_fragment(input, ctx))? {
        items.push(SequenceItem::Fragment(fragment));
        return Ok(true);
    }
    if let Some(grouped) = attempt(input, |input| parse_group(input, ctx))? {
        items.extend(grouped);
        return Ok(true);
    }
    if input.starts_with('#') {
        rest_of_line(input);
        return Ok(true);
    }
    if attempt(input, |input| ignored_line(input, &IGNORED))?.is_some() {
        return Ok(true);
    }
    items.push(SequenceItem::Message(parse_message(
        input,
        &mut ctx.participants,
    )?));
    Ok(true)
}

/// Parse a participant's name as mermaid reads one: spaces and letters of any script are of it, and
/// a run of `-` is too unless an arrow starts there.
fn actor<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    let mut end = 0;
    while let Some(c) = input[end..].chars().next() {
        let rest = &input[end..];
        if "+<>:,;\n\r".contains(c) || rest.starts_with("%%") || rest.starts_with("@{") {
            break;
        }
        if c != '-' {
            end += c.len_utf8();
            continue;
        }
        let after = rest.trim_start_matches('-');
        if after.trim_start().is_empty()
            || after.starts_with(|c: char| ">x)+<:,;".contains(c) || c.is_whitespace())
        {
            break;
        }
        end += rest.len() - after.len();
    }
    let name = input[..end].trim();
    if name.is_empty() {
        return unfit();
    }
    *input = &input[end..];
    Ok(name)
}

/// Parse `activate Name` or `deactivate Name`.
fn parse_activation(input: &mut &str) -> ModalResult<Activation> {
    let active = attempt(input, |input| keyword(input, "activate"))?.is_some();
    if !active {
        keyword(input, "deactivate")?;
    }
    Ok(Activation {
        actor: actor(input)?.to_string(),
        active,
    })
}

/// Parse `box Color Title ... end` or `rect rgb(…) ... end`: what they hold is drawn, the box
/// behind it is not.
fn parse_group(input: &mut &str, ctx: &mut ParseContext) -> ModalResult<Vec<SequenceItem>> {
    if attempt(input, |input| block_keyword(input, "box"))?.is_none() {
        block_keyword(input, "rect")?;
    }
    let items = parse_items(input, ctx, &["end"])?;
    attempt(input, |input| keyword(input, "end"))?;
    Ok(items)
}

// ── Title ──────────────────────────────────────────────────

fn parse_title(input: &mut &str) -> ModalResult<String> {
    keyword(input, "title")?;
    ws.parse_next(input)?;
    opt(':').parse_next(input)?;
    ws.parse_next(input)?;
    let text = take_while(1.., |c: char| c != '\n' && c != '\r').parse_next(input)?;
    Ok(text.trim().to_string())
}

// ── Autonumber ─────────────────────────────────────────────

fn parse_autonumber(input: &mut &str) -> ModalResult<Option<AutoNumber>> {
    keyword(input, "autonumber")?;
    ws.parse_next(input)?;

    // "autonumber off" disables numbering
    if attempt(input, |input| keyword(input, "off"))?.is_some() {
        return Ok(None);
    }

    let start_str: &str = take_while(0.., |c: char| c.is_ascii_digit()).parse_next(input)?;
    let start = if start_str.is_empty() {
        1
    } else {
        start_str.parse::<u32>().or_else(|_| unfit())?
    };

    ws.parse_next(input)?;

    let step_str: &str = take_while(0.., |c: char| c.is_ascii_digit()).parse_next(input)?;
    let step = if step_str.is_empty() {
        1
    } else {
        step_str.parse::<u32>().or_else(|_| unfit())?
    };

    Ok(Some(AutoNumber { start, step }))
}

// ── Participant / Actor ────────────────────────────────────

/// Parse `participant Name`, `actor Name as Label` or either after `create`. The settings in
/// `participant Name@{ … }` are read past.
fn parse_participant_decl(input: &mut &str) -> ModalResult<Participant> {
    if attempt(input, |input| keyword(input, "create"))?.is_some() {
        ws.parse_next(input)?;
    }
    let kind = if attempt(input, |input| keyword(input, "participant"))?.is_some() {
        ParticipantKind::Box
    } else {
        keyword(input, "actor")?;
        ParticipantKind::Actor
    };

    let id = participant_id(input)?.to_string();
    if input.starts_with("@{") {
        (take_while(1.., |c: char| c != '}'), '}').parse_next(input)?;
    }
    let label = parse_as_label(input)?.unwrap_or_else(|| id.clone());

    Ok(Participant { id, label, kind })
}

/// Parse a declared participant's name: up to ` as `, its settings or the end of its line.
fn participant_id<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    let mut end = input.len();
    for (at, c) in input.char_indices() {
        let rest = &input[at..];
        let names_label = c.is_whitespace() && {
            let mut after = rest.trim_start();
            keyword(&mut after, "as").is_ok() && after.starts_with(char::is_whitespace)
        };
        if "<>:,;#\n\r".contains(c)
            || names_label
            || rest.starts_with("%%")
            || rest.starts_with("@{")
        {
            end = at;
            break;
        }
    }
    let name = input[..end].trim();
    if name.is_empty() {
        return unfit();
    }
    *input = &input[end..];
    Ok(name)
}

/// Parse optional `as Label` or `as "Quoted Label"`.
fn parse_as_label(input: &mut &str) -> ModalResult<Option<String>> {
    ws.parse_next(input)?;
    if attempt(input, |input| keyword(input, "as"))?.is_none() {
        return Ok(None);
    }
    ws.parse_next(input)?;

    if input.starts_with('"') {
        *input = &input[1..];
        let label = take_while(0.., |c: char| c != '"').parse_next(input)?;
        '"'.parse_next(input)?;
        Ok(Some(label.to_string()))
    } else {
        let label = take_while(1.., |c: char| c != '\n' && c != '\r').parse_next(input)?;
        Ok(Some(label.trim().to_string()))
    }
}

// ── Note ───────────────────────────────────────────────────

fn parse_note(input: &mut &str) -> ModalResult<Note> {
    keyword(input, "note")?;
    ws.parse_next(input)?;

    let position = if attempt(input, |input| Caseless("left of").parse_next(input))?.is_some() {
        NotePosition::LeftOf(actor(input)?.to_string())
    } else if attempt(input, |input| Caseless("right of").parse_next(input))?.is_some() {
        NotePosition::RightOf(actor(input)?.to_string())
    } else {
        keyword(input, "over")?;
        let mut actors = vec![actor(input)?.to_string()];
        while attempt(input, |input| ','.parse_next(input))?.is_some() {
            actors.push(actor(input)?.to_string());
        }
        NotePosition::Over(actors)
    };

    ws.parse_next(input)?;
    ':'.parse_next(input)?;
    ws.parse_next(input)?;
    let text = take_while(1.., |c: char| c != '\n' && c != '\r').parse_next(input)?;

    Ok(Note {
        position,
        text: text.trim().to_string(),
    })
}

// ── Fragment ───────────────────────────────────────────────

/// Every block mermaid draws a frame around, `par_over` as the `par` it is drawn like.
const FRAGMENTS: [(&str, FragmentKind); 7] = [
    ("loop", FragmentKind::Loop),
    ("critical", FragmentKind::Critical),
    ("break", FragmentKind::Break),
    ("alt", FragmentKind::Alt),
    ("opt", FragmentKind::Opt),
    ("par", FragmentKind::Par),
    ("par_over", FragmentKind::Par),
];

fn parse_fragment(input: &mut &str, ctx: &mut ParseContext) -> ModalResult<Fragment> {
    let Some((word, kind)) = FRAGMENTS
        .into_iter()
        .find(|(word, _)| at_block_keyword(input, word))
    else {
        return unfit();
    };
    let label = block_keyword(input, word)?;

    // Determine section divider keyword
    let divider = match kind {
        FragmentKind::Alt => Some("else"),
        FragmentKind::Par => Some("and"),
        FragmentKind::Critical => Some("option"),
        _ => None,
    };

    // Stop keywords for inner sections
    let inner_stop: Vec<&str> = match divider {
        Some(d) => vec!["end", d],
        None => vec!["end"],
    };

    let mut frag = Fragment::new(kind);
    frag.label = label.clone();

    // First section
    let section_items = parse_items(input, ctx, &inner_stop)?;
    let mut first_section = FragmentSection::new();
    first_section.label = label;
    first_section.items = section_items;
    frag.sections.push(first_section);

    // Additional sections (else/and/option)
    if let Some(d) = divider {
        while let Some(section_label) = attempt(input, |input| block_keyword(input, d))? {
            let section_items = parse_items(input, ctx, &inner_stop)?;
            let mut section = FragmentSection::new();
            section.label = section_label;
            section.items = section_items;
            frag.sections.push(section);
        }
    }

    // Consume "end"
    attempt(input, |input| keyword(input, "end"))?;

    Ok(frag)
}

// ── Message ────────────────────────────────────────────────

fn parse_message(input: &mut &str, participants: &mut Vec<Participant>) -> ModalResult<Message> {
    let from = actor(input)?;
    let from_str = from.to_string();

    ws.parse_next(input)?;
    let arrow = parse_arrow(input)?;

    // Optional activation suffix: + activates target, - deactivates source
    let (activate, deactivate) = match input.chars().next() {
        Some('+') => {
            *input = &input[1..];
            (true, false)
        }
        Some('-') => {
            *input = &input[1..];
            (false, true)
        }
        _ => (false, false),
    };

    ws.parse_next(input)?;
    let to = actor(input)?;
    let to_str = to.to_string();

    ensure_participant(participants, &from_str);
    ensure_participant(participants, &to_str);

    // Optional `: label`
    ws.parse_next(input)?;
    let label = if input.starts_with(':') {
        *input = &input[1..];
        ws.parse_next(input)?;
        let text = take_while(0.., |c: char| c != '\n' && c != '\r').parse_next(input)?;
        let text = text.trim();
        if text.is_empty() {
            None
        } else {
            Some(text.to_string())
        }
    } else {
        None
    };

    Ok(Message {
        from: from_str,
        to: to_str,
        label,
        arrow,
        activate,
        deactivate,
    })
}

fn ensure_participant(participants: &mut Vec<Participant>, id: &str) {
    if !participants.iter().any(|p| p.id == id) {
        participants.push(Participant::new(id, id));
    }
}

/// Parse a sequence diagram arrow. Longest match first to avoid prefix ambiguity.
fn parse_arrow(input: &mut &str) -> ModalResult<ArrowStyle> {
    alt((
        "<<-->>".value(ArrowStyle {
            line: LineStyle::Dotted,
            head: ArrowHead::Both,
        }),
        "<<->>".value(ArrowStyle {
            line: LineStyle::Solid,
            head: ArrowHead::Both,
        }),
        "-->>".value(ArrowStyle::DOTTED_FILLED),
        "--x".value(ArrowStyle::DOTTED_CROSS),
        "--)".value(ArrowStyle {
            line: LineStyle::Dotted,
            head: ArrowHead::None,
        }),
        "-->".value(ArrowStyle::DOTTED_OPEN),
        "->>".value(ArrowStyle::SOLID_FILLED),
        "-x".value(ArrowStyle::SOLID_CROSS),
        "-)".value(ArrowStyle {
            line: LineStyle::Solid,
            head: ArrowHead::None,
        }),
        "->".value(ArrowStyle::SOLID_OPEN),
    ))
    .parse_next(input)
}

#[cfg(test)]
#[path = "parser_tests.rs"]
mod parser_tests;
