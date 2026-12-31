//! A table and code as a printed page sets a figure: as wide as the words they stand among, between
//! two rules (`design::ruled`), with nothing round them.
use view::design::{Ladder, TextType, space};
use view::prelude::*;
use view::{Div, Stateful, StyledText};

use crate::{Text, id};

/// What each cell of `rows` says, a row at a time.
pub(crate) fn said(rows: &[Vec<Text>]) -> impl Iterator<Item = impl Iterator<Item = &str>> {
    rows.iter()
        .map(|row| row.iter().map(|words| words.text.as_str()))
}

/// A table whose columns share its width by their longest words, each cell's words drawn by `cell`
/// under the name it is given.
pub(crate) fn table(
    key: &str,
    rows: &[Vec<Text>],
    cell: impl Fn(&str, &Text) -> AnyElement,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let cells = rows.iter().enumerate().map(|(r, row)| {
        let words = row.iter().enumerate();
        words
            .map(|(c, words)| {
                let drawn = cell(&format!("{key}-{r}-{c}"), words);
                (words.text.clone(), drawn)
            })
            .collect()
    });
    let name = format!("{key}-table");
    design::ruled(theme)
        .id(id(format!("{key}-ruled")))
        .child(design::shared_columns(
            &name,
            &design::column_shares(said(rows)),
            cells.collect(),
            ladder,
            theme,
        ))
        .into_any_element()
}

/// Code, with `end` beside its first line.
pub fn code(
    key: &str,
    lang: &str,
    text: &str,
    end: Option<AnyElement>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    design::ruled(theme)
        .id(id(format!("{key}-panel")))
        .flex_row()
        .items_start()
        .child(
            source(key, lang, text, ladder, theme)
                .flex_1()
                .py(space::SM),
        )
        .children(end)
        .into_any_element()
}

/// The lines of code alone, for what has a line round it already: monospace naming `lang` (a file
/// name or a fence's language), scrolling sideways.
pub fn source(key: &str, lang: &str, text: &str, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let source = StyledText::new(text.trim_end_matches('\n').to_owned()).language(lang);
    let lines = div()
        .font_family(design::fonts::FAMILY_MONO)
        .text_type(ladder.secondary)
        .text_color(theme.foreground)
        .whitespace_nowrap()
        .child(source);
    div()
        .id(id(format!("{key}-code")))
        .role(Role::Group)
        .aria_label(crate::code_said(lang))
        .min_w_0()
        .flex()
        .flex_col()
        .items_start()
        .overflow_x_scroll()
        .child(lines)
}
