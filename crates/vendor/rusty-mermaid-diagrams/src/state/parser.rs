use winnow::ascii::Caseless;
use winnow::combinator::alt;
use winnow::prelude::*;
use winnow::token::take_while;

use rusty_mermaid_core::Direction;

use crate::common::error::{ParseError, ParseErrorKind};
use crate::common::styling::{ClassDef, class_apply_body, class_def_body, style_stmt_body};
use crate::common::tokens::{
    attempt, direction, ignored_line, keyword, quoted_string, read_or_stop, rest_of_line, skip,
    style_class, unescape_unicode, ws,
};

use super::ir::*;

/// Accumulates parsed statements during recursive descent.
struct ParseCtx {
    states: Vec<StateNode>,
    transitions: Vec<StateTransition>,
    notes: Vec<StateNote>,
    class_defs: Vec<ClassDef>,
    style_stmts: Vec<StateStyleStmt>,
    direction: Direction,
}

/// Parse a mermaid state diagram string into IR.
pub fn parse(input: &str) -> Result<StateDiagram, ParseError> {
    let mut rest = input;
    parse_state_diagram(&mut rest).map_err(|_| {
        let offset = input.len() - rest.len();
        ParseError::new(ParseErrorKind::UnexpectedToken, offset..offset, input)
    })
}

fn parse_state_diagram(input: &mut &str) -> ModalResult<StateDiagram> {
    skip.parse_next(input)?;
    header.parse_next(input)?;
    skip.parse_next(input)?;

    let mut ctx = ParseCtx {
        states: Vec::new(),
        transitions: Vec::new(),
        notes: Vec::new(),
        class_defs: Vec::new(),
        style_stmts: Vec::new(),
        direction: Direction::TB,
    };
    loop {
        skip.parse_next(input)?;
        if input.is_empty() {
            break;
        }
        read_or_stop(input, |input| try_parse_statement(input, &mut ctx, true))?;
    }

    Ok(StateDiagram {
        states: ctx.states,
        transitions: ctx.transitions,
        notes: ctx.notes,
        class_defs: ctx.class_defs,
        style_stmts: ctx.style_stmts,
        direction: ctx.direction,
    })
}

fn header(input: &mut &str) -> ModalResult<()> {
    alt(("stateDiagram-v2".void(), "stateDiagram".void())).parse_next(input)
}

/// Lines a drawing has no use for: they name clicks, the page's size and what mermaid itself hides.
const IGNORED: [&str; 3] = ["click", "scale", "hide empty description"];

/// Try to parse a single statement. Returns true if something was parsed.
fn try_parse_statement(
    input: &mut &str,
    ctx: &mut ParseCtx,
    update_direction: bool,
) -> ModalResult<bool> {
    if let Some(defs) = attempt(input, |input| {
        keyword(input, "classDef")?;
        class_def_body(input)
    })? {
        ctx.class_defs.extend(defs);
        return Ok(true);
    }

    if let Some(style) = attempt(input, |input| {
        keyword(input, "style")?;
        style_stmt_body(input)
    })? {
        ctx.style_stmts.push(style);
        return Ok(true);
    }

    if let Some(applied) = attempt(input, |input| {
        keyword(input, "class")?;
        class_apply_body(input)
    })? {
        for id in &applied.ids {
            if let Some(s) = ctx.states.iter_mut().find(|s| s.id == *id) {
                s.classes.push(applied.class_name.clone());
            }
        }
        return Ok(true);
    }

    if let Some(dir) = attempt(input, parse_direction_stmt)? {
        if update_direction {
            ctx.direction = dir;
        }
        return Ok(true);
    }

    if let Some(note) = attempt(input, parse_note)? {
        ctx.notes.push(note);
        return Ok(true);
    }

    if let Some(node) = attempt(input, |input| parse_composite_state(input, ctx))? {
        upsert_state_full(&mut ctx.states, node);
        return Ok(true);
    }

    if let Some(node) = attempt(input, parse_state_decl)? {
        match node.kind {
            StateKind::Normal => upsert_state(&mut ctx.states, node),
            _ => upsert_state_full(&mut ctx.states, node),
        }
        return Ok(true);
    }

    if let Some((trans, ends)) = attempt(input, parse_transition)? {
        for end in ends {
            upsert_state(&mut ctx.states, end);
        }
        ctx.transitions.push(trans);
        return Ok(true);
    }

    if let Some(node) = attempt(input, parse_state_label)? {
        upsert_state(&mut ctx.states, node);
        return Ok(true);
    }

    if input.starts_with('#') {
        rest_of_line(input);
        return Ok(true);
    }
    if attempt(input, |input| ignored_line(input, &IGNORED))?.is_some()
        || attempt(input, parse_floating_note)?.is_some()
    {
        return Ok(true);
    }

    // A state named alone: mermaid reads several on one line too
    let node = state_ref(input)?;
    upsert_state(&mut ctx.states, node);
    Ok(true)
}

