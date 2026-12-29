//! The formats a press puts round the selection or takes away, each with the key it comes with.
use std::ops::Range;

use conversations_contract::message::{Markup, MarkupKind};
use view::{ElementId, Shortcut, TextField, wire};

use crate::{code, items, preview, signs};

const LINK: Shortcut =
    Shortcut::new("write/link", crate::sentences::link, &["secondary-shift-k"]).while_typing();
const CODE_BLOCK: Shortcut = Shortcut::new(
    "write/code-block",
    crate::sentences::code_block,
    &["secondary-shift-c"],
)
.while_typing();
const QUOTE: Shortcut =
    Shortcut::new("write/quote", crate::sentences::quote, &["secondary-("]).while_typing();
const LIST: Shortcut =
    Shortcut::new("write/list", crate::sentences::list, &["secondary-*"]).while_typing();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Bold,
    Italic,
    Code,
    CodeBlock,
    Link,
    Quote,
    List,
}

impl Format {
    const ALL: [Format; 7] = [
        Format::Bold,
        Format::Italic,
        Format::Code,
        Format::CodeBlock,
        Format::Link,
        Format::Quote,
        Format::List,
    ];

    /// The key that presses it, which a view that offers it says among its `SHORTCUTS`.
    pub const fn shortcut(self) -> Shortcut {
        match self {
            Format::Bold => Shortcut::BOLD,
            Format::Italic => Shortcut::ITALIC,
            Format::Code => Shortcut::CODE,
            Format::CodeBlock => CODE_BLOCK,
            Format::Link => LINK,
            Format::Quote => QUOTE,
            Format::List => LIST,
        }
    }

    /// Its name in an id and an event.
    pub const fn tag(self) -> &'static str {
        match self {
            Format::Bold => "bold",
            Format::Italic => "italic",
            Format::Code => "code",
            Format::CodeBlock => "code-block",
            Format::Link => "link",
            Format::Quote => "quote",
            Format::List => "list",
        }
    }

    pub(crate) const fn icon(self) -> &'static str {
        match self {
            Format::CodeBlock => "square-code",
            format => format.tag(),
        }
    }

    pub fn tagged(tag: &str) -> Option<Format> {
        Self::ALL.into_iter().find(|format| format.tag() == tag)
    }
}

pub(crate) fn press(
    field: &TextField,
    editor: &ElementId,
    format: Format,
) -> Vec<wire::WidgetCommand> {
    let (text, selection) = (field.text(), field.selection());
    let picks_lines = (text.get(selection.clone())).is_some_and(|picked| picked.contains('\n'));
    let format = match format {
        Format::Code if picks_lines => Format::CodeBlock,
        format => format,
    };
    let beside = (selection.is_empty()).then(|| signs::press(&text, selection.start, format));
    if let Some(made) = beside.flatten() {
        return vec![field.replace(editor.clone(), made.range, made.text, None, made.cursor)];
    }
    if let Some(run) = preview::pressed_run(&text, selection.clone(), format) {
        return unwrapped(field, editor, &run, selection);
    }
    match format {
        Format::Bold => wrapped(field, editor, ("**", "**", 0)),
        Format::Italic => wrapped(field, editor, ("*", "*", 0)),
        Format::Code => wrapped(field, editor, ("`", "`", 0)),
        Format::Link => wrapped(field, editor, ("[", "]()", 1)),
        Format::Quote => wrapped(field, editor, ("> ", "", 0)),
        Format::CodeBlock => boxed(field, editor, code::wraps(&text, selection)),
        Format::List => items::press(field, editor),
    }
}

// `caret_back` is how far before the end of what closes the caret stands. A selection is wrapped by two insertions, so
// that a mention in it stays one span: the host rebases the second over the first.
fn wrapped(
    field: &TextField,
    editor: &ElementId,
    (opens, closes, caret_back): (&str, &str, usize),
) -> Vec<wire::WidgetCommand> {
    let range = field.selection();
    let under = range.start + opens.len();
    if range.is_empty() {
        let both = format!("{opens}{closes}");
        return vec![field.replace(editor.clone(), range, both, None, under)];
    }
    let mut edits =
        vec![field.replace(editor.clone(), range.start..range.start, opens, None, under)];
    if !closes.is_empty() {
        let caret = range.end + closes.len() - caret_back;
        edits.push(field.replace(editor.clone(), range.end..range.end, closes, None, caret));
    }
    edits
}

fn unwrapped(
    field: &TextField,
    editor: &ElementId,
    run: &Markup,
    selection: Range<usize>,
) -> Vec<wire::WidgetCommand> {
    let edges = match &run.kind {
        MarkupKind::CodeBlock { code, .. } => {
            vec![run.span.start..code.start, code.end..run.span.end]
        }
        _ => run.markers.clone(),
    };
    let opening = (edges.first().cloned()).unwrap_or(run.span.start..run.span.start);
    let content_end = (edges.get(1)).map_or(run.span.end, |closing| closing.start);
    let caret = selection.end.clamp(opening.end, content_end) - opening.len();
    (edges.iter().rev())
        .map(|marker| {
            let is_opening = marker.start == opening.start;
            let cursor = if is_opening { caret } else { marker.start };
            field.replace(editor.clone(), marker.clone(), String::new(), None, cursor)
        })
        .collect()
}

// The two pieces round some code, put in one after the other so that a mention between them stays one span, the caret
// at the end of the code.
fn boxed(
    field: &TextField,
    editor: &ElementId,
    [(start, opens), (end, closes)]: [(usize, String); 2],
) -> Vec<wire::WidgetCommand> {
    let under = start + opens.len();
    if start == end {
        return vec![field.replace(editor.clone(), start..end, opens + &closes, None, under)];
    }
    vec![
        field.replace(editor.clone(), start..start, opens, None, under),
        field.replace(editor.clone(), end..end, closes, None, end),
    ]
}
