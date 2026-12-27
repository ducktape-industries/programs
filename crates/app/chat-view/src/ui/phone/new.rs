//! New channel (Expo `app/(tabs)/chat/new.tsx`, board 54): a name and who may post, Create in the
//! title row, faint and saying why without an account; the program's refusal under the field,
//! verbatim. Create sends the form (`Chat::create`), and the channel it made opens in its place.
use view::prelude::*;
use view::{Div, Stateful};

use crate::words;
use crate::{ChannelCreate, Chat};
use view::FontWeight;
use view::design::Ladder;

pub(super) fn screen(
    chat: &Chat,
    back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let Some(create) = &chat.create else {
        return div().into_any_element();
    };
    let account = chat.session.connected && chat.holds_account();
    let why = chat.nobody().map(|nobody| {
        div()
            .id("chat-new-nobody")
            .text_type(ladder.caption)
            .text_color(theme.muted)
            .child(nobody.before(&words::TO_CREATE))
    });
    design::page(
        "chat-new-page",
        words::NEW_CHANNEL,
        design::Nav::back(chat.pages().depth(), back),
        ladder,
        theme,
    )
    .trailing(create_button(create, account, cx, theme, ladder))
    .child(
        div()
            .id("chat-new-form")
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(design::space::BLOCK)
            .p(design::space::BLOCK)
            .child(name_field(create, account, cx, theme, ladder))
            .children(why)
            .child(policy(create, cx, theme, ladder))
            .child(crate::ui::dialogs::invites(
                chat,
                create,
                design::field(crate::ui::dialogs::invite_input(create), ladder, theme)
                    .label(words::INVITE_PEOPLE)
                    .into_any_element(),
                cx,
                theme,
                ladder,
            )),
    )
    .into_any_element()
}

fn create_button(
    create: &ChannelCreate,
    account: bool,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let enabled = account && !create.name.is_blank() && !create.busy;
    let label = match create.busy {
        true => says!("Creating", "만드는 중"),
        false => says!("Create", "만들기"),
    };
    let button = div()
        .id("create")
        .h(ladder.hit)
        .px(design::space::SM)
        .flex()
        .flex_none()
        .items_center()
        .text_type(ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .text_color(if enabled {
            theme.foreground
        } else {
            theme.faint
        })
        .role(Role::Button)
        .aria_label(label)
        .aria_disabled(!enabled)
        .aria_busy(create.busy)
        .child(design::said_in_turn(
            [says!("Create", "만들기"), says!("Creating", "만드는 중")],
            create.busy,
            ladder.body.size,
            theme.muted,
        ));
    match enabled {
        true => design::pressed(button.focusable(), ladder).on_click(cx.listener(
            |chat, _: &ClickEvent, _window, cx| {
                cx.notify();
                chat.create_channel(cx)
            },
        )),
        false => button,
    }
}

fn name_field(
    create: &ChannelCreate,
    account: bool,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let submit = cx.listener(|chat, _: &(), _window, cx| {
        cx.notify();
        chat.create_channel(cx)
    });
    let input = Input::new("chat-new-name", &create.name, words::NAME);
    let input = match account {
        true => input.on_submit(submit),
        false => input,
    };
    let problem = create.problem.as_ref().map(crate::Unmade::said);
    design::field(input, ladder, theme)
        .label(words::NAME)
        .when_some(problem, design::Field::problem)
        .into_element()
}

fn policy(create: &ChannelCreate, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> Div {
    let pick = cx.processor(|chat, index: usize, _window, cx| {
        if let Some(create) = &mut chat.create {
            create.members_only = index == 1;
        }
        cx.notify();
    });
    let choices = [
        (
            ElementId::from("chat-new-anyone"),
            says!("Anyone", "누구나").into(),
        ),
        (
            ElementId::from("chat-new-members-only"),
            words::MEMBERS_ONLY.into(),
        ),
    ];
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(
            div()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(words::WHO_MAY_POST),
        )
        .child(design::segmented(
            "chat-new-policy",
            words::WHO_MAY_POST,
            ladder,
            theme,
            Some(usize::from(create.members_only)),
            choices,
            pick,
        ))
}
