//! A markdown document on the phone (Expo `src/forge/Document.tsx`): [`Block`]s as the kit's text
//! at the phone's scale, code on `surface_raised` naming its language for the host to colour,
//! scrolling sideways, links pressed through the caller's [`OnLink`].
use std::ops::Range;

use view::design::{Ladder, TextType};
use view::prelude::*;
use view::{
    Div, FontStyle, FontWeight, HighlightStyle, InteractiveText, Rems, Stateful,
    StrikethroughStyle, StyledText, UnderlineStyle,
};

use view::wire::gpui::{linear_color_stop, linear_gradient};
use view::wire::{Mark, TextMark};

use crate::{Block, DrawFence, Marker, OnLink, Text, id, marker_sign};

// A list item's marker column and how far its marker sits down to meet
// the body's first line (`Document.tsx` `item`).
const MARKER_W: Pixels = px(18.);
const MARKER_DROP: Pixels = px(2.);

// Over how much of its end a line of code fades out before what stands there.
const FADE_W: Rems = design::space::XL;

// `blocks` drawn under the element `name`: blocks 10 apart in body text;
// headings medium on the heading and title roles; lists with mono markers;
// quotes muted behind a rule; bold is medium.
pub fn markdown(
    name: &str,
    blocks: &[Block],
    on_link: &OnLink,
    fence: &mut DrawFence<'_>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let look = Look::plain(ladder, theme);
    column(name, blocks, look, on_link, fence)
        .text_color(theme.foreground)
        .text_type(ladder.body)
        .into_any_element()
}

// One block under the element `key`, in the body text the caller sets: what
// a view that keeps blocks of its own draws each of them through.
pub fn block(
    key: &str,
    block: &Block,
    on_link: &OnLink,
    fence: &mut DrawFence<'_>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    block_element(key, block, Look::plain(ladder, theme), on_link, fence)
}

// How a column's prose reads: as it is, or muted inside a quote.
#[derive(Clone, Copy)]
enum Voice {
    Plain,
    Quoted,
}

#[derive(Clone, Copy)]
struct Look<'a> {
    voice: Voice,
    ladder: &'a Ladder,
    theme: &'a Theme,
}

impl<'a> Look<'a> {
    fn plain(ladder: &'a Ladder, theme: &'a Theme) -> Self {
        Self {
            voice: Voice::Plain,
            ladder,
            theme,
        }
    }

    fn quoted(self) -> Self {
        Self {
            voice: Voice::Quoted,
            ..self
        }
    }
}

fn column(
    name: &str,
    blocks: &[Block],
    look: Look<'_>,
    on_link: &OnLink,
    fence: &mut DrawFence<'_>,
) -> Stateful<Div> {
    let elements = blocks.iter().enumerate().map(|(at, block)| {
        let key = format!("{name}-{at}");
        block_element(&key, block, look, on_link, fence)
    });
    div()
        .id(id(name.to_owned()))
        .flex()
        .flex_col()
        .gap(design::space::MD)
        .children(elements)
}

fn block_element(
    key: &str,
    block: &Block,
    look: Look<'_>,
    on_link: &OnLink,
    fence: &mut DrawFence<'_>,
) -> AnyElement {
    let Look {
        voice,
        ladder,
        theme,
    } = look;
    match block {
        Block::Heading(level, text) => heading(key, *level, text, on_link, ladder, theme),
        Block::Paragraph(text) => {
            let tone = match voice {
                Voice::Plain => theme.foreground,
                Voice::Quoted => theme.muted,
            };
            div()
                .text_color(tone)
                .child(runs(key, text, on_link, theme))
                .into_any_element()
        }
        Block::Item(marker, body) => item(key, marker, body, look, on_link, fence),
        Block::Code(lang, text) => {
            fence(key, lang, text).unwrap_or_else(|| code_box(key, lang, text, ladder, theme))
        }
        Block::Quote(body) => div()
            .id(id(format!("{key}-quote")))
            .role(Role::Blockquote)
            .aria_label(say!(quote))
            .pl(design::space::LG)
            .border_l_1()
            .border_color(theme.border_strong)
            .child(column(key, body, look.quoted(), on_link, fence))
            .into_any_element(),
        Block::Rule => div().h(px(1.)).bg(theme.border).into_any_element(),
        Block::Table(rows) => table(key, rows, on_link, ladder, theme),
    }
}

