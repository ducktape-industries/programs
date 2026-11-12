//! A page's comments, beside the page on a desktop and in a sheet on a phone: one block's threads
//! with a field to open another, or every thread of the page; each thread's notes, the open one's
//! reply field, and Resolve.
use pages::{BlockId, Note, Threaded};
use view::design::{self, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful, Textarea};

use crate::{Cx, Kit, Pages, Side, words};

fn excerpt(view: &Pages, block: BlockId) -> Option<String> {
    let doc = view.doc.as_ref()?;
    let text = doc.row(block)?.block.inline.text.clone();
    let line = text.lines().next().unwrap_or_default().trim().to_owned();
    Some(match line.is_empty() {
        true => words::UNTITLED.to_owned(),
        false => line,
    })
}

pub(crate) fn panel(view: &Pages, cx: Cx, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    let on = view.comments_on();
    let close = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
        let side = view.side;
        view.show_side(side, cx)
    });
    let whole = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
        view.side = Side::Comments(None);
        view.talk.open = None;
        cx.notify();
    });
    let copy = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
        let link = view.comments_on().and_then(|block| view.block_link(block));
        if let Some(link) = link {
            cx.host().notify::<view::methods::ClipboardWrite>(link);
        }
    });
    let about = match on {
        Some(block) => excerpt(view, block).unwrap_or_else(|| words::REMOVED.to_owned()),
        None => words::ALL_COMMENTS.to_owned(),
    };
    let head = div()
        .px(space::BLOCK)
        .py(space::MD)
        .flex()
        .items_center()
        .gap(space::SM)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().font_weight(FontWeight::MEDIUM).child(words::COMMENTS))
                .child(div().text_color(theme.muted).truncate().child(about)),
        )
        .when(on.is_some(), |head| {
            head.child(design::icon_button(
                "pages-talk-link",
                design::icon("link", k.ladder.icon_row),
                words::COPY_LINK,
                &k.ladder,
                &theme,
                copy,
            ))
            .child(design::icon_button(
                "pages-talk-all",
                design::icon("list", k.ladder.icon_row),
                words::ALL_COMMENTS,
                &k.ladder,
                &theme,
                whole,
            ))
        })
        .when(!k.ladder.touch, |head| {
            head.child(design::icon_button(
                "pages-talk-close",
                design::icon("x", k.ladder.icon_row),
                words::CLOSE,
                &k.ladder,
                &theme,
                close,
            ))
        });
    let threads: Vec<Threaded> = view
        .talk
        .threads
        .ready()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|threaded| on.is_none_or(|block| threaded.thread.block == block))
        .collect();
    let empty = threads.is_empty();
    div()
        .id("pages-talk")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(head)
        .children(on.map(|_| draft(view, cx, k)))
        .child(
            div()
                .id("pages-talk-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p(space::MD)
                .flex()
                .flex_col()
                .gap(space::MD)
                .children(
                    threads
                        .iter()
                        .map(|threaded| card(view, threaded, on.is_none(), cx, k)),
                )
                .when(empty, |list| {
                    list.child(
                        div()
                            .text_color(theme.muted)
                            .text_size(design::text::SECONDARY)
                            .child(words::NO_COMMENTS),
                    )
                }),
        )
}

fn draft(view: &Pages, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let send = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.send_comment(cx));
    let field = Textarea::new("pages-comment-draft", &view.talk.draft, words::COMMENT_ON)
        .placeholder(words::MENTION_HINT);
    div()
        .id("pages-talk-draft")
        .p(space::MD)
        .flex()
        .flex_col()
        .gap(space::SM)
        .border_b_1()
        .border_color(theme.border)
        .child(design::field(field, &k.ladder, &theme))
        .child(
            div().flex().justify_end().child(
                design::button("pages-talk-send", words::COMMENT, &k.ladder, &theme, send)
                    .small()
                    .busy(view.talk.sending),
            ),
        )
        .into_any_element()
}

fn said(view: &Pages, note: &Note, k: &Kit) -> Div {
    let name = view
        .names
        .get(&note.by)
        .cloned()
        .unwrap_or_else(|| note.by.to_string());
    div()
        .flex()
        .gap(space::SM)
        .child(design::avatar(&name, k.ladder.avatar, &k.theme))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().font_weight(FontWeight::MEDIUM).child(name))
                .child(div().whitespace_normal().child(note.text.clone())),
        )
}

fn card(view: &Pages, threaded: &Threaded, whole_page: bool, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let thread = threaded.thread.thread;
    let block = threaded.thread.block;
    let open = view.talk.open == Some(thread);
    let resolved = threaded.thread.resolved;
    let opens = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
        view.open_thread(thread, block, cx)
    });
    let resolve = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
        view.resolve(thread, !resolved, cx)
    });
    let notes: Vec<Note> = match open {
        true => view
            .talk
            .notes
            .ready()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|note| note.n > 0)
            .collect(),
        false => Vec::new(),
    };
    let replies = threaded.thread.notes.saturating_sub(1);
    let gone = excerpt(view, block).is_none();
    let reply = open.then(|| {
        let send = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.send_reply(cx));
        let field =
            Textarea::new("pages-reply", &view.talk.reply, words::REPLY).placeholder(words::REPLY);
        div()
            .flex()
            .flex_col()
            .gap(space::SM)
            .child(design::field(field, &k.ladder, &theme))
            .child(
                div().flex().justify_end().child(
                    design::button("pages-reply-send", words::SEND, &k.ladder, &theme, send)
                        .small()
                        .busy(view.talk.sending),
                ),
            )
    });
    let (glyph, label) = match resolved {
        true => ("rotate-ccw", words::REOPEN),
        false => ("check", words::RESOLVE),
    };
    let about = match whole_page | gone {
        true => Some(excerpt(view, block).unwrap_or_else(|| words::REMOVED.to_owned())),
        false => None,
    };
    div()
        .id(ElementId::Name(format!("pages-thread-{thread}").into()))
        .p(space::MD)
        .flex()
        .flex_col()
        .gap(space::SM)
        .rounded_md()
        .border_1()
        .border_color(match open {
            true => theme.accent,
            false => theme.border,
        })
        .when(resolved, |card| card.opacity(0.6))
        .child(
            div()
                .id(ElementId::Name(
                    format!("pages-thread-{thread}-open").into(),
                ))
                .flex()
                .flex_col()
                .gap(space::SM)
                .cursor_pointer()
                .on_click(opens)
                .children(about.map(|about| {
                    div()
                        .border_l_2()
                        .border_color(theme.warning)
                        .pl(space::SM)
                        .text_color(theme.muted)
                        .truncate()
                        .child(about)
                }))
                .child(said(view, &threaded.opening, k)),
        )
        .children(notes.iter().map(|note| said(view, note, k)))
        .when(!open & (replies > 0), |card| {
            card.child(
                div()
                    .text_color(theme.muted)
                    .text_size(design::text::CAPTION)
                    .child(format!("{replies} ↩")),
            )
        })
        .children(reply)
        .child(div().flex().justify_end().child(design::icon_button(
            ElementId::Name(format!("pages-thread-{thread}-resolve").into()),
            design::icon(glyph, k.ladder.icon_row),
            label,
            &k.ladder,
            &theme,
            resolve,
        )))
        .into_any_element()
}
