//! A forum group's topics: the chat rail beside them on a desktop, the topic rows, a topic's
//! icon, the closed bar, the topic menu and the sheet that creates or edits a topic.
use super::{HEAD_HEIGHT, face, lone_line, when};
use crate::Telegram;
use crate::topics::{GENERAL, Menu, SWATCHES, Sheet, Tone, Topic, Topics, tone};
use crate::words;
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

pub(super) const RAIL_WIDTH: f32 = 72.;
const ROW_HEIGHT: f32 = 64.;
const PHONE_ROW_HEIGHT: f32 = 72.;
const ICON: f32 = 40.;

pub(super) fn tone_colors(tone: Tone, theme: &Theme) -> (Hsla, Hsla) {
    match tone {
        Tone::Neutral => (theme.surface_raised, theme.muted),
        Tone::Warning => (theme.warning_soft, theme.warning),
        Tone::Agent => (theme.agent_soft, theme.agent),
        Tone::Success => (theme.success_soft, theme.success),
        Tone::Danger => (theme.danger_soft, theme.danger),
    }
}

pub(super) fn icon(
    view: &Telegram,
    id: i32,
    title: &str,
    color: i32,
    emoji: Option<i64>,
    side: f32,
    theme: &Theme,
) -> Div {
    let (ground, ink) = tone_colors(tone(color), theme);
    let alt = emoji.and_then(|emoji| view.forum.icons.alts.get(&emoji).cloned());
    let shape = div()
        .size(px(side))
        .flex_none()
        .rounded_full()
        .bg(ground)
        .text_color(ink)
        .flex()
        .items_center()
        .justify_center()
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(side * 0.45));
    match (alt, id == GENERAL) {
        (Some(alt), _) => shape.child(alt),
        (None, true) => shape.child(design::icon("hash", design::rem(f64::from(side) * 0.45))),
        (None, false) => shape.child(
            title
                .chars()
                .next()
                .map(|first| first.to_uppercase().collect::<String>())
                .unwrap_or_default(),
        ),
    }
}

pub(super) fn rail(
    view: &Telegram,
    open: crate::chats::Peer,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Stateful<Div> {
    let faces = view.chats.dialogs.iter().map(|dialog| {
        let peer = dialog.peer;
        let selected = peer == open;
        div()
            .id(format!("rail-{}", peer.key()))
            .flex_none()
            .p(px(4.))
            .rounded(px(14.))
            .when(selected, |slot| slot.bg(theme.surface_raised))
            .cursor_pointer()
            .role(Role::Button)
            .aria_label(view.peer_name(peer))
            .focusable()
            .on_click(cx.listener(move |view: &mut Telegram, _, _, cx| view.open_chat(peer, cx)))
            .child(face(view, peer, 44., theme.background, theme))
    });
    div()
        .id("rail")
        .w(px(RAIL_WIDTH))
        .flex_none()
        .h_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.))
        .py(px(10.))
        .border_r_1()
        .border_color(theme.border)
        .children(faces)
}

