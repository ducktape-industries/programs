//! Signing in: the phone number with its country, the code in one box per digit, then the password.
use super::{connect_button, strips};
use crate::{Telegram, login::Screen, words};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

const FORM_WIDTH: f32 = 360.;
const FIELD_HEIGHT: f32 = 52.;
const DIGIT_WIDTH: f32 = 48.;
const DIGIT_HEIGHT: f32 = 56.;
const LABEL_RISE: f32 = 9.;

pub(super) fn page(
    view: &Telegram,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Stateful<Div> {
    let can_go_back = !matches!(view.screen, Screen::Phone);
    let enabled = view.live.ready && !view.login_busy();
    let form = match view.screen {
        Screen::Phone => phone(view, enabled, theme, cx),
        Screen::Code { email } => code(view, email, enabled, theme, cx),
        Screen::Password => password(view, enabled, theme, cx),
        Screen::Chats => div(),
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
    div()
        .id("sign-in")
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(56.))
                .flex_none()
                .px(px(16.))
                .flex()
                .items_center()
                .children(can_go_back.then(|| {
                    design::icon_button(
                        "sign-in-back",
                        design::icon("chevron-left", design::rem(22.)),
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
                .children(view.live.ready.then(|| {
                    div()
                        .ml_auto()
                        .text_size(px(12.))
                        .text_color(theme.muted)
                        .child(view.status.clone())
                })),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .justify_center()
                .pt(px(16.))
                .pb(px(40.))
                .px(px(16.))
                .child(form),
        )
}

fn column() -> Div {
    div().w(px(FORM_WIDTH)).flex().flex_col().items_center()
}

fn fieldset() -> Div {
    div()
        .w_full()
        .mt(px(-LABEL_RISE))
        .flex()
        .flex_col()
        .gap(px(10. - LABEL_RISE))
        .mb(px(22.))
}

fn mark(icon: &str, theme: &Theme) -> Div {
    div()
        .size(px(84.))
        .mb(px(22.))
        .rounded_full()
        .bg(theme.foreground)
        .text_color(theme.background)
        .flex()
        .items_center()
        .justify_center()
        .child(design::icon(icon, design::rem(36.)))
}

fn title(text: String) -> Div {
    div()
        .text_size(px(22.))
        .line_height(px(28.))
        .font_weight(FontWeight::BOLD)
        .text_center()
        .child(text)
}

fn lead(text: String, theme: &Theme) -> Div {
    div()
        .mb(px(26.))
        .text_size(px(14.5))
        .line_height(px(21.))
        .text_color(theme.muted)
        .text_center()
        .child(text)
}

fn outlined(label: &'static str, inner: impl IntoElement, focused: bool, theme: &Theme) -> Div {
    let (edge, tone) = match focused {
        true => (theme.foreground, theme.foreground),
        false => (theme.border_strong, theme.muted),
    };
    div()
        .relative()
        .w_full()
        .pt(px(LABEL_RISE))
        .child(
            div()
                .w_full()
                .h(px(FIELD_HEIGHT))
                .px(px(14.))
                .rounded(px(12.))
                .border_1()
                .border_color(edge)
                .flex()
                .items_center()
                .child(inner),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .left(px(11.))
                .px(px(4.))
                .bg(theme.background)
                .text_size(px(12.))
                .line_height(px(LABEL_RISE * 2.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(tone)
                .child(label),
        )
}

fn next(
    id: &'static str,
    label: &'static str,
    ready: bool,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Div {
    let (ground, ink) = match ready {
        true => (theme.foreground, theme.background),
        false => (theme.surface, theme.muted),
    };
    div().w_full().child(
        div()
            .id(id)
            .w_full()
            .h(px(48.))
            .rounded(px(12.))
            .bg(ground)
            .text_color(ink)
            .text_size(px(15.5))
            .font_weight(FontWeight::SEMIBOLD)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .role(Role::Button)
            .focusable()
            .on_click(cx.listener(|view: &mut Telegram, _, _, cx| view.submit_login(cx)))
            .child(label),
    )
}

fn phone(view: &Telegram, enabled: bool, theme: &Theme, cx: &mut Context<Telegram>) -> Div {
    let typed = view.phone.text();
    let country = crate::countries::of(&typed);
    column()
        .child(mark("send", theme))
        .child(title(words::SIGN_IN_TITLE.into()).mb(px(8.)))
        .child(lead(words::SIGN_IN_LEAD.into(), theme))
        .child(
            fieldset()
                .child(outlined(
                    words::COUNTRY_LABEL,
                    div()
                        .text_size(px(16.))
                        .text_color(match country {
                            Some(_) => theme.foreground,
                            None => theme.muted,
                        })
                        .child(country.unwrap_or(words::COUNTRY_FROM_CODE).to_owned()),
                    false,
                    theme,
                ))
                .child(outlined(
                    words::PHONE_LABEL,
                    Input::new("phone", &view.phone, words::PHONE_LABEL)
                        .placeholder(words::PHONE_EXAMPLE)
                        .disabled(!enabled)
                        .flex_1()
                        .border_1()
                        .border_color(theme.background)
                        .bg(theme.background)
                        .text_size(px(16.))
                        .on_submit(
                            cx.listener(|view: &mut Telegram, _, _, cx| view.submit_login(cx)),
                        ),
                    true,
                    theme,
                )),
        )
        .child(next(
            "login",
            words::NEXT,
            enabled && !typed.trim().is_empty(),
            theme,
            cx,
        ))
        .child(
            div()
                .mt(px(18.))
                .text_size(px(12.5))
                .text_color(theme.muted)
                .text_center()
                .child(words::SIGNUP),
        )
}

fn code(
    view: &Telegram,
    email: bool,
    enabled: bool,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Div {
    let typed: Vec<char> = view
        .code
        .text()
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    let length = view.live.code_length.max(typed.len());
    let caret = typed.len();
    let boxes = div().flex().gap(px(10.)).children((0..length).map(|index| {
        let edge = match index == caret {
            true => theme.foreground,
            false => theme.border_strong,
        };
        div()
            .w(px(DIGIT_WIDTH))
            .h(px(DIGIT_HEIGHT))
            .rounded(px(12.))
            .border_1()
            .border_color(edge)
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(24.))
            .font_weight(FontWeight::SEMIBOLD)
            .children(typed.get(index).map(|digit| digit.to_string()))
    }));
    let entry = div().relative().mb(px(22.)).child(boxes).child(
        div().absolute().inset_0().opacity(0.01).child(
            Input::new("code", &view.code, words::CODE_LABEL)
                .disabled(!enabled)
                .size_full()
                .on_submit(cx.listener(|view: &mut Telegram, _, _, cx| view.submit_login(cx))),
        ),
    );
    let all_typed = typed.len() >= view.live.code_length;
    let lead_text = match (email, view.live.code_by_sms) {
        (true, _) => words::EMAIL_CODE_LEAD,
        (false, true) => words::SMS_CODE_LEAD,
        (false, false) => words::CODE_LEAD,
    };
    let sms = (!email && view.live.sms_next).then(|| {
        div()
            .id("send-sms")
            .mt(px(18.))
            .text_size(px(14.))
            .font_weight(FontWeight::MEDIUM)
            .underline()
            .cursor_pointer()
            .role(Role::Button)
            .focusable()
            .on_click(cx.listener(|view: &mut Telegram, _, _, cx| view.resend_code(cx)))
            .child(words::SEND_BY_SMS)
    });
    column()
        .child(mark("smartphone", theme))
        .child(
            div()
                .id("change-number")
                .mb(px(8.))
                .flex()
                .items_center()
                .gap(px(6.))
                .cursor_pointer()
                .role(Role::Button)
                .focusable()
                .aria_label(words::OTHER_NUMBER)
                .on_click(cx.listener(|view: &mut Telegram, _, _, cx| {
                    view.screen = Screen::Phone;
                    view.failed = None;
                    cx.notify();
                }))
                .child(title(view.live.phone.clone()))
                .child(design::icon("pencil", design::rem(15.)).text_color(theme.muted)),
        )
        .child(lead(lead_text.into(), theme))
        .child(entry)
        .child(next("login", words::NEXT, enabled && all_typed, theme, cx))
        .children(sms)
}

fn password(view: &Telegram, enabled: bool, theme: &Theme, cx: &mut Context<Telegram>) -> Div {
    let hint = view
        .live
        .password
        .as_ref()
        .and_then(|password| password.hint.clone())
        .filter(|hint| !hint.is_empty());
    let shown = view.show_password;
    let field = div()
        .flex_1()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(
            Input::new("password", &view.password, words::PASSWORD_LABEL)
                .secure(!shown)
                .disabled(!enabled)
                .flex_1()
                .border_1()
                .border_color(theme.background)
                .bg(theme.background)
                .text_size(px(16.))
                .on_submit(cx.listener(|view: &mut Telegram, _, _, cx| view.submit_login(cx))),
        )
        .child(
            div()
                .id("show-password")
                .cursor_pointer()
                .role(Role::Button)
                .focusable()
                .aria_label(words::SHOW_PASSWORD)
                .text_color(theme.muted)
                .on_click(cx.listener(|view: &mut Telegram, _, _, cx| {
                    view.show_password = !view.show_password;
                    cx.notify();
                }))
                .child(design::icon(
                    match shown {
                        true => "eye-off",
                        false => "eye",
                    },
                    design::rem(17.),
                )),
        );
    column()
        .child(mark("lock", theme))
        .child(title(words::PASSWORD_TITLE.into()).mb(px(8.)))
        .child(lead(words::PASSWORD_LEAD.into(), theme))
        .child(fieldset().child(outlined(words::PASSWORD_LABEL, field, true, theme)))
        .children(hint.map(|hint| {
            div()
                .w_full()
                .mt(px(-12.))
                .mb(px(22.))
                .text_size(px(13.))
                .text_color(theme.muted)
                .child(words::hint(&hint))
        }))
        .child(next("login", words::SIGN_IN, enabled, theme, cx))
}
