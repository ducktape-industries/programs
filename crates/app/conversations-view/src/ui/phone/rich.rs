//! A message's blocks as the row draws them (Expo `src/chat/Rich.tsx`):
//! a line of runs per paragraph or quote, list lines with their marker,
//! code blocks that scroll sideways, dividers. Bold is medium, a link
//! underlined in the line's own tone, a mention its pill, or medium on the
//! accent's soft ground in an app that draws none, inline code a Code mark the host draws. Reads
//! the message and the roster; a press on a link or a mention opens it
//! (the shared runs machinery, `ui::message::rich`).
use view::Rems;
use view::prelude::*;
use view::{FontStyle, FontWeight, HighlightStyle, UnderlineStyle};

use super::parts::HAIRLINE;
use crate::Conversation;
use crate::Pane;
use crate::fences::message_key;
use crate::markup::{Drawn, Piece, Standing, folded_key, nested, opens, pieces, standing};
use crate::message::{ChatMessage, ChatSpan, Line, Run, SpanStyle, drawn_line, rising_line};
use crate::ui::full;
use crate::ui::message::Whose;
use crate::ui::pill::Posted;
use conversations_contract::{Block, MsgRow, Span};
use fence_view::{Fence, Key, Source};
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
) -> Vec<Drawn> {
    if message.blocks.is_empty() {
        let text = div()
            .id(format!("chat-message-{}-text", message.id))
            .child(message.body.clone());
        return vec![Drawn::alone(true, text.into_any_element())];
    }
    let key = message_key(&message.id);
    let whose = Whose::of(chat, message, pane, &key);
    whose_drawn(chat, &key, &message.blocks, whose, cx, theme, ladder)
}

fn quoted(
    chat: &Conversation,
    key: &str,
    row: &MsgRow,
    whose: Whose<'_>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let whose = whose.quoting(row, key);
    whose_drawn(chat, key, &row.blocks, whose, cx, theme, ladder)
        .into_iter()
        .map(|drawn| drawn.piece)
        .collect()
}