pub(super) fn pane(
    view: &Telegram,
    topics: &Topics,
    beside_chat: bool,
    touch: bool,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Div {
    let open = view.history.as_ref().and_then(|history| history.topic);
    let pinned: Vec<&Topic> = topics.list.iter().filter(|topic| topic.pinned).collect();
    let rest: Vec<&Topic> = topics.list.iter().filter(|topic| !topic.pinned).collect();
    let mut rows = div().flex().flex_col().pb(px(8.));
    if !pinned.is_empty() {
        rows = rows.child(section(words::PINNED, Some("pin"), theme));
        rows = rows.children(
            pinned
                .iter()
                .map(|topic| row(view, topic, open, touch, theme, cx)),
        );
        rows = rows.child(section(words::TOPICS, None, theme));
    }
    rows = rows.children(
        rest.iter()
            .map(|topic| row(view, topic, open, touch, theme, cx)),
    );
    if !topics.loaded {
        rows = rows.child(
            div()
                .p(px(16.))
                .child(lone_line(words::READING_TOPICS, theme)),
        );
    }
    if topics.loaded && topics.list.is_empty() {
        rows = rows.child(div().p(px(16.)).child(lone_line(words::NO_TOPICS, theme)));
    }
    let list = div()
        .id("topics")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .on_scroll_wheel(
            cx.listener(|view: &mut Telegram, event: &ScrollWheelEvent, _, cx| {
                let scrolling_down = event.delta.pixel_delta(px(1.)).y < px(0.);
                let more = view.forum.open.as_ref().is_some_and(|topics| topics.more);
                if scrolling_down && more {
                    view.read_topics(true, cx);
                }
            }),
        )
        .child(rows);
    let pane = div().h_full().flex().flex_col();
    let pane = match beside_chat {
        true => pane
            .w(px(super::LIST_WIDTH))
            .flex_none()
            .border_r_1()
            .border_color(theme.border),
        false => pane.flex_1(),
    };
    pane.child(head(view, topics, touch, ladder, theme, cx))
        .children(super::strips(view, theme))
        .child(list)
}

fn head(
    view: &Telegram,
    topics: &Topics,
    touch: bool,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Div {
    let head = div()
        .h(HEAD_HEIGHT)
        .flex_none()
        .flex()
        .items_center()
        .gap(px(8.))
        .pl(px(8.))
        .pr(px(12.))
        .border_b_1()
        .border_color(theme.border)
        .child(design::icon_button(
            "topics-back",
            design::icon("chevron-left", design::rem(22.)),
            words::BACK,
            ladder,
            theme,
            cx.listener(|view: &mut Telegram, _, _, cx| view.close_forum(cx)),
        ))
        .child(face(view, topics.peer, 36., theme.background, theme))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .truncate()
                        .text_size(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(view.peer_name(topics.peer)),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme.muted)
                        .child(words::TOPICS),
                ),
        )
        .child(
            design::icon_button(
                "topic-new",
                design::icon("plus", design::rem(20.)),
                words::NEW_TOPIC,
                ladder,
                theme,
                cx.listener(|view: &mut Telegram, _, _, cx| view.start_topic_sheet(Sheet::New, cx)),
            )
            .enabled(view.live.ready),
        );
    match touch {
        true => head.pr(design::CAPSULE_CLEARANCE),
        false => head,
    }
}

fn section(label: &'static str, icon: Option<&str>, theme: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .px(px(20.))
        .pt(px(10.))
        .pb(px(6.))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.muted)
        .children(icon.map(|icon| design::icon(icon, design::rem(12.))))
        .child(label)
}

fn row(
    view: &Telegram,
    topic: &Topic,
    open: Option<i32>,
    touch: bool,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Stateful<Div> {
    let id = topic.id;
    let selected = open == Some(id);
    let (ground, ink, quiet) = match (selected, theme.dark) {
        (true, false) => (
            theme.foreground,
            theme.background,
            theme.background.opacity(0.72),
        ),
        (true, true) => (theme.surface_raised, theme.foreground, theme.muted),
        (false, _) => (theme.background, theme.foreground, theme.muted),
    };
    let muted = topic.muted_until > super::now(view);
    let mut name_line = div().flex().items_center().gap(px(6.));
    if topic.closed {
        name_line = name_line.child(design::icon("lock", design::rem(13.)).text_color(quiet));
    }
    name_line = name_line.child(
        div()
            .min_w_0()
            .truncate()
            .text_size(px(14.5))
            .font_weight(FontWeight::SEMIBOLD)
            .child(topic.title.clone()),
    );
    if muted {
        name_line = name_line.child(design::icon("bell-off", design::rem(13.)).text_color(quiet));
    }
    let preview = topic.last.as_ref().map(|last| {
        let (_, gist) = super::list::gist(view, last);
        let speaker = match last.out {
            true => Some(words::YOU.to_owned()),
            false => last.service.is_none().then(|| view.peer_name(last.sender)),
        };
        div()
            .flex()
            .gap(px(5.))
            .children(speaker.map(|speaker| div().text_color(ink).child(words::speaker(&speaker))))
            .child(div().min_w_0().truncate().child(gist))
    });
    let mut badges = div().flex_none().flex().items_center().gap(px(6.));
    if topic.mentions > 0 {
        badges = badges.child(pill("@".into(), ground, ink, theme, false));
    }
    if topic.unread > 0 {
        badges = badges.child(pill(
            design::grouped(topic.unread as u64),
            ground,
            ink,
            theme,
            muted,
        ));
    }
    let height = match touch {
        true => PHONE_ROW_HEIGHT,
        false => ROW_HEIGHT,
    };
    let row = div()
        .id(format!("topic-{id}"))
        .h(px(height))
        .flex_none()
        .mx(px(8.))
        .px(px(12.))
        .rounded(px(12.))
        .bg(ground)
        .text_color(ink)
        .flex()
        .items_center()
        .gap(px(12.))
        .cursor_pointer()
        .role(Role::Button)
        .focusable()
        .on_click(cx.listener(move |view: &mut Telegram, _, _, cx| view.open_topic(id, cx)));
    let row = match selected {
        true => row,
        false => {
            let hover = theme.hover;
            row.hover(move |style| style.bg(hover))
        }
    };
    row.child(icon(
        view,
        id,
        &topic.title,
        topic.color,
        topic.emoji,
        ICON,
        theme,
    ))
    .child(
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().flex_1().min_w_0().child(name_line))
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(12.))
                            .text_color(quiet)
                            .child(when(view, topic.date)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(13.5))
                            .text_color(quiet)
                            .children(preview),
                    )
                    .child(badges),
            ),
    )
}

