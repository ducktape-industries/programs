//! How the page reads, alike on a desktop and a phone: how this device stands, with its press and the
//! question before that, and a row a device.
use mls_client::{Listed, Stands};
use view::design::{Kind, Ladder, Lead, Nav, placeholder};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::words::Press;
use crate::{Asked, EncryptionKey, Ended, words};

const PRESS: &str = "key-press";
const GOES_ON: &str = "key-goes-on";

struct Page<'a> {
    view: &'a EncryptionKey,
    ladder: &'a Ladder,
    theme: &'a Theme,
}

fn is_by_keys(pressed: &ClickEvent) -> bool {
    matches!(pressed, ClickEvent::Keyboard(_))
}

impl Page<'_> {
    fn body(&self, cx: &mut Context<EncryptionKey>) -> AnyElement {
        let (ladder, theme) = (self.ladder, self.theme);
        let again = cx.listener(|view: &mut EncryptionKey, _: &ClickEvent, _, cx| view.read(cx));
        match (&self.view.devices, self.view.nobody()) {
            (None, Some(nobody)) => {
                let what = say!(which_devices_have_your_key);
                let screen = nobody.screen("key-nobody", "key-round", what, ladder, theme, cx);
                screen.into_any_element()
            }
            (None, None) => {
                let list = design::coming("key-reading", say!(reading), ladder, theme);
                list.rows(Lead::Nothing, placeholder::ROWS)
                    .build()
                    .into_any_element()
            }
            (Some(Err(refused)), _) => {
                let why = words::unread(say!(your_devices_did_not_read), &refused.message);
                design::refused("key", why, ladder, theme, again).into_any_element()
            }
            (Some(Ok(devices)), _) => {
                let head = design::section_head("key-devices", say!(your_devices), ladder, theme);
                div()
                    .flex()
                    .flex_col()
                    .child(self.stands(cx))
                    .child(head)
                    .children(devices.iter().map(|device| self.device(device)))
                    .into_any_element()
            }
        }
    }

    fn stands(&self, cx: &mut Context<EncryptionKey>) -> Div {
        let (ladder, theme) = (self.ladder, self.theme);
        let block = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(design::space::XS)
            .p(design::space::BLOCK);
        let lines = || div().flex().flex_col().gap(design::space::XXS);
        let said = |title: &'static str, detail: &'static str| {
            let title = design::heading("key-stands", title, 2, theme);
            let detail = div()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(detail);
            lines().child(title).child(detail)
        };
        let stands = match &self.view.ended {
            None => {
                let fill = theme.surface_raised;
                let title = placeholder::line(design::text::BODY, placeholder::TITLE, fill);
                let detail = placeholder::line(ladder.secondary, placeholder::CAPTION, fill);
                let shapes = lines().child(title).child(detail);
                let reading = placeholder::region("key-checking", say!(reading), shapes);
                return block.child(reading.w_full());
            }
            Some(Ended::Unsupported) => {
                let (title, detail) = (
                    say!(this_device_waits_for_your),
                    say!(update_the_app_to_get),
                );
                return block.child(said(title, detail));
            }
            Some(Ended::Refused(why)) => {
                let why = words::unread(say!(your_encryption_key_did_not), why);
                let again = cx.listener(|view: &mut EncryptionKey, _: &ClickEvent, _, cx| {
                    view.passes(cx);
                });
                return div().child(design::refused("key-pass", why, ladder, theme, again));
            }
            Some(Ended::Stands(stands)) => *stands,
        };
        let (title, detail) = words::stands(stands);
        let block = block.child(said(title, detail));
        let Some(press) = words::press(stands) else {
            return block;
        };
        match self.view.asked.filter(|asked| asked.over == stands) {
            Some(asked) => block.child(self.question(asked, &press, cx)),
            None => {
                let asks = cx.listener(
                    move |view: &mut EncryptionKey, pressed: &ClickEvent, window, cx| {
                        view.asks(Some(stands), cx);
                        if is_by_keys(pressed) {
                            window.focus(GOES_ON);
                        }
                    },
                );
                block.child(design::button(PRESS, press.label, ladder, theme, asks))
            }
        }
    }

    fn question(
        &self,
        asked: Asked,
        press: &Press,
        cx: &mut Context<EncryptionKey>,
    ) -> Stateful<Div> {
        let (ladder, theme) = (self.ladder, self.theme);
        let over: Stands = asked.over;
        let goes_on = cx.listener(move |view: &mut EncryptionKey, _: &ClickEvent, _, cx| {
            view.goes_on(over, cx);
        });
        let leave = cx.listener(
            |view: &mut EncryptionKey, pressed: &ClickEvent, window, cx| {
                view.asks(None, cx);
                if is_by_keys(pressed) {
                    window.focus(PRESS);
                }
            },
        );
        let goes_on = design::button(GOES_ON, press.label, ladder, theme, goes_on)
            .kind(Kind::Primary)
            .busy(asked.is_sent);
        let leave = design::button("key-leaves", say!(cancel), ladder, theme, leave)
            .kind(Kind::Quiet)
            .enabled(!asked.is_sent);
        let verbs = div().flex().gap(design::space::XS);
        div()
            .id("key-question")
            .role(Role::Group)
            .aria_label(design::heard([
                press.asked.to_owned(),
                press.said.to_owned(),
            ]))
            .flex()
            .flex_col()
            .gap(design::space::XS)
            .p(design::space::SM)
            .border_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .child(div().font_weight(FontWeight::SEMIBOLD).child(press.asked))
            .child(press.said)
            .child(verbs.child(goes_on).child(leave))
    }

    fn device(&self, device: &Listed) -> Stateful<Div> {
        let (ladder, theme) = (self.ladder, self.theme);
        let is_this = self.view.is_this(device);
        let this = match &self.view.ended {
            Some(Ended::Stands(stands)) if is_this => Some(*stands),
            _ => None,
        };
        let id = format!("key-device-{}", device.index);
        let mark = is_this.then(|| {
            let id = format!("{id}-this");
            design::badge(
                id,
                say!(this_device),
                ladder,
                theme.accent,
                theme.accent_soft,
            )
        });
        let name = design::row_title(words::name(device), ladder, theme);
        let title = design::wraps(div(), ladder)
            .flex()
            .items_center()
            .gap(design::space::SM)
            .min_w_0()
            .child(name.font_weight(FontWeight::MEDIUM))
            .children(mark);
        let caption = design::row_caption(words::device(device.key, this), ladder, theme);
        design::row(id, ladder, theme)
            .min_h(ladder.row_tall)
            .child(design::row_words(title).child(caption))
    }
}

impl Render for EncryptionKey {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let page = Page {
            view: self,
            ladder: &ladder,
            theme: &theme,
        };
        let body = div()
            .id("key-body")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(page.body(cx));
        let title = say!(encryption_key);
        div()
            .id("encryption-key")
            .relative()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(design::page("key-page", title, Nav::Child, &ladder, &theme).child(body))
    }
}