pub(crate) fn whose_drawn(
    chat: &Conversation,
    key: &str,
    blocks: &[Block],
    whose: Whose<'_>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<Drawn> {
    let names = chat.names();
    let files = chat.files();
    let sites = |file: &conversations_contract::message::Attachment| files.holds_a_site(file);
    let depths = conversations_contract::list_depths(blocks);
    let chain = &chat.session.chain_id;
    let pieces = pieces(
        blocks,
        names,
        chain,
        &chat.stored,
        whose.author,
        &sites,
        whose.unfolds_links,
        files.shows.unwrap_or_default(),
        files.host_plays_videos,
    );
    let standing = standing(chat, blocks, whose, pieces).into_iter();
    standing
        .map(|stands| {
            let Standing {
                index,
                piece,
                whose,
                goes_on_a_list,
            } = stands;
            let (folds, part) = (piece.folds(chat), piece.part(chat));
            let id = piece.id(key, index);
            let drawn = piece_view(chat, id.clone(), piece, whose, cx, theme, ladder);
            let piece = nested(&id, depths[index], drawn);
            let drawn = Drawn { folds, part, piece };
            full::set(chat, whose.is_own, goes_on_a_list, drawn)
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
            crate::ui::attachment::line::view(chat, id, &files, whose, cx, theme, ladder)
        }
        Piece::Embed(link, _) => {
            crate::ui::embedded::view(chat, id, link, whose.under(), cx, theme, ladder)
        }
        Piece::Remark(link) => {
            let said = match chat.remark(&link).and_then(|remark| remark.said) {
                Some(row) => quoted(
                    chat,
                    &format!("{id}{}", crate::quoting::QUOTED_SOURCE),
                    row,
                    whose,
                    cx,
                    theme,
                    ladder,
                ),
                None => Vec::new(),
            };
            crate::ui::remark::view(chat, id, &link, said, whose.at_the_right, cx, theme)
        }
        Piece::Fenced(lang, text) => {
            let (block, place) = whose.fence_at(&id);
            let (block, place) = (&*block, &*place);
            if whose.rising.is_some() {
                return code_panel(chat, place, lang, text, cx, theme, ladder);
            }
            let fence = Fence {
                key: Key { block, place },
                lang,
                text,
                source: Source::Read,
                stance: full::stance(chat),
                written: whose.written,
                asks_its_reader: true,
                code: code_panel(chat, place, lang, text, cx, theme, ladder),
            };
            chat.fences.draw(fence, ladder, theme, cx)
        }
        Piece::Markdown(block) => {
            let opens = opens(chat, cx, theme);
            if let (markdown::Block::Table(rows), true) = (&block, chat.full_width) {
                return markdown::phone::ruled_table(&id, rows, &opens, ladder, theme);
            }
            markdown::phone::block(&id, &block, &opens, &mut markdown::as_code, ladder, theme)
        }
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
    match block {
        Block::Citations(citations) => {
            let rows = citations
                .iter()
                .enumerate()
                .map(|(number, citation)| {
                    let spans = crate::message::citation_spans(citation, number);
                    runs(
                        chat,
                        ElementId::from(format!("{id}-source-{}", citation.reference)),
                        &spans,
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
                .child(say!(sources))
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
            let summary = runs(chat, said_id, &said, cx, theme);
            let folded = chat.opened(&id).then(|| {
                let folded_id = folded_key(&id);
                let whose = whose.among_words();
                let drawn = whose_drawn(chat, &folded_id, blocks, whose, cx, theme, ladder);
                drawn.into_iter().map(|drawn| drawn.piece).collect()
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
        Block::Code { lang, text } => code(chat, id, lang.as_deref(), text, cx, theme, ladder),
        Block::Quote(spans) => match chat.quoted(&id, spans) {
            Some((link, row)) => {
                let body = match row {
                    Some(row) => quoted(
                        chat,
                        &format!("{id}{}", crate::quoting::QUOTED_SOURCE),
                        row,
                        whose,
                        cx,
                        theme,
                        ladder,
                    ),
                    None => Vec::new(),
                };
                let at_the_right = whose.at_the_right;
                crate::quoting::card(chat, &id, (link, row), body, at_the_right, cx, theme)
            }
            None => div()
                .border_l_2()
                .border_color(theme.border_strong)
                .pl(QUOTE_INSET)
                .text_color(theme.muted)
                .child(runs(chat, id.into(), spans, cx, theme))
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
                chat,
                id.into(),
                &crate::message::notice_spans(notice, &chat.session.chain_id),
                cx,
                theme,
            )))
            .into_any_element(),
        Block::Paragraph(spans) => match conversations_contract::list_item(spans) {
            Some((marker, item)) => div()
                .id(format!("{id}-item"))
                .flex()
                .pl(design::space::XS)
                .child(
                    div()
                        .flex_none()
                        .min_w(MARKER)
                        .pr(design::space::XXS)
                        .whitespace_nowrap()
                        .child(match marker {
                            conversations_contract::ListMarker::Bullet => "•".to_owned(),
                            conversations_contract::ListMarker::Ordered(number) => {
                                format!("{number}.")
                            }
                        }),
                )
                .child(div().flex_1().min_w(px(0.)).child(said_runs(
                    chat,
                    id.into(),
                    &item,
                    whose,
                    cx,
                    theme,
                )))
                .into_any_element(),
            None => said_runs(chat, id.into(), spans, whose, cx, theme).into_any_element(),
        },
    }
}

fn code(
    chat: &Conversation,
    id: String,
    lang: Option<&str>,
    text: &str,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let lang = lang.unwrap_or_default();
    let eyebrow = full::names_its_code(chat, lang).then(|| {
        design::eyebrow(lang.to_owned(), ladder, theme).text_type(design::Type {
            size: CODE_LANG,
            ..ladder.eyebrow
        })
    });
    let panel = code_panel(chat, &id, lang, text, cx, theme, ladder);
    div()
        .id(id.clone())
        .flex()
        .flex_col()
        .when(!chat.full_width, |code| code.my(design::space::XXS))
        .children(eyebrow)
        .child(panel)
        .into_any_element()
}

fn code_panel(
    chat: &Conversation,
    key: &str,
    lang: &str,
    text: &str,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    if chat.full_width {
        return full::code(chat, key, (lang, text), cx, theme, ladder);
    }
    let copy = crate::ui::snippet::copy(
        chat,
        format!("{key}-copy"),
        text,
        ladder.code.size,
        cx,
        theme,
        ladder,
    );
    let copy = Some(copy.into_any_element());
    markdown::phone::code_box_with(key, lang, text, copy, ladder, theme)
}

fn runs(
    chat: &Conversation,
    id: ElementId,
    spans: &[Span],
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> Line {
    let posted = Posted::of(chat, theme);
    let found = crate::find::Found::default();
    let height = crate::custom::height(design::TOUCH.body);
    drawn_line(id, spans, chat, &found, height, cx, |span| {
        run(span, posted.as_ref(), theme)
    })
}

fn said_runs(
    chat: &Conversation,
    id: ElementId,
    spans: &[Span],
    whose: Whose<'_>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> Line {
    let Some(stood) = whose.rising else {
        return runs(chat, id, spans, cx, theme);
    };
    let posted = Posted::of(chat, theme);
    let height = crate::custom::height(design::TOUCH.body);
    rising_line(id, spans, chat, height, stood, cx, |span| {
        run(span, posted.as_ref(), theme)
    })
}

fn run(span: &ChatSpan, posted: Option<&Posted>, theme: &Theme) -> Run {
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
        SpanStyle::Mention(account) => Run::mention(
            span,
            account,
            posted,
            HighlightStyle {
                font_weight: medium,
                background_color: Some(theme.accent_soft),
                ..Default::default()
            },
        ),
        SpanStyle::Code => Run {
            code: true,
            ..Run::of(span, HighlightStyle::default(), None)
        },
    }
}