fn pill(text: String, ground: Hsla, ink: Hsla, theme: &Theme, muted: bool) -> Div {
    let (fill, letters) = match muted {
        true => (theme.surface_raised, theme.muted),
        false => (ink, ground),
    };
    div()
        .min_w(px(20.))
        .h(px(20.))
        .px(px(6.))
        .rounded_full()
        .bg(fill)
        .text_color(letters)
        .text_size(px(11.5))
        .font_weight(FontWeight::SEMIBOLD)
        .flex()
        .items_center()
        .justify_center()
        .child(text)
}

pub(super) fn closed_bar(
    view: &Telegram,
    topic: &Topic,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Div {
    let id = topic.id;
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(10.))
        .px(px(16.))
        .py(px(14.))
        .border_t_1()
        .border_color(theme.border)
        .text_color(theme.muted)
        .child(design::icon("lock", design::rem(15.)))
        .child(words::TOPIC_IS_CLOSED)
        .children(view.may_change_topic(topic).then(|| {
            design::button(
                "topic-reopen",
                words::REOPEN,
                ladder,
                theme,
                cx.listener(move |view: &mut Telegram, _, _, cx| view.close_topic(id, false, cx)),
            )
            .enabled(view.live.ready)
        }))
}

struct Action {
    id: &'static str,
    label: &'static str,
    icon: &'static str,
    danger: bool,
    act: fn(&mut Telegram, i32, &mut Context<Telegram>),
}

fn actions(view: &Telegram, topic: &Topic) -> Vec<Action> {
    let changes = view.may_change_topic(topic);
    let manages = view.manages_topics();
    let muted = topic.muted_until > super::now(view);
    let mut actions = Vec::new();
    if changes {
        actions.push(Action {
            id: "edit",
            label: words::EDIT_TOPIC,
            icon: "pencil",
            danger: false,
            act: |view, id, cx| view.start_topic_sheet(Sheet::Edit(id), cx),
        });
    }
    if manages {
        actions.push(match topic.pinned {
            true => Action {
                id: "unpin",
                label: words::UNPIN,
                icon: "pin-off",
                danger: false,
                act: |view, id, cx| view.pin_topic(id, false, cx),
            },
            false => Action {
                id: "pin",
                label: words::PIN,
                icon: "pin",
                danger: false,
                act: |view, id, cx| view.pin_topic(id, true, cx),
            },
        });
    }
    actions.push(match muted {
        true => Action {
            id: "unmute",
            label: words::UNMUTE,
            icon: "bell",
            danger: false,
            act: |view, id, cx| view.mute_topic(id, false, cx),
        },
        false => Action {
            id: "mute",
            label: words::MUTE,
            icon: "bell-off",
            danger: false,
            act: |view, id, cx| view.mute_topic(id, true, cx),
        },
    });
    if changes {
        actions.push(match topic.closed {
            true => Action {
                id: "reopen",
                label: words::REOPEN_TOPIC,
                icon: "lock-open",
                danger: false,
                act: |view, id, cx| view.close_topic(id, false, cx),
            },
            false => Action {
                id: "close",
                label: words::CLOSE_TOPIC,
                icon: "lock",
                danger: false,
                act: |view, id, cx| view.close_topic(id, true, cx),
            },
        });
    }
    if manages && topic.id != GENERAL {
        actions.push(Action {
            id: "delete",
            label: words::DELETE_TOPIC,
            icon: "trash-2",
            danger: true,
            act: |view, id, cx| view.delete_topic(id, cx),
        });
    }
    actions
}

