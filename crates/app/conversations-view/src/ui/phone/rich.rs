//! A message's blocks as the row draws them (Expo `src/chat/Rich.tsx`):
//! a line of runs per paragraph or quote, list lines with their marker,
//! code blocks that scroll sideways, dividers. Bold is medium, a link
//! underlined in the line's own tone, a mention medium on the accent's
//! soft ground, inline code a Code mark the host draws. Reads
//! the message and the roster; a press on a link or a mention opens it
//! (the shared runs machinery, `ui::message::rich`).
use view::Rems;
use view::prelude::*;
use view::{FontStyle, FontWeight, HighlightStyle, UnderlineStyle};

use super::parts::HAIRLINE;
use crate::Conversation;
use crate::Pane;
use crate::custom::Custom;
use crate::markup::{Piece, nested, opens, pieces};
use crate::message::{ChatMessage, ChatSpan, Line, Run, SpanStyle, drawn_line};
use crate::ui::message::Whose;
use chat::Principal;
use conversations::view::Names;
use conversations::{Block, Span};
use view::design::Ladder;

const QUOTE_INSET: Pixels = px(10.);
const MARKER: Pixels = px(16.);
const CODE_LANG: Rems = design::rem(10.);

pub(super) fn blocks(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<(bool, AnyElement)> {
    if message.blocks.is_empty() {
        let text = div()
            .id(format!("chat-message-{}-text", message.id))
            .child(message.body.clone());
        return vec![(true, text.into_any_element())];
    }
    let key = format!("chat-message-{}", message.id);
    let whose = Whose {
        author: Some(&message.from),
        holder: crate::copy_picture::holder(pane, message),
        carded: chat.drawn_by_card(message),
    };
    whose_drawn(chat, &key, &message.blocks, whose, cx, theme, ladder)
}

pub(crate) fn drawn(
    chat: &Conversation,
    key: &str,
    blocks: &[Block],
    author: Option<&Principal>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let whose = Whose {
        author,
        holder: None,
        carded: None,
    };
    whose_drawn(chat, key, blocks, whose, cx, theme, ladder)
        .into_iter()
        .map(|(_, block)| block)
        .collect()
}

fn whose_drawn(
    chat: &Conversation,
    key: &str,
    blocks: &[Block],
    whose: Whose<'_>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<(bool, AnyElement)> {
    let empty = Names::empty();
    let names = chat.names.ready().unwrap_or(&empty);
    let sites = |file: &conversations::message::Attachment| chat.holds_a_site(file);
    let depths = conversations::list_depths(blocks);
    let chain = &chat.session.chain_id;
    pieces(
        blocks,
        names,
        chain,
        &chat.stored,
        whose.author,
        &sites,
        chat.host_draws_embeds,
        chat.shows.unwrap_or_default(),
        chat.host_plays_videos,
    )
    .into_iter()
    .filter(|(_, piece)| !piece.drawn_by(whose.carded))
    .map(|(index, piece)| {
        let folds = piece.folds(chat);
        let id = piece.id(key, index);
        let drawn = piece_view(chat, id.clone(), piece, whose, cx, theme, ladder);
        (folds, nested(&id, depths[index], drawn))
    })
    .collect()
}

fn piece_view(
    chat: &Conversation,
    id: String,
    piece: Piece<'_>,
    whose: Whose<'_>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    match piece {
        Piece::Conversation(block) => block_view(chat, id, block, whose, cx, theme, ladder),
        Piece::Gallery(files) => {
            crate::ui::attachment::gallery::view(chat, id, &files, whose.holder, cx, theme, ladder)
        }
        Piece::Embed(link, _) => crate::ui::embedded::view(chat, id, link, cx, theme, ladder),
        Piece::Remark(link) => {
            let said = match chat.remark(&link).and_then(|remark| remark.said) {
                Some(row) => drawn(
                    chat,
                    &format!("{id}{}", crate::quoting::QUOTED_SOURCE),
                    &row.blocks,
                    Some(&row.author),
                    cx,
                    theme,
                    ladder,
                ),
                None => Vec::new(),
            };
            crate::ui::remark::view(chat, id, &link, said, cx, theme)
        }
        Piece::Spec(source) => crate::specs::draw(chat, &id, source, ladder, theme, cx),
        Piece::Markdown(block) => markdown::phone::block(&id, &block, &opens(cx), ladder, theme),
    }
}