// A heading: medium on the heading role (level 1), the title role
// (level 2) or body text; 8 over it, and under the first two levels 4
// more and a hairline.
fn heading(
    key: &str,
    level: usize,
    text: &Text,
    on_link: &OnLink,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let role = match level {
        1 => ladder.heading,
        2 => ladder.title,
        _ => ladder.body,
    };
    div()
        .id(id(format!("{key}-h")))
        .role(Role::Heading)
        .aria_level(level)
        .pt(design::space::SM)
        .when(level <= 2, |heading| {
            heading
                .pb(design::space::XXS)
                .border_b_1()
                .border_color(theme.border)
        })
        .text_type(role)
        .font_weight(FontWeight::MEDIUM)
        .child(runs(key, text, on_link, theme))
        .into_any_element()
}

// A list item: its marker mono, muted, secondary, in its column; its
// body a column of its own.
fn item(
    key: &str,
    marker: &Marker,
    body: &[Block],
    look: Look<'_>,
    on_link: &OnLink,
    fence: &mut DrawFence<'_>,
) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let is_item = |block: &Block| matches!(block, Block::Item(..));
    let said_until = body.iter().position(is_item).unwrap_or(body.len());
    let (said, under) = body.split_at(said_until);
    let line = div()
        .id(id(format!("{key}-li")))
        .flex()
        .gap(design::space::SM)
        .child(
            div()
                .id(id(format!("{key}-marker")))
                .flex_none()
                .min_w(MARKER_W)
                .whitespace_nowrap()
                .pt(MARKER_DROP)
                .role(Role::ListMarker)
                .font_family(design::fonts::FAMILY_MONO)
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(marker_sign(marker, theme)),
        )
        .child(
            column(key, said, look, on_link, fence)
                .flex_1()
                .min_w(px(0.)),
        );
    if under.is_empty() {
        return line.into_any_element();
    }
    let under = under.iter().enumerate().map(|(at, each)| {
        let under_key = format!("{key}-under-{at}");
        let drawn = block_element(&format!("{under_key}-block"), each, look, on_link, fence);
        match is_item(each) {
            true => div()
                .id(id(under_key))
                .pl(crate::NESTED_LIST_STEP)
                .child(drawn),
            false => div()
                .id(id(under_key))
                .flex()
                .gap(design::space::SM)
                .child(div().min_w(MARKER_W).flex_none())
                .child(div().flex_1().min_w(px(0.)).child(drawn)),
        }
    });
    div()
        .flex()
        .flex_col()
        .gap(design::space::MD)
        .child(line)
        .children(under)
        .into_any_element()
}

// A table: a hairline around and between its cells, the header row on
// `surface` and medium; cells secondary, 8 in, 4 over and under. Each
// column is as wide as its widest cell on one line; a table wider than the
// screen scrolls sideways, its words unbroken.
fn table(
    key: &str,
    rows: &[Vec<Text>],
    on_link: &OnLink,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let cells = rows.iter().enumerate().flat_map(|(r, row)| {
        (0..width).map(move |c| {
            let text = crate::cell(row, c);
            let drawn = div().id(id(format!("{key}-{r}-{c}-cell")));
            let head = &crate::cell(&rows[0], c).text;
            design::table_cell(drawn, (r, c), head, &text.text)
                .px(design::space::SM)
                .py(design::space::XXS)
                .whitespace_nowrap()
                .when(r > 0, |cell| cell.border_t_1().border_color(theme.border))
                .when(c > 0, |cell| cell.border_l_1().border_color(theme.border))
                .when(r == 0, |cell| {
                    cell.bg(theme.surface).font_weight(FontWeight::MEDIUM)
                })
                .child(runs(&format!("{key}-{r}-{c}"), text, on_link, theme))
        })
    });
    let grid = div()
        .flex_none()
        .grid()
        .grid_cols_max_content(width as u16)
        .children(cells.collect::<Vec<_>>());
    design::table(div().id(id(format!("{key}-table"))), rows.len(), width)
        .flex()
        .overflow_x_scroll()
        .border_1()
        .border_color(theme.border)
        .text_type(ladder.secondary)
        .child(grid)
        .into_any_element()
}

/// A table between two rules (`ruled.rs`), its words as this design draws them.
pub fn ruled_table(
    key: &str,
    rows: &[Vec<Text>],
    on_link: &OnLink,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let cell = |key: &str, words: &Text| runs(key, words, on_link, theme);
    crate::ruled::table(key, rows, cell, ladder, theme)
}

// A fenced block (`CodeBox`): code on `surface_raised`, 12 in, in monospace
// naming `lang` (a file name or a fence's language), scrolling sideways across
// the whole panel, so a longer line is cut by its edge and seen to go on.
pub fn code_box(key: &str, lang: &str, text: &str, ladder: &Ladder, theme: &Theme) -> AnyElement {
    code_box_with(key, lang, text, None, ladder, theme)
}

