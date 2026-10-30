//! Signing in on the kit: a page header over one form column, the phone number with its
//! country, then the code, then the password.
use super::{HEAD_HEIGHT, connect_button, strips};
use crate::{Telegram, login::Screen, words};
use view::prelude::*;
use view::{Div, Stateful};

const FORM_WIDTH: f32 = 360.;

pub(super) fn page(
    view: &Telegram,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Stateful<Div> {
    let can_go_back = !matches!(view.screen, Screen::Phone);
    let enabled = view.live.ready && !view.login_busy();
    let (heading, form) = match view.screen {
        Screen::Phone => (
            words::SIGN_IN_TITLE,
            phone(view, enabled, ladder, theme, cx),
        ),
        Screen::Code { email } => (
            words::CODE_TITLE,
            code(view, email, enabled, ladder, theme, cx),
        ),
        Screen::Password => (
            words::PASSWORD_TITLE,
            password(view, enabled, ladder, theme, cx),
        ),
        Screen::Chats => (words::SIGN_IN_TITLE, div()),
    };
    let form = form.children(
        strips(view, theme)
            .into_iter()
            .map(|strip| strip.mx_0().mb_0()),
    );
    let form = form.children(connect_button(view, ladder, theme, cx));
    let refused_keys_removal_on_phone = matches!(view.screen, Screen::Phone)
        && view
            .live
            .unconfirmed_keys_removal
            .as_ref()
            .is_some_and(|removal| removal.refused);
    let form = form.when(refused_keys_removal_on_phone, |form| {
        form.child(design::button(
            "remove-keys-again",
            words::REMOVE_KEYS_AGAIN,
            ladder,
            theme,
            cx.listener(|view: &mut Telegram, _, _, cx| view.remove_keys_from_key_store(cx)),
        ))
    });
    let head = div()
        .h(HEAD_HEIGHT)
        .flex_none()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .border_b_1()
        .border_color(theme.border)
        .children(can_go_back.then(|| {
            design::icon_button(
                "sign-in-back",
                design::icon("chevron-left", ladder.icon),
                words::BACK,
                ladder,
                theme,
                cx.listener(|view: &mut Telegram, _, _, cx| {
                    view.screen = Screen::Phone;
                    view.failed = None;
                    cx.notify();
                }),
            )
        }))
        .child(design::heading("sign-in-title", heading, 1, theme).flex_none())
        .children(view.live.ready.then(|| {
            div()
                .ml_auto()
                .min_w_0()
                .truncate()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(view.status.clone())
        }));
    let head = match ladder.touch {
        true => head.pr(design::CAPSULE_CLEARANCE),
        false => head,
    };
    let column = match ladder.touch {
        true => form.w_full().mt(design::space::BLOCK),
        false => form.w(px(FORM_WIDTH)).max_w_full().my(design::space::XL),
    };
    div()
        .id("sign-in")
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .child(head)
        .child(div().flex().justify_center().child(column))
}

fn form() -> Div {
    div()
        .flex()
        .flex_col()
        .gap(design::space::BLOCK)
        .px(design::space::BLOCK)
}

fn next(
    id: &'static str,
    label: &'static str,
    ready: bool,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> impl IntoElement {
    div().flex().child(
        design::button(
            id,
            label,
            ladder,
            theme,
            cx.listener(|view: &mut Telegram, _, _, cx| view.submit_login(cx)),
        )
        .kind(match ready {
            true => design::Kind::Primary,
            false => design::Kind::Plain,
        }),
    )
}

fn shown(
    label: &'static str,
    text: &str,
    known: bool,
    ladder: &design::Ladder,
    theme: &Theme,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(
            div()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(label),
        )
        .child(
            div()
                .min_h(ladder.control)
                .px(design::space::LG)
                .flex()
                .items_center()
                .border_1()
                .border_color(theme.border_strong)
                .text_type(ladder.body)
                .text_color(match known {
                    true => theme.foreground,
                    false => theme.muted,
                })
                .child(text.to_owned()),
        )
}

fn phone(
    view: &Telegram,
    enabled: bool,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Div {
    let typed = view.phone.text();
    let country = crate::countries::of(&typed);
    form()
        .child(design::quiet(words::SIGN_IN_LEAD, theme))
        .child(shown(
            words::COUNTRY_LABEL,
            country.unwrap_or(words::COUNTRY_FROM_CODE),
            country.is_some(),
            ladder,
            theme,
        ))
        .child(
            design::field(
                Input::new("phone", &view.phone, words::PHONE_LABEL)
                    .placeholder(words::PHONE_EXAMPLE)
                    .disabled(!enabled)
                    .on_submit(cx.listener(|view: &mut Telegram, _, _, cx| view.submit_login(cx))),
                ladder,
                theme,
            )
            .label(words::PHONE_LABEL),
        )
        .child(next(
            "login",
            words::NEXT,
            enabled && !typed.trim().is_empty(),
            ladder,
            theme,
            cx,
        ))
        .child(design::quiet(words::SIGNUP, theme))
}

fn code(
    view: &Telegram,
    email: bool,
    enabled: bool,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Div {
    let typed = view
        .code
        .text()
        .chars()
        .filter(char::is_ascii_digit)
        .count();
    let all_typed = typed >= view.live.code_length;
    let lead = match (email, view.live.code_by_sms) {
        (true, _) => words::EMAIL_CODE_LEAD,
        (false, true) => words::SMS_CODE_LEAD,
        (false, false) => words::CODE_LEAD,
    };
    let sms = (!email && view.live.sms_next).then(|| {
        div()
            .id("send-sms")
            .min_h(ladder.hit)
            .flex()
            .items_center()
            .text_type(ladder.caption)
            .font_family(design::fonts::FAMILY_MONO)
            .text_color(theme.muted)
            .underline()
            .cursor_pointer()
            .role(Role::Button)
            .focusable()
            .on_click(cx.listener(|view: &mut Telegram, _, _, cx| view.resend_code(cx)))
            .child(words::SEND_BY_SMS)
    });
    form()
        .child(
            div()
                .flex()
                .items_center()
                .gap(design::space::XXS)
                .child(design::mono(view.live.phone.clone()))
                .child(design::icon_button(
                    "change-number",
                    design::icon("pencil", ladder.icon),
                    words::OTHER_NUMBER,
                    ladder,
                    theme,
                    cx.listener(|view: &mut Telegram, _, _, cx| {
                        view.screen = Screen::Phone;
                        view.failed = None;
                        cx.notify();
                    }),
                )),
        )
        .child(
            design::field(
                Input::new("code", &view.code, words::CODE_LABEL)
                    .disabled(!enabled)
                    .on_submit(cx.listener(|view: &mut Telegram, _, _, cx| view.submit_login(cx))),
                ladder,
                theme,
            )
            .label(words::CODE_LABEL)
            .mono()
            .caption(lead),
        )
        .child(next(
            "login",
            words::NEXT,
            enabled && all_typed,
            ladder,
            theme,
            cx,
        ))
        .children(sms)
}

fn password(
    view: &Telegram,
    enabled: bool,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Div {
    let hint = view
        .live
        .password
        .as_ref()
        .and_then(|password| password.hint.clone())
        .filter(|hint| !hint.is_empty());
    let shown = view.show_password;
    let field = design::field(
        Input::new("password", &view.password, words::PASSWORD_LABEL)
            .secure(!shown)
            .disabled(!enabled)
            .on_submit(cx.listener(|view: &mut Telegram, _, _, cx| view.submit_login(cx))),
        ladder,
        theme,
    )
    .label(words::PASSWORD_LABEL)
    .when_some(hint, |field, hint| field.caption(words::hint(&hint)));
    form()
        .child(design::quiet(words::PASSWORD_LEAD, theme))
        .child(
            div()
                .flex()
                .items_start()
                .gap(design::space::XXS)
                .child(div().flex_1().min_w_0().child(field))
                .child(div().pt(design::space::LG).child(design::icon_button(
                    "show-password",
                    design::icon(
                        match shown {
                            true => "eye-off",
                            false => "eye",
                        },
                        ladder.icon,
                    ),
                    words::SHOW_PASSWORD,
                    ladder,
                    theme,
                    cx.listener(|view: &mut Telegram, _, _, cx| {
                        view.show_password = !view.show_password;
                        cx.notify();
                    }),
                ))),
        )
        .child(next("login", words::SIGN_IN, enabled, ladder, theme, cx))
}