fn block_view(
    chat: &Conversation,
    id: String,
    block: &Block,
    whose: Whose<'_>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let empty = Names::empty();
    let names = chat.names.ready().unwrap_or(&empty);
    match block {
        Block::Citations(citations) => {
            let rows = citations
                .iter()
                .enumerate()
                .map(|(number, citation)| {
                    let spans = crate::message::citation_spans(citation, number);
                    runs(
                        ElementId::from(format!("{id}-source-{}", citation.reference)),
                        &spans,
                        names,
                        &chat.custom,
                        cx,
                        theme,
                    )
                })
                .collect::<Vec<_>>();
            div()
                .id(id)
                .flex()
                .flex_col()
                .gap(design::space::XS)
                .pt(design::space::SM)
                .border_t_1()
                .border_color(theme.border)
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child("Sources")
                .children(rows)
                .into_any_element()
        }
        Block::Details { summary, blocks } => {
            let said = match summary.is_empty() {
                true => vec![Span::plain(crate::words::DETAILS)],
                false => summary.clone(),
            };
            let label: String = said.iter().map(|span| span.text.as_str()).collect();
            let said_id = ElementId::from(format!("{id}-said"));
            let summary = runs(said_id, &said, names, &chat.custom, cx, theme);
            let folded = chat.opened(&id).then(|| {
                let folded_id = format!("{id}-folded");
                let drawn = whose_drawn(chat, &folded_id, blocks, whose, cx, theme, ladder);
                drawn.into_iter().map(|(_, block)| block).collect()
            });
            let summary = div().child(summary).into_any_element();
            crate::ui::folded::view(id, label, summary, folded, cx, theme, ladder)
        }
        Block::Divider => div()
            .id(id)
            .h(HAIRLINE)
            .my(design::space::SM)
            .w_full()
            .bg(theme.border_strong)
            .into_any_element(),
        Block::Code { lang, text } => code(id, lang.as_deref(), text, cx, theme, ladder),
        Block::Quote(spans) => match chat.quoted(&id, spans) {
            Some((link, row)) => {
                let body = match row {
                    Some(row) => drawn(
                        chat,
                        &format!("{id}{}", crate::quoting::QUOTED_SOURCE),
                        &row.blocks,
                        Some(&row.author),
                        cx,
                        theme,
                        ladder,
                    ),
                    None => Vec::new(),
                };
                crate::quoting::card(chat, &id, (link, row), body, cx, theme)
            }
            None => div()
                .border_l_2()
                .border_color(theme.border_strong)
                .pl(QUOTE_INSET)
                .text_color(theme.muted)
                .child(runs(id.into(), spans, names, &chat.custom, cx, theme))
                .into_any_element(),
        },
        Block::Attachment(file) => crate::ui::attachment::view(
            chat,
            id,
            file,
            whose.holder,
            crate::attach::Place::Card,
            cx,
            theme,
            ladder,
        ),
        Block::Notice(notice) => div()
            .id(format!("{id}-notice"))
            .flex()
            .gap(design::space::XS)
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(
                div()
                    .flex_none()
                    .text_color(crate::message::notice_tone(notice.status, theme))
                    .child(crate::words::NOTICE_MARK),
            )
            .child(div().flex_1().min_w(px(0.)).child(runs(
                id.into(),
                &crate::message::notice_spans(notice, &chat.session.chain_id),
                names,
                &chat.custom,
                cx,
                theme,
            )))
            .into_any_element(),
        Block::Paragraph(spans) => match conversations::list_item(spans) {
            Some((marker, item)) => div()
                .id(format!("{id}-item"))
                .flex()
                .pl(design::space::XS)
                .child(div().w(MARKER).flex_none().child(match marker {
                    conversations::ListMarker::Bullet => "•".to_owned(),
                    conversations::ListMarker::Ordered(number) => format!("{number}."),
                }))
                .child(div().flex_1().min_w(px(0.)).child(runs(
                    id.into(),
                    &item,
                    names,
                    &chat.custom,
                    cx,
                    theme,
                )))
                .into_any_element(),
            None => runs(id.into(), spans, names, &chat.custom, cx, theme).into_any_element(),
        },
    }
}

fn code(
    id: String,
    lang: Option<&str>,
    text: &str,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let lang = lang.unwrap_or_default();
    let eyebrow = (!lang.is_empty()).then(|| {
        design::eyebrow(lang.to_owned(), ladder, theme).text_type(design::Type {
            size: CODE_LANG,
            ..ladder.eyebrow
        })
    });
    let copied = text.to_owned();
    let copy = design::icon_button(
        format!("{id}-copy"),
        design::icon("copy", ladder.code.size),
        crate::words::COPY_CODE,
        ladder,
        theme,
        cx.listener(move |chat, _: &ClickEvent, _, cx| chat.copy_text(copied.clone(), "code", cx)),
    );
    let copy = Some(copy.into_any_element());
    let panel = markdown::phone::code_box_with(&id, lang, text, copy, ladder, theme);
    div()
        .id(id.clone())
        .flex()
        .flex_col()
        .my(design::space::XXS)
        .children(eyebrow)
        .child(panel)
        .into_any_element()
}

fn runs(
    id: ElementId,
    spans: &[Span],
    names: &Names,
    custom: &Custom,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> Line {
    let theme = *theme;
    let found = crate::find::Found::default();
    let height = crate::custom::height(design::TOUCH.body);
    drawn_line(id, spans, names, custom, &found, height, cx, move |span| {
        run(span, &theme)
    })
}

fn run(span: &ChatSpan, theme: &Theme) -> Run {
    let medium = Some(FontWeight::MEDIUM);
    let style = |style: HighlightStyle| Run::of(span, style, None);
    match &span.style {
        SpanStyle::Plain => style(HighlightStyle::default()),
        SpanStyle::Bold => style(HighlightStyle {
            font_weight: medium,
            ..Default::default()
        }),
        SpanStyle::Italic => style(HighlightStyle {
            font_style: Some(FontStyle::Italic),
            ..Default::default()
        }),
        SpanStyle::BoldItalic => style(HighlightStyle {
            font_weight: medium,
            font_style: Some(FontStyle::Italic),
            ..Default::default()
        }),
        SpanStyle::Link(target) => Run::of(
            span,
            HighlightStyle {
                underline: Some(UnderlineStyle {
                    thickness: HAIRLINE,
                    color: None,
                    wavy: false,
                }),
                ..Default::default()
            },
            Some(target),
        ),
        SpanStyle::Mention(account) => Run::of(
            span,
            HighlightStyle {
                font_weight: medium,
                background_color: Some(theme.accent_soft),
                ..Default::default()
            },
            Some(account),
        ),
        SpanStyle::Code => Run {
            code: true,
            ..Run::of(span, HighlightStyle::default(), None)
        },
    }
}