pub(super) fn menu_button(
    view: &Telegram,
    topic: i32,
    touch: bool,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> impl IntoElement {
    design::icon_button(
        "topic-menu",
        design::icon("ellipsis-vertical", design::rem(20.)),
        words::TOPIC_ACTIONS,
        ladder,
        theme,
        cx.listener(move |view: &mut Telegram, event: &ClickEvent, _, cx| {
            let at = (!touch).then(|| event.position());
            view.menu_for_topic(topic, at, cx)
        }),
    )
    .enabled(view.live.ready)
}

fn menu_topic<'a>(view: &'a Telegram, menu: &Menu) -> Option<&'a Topic> {
    view.forum.open.as_ref()?.get(menu.topic)
}

pub(super) fn with_menu(
    view: &Telegram,
    page: AnyElement,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> AnyElement {
    let opened = view
        .forum
        .menu
        .and_then(|menu| Some((menu.at?, menu_topic(view, &menu)?)));
    let menu = opened.map(|(at, topic)| {
        let id = topic.id;
        actions(view, topic).into_iter().fold(
            design::menu("topic-menu-list", words::TOPIC_ACTIONS, at, theme),
            |menu, action| {
                let act = action.act;
                let item = design::menu_item(
                    format!("topic-menu/{}", action.id),
                    action.label,
                    ladder,
                    theme,
                    cx.listener(move |view: &mut Telegram, _, _, cx| act(view, id, cx)),
                )
                .icon(action.icon);
                menu.item(match action.danger {
                    true => item.danger(),
                    false => item,
                })
            },
        )
    });
    let dismiss = cx.listener(|view: &mut Telegram, _: &(), _, cx| view.close_topic_menu(cx));
    modal_overlay("topic-menu-overlay", words::TOPIC_ACTIONS, page, menu)
        .on_dismiss(dismiss)
        .into_any_element()
}

pub(super) fn sheet(
    view: &Telegram,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Option<AnyElement> {
    if view.forum.editing.is_some() {
        return Some(edit_sheet(view, ladder, theme, cx));
    }
    let menu = view.forum.menu.filter(|menu| menu.at.is_none())?;
    let topic = menu_topic(view, &menu)?;
    let id = topic.id;
    let rows = actions(view, topic).into_iter().map(|action| {
        let act = action.act;
        let row = design::sheet_row(
            format!("topic-menu/{}", action.id),
            action.label,
            ladder,
            theme,
            cx.listener(move |view: &mut Telegram, _, _, cx| act(view, id, cx)),
        )
        .icon(action.icon);
        match action.danger {
            true => row.danger(),
            false => row,
        }
    });
    let dismiss = cx.listener(|view: &mut Telegram, _: &(), _, cx| view.close_topic_menu(cx));
    Some(
        design::sheet("topic-actions", words::TOPIC_ACTIONS, ladder, theme)
            .on_dismiss(dismiss)
            .child(
                design::sheet_head("topic-actions-head", theme).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(icon(
                            view,
                            id,
                            &topic.title,
                            topic.color,
                            topic.emoji,
                            32.,
                            theme,
                        ))
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(topic.title.clone()),
                        ),
                ),
            )
            .children(rows)
            .into_any_element(),
    )
}

