//! What the view draws: the circle where the host keeps a place for one over every screen, and on a
//! screen of its own the talks there were (`history`) or one of them whole. What a link's card shows
//! instead is `card`'s.
use view::design::{Ladder, Nav};
use view::methods::OverAll;
use view::prelude::*;
use view::{Div, Rems, Stateful, fitted, sensor};

use crate::{Naming, Quickchats, Rename};

pub(crate) const NAME: &str = "quickchat-name";
pub(crate) const TITLE: &str = "quickchat-title";

const WIDE: Rems = design::rem(760.);

impl Render for Quickchats {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = &window.ladder();
        if let Some(card) = self.in_its_card(ladder, &theme, cx) {
            return card;
        }
        match self.over_all {
            None => {
                return div()
                    .id("quickchat-unplaced")
                    .size_full()
                    .into_any_element();
            }
            Some(OverAll::Here { .. }) => return self.over_every_screen(window, &theme, cx),
            Some(OverAll::Nowhere | OverAll::Elsewhere) => {}
        }
        let body = match self.opened {
            Some(_) => self.whole_talk(ladder, &theme, cx),
            None => self.history_page(ladder, &theme, cx),
        };
        let leaves = window.touch() && self.visits.pops(1) && self.opened.is_some();
        let back = cx.listener(|view: &mut Quickchats, _: &BackEvent, _, cx| view.leave(cx));
        div()
            .id("quickchat-view")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_size(design::text::BODY)
            .when(leaves, |root| root.on_back(back))
            .child(body)
            .child(self.results.told(cx))
            .into_any_element()
    }
}

