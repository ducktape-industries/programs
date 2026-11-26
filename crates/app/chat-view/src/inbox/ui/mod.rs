//! The desk under a pointer, and the parts the phone draws alike: the threads that ask the reader
//! something, blocked first then oldest, and a picked thread's asks as cards turned one at a time.
pub(crate) mod answered;
pub(crate) mod phone;
pub(crate) mod saved;

use std::rc::Rc;

use view::design::Ladder;
use view::prelude::*;
use view::{Div, Stateful};

use crate::inbox::Inbox;
use crate::inbox::saved::Tab;
use crate::inbox::stacks::{Card, Reply, Stack};
use crate::inbox::words;
use view::design::{badge, button};

const SHOWN_REPLIES: usize = 2;

pub(crate) fn card_page(
    desk: &Inbox,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let stack = desk.selected_stack().filter(|_| desk.card_open)?;
    Some(
        div()
            .id("desk")
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(card_pane(desk, stack, true, cx, theme, ladder))
            .into_any_element(),
    )
}

pub(crate) fn list(
    desk: &Inbox,
    side_by_side: bool,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let order = desk.blocked_first_then_oldest_waiting_last();
    let count = order.len();
    let rows: Vec<AnyElement> = order
        .iter()
        .enumerate()
        .map(|(shown_at, &at)| {
            let picked = side_by_side && shown_at == desk.selected;
            stack_row(desk, shown_at, &desk.stacks[at], picked, cx, theme, ladder)
        })
        .collect();
    design::composite("desk-list", Role::ListBox, words::WAITING_ON_YOU)
        .active(desk.selected, count)
        .on_move(cx.processor(|desk, shown_at: usize, _, cx| {
            desk.point_desk_stack(shown_at);
            cx.notify();
        }))
        .on_press(cx.processor(|desk, shown_at: usize, _, cx| {
            desk.select_desk_stack(shown_at);
            cx.notify();
        }))
        .build()
        .mr(-design::size::SCROLLBAR)
        .children(rows)
}

