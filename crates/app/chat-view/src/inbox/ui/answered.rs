//! The Answered tab: a row per reply of the reader's that answered asks, newest first, a screenful
//! a page, each opening the answer in its thread; Show more reads the next page.
use chat::Answer;
use chat::view::Names;
use view::design::{Ladder, badge, button};
use view::prelude::*;
use view::{Div, Paged, Stateful};

use super::face;
use crate::inbox::Inbox;
use crate::inbox::answered::ANSWERED_LIST;
use crate::inbox::words;

pub(crate) fn list(
    desk: &Inbox,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let scroll = div()
        .id("desk-answered-scroll")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .pb(design::space::LG);
    let loading = || design::quiet(words::LOADING_ANSWERED, theme).p(design::space::BLOCK);
    let Some(pages) = desk.answered_pages() else {
        return scroll.child(loading());
    };
    if let Some(refusal) = pages.read(|pages| pages.failed().cloned()) {
        let retry = cx.listener(|desk, _: &ClickEvent, _, cx| {
            desk.reread_answered(cx);
            cx.notify();
        });
        let sentence = design::sentence(&refusal);
        return scroll.child(design::refused(
            "desk-answered",
            sentence,
            ladder,
            theme,
            retry,
        ));
    }
    if pages.read(Paged::is_loading) {
        return scroll.child(loading());
    }
    let (answers, goes_on) =
        pages.read(|pages| (pages.rows().to_vec(), pages.count() > pages.rows().len()));
    let nothing_answered = answers.is_empty() && !goes_on;
    if nothing_answered {
        return scroll.child(design::empty_state(
            "desk-answered-empty",
            "message-square",
            words::NOTHING_ANSWERED,
            words::NOTHING_ANSWERED_DETAIL,
            ladder,
            theme,
        ));
    }
    let count = answers.len();
    let rows: Vec<AnyElement> = (answers.iter().enumerate())
        .map(|(at, answer)| {
            let active = at == desk.answered_cursor;
            answer_row(desk, answer, active, cx, theme, ladder)
        })
        .collect();
    let list = (count > 0).then(|| {
        design::composite(ANSWERED_LIST, Role::ListBox, words::ANSWERED_ASKS)
            .active(desk.answered_cursor, count)
            .on_move(cx.processor(|desk, at: usize, _, cx| {
                desk.answered_cursor = at;
                cx.notify();
            }))
            .on_press(cx.processor(|desk, at: usize, _, cx| {
                desk.open_answered_at(at, cx);
                cx.notify();
            }))
            .build()
            .mr(-design::size::SCROLLBAR)
            .children(rows)
    });
    let more = goes_on.then(|| {
        let more = cx.listener(|desk, _: &ClickEvent, _, cx| {
            desk.more_answered(cx);
            cx.notify();
        });
        div().p(design::space::BLOCK).child(
            button("desk-answered-more", words::SHOW_MORE, ladder, theme, more)
                .kind(design::Kind::Quiet)
                .small(),
        )
    });
    scroll.children(list).children(more)
}

fn question(ask: &chat::MsgRow, names: &Names) -> String {
    match (ask.deleted, chat::asking::read(&ask.blocks)) {
        (true, _) => words::DELETED.to_owned(),
        (false, Some(asked)) => asked.question,
        (false, None) => chat::document::one_line(&ask.blocks, names),
    }
}

fn answer_row(
    desk: &Inbox,
    answer: &Answer,
    active: bool,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let (room, seq) = (answer.channel_id.clone(), answer.answer.seq);
    let key = format!("desk-answered-{room}-{seq}");
    let names = desk.names.ready();
    let asked = (answer.asks.first())
        .or(answer.root.as_ref())
        .unwrap_or(&answer.answer);
    let asker = names.map_or_else(
        || crate::inbox::unnamed(&asked.author),
        |names| names.member(&asked.author),
    );
    let agent = names.is_some_and(|names| crate::inbox::agent(names, &asked.author));
    let picture = (asked.author.account()).and_then(|account| desk.faces.of(account, cx));
    let opened = room.clone();
    let open = cx.listener(move |desk, _: &ClickEvent, _, cx| {
        desk.open_in_chat(&opened, seq, cx);
        cx.notify();
    });
    let theme_copy = *theme;
    let head = div()
        .flex()
        .items_center()
        .gap(design::space::XS)
        .min_w(px(0.))
        .child(
            div()
                .flex_none()
                .text_type(ladder.body)
                .font_weight(view::FontWeight::MEDIUM)
                .child(asker.clone()),
        )
        .when(agent, |head| {
            head.child(badge(
                format!("{key}-agent"),
                words::AGENT,
                ladder,
                theme.foreground,
                theme.surface_raised,
            ))
        })
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(desk.room_name(&room)),
        )
        .child(
            div()
                .flex_none()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(words::answered_ago(&design::ago(
                    desk.shown_now(),
                    answer.answer.time,
                ))),
        );
    let questions = (answer.asks.iter()).map(|ask| {
        div()
            .text_type(ladder.secondary)
            .line_clamp(2)
            .when(ask.deleted, |text| text.text_color(theme.muted))
            .child(question(ask, desk.names_heard()))
    });
    let said = match answer.answer.deleted {
        true => words::DELETED.to_owned(),
        false => chat::document::one_line(&answer.answer.blocks, desk.names_heard()),
    };
    let reply = div()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .line_clamp(2)
        .child(words::your_answer(&said));
    let row = design::row(key, ladder, theme)
        .items_start()
        .gap(design::space::MD)
        .py(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
        .cursor_pointer()
        .bg(match active {
            true => theme.surface_raised,
            false => theme.background,
        })
        .hover(move |style| style.bg(theme_copy.surface_raised))
        .aria_label(words::asked_in(&asker, &desk.room_name(&room)))
        .aria_selected(active)
        .on_click(open)
        .child(design::lead(face(
            &asker,
            agent,
            picture,
            ladder.avatar,
            theme,
        )))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(design::space::HAIR)
                .child(head)
                .children(questions)
                .child(reply),
        );
    design::item(row, Role::ListBoxOption, active).into_any_element()
}