/// Replace an existing placeholder state with a fully-defined one (composite, stereotype),
/// or insert if new. This upgrades auto-created Normal states from transitions, and keeps the
/// label `state "Label" as Name` gave it before `state Name {` opened it.
fn upsert_state_full(states: &mut Vec<StateNode>, node: StateNode) {
    if let Some(existing) = states.iter_mut().find(|s| s.id == node.id) {
        let label = node.label.or_else(|| existing.label.take());
        let mut classes = std::mem::take(&mut existing.classes);
        classes.extend(node.classes);
        *existing = StateNode {
            id: node.id,
            label,
            kind: node.kind,
            classes,
        };
    } else {
        states.push(node);
    }
}

/// Insert or update a state (e.g., when a label is assigned after first reference). The `[*]`
/// pseudo-states need no node.
fn upsert_state(states: &mut Vec<StateNode>, node: StateNode) {
    if node.id == "[*]" {
        return;
    }
    if let Some(existing) = states.iter_mut().find(|s| s.id == node.id) {
        if node.label.is_some() {
            existing.label = node.label;
        }
        existing.classes.extend(node.classes);
    } else {
        states.push(node);
    }
}

/// Parse a state ID, as mermaid reads one: any run of letters but the ones that start another
/// token. `[*]` is one too.
fn state_id<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    take_while(1.., |c: char| {
        !c.is_whitespace() && !":-{};<>\"".contains(c)
    })
    .parse_next(input)
}

/// Parse a state's name where it stands in a statement: `Name` or `Name:::class`.
fn state_ref(input: &mut &str) -> ModalResult<StateNode> {
    let mut node = StateNode::new(state_id(input)?, StateKind::Normal);
    if let Some(class) = attempt(input, style_class)? {
        node.classes.push(class.to_string());
    }
    Ok(node)
}

/// Parse `direction LR` / `direction TB` etc.
fn parse_direction_stmt(input: &mut &str) -> ModalResult<Direction> {
    keyword(input, "direction")?;
    ws.parse_next(input)?;
    direction(input)
}

/// Parse `note "text" as Name`, a note mermaid reads and draws nowhere.
fn parse_floating_note(input: &mut &str) -> ModalResult<()> {
    keyword(input, "note")?;
    (ws, quoted_string, ws, "as", ws, state_id)
        .void()
        .parse_next(input)
}

/// Parse `note right of StateId : text` or `note left of StateId : text`.
/// Also handles multi-line notes: `note right of StateId\n  text\nend note`.
fn parse_note(input: &mut &str) -> ModalResult<StateNote> {
    keyword(input, "note")?;
    ws.parse_next(input)?;
    let position = alt((
        Caseless("right").value(NotePosition::Right),
        Caseless("left").value(NotePosition::Left),
    ))
    .parse_next(input)?;
    ws.parse_next(input)?;
    Caseless("of").parse_next(input)?;
    ws.parse_next(input)?;
    let state_id = state_id.parse_next(input)?;
    ws.parse_next(input)?;

    // Inline note: `: text`
    // Multi-line note: newline ... end note
    let text = if attempt(input, |input| ":".parse_next(input))?.is_some() {
        rest_of_line(input).to_string()
    } else {
        // Multi-line: consume until "end note"
        parse_multiline_note_body(input)?
    };

    Ok(StateNote {
        position,
        state_id: state_id.to_string(),
        text,
    })
}

fn parse_multiline_note_body(input: &mut &str) -> ModalResult<String> {
    let mut lines = Vec::new();
    loop {
        // Skip to next line
        take_while(0.., |c: char| {
            c == '\n' || c == '\r' || c == ' ' || c == '\t'
        })
        .parse_next(input)?;
        if input.starts_with("end note") {
            "end note".parse_next(input)?;
            break;
        }
        if input.is_empty() {
            break;
        }
        let line = take_while(1.., |c: char| c != '\n' && c != '\r').parse_next(input)?;
        lines.push(line.trim());
    }
    Ok(lines.join("\n"))
}

/// Parse `state "Label" as Name` or `state Name`, the start of every declaration.
fn parse_state_head(input: &mut &str) -> ModalResult<StateNode> {
    keyword(input, "state")?;
    ws.parse_next(input)?;
    let label = if input.starts_with('"') {
        let label = quoted_string(input)?;
        ws.parse_next(input)?;
        keyword(input, "as")?;
        ws.parse_next(input)?;
        Some(unescape_unicode(label))
    } else {
        None
    };
    let node = state_ref(input)?;
    Ok(StateNode { label, ..node })
}