impl Quickchats {
    fn whole_talk(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let back = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.leave(cx));
        let list = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.step_under(cx));
        let nav = match self.visits.landed_on(1) {
            true => Nav::landed(1, back, say!(quickchats), list),
            false => Nav::back(1, back),
        };
        let Some(shown) = self.shown().cloned() else {
            return design::page("quickchat-open", say!(quickchat), nav, ladder, theme)
                .child(self.unshown_pane(ladder, theme, cx))
                .into_any_element();
        };
        let start = cx.listener(|view: &mut Quickchats, _: &ClickEvent, window, cx| {
            view.start_renaming(window, cx)
        });
        let rename = design::icon_button(
            TITLE,
            design::icon("pencil", ladder.icon_row),
            say!(rename_this_quickchat),
            ladder,
            theme,
            start,
        );
        let naming = self.rename.as_ref().map(|rename| {
            div()
                .flex_none()
                .p(design::space::BLOCK)
                .border_b_1()
                .border_color(theme.border)
                .child(name_field(rename, ladder, theme, cx))
        });
        let agent = self.agent(shown.agent);
        let title = shown.title().to_owned();
        let page = design::page("quickchat-open", title, nav, ladder, theme).caption(agent);
        let page = match self.renews(shown.id, ladder, theme, cx) {
            Some(renew) => page.trailing(renew),
            None => page,
        };
        page.trailing(rename)
            .children(naming)
            .children(self.refused_line(ladder, theme, cx))
            .children(
                self.talk(ladder)
                    .map(|talk| self.in_its_column(talk, ladder, cx)),
            )
            .into_any_element()
    }

    /// A desk's talk begins at the top and its field stands after its last words, or at the foot of the
    /// room there is; a phone's field stays at the thumb.
    fn in_its_column(&self, talk: view::Embed, ladder: &Ladder, cx: &mut Context<Self>) -> Div {
        let column = div().w_full().flex_1().min_h_0().flex().flex_col();
        let column = match ladder.touch {
            true => column.child(talk.flex_1().min_h_0()),
            false => {
                let room = self.room_for_the_talk;
                let talk = fitted(talk.fits().min_h_0(), move |pane, style| {
                    style.max_h(room.unwrap_or(pane.height))
                });
                let laid = cx.listener(|view: &mut Quickchats, room: &Bounds<Pixels>, _, cx| {
                    view.room_for_the_talk = Some(room.size.height);
                    cx.notify();
                });
                let room = sensor("quickchat-talk-room", div().size_full());
                let room = room.absolute().inset_0().on_bounds(laid);
                column.relative().max_w(WIDE).child(room).child(talk)
            }
        };
        div()
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .child(column)
    }

    pub(crate) fn talk(&self, ladder: &Ladder) -> Option<view::Embed> {
        let given = conversations_contract::frame::Given {
            story: true,
            full_width: !(ladder.touch | self.in_a_card),
            compose: self.goes_on,
            inline: self.in_a_card,
            in_a_card: self.in_a_card,
            writes_to: (self.shown()).map(|shown| self.answers(shown.agent).unwrap_or_default()),
            ..Default::default()
        };
        let link = self.talk_link(self.opened?)?;
        let talk = view::embed("quickchat-talk", link)
            .body()
            .given(conversations_contract::frame::encode(&given))
            .w_full();
        Some(talk)
    }

    pub(crate) fn refused_line(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let name_refused = match self.rename.as_ref().map(|rename| &rename.stands) {
            Some(Naming::Refused(why)) => Some(why),
            Some(Naming::Typed | Naming::Sent(_)) | None => None,
        };
        let stays = name_refused.is_none() && self.holds_what_they_wrote;
        let why = name_refused.or(self.told.as_ref())?.clone();
        let words = why.clone();
        let why = design::alerted(div().id("quickchat-refused-words")).child(why);
        let line = div()
            .px(design::space::BLOCK)
            .py(design::space::XS)
            .text_size(design::text::SECONDARY)
            .text_color(theme.danger);
        let id = "quickchat-refused";
        if stays {
            let dismiss = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| {
                view.dismiss_refused(cx);
            });
            return Some(design::stays_line(id, why, line, ladder, theme, dismiss));
        }
        let dismiss = cx.listener(|view: &mut Quickchats, _: &(), _, cx| {
            view.dismiss_refused(cx);
        });
        Some(design::goes_line(
            id, words, why, line, ladder, theme, dismiss,
        ))
    }

    fn unshown_pane(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let body = self.unshown(ladder, theme, cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(div().flex_1().min_h(px(0.)).child(body))
    }

    pub(crate) fn unshown(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match &*self.quickchat {
            Loadable::Failed(refusal) => {
                let retry =
                    cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| view.reread(cx));
                design::refused("quickchat", design::sentence(refusal), ladder, theme, retry)
                    .into_any_element()
            }
            Loadable::Ready(None) | Loadable::Reloading(None, _) => design::empty_state(
                "no-such-quickchat",
                "message-circle",
                say!(no_such_quickchat),
                say!(this_network_holds_no_quickchat),
                ladder,
                theme,
            )
            .into_any_element(),
            _ => {
                let said = design::coming("quickchat-reading", say!(reading), ladder, theme);
                let said = match self.in_a_card {
                    true => said
                        .inset()
                        .rows(design::Lead::Face, design::placeholder::ROWS),
                    false => said.rows(design::Lead::Face, design::placeholder::PAGE),
                };
                said.build().into_any_element()
            }
        }
    }
}

fn name_field(
    rename: &Rename,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Quickchats>,
) -> Stateful<Div> {
    let input = design::field_box(
        Input::new(NAME, &rename.name, say!(rename_this_quickchat)),
        ladder,
        theme,
    )
    .flex_1()
    .disabled(rename.is_sent())
    .on_submit(cx.listener(|view: &mut Quickchats, _: &(), window, cx| view.send_name(window, cx)));
    let save =
        cx.listener(|view: &mut Quickchats, _: &ClickEvent, window, cx| view.send_name(window, cx));
    let save = design::button("quickchat-rename-save", say!(save), ladder, theme, save)
        .enabled(!rename.name.is_blank())
        .busy(rename.is_sent());
    let cancel = cx.listener(|view: &mut Quickchats, _: &ClickEvent, window, cx| {
        view.stop_renaming(window, cx)
    });
    let leaves = cx.listener(|view: &mut Quickchats, event: &KeyDownEvent, window, cx| {
        if event.keystroke.key == "escape" {
            view.stop_renaming(window, cx);
        }
    });
    div()
        .id("quickchat-naming")
        .role(Role::Group)
        .aria_label(say!(quickchats_name))
        .consumes_keys(["escape"])
        .on_key_down(leaves)
        .flex_1()
        .flex()
        .items_center()
        .gap(design::space::XS)
        .child(input)
        .child(save)
        .child(design::icon_button(
            "quickchat-rename-cancel",
            design::icon("x", ladder.icon_row),
            say!(cancel),
            ladder,
            theme,
            cancel,
        ))
}
