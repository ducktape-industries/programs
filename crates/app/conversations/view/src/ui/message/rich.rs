//! The desktop's runs of a message's styled lines, over the machinery both
//! designs share ([`crate::message::drawn_line`]).
use super::*;
use crate::find::Found;
use crate::message::{ChatSpan, Line, Run, drawn_line};
use crate::ui::pill::Posted;

pub(crate) fn rich_line(
    chat: &Conversation,
    id: ElementId,
    spans: &[Span],
    found: &Found,
    whose: Whose<'_>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> Line {
    written_line(chat, id, spans, found, whose.written_out(), cx, theme)
}

/// A line of which `whose` newest came last, or one that is written to its end.
pub(super) fn written_line(
    chat: &Conversation,
    id: ElementId,
    spans: &[Span],
    found: &Found,
    whose: Whose<'_>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> Line {
    let posted = Posted::of(chat, theme);
    let height = crate::custom::height(design::POINTER.body);
    let newest = whose.newest.map(|newest| (newest, theme));
    let heard = (found, whose.menu_of);
    let comes = (newest, whose.comes.and_then(Comes::turn));
    drawn_line(id, spans, chat, heard, height, comes, cx, |span| {
        run(span, posted.as_ref(), theme)
    })
}

fn run(span: &ChatSpan, posted: Option<&Posted>, theme: &Theme) -> Run {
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
            return Run::mention(span, account, posted, mention_view::mention_style(theme));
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