pub(crate) fn stack_row(
    desk: &Inbox,
    shown_at: usize,
    stack: &Stack,
    picked: bool,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let key = format!("desk-{}", stack.key());
    let open = cx.listener(move |desk, _: &ClickEvent, _, cx| {
        desk.select_desk_stack(shown_at);
        cx.notify();
    });
    let picture = desk.faces.of(stack.from, cx);
    let theme_copy = *theme;
    let head = div()
        .flex()
        .items_center()
        .gap(design::space::XXS)
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_type(ladder.body)
                .font_weight(view::FontWeight::MEDIUM)
                .child(stack.title()),
        )
        .child(
            div()
                .flex_none()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(design::ago(desk.shown_now(), stack.oldest_ask())),
        );
    let waiting = stack.waiting_on_asker();
    let foot = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::XXS)
        .child(
            div()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(format!(
                    "{} · {}",
                    stack.author,
                    words::plural_of(stack.cards.len(), "ask", "asks")
                )),
        )
        .when(stack.blocked(), |foot| {
            foot.child(badge(
                format!("{key}-blocked"),
                words::BLOCKED,
                ladder,
                theme.danger,
                theme.danger_soft,
            ))
        })
        .when(waiting > 0, |foot| {
            foot.child(badge(
                format!("{key}-waiting"),
                words::waiting_on(&stack.author),
                ladder,
                theme.foreground,
                theme.warning_soft,
            ))
        });
    let row = design::row(key.clone(), ladder, theme)
        .items_start()
        .py(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
        .cursor_pointer()
        .bg(match picked {
            true => theme.surface_raised,
            false => theme.background,
        })
        .hover(move |style| style.bg(theme_copy.surface_raised))
        .aria_label(stack.title())
        .aria_selected(picked)
        .on_click(open)
        .child(design::lead(face(
            &stack.author,
            stack.agent,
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
                .child(
                    div()
                        .truncate()
                        .text_type(ladder.secondary)
                        .child(stack.headers()),
                )
                .child(foot),
        );
    design::item(row, Role::ListBoxOption, picked).into_any_element()
}

fn card_pane(
    desk: &Inbox,
    stack: &Stack,
    alone: bool,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let key = format!("desk-{}", stack.key());
    let back = cx.listener(|desk, _: &ClickEvent, _, cx| {
        desk.close_desk_card();
        cx.notify();
    });
    let all_asks = button(format!("{key}-all"), words::ALL_ASKS, ladder, theme, back)
        .kind(design::Kind::Quiet)
        .small();
    let column = |child: Div| div().w_full().px(design::space::XL).child(child);
    let body = div()
        .flex()
        .flex_col()
        .gap(design::space::LG)
        .py(design::space::XL)
        .when(alone, |body| body.child(div().flex().child(all_asks)))
        .child(card_head(desk, stack, &key, cx, theme, ladder))
        .children(card_body(desk, stack, &key, cx, theme, ladder));
    let foot = div()
        .flex()
        .flex_col()
        .gap(design::space::LG)
        .py(design::space::LG)
        .children(answer_bar(desk, stack, &key, cx, theme, ladder))
        .children(turn_bar(desk, stack, &key, cx, theme, ladder));
    div()
        .id("desk-card")
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .flex()
        .flex_col()
        .child(
            div()
                .id("desk-card-body")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .child(column(body)),
        )
        .child(
            div()
                .border_t_1()
                .border_color(theme.border)
                .child(column(foot)),
        )
}

fn card_head(
    desk: &Inbox,
    stack: &Stack,
    key: &str,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let picture = desk.faces.of(stack.from, cx);
    let asks = stack.cards.len();
    let at = desk.card;
    let asker = div()
        .flex_1()
        .min_w(px(0.))
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(face(
            &stack.author,
            stack.agent,
            picture,
            ladder.avatar,
            theme,
        ))
        .child(
            div()
                .flex_none()
                .font_weight(view::FontWeight::MEDIUM)
                .child(stack.author.clone()),
        )
        .when(stack.agent, |asker| {
            asker.child(badge(
                format!("{key}-agent"),
                words::AGENT,
                ladder,
                theme.agent,
                theme.agent_soft,
            ))
        })
        .child(
            div()
                .min_w(px(0.))
                .truncate()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(stack.place()),
        );
    let earlier = cx.listener(move |desk, _: &ClickEvent, _, cx| {
        desk.turn_desk_card(at.saturating_sub(1));
        cx.notify();
    });
    let later = cx.listener(move |desk, _: &ClickEvent, _, cx| {
        desk.turn_desk_card(at + 1);
        cx.notify();
    });
    let has_earlier = at > 0;
    let has_later = at + 1 < asks;
    let pager = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(design::space::XXS)
        .child(
            div()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(words::ask_of(at, asks)),
        )
        .child(
            design::icon_button(
                format!("{key}-previous"),
                design::icon("chevron-left", ladder.icon),
                words::PREVIOUS_ASK,
                ladder,
                theme,
                earlier,
            )
            .enabled(has_earlier),
        )
        .child(
            design::icon_button(
                format!("{key}-next-ask"),
                design::icon("chevron-right", ladder.icon),
                words::NEXT_ASK,
                ladder,
                theme,
                later,
            )
            .enabled(has_later),
        );
    design::section_bar(asker, pager)
}

pub(crate) fn card_body(
    desk: &Inbox,
    stack: &Stack,
    key: &str,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Div> {
    let at = desk.card;
    let card = stack.cards.get(at)?;
    let card_key = format!("{key}-card-{}", card.seq);
    let waited = words::waited(&design::ago(desk.shown_now(), card.asked_at));
    let head = div()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(waited);
    let question = div()
        .id(format!("{card_key}-question"))
        .text_size(design::text::TITLE)
        .font_weight(view::FontWeight::SEMIBOLD)
        .role(Role::Heading)
        .aria_level(3)
        .child(card.question.clone());
    let quoted = card.in_reply_to.as_ref().map(|quoted| {
        div()
            .id(format!("{card_key}-in-reply-to"))
            .flex()
            .flex_col()
            .gap(design::space::XXS)
            .pl(design::space::MD)
            .border_l_2()
            .border_color(theme.border)
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(
                div()
                    .font_weight(view::FontWeight::MEDIUM)
                    .child(words::in_reply_to(&quoted.author)),
            )
            .child(document(
                &format!("{card_key}-quoted"),
                &quoted.blocks,
                cx,
                theme,
                ladder,
            ))
    });
    let said = (!card.body.is_empty()).then(|| {
        div()
            .id(format!("{card_key}-body"))
            .text_type(ladder.body)
            .child(document(&card_key, &card.body, cx, theme, ladder))
    });
    let answers = match card.options.is_empty() {
        true => div()
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(words::OPEN_ASK)
            .into_any_element(),
        false => options(card, &card_key, cx, theme, ladder).into_any_element(),
    };
    Some(
        div()
            .flex()
            .flex_col()
            .gap(design::space::LG)
            .child(head)
            .children(quoted)
            .child(question)
            .children(said)
            .when(card.waiting_on_asker(), |body| {
                body.child(
                    div()
                        .px(design::space::MD)
                        .py(design::space::SM)
                        .bg(theme.warning_soft)
                        .text_type(ladder.secondary)
                        .child(words::waiting_card(&stack.author)),
                )
            })
            .child(answers)
            .children(card.worded.clone().map(|worded| {
                div()
                    .text_type(ladder.secondary)
                    .text_color(theme.muted)
                    .child(words::your_answer(&worded))
            }))
            .children(
                (desk.refused.get(&stack.key())).map(|said| {
                    note(said.clone(), theme, ladder).id(format!("{card_key}-not-sent"))
                }),
            )
            .children(thread(desk, stack, card, &card_key, cx, theme, ladder)),
    )
}

fn note(said: String, theme: &Theme, ladder: &Ladder) -> Div {
    div()
        .px(design::space::MD)
        .py(design::space::SM)
        .bg(theme.warning_soft)
        .text_type(ladder.secondary)
        .child(said)
}

fn options(
    card: &Card,
    key: &str,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let count = card.options.len();
    let at = card
        .picked
        .or(card.default)
        .unwrap_or_default()
        .min(count - 1);
    let mut radios = design::composite(
        format!("{key}-options"),
        Role::RadioGroup,
        card.question.clone(),
    )
    .active(at, count)
    .on_move(cx.processor(|desk, option: usize, _, cx| {
        desk.pick_desk_option(option);
        cx.notify();
    }))
    .on_press(cx.processor(|desk, option: usize, _, cx| {
        desk.pick_desk_option(option);
        cx.notify();
    }))
    .build()
    .flex()
    .flex_col()
    .border_1()
    .border_color(theme.border);
    for (option, choice) in card.options.iter().enumerate() {
        let on = card.picked == Some(option);
        let recommended = card.default == Some(option);
        let pick = cx.listener(move |desk, _: &ClickEvent, _, cx| {
            desk.pick_desk_option(option);
            cx.notify();
        });
        let title = div()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .child(design::row_title(choice.label.clone(), ladder, theme))
            .when(recommended, |title| {
                title.child(badge(
                    format!("{key}-option-{option}-recommended"),
                    words::RECOMMENDED,
                    ladder,
                    theme.foreground,
                    theme.accent_soft,
                ))
            });
        let words_of = design::row_words(title).when(!choice.detail.is_empty(), |words_of| {
            words_of.child(
                div()
                    .text_type(ladder.caption)
                    .text_color(theme.muted)
                    .child(choice.detail.clone()),
            )
        });
        let row = design::row(format!("{key}-option-{option}"), ladder, theme)
            .min_h(ladder.row_tall)
            .when(option > 0, |row| {
                row.border_t_1().border_color(theme.border)
            })
            .when(on, |row| row.bg(theme.surface_raised))
            .child(design::lead(radio_mark(on, theme)))
            .child(words_of)
            .aria_toggled(on.into())
            .map(|row| design::pressed(row.cursor_pointer().on_click(pick), ladder));
        radios = radios.child(design::item(row, Role::RadioButton, option == at));
    }
    radios
}

fn thread(
    desk: &Inbox,
    stack: &Stack,
    card: &Card,
    key: &str,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Div> {
    if card.replies.is_empty() {
        return None;
    }
    let folded = card.replies.len().saturating_sub(SHOWN_REPLIES);
    let earlier = button(
        format!("{key}-earlier"),
        words::earlier_replies(folded),
        ladder,
        theme,
        opens(stack, card, cx),
    )
    .kind(design::Kind::Quiet)
    .small();
    let replies: Vec<AnyElement> = card.replies[folded..]
        .iter()
        .enumerate()
        .map(|(index, reply)| {
            let reply_key = format!("{key}-reply-{}", folded + index);
            reply_row(desk, reply, reply_key, cx, theme, ladder)
        })
        .collect();
    Some(
        div()
            .flex()
            .flex_col()
            .gap(design::space::LG)
            .pt(design::space::LG)
            .border_t_1()
            .border_color(theme.border)
            .when(folded > 0, |thread| {
                thread.child(div().flex().child(earlier))
            })
            .children(replies),
    )
}

fn reply_row(
    desk: &Inbox,
    reply: &Reply,
    key: String,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let picture = desk.faces.of(reply.from, cx);
    let said = document(&format!("{key}-said"), &reply.said, cx, theme, ladder);
    let head = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(
            div()
                .font_weight(view::FontWeight::MEDIUM)
                .child(reply.author.clone()),
        )
        .child(
            div()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(design::ago(desk.shown_now(), reply.at)),
        )
        .when(reply.asks_back, |head| {
            head.child(badge(
                format!("{key}-asked-back"),
                words::ASKED_BACK,
                ladder,
                theme.foreground,
                theme.warning_soft,
            ))
        });
    div()
        .id(key)
        .flex()
        .items_start()
        .gap(design::space::SM)
        .child(face(
            &reply.author,
            reply.agent,
            picture,
            ladder.avatar,
            theme,
        ))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(design::space::HAIR)
                .child(head)
                .child(said.text_type(ladder.secondary)),
        )
        .into_any_element()
}

pub(crate) fn answer_bar(
    desk: &Inbox,
    stack: &Stack,
    key: &str,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Div> {
    let card = stack.cards.get(desk.card)?;
    if stack.sealed {
        let sealed = note(words::SEALED_ANSWER.to_owned(), theme, ladder).flex_1();
        return Some(
            div()
                .flex()
                .items_center()
                .gap(design::space::SM)
                .child(sealed)
                .child(open_thread(stack, card, key, cx, theme, ladder)),
        );
    }
    let placeholder = match ladder.touch {
        true => words::ANSWER_OR_ASK,
        false => words::ANSWER_FIELD,
    };
    let field = Textarea::new(format!("{key}-answer"), &desk.draft, words::ANSWER_FIELD)
        .placeholder(placeholder);
    let ask_back = button(
        format!("{key}-ask-back"),
        words::ASK_BACK,
        ladder,
        theme,
        cx.listener(|desk, _: &ClickEvent, _, cx| {
            desk.ask_desk_back(cx);
            cx.notify();
        }),
    )
    .kind(design::Kind::Outline)
    .small();
    if stack.cards.len() == 1 {
        let row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(design::space::SM)
            .child(ask_back)
            .when(!ladder.touch, |row| {
                row.child(open_thread(stack, card, key, cx, theme, ladder))
            })
            .child(div().flex_1())
            .child(dismiss(desk, stack, key, cx, theme, ladder))
            .child(later(key, cx, theme, ladder))
            .child(send(desk, stack, key, cx, theme, ladder));
        return Some(
            div()
                .flex()
                .flex_col()
                .gap(design::space::SM)
                .child(design::field(field, ladder, theme))
                .child(row),
        );
    }
    let answer_label = match ladder.touch {
        true => words::KEEP,
        false => words::KEEP_ANSWER,
    };
    let answer = button(
        format!("{key}-answer-with"),
        answer_label,
        ladder,
        theme,
        cx.listener(|desk, _: &ClickEvent, _, cx| {
            desk.answer_desk_in_words();
            cx.notify();
        }),
    )
    .kind(design::Kind::Outline)
    .small();
    if ladder.touch {
        return Some(
            div()
                .flex()
                .items_center()
                .gap(design::space::SM)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(design::field(field, ladder, theme)),
                )
                .child(ask_back)
                .child(answer),
        );
    }
    Some(
        div()
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .child(design::field(field, ladder, theme))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(design::space::SM)
                    .child(ask_back)
                    .child(answer)
                    .child(div().flex_1())
                    .child(open_thread(stack, card, key, cx, theme, ladder)),
            ),
    )
}

pub(crate) fn open_thread(
    stack: &Stack,
    card: &Card,
    key: &str,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> view::design::Button<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static> {
    button(
        format!("{key}-open-thread"),
        words::OPEN_THREAD,
        ladder,
        theme,
        opens(stack, card, cx),
    )
    .kind(design::Kind::Quiet)
    .small()
}

pub(crate) fn turn_bar(
    desk: &Inbox,
    stack: &Stack,
    key: &str,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Div> {
    stack.cards.get(desk.card)?;
    let asks = stack.cards.len();
    if asks == 1 && !stack.sealed {
        return None;
    }
    let at = desk.card;
    let next = cx.listener(move |desk, _: &ClickEvent, _, cx| {
        desk.turn_desk_card(at + 1);
        cx.notify();
    });
    let verb = match at + 1 == asks {
        true => send(desk, stack, key, cx, theme, ladder).into_any_element(),
        false => button(format!("{key}-next"), words::NEXT, ladder, theme, next)
            .kind(design::Kind::Outline)
            .into_any_element(),
    };
    let later = later(key, cx, theme, ladder);
    Some(
        div()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .text_type(ladder.caption)
                    .text_color(theme.muted)
                    .child(words::answered_of(desk.answers_ready(stack), asks)),
            )
            .child(dismiss(desk, stack, key, cx, theme, ladder))
            .child(later)
            .child(verb),
    )
}

fn later(
    key: &str,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> view::design::Button<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static> {
    let later = cx.listener(|desk, _: &ClickEvent, _, cx| {
        desk.later_desk_stack();
        cx.notify();
    });
    button(format!("{key}-later"), words::LATER, ladder, theme, later).kind(design::Kind::Quiet)
}

fn dismiss(
    desk: &Inbox,
    stack: &Stack,
    key: &str,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> view::design::Button<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static> {
    let dismiss = cx.listener(|desk, _: &ClickEvent, _, cx| {
        desk.dismiss_desk_card(cx);
        cx.notify();
    });
    button(
        format!("{key}-dismiss"),
        words::DISMISS,
        ladder,
        theme,
        dismiss,
    )
    .kind(design::Kind::Quiet)
    .enabled(!desk.sending.contains(&stack.key()))
}

fn send(
    desk: &Inbox,
    stack: &Stack,
    key: &str,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> view::design::Button<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static> {
    let (ready, asks) = (desk.answers_ready(stack), stack.cards.len());
    let sends = cx.listener(|desk, _: &ClickEvent, _, cx| {
        desk.send_desk_answers(cx);
        cx.notify();
    });
    let label = words::send_answers(ready, asks);
    button(format!("{key}-send"), label, ladder, theme, sends)
        .kind(design::Kind::Primary)
        .enabled(ready == asks && !stack.sealed && !desk.sending.contains(&stack.key()))
}

fn document(
    key: &str,
    blocks: &[markdown::Block],
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let on_link: markdown::OnLink =
        Rc::new(cx.listener(|_, link: &String, _, cx| cx.host().open_link(link)));
    let drawn = (blocks.iter().enumerate()).map(|(at, block)| {
        let key = format!("{key}-said-{at}");
        match ladder.touch {
            true => markdown::phone::block(&key, block, &on_link, ladder, theme),
            false => markdown::desktop::block(&key, block, theme, &on_link),
        }
    });
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .children(drawn)
}

pub(crate) fn opens(
    stack: &Stack,
    card: &Card,
    cx: &mut Context<Inbox>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let in_thread = match card.seq == stack.root {
        true => stack.last,
        false => card.seq,
    };
    let (room, seq) = (stack.room.clone(), in_thread);
    cx.listener(move |desk, _: &ClickEvent, _, cx| {
        cx.notify();
        desk.open_in_chat(&room, seq, cx)
    })
}

pub(crate) fn face(
    name: &str,
    agent: bool,
    picture: Option<std::sync::Arc<view::Image>>,
    size: design::Face,
    theme: &Theme,
) -> Div {
    match agent {
        true => design::agent_avatar(name, picture, size, theme),
        false => design::avatar_with(name, picture, size, theme),
    }
}

pub(crate) fn render(desk: &Inbox, window: &Window, cx: &mut Context<Inbox>) -> Stateful<Div> {
    let theme = *cx.global::<Theme>();
    let ladder = &design::POINTER;
    let wide = matches!(
        design::width_class(window.viewport_size().width, window.rem_size()),
        design::WidthClass::Wide
    );
    let waiting_shown = desk.tab == Tab::Waiting;
    let beside = match (wide, waiting_shown) {
        (true, true) => desk.selected_stack(),
        _ => None,
    };
    let side = desk.side_width(f32::from(window.viewport_size().width));
    let back = cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(crate::inbox::Moved::Closed));
    let shown = match beside {
        Some(stack) => div()
            .size_full()
            .flex()
            .child(
                div()
                    .w(px(side))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .child(listed_page(
                        desk,
                        design::Nav::back(1, back),
                        true,
                        cx,
                        &theme,
                        ladder,
                    )),
            )
            .child(design::divider(
                "desk-side-resize",
                words::RESIZE_LIST,
                &theme,
                cx,
                |desk: &mut Inbox, dx| desk.drag_side(dx),
            ))
            .child(card_pane(desk, stack, false, cx, &theme, ladder))
            .into_any_element(),
        None => {
            let card = match waiting_shown {
                true => card_page(desk, cx, &theme, ladder),
                false => None,
            };
            match card {
                Some(card) => card,
                None => list_page(desk, design::Nav::back(1, back), cx, &theme, ladder),
            }
        }
    };
    let shown = saved::over(desk, shown, cx, &theme, ladder);
    div()
        .id("desk-view")
        .flex()
        .flex_col()
        .size_full()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(ladder.body)
        .child(shown)
}

pub(crate) fn list_page(
    desk: &Inbox,
    nav: design::Nav,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    listed_page(desk, nav, false, cx, theme, ladder)
}

fn listed_page(
    desk: &Inbox,
    nav: design::Nav,
    side_by_side: bool,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let page = design::page("desk-waiting", words::DESK, nav, ladder, theme);
    let waiting_shown = desk.tab == Tab::Waiting;
    let page = match (waiting_shown, side_by_side, desk.stacks.len()) {
        (true, false, threads) if threads > 0 => page.caption(words::waiting_count(
            threads,
            desk.asks_not_waiting_on_asker(),
        )),
        _ => page,
    };
    let tabs = tabs(desk, cx, theme, ladder);
    let shown = match desk.tab {
        Tab::Waiting => waiting(desk, side_by_side, cx, theme, ladder),
        Tab::Answered => answered::list(desk, cx, theme, ladder),
        Tab::Saved => saved::list(desk, cx, theme, ladder),
    };
    page.child(tabs).child(shown).into_any_element()
}

fn waiting(
    desk: &Inbox,
    side_by_side: bool,
    cx: &mut Context<Inbox>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let scroll = div()
        .id("desk-scroll")
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .pb(design::space::LG);
    if let Some(refusal) = desk.places.failed() {
        let retry = cx.listener(|desk, _: &ClickEvent, _, cx| {
            desk.reread(cx);
            cx.notify();
        });
        let refused = design::refused("desk", design::sentence(refusal), ladder, theme, retry);
        return scroll.child(refused);
    }
    if !desk.stacks.is_empty() {
        return scroll.child(list(desk, side_by_side, cx, theme, ladder));
    }
    if desk.places.ready().is_none() {
        return scroll.child(design::quiet(words::LOADING, theme).p(design::space::BLOCK));
    }
    scroll.child(design::empty_state(
        "desk-empty",
        "check-check",
        words::NOTHING_WAITING,
        words::NOTHING_WAITING_DETAIL,
        ladder,
        theme,
    ))
}

fn radio_mark(on: bool, theme: &Theme) -> Div {
    div()
        .size(px(14.))
        .flex_none()
        .rounded_full()
        .border_1()
        .border_color(match on {
            true => theme.foreground,
            false => theme.border_strong,
        })
        .when(on, |dot| dot.bg(theme.foreground))
}

fn tabs(desk: &Inbox, cx: &mut Context<Inbox>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let chosen = desk.tab;
    let asks = desk.asks_not_waiting_on_asker();
    let to_waiting = cx.listener(|desk, _: &ClickEvent, _, cx| {
        desk.pick_tab(Tab::Waiting, cx);
        cx.notify();
    });
    let to_answered = cx.listener(|desk, _: &ClickEvent, _, cx| {
        desk.pick_tab(Tab::Answered, cx);
        cx.notify();
    });
    let to_saved = cx.listener(|desk, _: &ClickEvent, _, cx| {
        desk.pick_tab(Tab::Saved, cx);
        cx.notify();
    });
    let waiting_chosen = chosen == Tab::Waiting;
    let waiting = design::tab(
        "desk-tab-waiting",
        words::WAITING_ON_YOU,
        waiting_chosen,
        ladder,
        theme,
        to_waiting,
    )
    .flex_none()
    .gap(design::space::XS)
    .when(asks > 0, |tab| {
        tab.child(badge(
            "desk-tab-waiting-count",
            asks.to_string(),
            ladder,
            theme.foreground,
            theme.surface_raised,
        ))
    });
    let answered_chosen = chosen == Tab::Answered;
    let answered = design::tab(
        "desk-tab-answered",
        words::ANSWERED,
        answered_chosen,
        ladder,
        theme,
        to_answered,
    )
    .flex_none();
    let saved_chosen = chosen == Tab::Saved;
    let saved = design::tab(
        "desk-tab-saved",
        words::SAVED,
        saved_chosen,
        ladder,
        theme,
        to_saved,
    )
    .flex_none();
    let bar = design::composite("desk-tabs", Role::TabList, words::DESK)
        .orientation(design::Orientation::Horizontal)
        .wrap()
        .active(chosen.index(), 3)
        .on_move(cx.processor(|desk, index: usize, _, cx| {
            desk.pick_tab(Tab::at(index), cx);
            cx.notify();
        }))
        .on_press(cx.processor(|desk, index: usize, _, cx| {
            desk.pick_tab(Tab::at(index), cx);
            cx.notify();
        }))
        .build();
    design::strip(bar, ladder, theme)
        .child(design::item(waiting, Role::Tab, waiting_chosen))
        .child(design::item(answered, Role::Tab, answered_chosen))
        .child(design::item(saved, Role::Tab, saved_chosen))
        .into_any_element()
}