/// [`code_box`] with `end`, a press as wide as the ladder's, over the end of the first line, which
/// can be scrolled clear of it.
pub fn code_box_with(
    key: &str,
    lang: &str,
    text: &str,
    end: Option<AnyElement>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let source = StyledText::new(text.trim_end_matches('\n').to_owned()).language(lang);
    let scrolled = div()
        .id(id(format!("{key}-code")))
        .role(Role::Group)
        .aria_label(crate::code_said(lang))
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .items_start()
        .p(design::space::LG)
        .when(end.is_some(), |code| code.pr(ladder.hit + FADE_W))
        .overflow_x_scroll()
        .child(
            div()
                .font_family(design::fonts::FAMILY_MONO)
                .text_type(ladder.code)
                .text_color(theme.foreground)
                .whitespace_nowrap()
                .child(source),
        );
    div()
        .id(id(format!("{key}-panel")))
        .relative()
        .flex()
        .items_start()
        .bg(theme.surface_raised)
        .when(end.is_some(), |panel| panel.min_h(ladder.hit))
        .child(scrolled)
        .children(end.map(|end| over_first_line(key, end, ladder, theme)))
        .into_any_element()
}

// `end` on the panel's ground at the first line's end, no taller than that line, the line fading
// out before it: no letter shows through it, and the second line is whole. On a message the panel is
// a wash (`Theme::on_any_ground`), so the ground here is what that comes to on the page.
fn over_first_line(key: &str, end: AnyElement, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let ground = theme.background.blend(theme.surface_raised);
    let height = design::space::LG + ladder.code.line_h();
    let faded = linear_gradient(
        90.,
        linear_color_stop(ground.opacity(0.), 0.),
        linear_color_stop(ground, 1.),
    );
    let under = div().id(id(format!("{key}-end-ground"))).absolute();
    let under = under.top_0().left_0().w_full().h(height).bg(ground);
    div()
        .id(id(format!("{key}-end")))
        .absolute()
        .top_0()
        .right_0()
        .flex()
        .items_start()
        .child(div().w(FADE_W).h(height).bg(faded))
        .child(div().relative().child(under).child(end))
}

// A run of prose (`Runs`): bold medium, italic, struck through, inline
// code a Code mark the host draws, quiet muted, a link underlined and
// pressed through `on_link`.
fn runs(element_id: &str, text: &Text, on_link: &OnLink, theme: &Theme) -> AnyElement {
    let mut links = Vec::new();
    let mut targets = Vec::new();
    let mut said = Vec::new();
    let mut drawn = Vec::new();
    let highlights: Vec<(Range<usize>, HighlightStyle)> = text
        .runs
        .iter()
        .map(|(range, marks)| {
            let over = (marks.link.as_deref())
                .and_then(|target| (on_link.draws)(target, &text.text[range.clone()]));
            let is_underlined = marks.link.is_some() && over.is_none();
            drawn.extend(over.map(|over| (range.clone(), over)));
            let style = HighlightStyle {
                font_weight: marks.bold.then_some(FontWeight::MEDIUM),
                font_style: marks.italic.then_some(FontStyle::Italic),
                strikethrough: marks.strike.then_some(StrikethroughStyle {
                    thickness: px(1.),
                    color: None,
                }),
                color: marks.quiet.then_some(theme.muted),
                underline: is_underlined.then_some(UnderlineStyle {
                    thickness: px(1.),
                    color: None,
                    wavy: false,
                }),
                ..Default::default()
            };
            if marks.code {
                said.push(TextMark {
                    range: range.clone().into(),
                    mark: Mark::Code,
                });
            }
            if let Some(target) = &marks.link {
                links.push(range.clone());
                targets.push(target.clone());
                said.extend((on_link.leads)(target).map(|address| TextMark {
                    range: range.clone().into(),
                    mark: Mark::Link(address),
                }));
            }
            (range.clone(), style)
        })
        .collect();
    let styled = StyledText::new(text.text.clone())
        .with_highlights(highlights)
        .with_marks(said);
    let on_link = on_link.clone();
    let words = InteractiveText::new(id(element_id.to_owned()), styled);
    (drawn.into_iter())
        .fold(words, |words, (range, over)| words.draw_over(range, over))
        .on_click(links, move |index, window, cx| {
            if let Some(target) = targets.get(index) {
                (on_link.press)(target, window, cx);
            }
        })
        .into_any_element()
}
