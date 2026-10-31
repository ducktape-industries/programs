//! A page's comments, beside the page on a desktop and in a sheet on a phone: the comment being
//! written on selected words, then each thread with the words it quotes (struck, when they are no
//! longer in the page), who said what, the replies of the open one and its reply field.
use view::design::{self, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful, Textarea};

use crate::comments::{Note, Said};
use crate::{Cx, Kit, Pages, Side, words};

pub(crate) fn panel(view: &Pages, cx: Cx, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    let path = view
        .doc
        .as_ref()
        .map(|doc| doc.opened.path.clone())
        .unwrap_or_default();
    let close =
        cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.show_side(Side::Comments, cx));
    let head = div()
        .px(space::BLOCK)
        .py(space::MD)
        .flex()
        .items_center()
        .gap(space::MD)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().font_weight(FontWeight::MEDIUM).child(words::COMMENTS))
                .child(
                    design::mono(words::chat_room(&path))
                        .text_color(theme.muted)
                        .truncate(),
                ),
        )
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
    let notes = view.talk.notes.ready().cloned().unwrap_or_default();
    let empty = notes.is_empty() & view.talk.draft.is_none();
    div()
        .id("pages-talk")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(head)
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
                .children(draft(view, cx, k))
                .children(notes.iter().map(|note| card(view, note, cx, k)))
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

fn quote(text: &str, lost: bool, k: &Kit) -> Div {
    let theme = k.theme;
    div()
        .flex()
        .flex_col()
        .gap(space::XXS)
        .border_l_2()
        .border_color(theme.warning)
        .pl(space::SM)
        .text_color(theme.muted)
        .child(
            div()
                .when(lost, |words| words.line_through())
                .child(text.to_owned()),
        )
        .when(lost, |quote| {
            quote.child(design::badge(
                "pages-quote-changed",
                words::CHANGED,
                &k.ladder,
                theme.warning,
                theme.warning_soft,
            ))
        })
}

fn draft(view: &Pages, cx: Cx, k: &Kit) -> Option<AnyElement> {
    let theme = k.theme;
    let draft = view.talk.draft.as_ref()?;
    let send = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.send_comment(cx));
    let field = Textarea::new("pages-comment-draft", &draft.field, words::COMMENT_ON)
        .placeholder(words::REPLY);
    Some(
        div()
            .id("pages-talk-draft")
            .p(space::MD)
            .flex()
            .flex_col()
            .gap(space::SM)
            .bg(theme.surface)
            .rounded_md()
            .child(quote(&draft.quote, false, k))
            .child(design::field(field, &k.ladder, &theme))
            .child(
                div().flex().justify_end().child(
                    design::button("pages-talk-send", words::SEND, &k.ladder, &theme, send)
                        .small()
                        .busy(view.talk.sending),
                ),
            )
            .into_any_element(),
    )
}

fn said(view: &Pages, id: String, said: &Said, k: &Kit) -> Div {
    let theme = k.theme;
    let name = said
        .author
        .and_then(|author| view.names.get(&author).cloned())
        .unwrap_or_default();
    let _ = id;
    div()
        .flex()
        .gap(space::SM)
        .child(design::avatar(&name, k.ladder.avatar, &theme))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().font_weight(FontWeight::MEDIUM).child(name))
                .child(
                    div()
                        .whitespace_normal()
                        .child(crate::comments::named(&said.text, &view.names)),
                ),
        )
}

fn card(view: &Pages, note: &Note, cx: Cx, k: &Kit) -> AnyElement {
    let theme = k.theme;
    let seq = note.seq;
    let open = view.talk.open == Some(seq);
    let lost = view.anchor(&note.quote).is_none();
    let opens = cx.listener(move |view: &mut Pages, _: &ClickEvent, window, cx| {
        view.open_note(seq, window, cx)
    });
    let resolved = note.resolved;
    let resolve = cx
        .listener(move |view: &mut Pages, _: &ClickEvent, _, cx| view.resolve(seq, !resolved, cx));
    let chat = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.open_in_chat(cx));
    let root = Said {
        author: note.author,
        time: note.time,
        text: note.text.clone(),
    };
    let replies: Vec<Said> = match open {
        true => view.talk.said.ready().cloned().unwrap_or_default(),
        false => Vec::new(),
    };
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
    div()
        .id(ElementId::Name(format!("pages-note-{seq}").into()))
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
                .id(ElementId::Name(format!("pages-note-{seq}-open").into()))
                .flex()
                .flex_col()
                .gap(space::SM)
                .cursor_pointer()
                .on_click(opens)
                .child(quote(&note.quote, lost, k))
                .child(said(view, format!("pages-note-{seq}-root"), &root, k)),
        )
        .children(
            replies
                .iter()
                .enumerate()
                .map(|(index, reply)| said(view, format!("pages-note-{seq}-{index}"), reply, k)),
        )
        .when(!open & (note.replies > 0), |card| {
            card.child(
                div()
                    .text_color(theme.muted)
                    .text_size(design::text::CAPTION)
                    .child(format!("{} ↩", note.replies)),
            )
        })
        .children(reply)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    design::button(
                        ElementId::Name(format!("pages-note-{seq}-chat").into()),
                        words::OPEN_IN_CHAT,
                        &k.ladder,
                        &theme,
                        chat,
                    )
                    .small(),
                )
                .child(design::icon_button(
                    ElementId::Name(format!("pages-note-{seq}-resolve").into()),
                    design::icon(glyph, k.ladder.icon_row),
                    label,
                    &k.ladder,
                    &theme,
                    resolve,
                )),
        )
        .into_any_element()
}