fn edit_sheet(
    view: &Telegram,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> AnyElement {
    let editing = view.forum.editing.as_ref().unwrap();
    let (title, verb, id) = match editing.sheet {
        Sheet::New => (words::NEW_TOPIC, words::CREATE, 0),
        Sheet::Edit(id) => (words::EDIT_TOPIC, words::SAVE, id),
    };
    let busy = editing.busy;
    let typed = view.forum.title.text();
    let preview = icon(view, id, &typed, editing.color, editing.emoji, 56., theme);
    let name = Input::new("topic-title", &view.forum.title, words::TOPIC_NAME)
        .placeholder(words::TOPIC_NAME)
        .disabled(busy)
        .on_submit(cx.listener(|view: &mut Telegram, _, _, cx| view.save_topic_sheet(cx)));
    let swatches = (editing.sheet == Sheet::New).then(|| {
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(theme.muted)
                    .child(words::TOPIC_COLOR),
            )
            .child(
                div()
                    .flex()
                    .gap(px(10.))
                    .children(SWATCHES.iter().zip(words::COLOR_NAMES).map(
                        |((tone, color), name)| {
                            let (ground, _) = tone_colors(*tone, theme);
                            let color = *color;
                            let chosen = editing.color == color;
                            div()
                                .id(format!("topic-color-{name}"))
                                .size(px(28.))
                                .rounded_full()
                                .bg(ground)
                                .border_1()
                                .border_color(theme.border_strong)
                                .when(chosen, |swatch| {
                                    swatch.border_2().border_color(theme.foreground)
                                })
                                .cursor_pointer()
                                .role(Role::Button)
                                .aria_label(name)
                                .focusable()
                                .on_click(cx.listener(move |view: &mut Telegram, _, _, cx| {
                                    view.pick_topic_color(color, cx)
                                }))
                        },
                    )),
            )
    });
    let none = div()
        .id("topic-emoji-none")
        .size(px(36.))
        .rounded(px(8.))
        .flex()
        .items_center()
        .justify_center()
        .when(editing.emoji.is_none(), |cell| {
            cell.bg(theme.surface_raised)
        })
        .cursor_pointer()
        .role(Role::Button)
        .aria_label(words::NO_ICON)
        .focusable()
        .on_click(cx.listener(|view: &mut Telegram, _, _, cx| view.pick_topic_emoji(None, cx)))
        .child(design::icon("ban", design::rem(16.)).text_color(theme.muted));
    let emojis = view.forum.icons.order.iter().filter_map(|emoji| {
        let alt = view.forum.icons.alts.get(emoji)?.clone();
        let emoji = *emoji;
        let chosen = editing.emoji == Some(emoji);
        Some(
            div()
                .id(format!("topic-emoji-{emoji}"))
                .size(px(36.))
                .rounded(px(8.))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(20.))
                .when(chosen, |cell| cell.bg(theme.surface_raised))
                .cursor_pointer()
                .role(Role::Button)
                .aria_label(alt.clone())
                .focusable()
                .on_click(cx.listener(move |view: &mut Telegram, _, _, cx| {
                    view.pick_topic_emoji(Some(emoji), cx)
                }))
                .child(alt),
        )
    });
    let icons = div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme.muted)
                .child(words::TOPIC_ICON),
        )
        .child(
            div()
                .id("topic-emojis")
                .max_h(px(180.))
                .overflow_y_scroll()
                .flex()
                .flex_wrap()
                .gap(px(4.))
                .child(none)
                .children(emojis),
        );
    let cancel = design::button(
        "topic-cancel",
        words::CANCEL,
        ladder,
        theme,
        cx.listener(|view: &mut Telegram, _, _, cx| view.cancel_topic_sheet(cx)),
    )
    .kind(design::Kind::Quiet)
    .enabled(!busy);
    let save = design::button(
        "topic-save",
        verb,
        ladder,
        theme,
        cx.listener(|view: &mut Telegram, _, _, cx| view.save_topic_sheet(cx)),
    )
    .kind(design::Kind::Primary)
    .enabled(!busy && view.live.ready && !typed.trim().is_empty())
    .busy(busy);
    let dismiss = cx.listener(|view: &mut Telegram, _: &(), _, cx| view.cancel_topic_sheet(cx));
    design::sheet("topic-sheet", title, ladder, theme)
        .on_dismiss(dismiss)
        .child(design::sheet_title(
            "topic-sheet-head",
            title,
            ladder,
            theme,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(design::space::LG)
                .p(design::SHEET_INSET)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(14.))
                        .child(preview)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(design::field(name, ladder, theme).into_element()),
                        ),
                )
                .children(swatches)
                .child(icons)
                .child(design::form_verbs(cancel, save)),
        )
        .into_any_element()
}
