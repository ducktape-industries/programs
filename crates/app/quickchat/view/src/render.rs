//! What the view draws: the circle where the host keeps a place for one over every screen, and on a
//! screen of its own the talks there were (`history`) or one of them whole. What a link's card shows
//! instead is `card`'s.
use crate::readers::Readers;
use view::design::{Ladder, Nav};
use view::methods::OverAll;
use view::prelude::*;
use view::{Div, FrameAsked, Rems, Stateful, fitted};

use crate::seal::{Offers, Press};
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
            .text_type(design::text::BODY)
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
        let takes_a_name = self.seals_a_name().is_some();
        let rename = rename.enabled(takes_a_name);
        let naming = self.rename.as_ref().map(|rename| {
            div()
                .flex_none()
                .p(design::space::BLOCK)
                .border_b_1()
                .border_color(theme.border)
                .child(name_field(rename, takes_a_name, ladder, theme, cx))
        });
        let agent = self.agent(shown.agent);
        let title = self.title_of(&shown);
        let page = design::page("quickchat-open", title, nav, ladder, theme).caption(agent);
        let page = match self.renews(shown.id, ladder, theme, cx) {
            Some(renew) => page.trailing(renew),
            None => page,
        };
        page.trailing(rename)
            .children(naming)
            .children(self.refused_line(ladder, theme, cx))
            .children(
                self.talk(ladder, cx)
                    .map(|talk| self.in_its_column(talk, ladder, theme, cx)),
            )
            .into_any_element()
    }

    /// A desk's talk begins at the top and its field stands after its last words, or at the foot of the
    /// room there is; a phone's field stays at the thumb. Who can read it stands in its place while the
    /// reader asks that.
    fn in_its_column(
        &self,
        talk: view::Embed,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let says = self.seal_says().map(|says| {
            let line = self.seal_line(says, ladder, theme, cx);
            let line = line.px(design::space::BLOCK).pt(design::space::SM);
            div().flex_none().w_full().max_w(WIDE).child(line)
        });
        let readers = self.readers_shown().map(|talk| {
            let readers = Readers {
                id: "quickchat",
                talk,
                names: self.accounts.names(),
                ladder,
                theme,
            };
            let readers = readers.alone(self.clears_the_notes(ladder, theme, cx));
            div()
                .id("quickchat-who-reads")
                .absolute()
                .inset_0()
                .overflow_y_scroll()
                .bg(theme.background)
                .flex()
                .flex_col()
                .children(readers)
        });
        let talk = talk.when(readers.is_some(), |talk| talk.invisible());
        let column = div()
            .relative()
            .w_full()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col();
        let column = match ladder.touch {
            true => column.child(talk.flex_1().min_h_0()),
            false => {
                let talk = talk.fits().h_full().min_h_0();
                let talk = fitted(talk, |pane, style| style.max_h(pane.height));
                column.max_w(WIDE).child(talk)
            }
        };
        div()
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .children(says)
            .child(column.children(readers))
    }

    /// What is said of how the talk is encrypted, and what the reader can do about it.
    pub(crate) fn seal_line(
        &self,
        (says, offers): (String, Offers),
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        use crate::readers::words;
        let press = match offers {
            Offers::Nothing => None,
            Offers::ToAskAgain => {
                let again = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| {
                    view.press(Press::AskAgain, cx)
                });
                let id = "quickchat-ask-again";
                let again = design::button(id, words::ASK_AGAIN, ladder, theme, again);
                let again = again.small().busy(self.is_pressed(Press::AskAgain));
                Some(again.into_any_element())
            }
            Offers::WhoReads => {
                let who = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| {
                    view.toggle_the_readers(cx)
                });
                let id = "quickchat-who-can-read";
                let who = design::button(id, words::WHO_CAN_READ, ladder, theme, who);
                let who = who.kind(design::Kind::Quiet).flush().small();
                Some(who.into_any_element())
            }
        };
        let says = div()
            .min_w_0()
            .text_type(design::text::SECONDARY)
            .text_color(theme.muted)
            .child(says);
        div()
            .id("quickchat-seal")
            .flex_none()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(design::space::SM)
            .child(says)
            .children(press)
    }

    pub(crate) fn clears_the_notes(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let clear = cx.listener(|view: &mut Quickchats, _: &ClickEvent, _, cx| {
            view.press(Press::ClearNotes, cx)
        });
        let says = crate::readers::words::CLEAR_NOTES;
        let clear = design::button("quickchat-clear-notes", says, ladder, theme, clear);
        clear.small().busy(self.is_pressed(Press::ClearNotes))
    }

    pub(crate) fn talk(&self, ladder: &Ladder, cx: &mut Context<Self>) -> Option<view::Embed> {
        let given = conversation::frame::Given {
            story: true,
            full_width: !(ladder.touch | self.in_a_card),
            compose: self.goes_on,
            inline: self.in_a_card,
            in_a_card: self.in_a_card,
            writes_to: (self.shown()).map(|shown| self.answers(shown.agent).unwrap_or_default()),
            ..Default::default()
        };
        let quickchat = self.opened?;
        let given = self.given_sealed(given);
        let asked = cx.listener(|view: &mut Quickchats, asked: &FrameAsked, _, cx| {
            view.frame_asked(asked, cx)
        });
        let talk = view::embed("quickchat-talk", self.talk_link(quickchat)?)
            .body()
            .given(conversation::frame::encode(&given))
            .on_ask(asked)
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
            .text_type(design::text::SECONDARY)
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
    takes_a_name: bool,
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
        .enabled(takes_a_name && !rename.name.is_blank())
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