/// Parse `state "Label" as Name {` or `state Name {`.
fn parse_composite_state(input: &mut &str, outer_ctx: &mut ParseCtx) -> ModalResult<StateNode> {
    let head = parse_state_head(input)?;
    ws.parse_next(input)?;
    '{'.parse_next(input)?;

    // Child context shares class_defs/style_stmts with outer, but has own states/transitions
    let mut inner_ctx = ParseCtx {
        states: Vec::new(),
        transitions: Vec::new(),
        notes: Vec::new(),
        class_defs: std::mem::take(&mut outer_ctx.class_defs),
        style_stmts: std::mem::take(&mut outer_ctx.style_stmts),
        direction: Direction::TB,
    };

    let mut regions: Vec<ConcurrentRegion> = Vec::new();
    let mut region_children: Vec<StateNode> = Vec::new();
    let mut region_trans: Vec<StateTransition> = Vec::new();
    let mut has_divider = false;
    let mut composite_direction = None;

    loop {
        skip.parse_next(input)?;
        if input.is_empty() {
            break;
        }
        if attempt(input, |input| '}'.parse_next(input))?.is_some() {
            break;
        }

        if input.starts_with("--") && !input.starts_with("-->") {
            "--".parse_next(input)?;
            take_while(0.., |c: char| c == '-').parse_next(input)?;
            regions.push(ConcurrentRegion {
                children: std::mem::take(&mut region_children),
                transitions: std::mem::take(&mut region_trans),
            });
            has_divider = true;
            continue;
        }

        if let Some(dir) = attempt(input, parse_direction_stmt)? {
            composite_direction = Some(dir);
            continue;
        }

        // Parse into region buffers via inner ctx
        inner_ctx.states = std::mem::take(&mut region_children);
        inner_ctx.transitions = std::mem::take(&mut region_trans);
        read_or_stop(input, |input| {
            try_parse_statement(input, &mut inner_ctx, false)
        })?;
        region_children = std::mem::take(&mut inner_ctx.states);
        region_trans = std::mem::take(&mut inner_ctx.transitions);
    }

    // Restore shared collections to outer ctx
    outer_ctx.class_defs = std::mem::take(&mut inner_ctx.class_defs);
    outer_ctx.style_stmts = std::mem::take(&mut inner_ctx.style_stmts);

    let (children, trans, notes);
    if has_divider {
        regions.push(ConcurrentRegion {
            children: std::mem::take(&mut region_children),
            transitions: std::mem::take(&mut region_trans),
        });
        let mut c = Vec::new();
        let mut t = Vec::new();
        for r in &regions {
            c.extend(r.children.clone());
            t.extend(r.transitions.clone());
        }
        children = c;
        trans = t;
        notes = inner_ctx.notes;
    } else {
        children = region_children;
        trans = region_trans;
        notes = inner_ctx.notes;
    }

    Ok(StateNode {
        kind: StateKind::Composite {
            direction: composite_direction,
            children,
            transitions: trans,
            notes,
            regions,
        },
        ..head
    })
}

/// Parse `state Name`, `state "Label" as Name`, `state Name : description`, or a declaration with
/// a stereotype: `state Name <<fork>>`, `state Name [[fork]]`.
fn parse_state_decl(input: &mut &str) -> ModalResult<StateNode> {
    let mut node = parse_state_head(input)?;
    ws.parse_next(input)?;

    if let Some(kind) = attempt(input, |input| {
        alt((
            alt(("<<fork>>", "[[fork]]")).value(StateKind::Fork),
            alt(("<<join>>", "[[join]]")).value(StateKind::Join),
            alt(("<<choice>>", "[[choice]]")).value(StateKind::Choice),
            "<<history>>".value(StateKind::History),
        ))
        .parse_next(input)
    })? {
        node.kind = kind;
    } else if let Some(label) = attempt(input, parse_description)? {
        node.label = Some(label);
    }
    Ok(node)
}

/// Parse `Name : description`.
fn parse_state_label(input: &mut &str) -> ModalResult<StateNode> {
    let node = state_ref(input)?;
    let label = parse_description(input)?;
    Ok(node.with_label(label))
}

/// Parse `A --> B` or `A --> B : label`, and the two states it names.
fn parse_transition(input: &mut &str) -> ModalResult<(StateTransition, [StateNode; 2])> {
    let src = state_ref(input)?;
    ws.parse_next(input)?;
    "-->".parse_next(input)?;
    ws.parse_next(input)?;
    let dst = state_ref(input)?;
    let label = attempt(input, parse_description)?;

    let transition = StateTransition {
        src: src.id.clone(),
        dst: dst.id.clone(),
        label: label.filter(|label| !label.is_empty()),
    };
    Ok((transition, [src, dst]))
}

/// Parse `: text`, to the end of the line.
fn parse_description(input: &mut &str) -> ModalResult<String> {
    ws.parse_next(input)?;
    ':'.parse_next(input)?;
    Ok(unescape_unicode(rest_of_line(input)))
}

#[cfg(test)]
#[path = "parser_tests.rs"]
mod parser_tests;
