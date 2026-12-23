//! The desktop's runs of a message's styled lines, over the machinery both
//! designs share ([`crate::message::drawn_line`]).
use super::*;
use crate::custom::Custom;
use crate::find::Found;
use crate::message::{ChatSpan, Line, Run, drawn_line, rising_line};

// The desktop's runs: bold is bold, a link and a mention in the link
// tone, inline code marked for the host to draw.
pub(crate) fn rich_line(
    id: ElementId,
    spans: &[Span],
    names: &Names,
    custom: &Custom,
    found: &Found,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> Line {
    let theme = *theme;
    let height = crate::custom::height(design::POINTER.body);
    drawn_line(id, spans, names, custom, found, height, cx, move |span| {
        run(span, &theme)
    })
}

pub(super) fn said_line(
    chat: &Conversation,
    id: ElementId,
    spans: &[Span],
    found: &Found,
    whose: Whose<'_>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> Line {
    let empty = Names::empty();
    let names = chat.names.ready().unwrap_or(&empty);
    let Some(stood) = whose.rising else {
        return rich_line(id, spans, names, &chat.custom, found, cx, theme);
    };
    let theme = *theme;
    let height = crate::custom::height(design::POINTER.body);
    rising_line(
        id,
        spans,
        names,
        &chat.custom,
        height,
        stood,
        cx,
        move |span| run(span, &theme),
    )
}

fn run(span: &ChatSpan, theme: &Theme) -> Run {
    let mut style = HighlightStyle::default();
    match &span.style {
        SpanStyle::Plain => {}
        SpanStyle::Bold => style.font_weight = Some(FontWeight::BOLD),
        SpanStyle::Italic => style.font_style = Some(FontStyle::Italic),
        SpanStyle::BoldItalic => {
            style.font_weight = Some(FontWeight::BOLD);
            style.font_style = Some(FontStyle::Italic);
        }
        SpanStyle::Link(target) => {
            style.color = Some(theme.link);
            style.font_weight = Some(FontWeight::MEDIUM);
            style.underline = Some(UnderlineStyle {
                thickness: px(1.),
                color: Some(theme.link),
                wavy: false,
            });
            return Run::of(span, style, Some(target));
        }
        SpanStyle::Mention(account) => {
            return Run::of(span, mention_view::mention_style(theme), Some(account));
        }
        SpanStyle::Code => {
            return Run {
                code: true,
                ..Run::of(span, style, None)
            };
        }
    }
    Run::of(span, style, None)
}
