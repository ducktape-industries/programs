//! What Email draws: an address's list beside the mail that is open, or one of them at a time on a
//! phone and in a pane too narrow for both. It only reads.
mod list;
mod parts;
mod thread;
mod write;

use view::design::{self, Ladder};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::route::Route;
use crate::{Email, people};

pub(crate) use list::row_id;
pub(crate) use parts::{coming, framed, icon_button, quiet, refused, verb};
pub(crate) use thread::{addresses, called, copy_id};

const LIST_W: Rems = design::rem(320.);
const DETAIL_KEEPS: Rems = design::rem(360.);

/// How everything on the screen is drawn: the sizes, the colours, and whether one page stands alone.
pub(crate) struct Look {
    pub(crate) ladder: Ladder,
    pub(crate) theme: Theme,
    pub(crate) alone: bool,
}

pub(crate) type Cx<'a, 'b> = &'a mut Context<'b, Email>;

pub(crate) fn is_by_keys(pressed: &ClickEvent) -> bool {
    matches!(pressed, ClickEvent::Keyboard(_))
}

pub(crate) fn render(view: &Email, window: &mut Window, cx: Cx) -> Stateful<Div> {
    let theme = *cx.global::<Theme>();
    let ladder = window.ladder();
    let one = cx.rem_size();
    let has_room = cx.measure(move |size| {
        let (list, detail) = (LIST_W.to_pixels(one), DETAIL_KEEPS.to_pixels(one));
        design::docks(size.width.into(), list.into(), detail.into())
    });
    let look = &Look {
        ladder,
        theme,
        alone: ladder.touch | !has_room,
    };
    let said = view.refused.clone().map(|said| {
        let line = div()
            .px(design::space::BLOCK)
            .py(design::space::XS)
            .text_color(theme.danger);
        let dismiss = cx.listener(|view: &mut Email, _: &(), _, cx| view.dismiss_refused(cx));
        let (id, words) = ("email-refused", said.clone());
        design::goes_line(id, words, said, line, &look.ladder, &theme, dismiss)
    });
    let body = body(view, look, cx);
    let back = cx.listener(|view: &mut Email, _: &BackEvent, _, cx| view.step_back(cx));
    let pops = view.visits.pops(view.depth());
    div()
        .id("email")
        .role(Role::Group)
        .aria_label(say!(email))
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_size(design::text::BODY)
        .when(pops, |root| root.on_back(back))
        .children(said)
        .child(body)
}

fn empty(
    id: &'static str,
    title: impl Into<SharedString>,
    hint: impl Into<SharedString>,
    look: &Look,
) -> Stateful<Div> {
    design::empty_state(id, "mail", title, hint, &look.ladder, &look.theme)
}

fn body(view: &Email, look: &Look, cx: Cx) -> AnyElement {
    let nobody = view.reader.as_ref().is_some_and(|it| it.account.is_none());
    if nobody {
        let signed_out = empty(
            "email-signed-out",
            say!(sign_in_to_read_mail),
            say!(address_is_read_by_accounts),
            look,
        );
        return page_or_bare(view, signed_out.into_any_element(), look, cx);
    }
    if let Some(refusal) = view.addresses.failed() {
        let retry = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| view.read_addresses(cx));
        let unread = refused(
            "email-addresses",
            say!(your_addresses_did_not_read),
            refusal,
            look,
            retry,
        );
        return page_or_bare(view, unread.into_any_element(), look, cx);
    }
    if view.addresses.ready().is_none() {
        let list = list::to_come("email-reading", look);
        let head = (!look.alone).then(|| list::head_to_come(look));
        let list = div()
            .size_full()
            .overflow_hidden()
            .children(head)
            .child(list);
        let list = list.into_any_element();
        return match look.alone {
            true => page_or_bare(view, list, look, cx),
            false => beside(list, div().into_any_element(), look),
        };
    }
    let detail = match &view.route {
        Route::AddAddress => Some(people::add_pane(view, look, cx)),
        _ if view.at().is_none() => Some(no_address(view, look, cx)),
        Route::People(_) => Some(people::pane(view, look, cx)),
        Route::Write(..) => Some(write::pane(view, look, cx)),
        Route::Thread(..) => Some(thread::pane(view, look, cx)),
        Route::First | Route::Inbox(_) | Route::Archive(_) => None,
    };
    match (look.alone, detail) {
        (true, Some(detail)) => page_or_bare(view, detail, look, cx),
        (true, None) => {
            let list = list::pane(view, look, cx);
            page_or_bare(view, list, look, cx)
        }
        (false, detail) => {
            let pick = || {
                empty(
                    "email-pick",
                    say!(pick_mail),
                    say!(it_opens_here_with_everything),
                    look,
                )
            };
            let detail = detail.unwrap_or_else(|| pick().into_any_element());
            beside(list::pane(view, look, cx), detail, look)
        }
    }
}

fn beside(list: AnyElement, detail: AnyElement, look: &Look) -> AnyElement {
    let list = div()
        .w(LIST_W)
        .flex_none()
        .h_full()
        .bg(look.theme.sidebar)
        .child(list);
    let detail = div()
        .id("email-detail")
        .flex_1()
        .min_w_0()
        .h_full()
        .child(detail);
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .child(list)
        .child(detail)
        .into_any_element()
}

fn no_address(view: &Email, look: &Look, cx: Cx) -> AnyElement {
    let hint = match view.owns() {
        true => say!(add_one_like_support_example),
        false => say!(people_who_own_this_network),
    };
    let add = view.owns().then(|| {
        let add = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| {
            view.go(Route::AddAddress, cx);
        });
        design::button(
            "email-add",
            say!(add_address),
            &look.ladder,
            &look.theme,
            add,
        )
        .kind(design::Kind::Primary)
    });
    empty("email-no-address", say!(no_address_yet), hint, look)
        .children(add)
        .into_any_element()
}

/// The page a phone or a narrow pane shows, under its title; a wide pane draws its own heads.
fn page_or_bare(view: &Email, held: AnyElement, look: &Look, cx: Cx) -> AnyElement {
    if !look.alone {
        return held;
    }
    let title = match &view.route {
        Route::First | Route::Inbox(_) => say!(email).to_owned(),
        Route::AddAddress => say!(add_address).to_owned(),
        Route::Archive(_) => say!(archive).to_owned(),
        Route::Write(..) => say!(new_mail).to_owned(),
        Route::People(_) => (view.at()).map_or_else(String::new, |at| at.address.clone()),
        Route::Thread(..) => thread::title(view),
    };
    let depth = view.depth();
    let nav = match depth {
        0 => design::Nav::Child,
        _ => {
            let back = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| view.step_back(cx));
            match view.visits.landed_on(depth) {
                true => {
                    let show =
                        cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| view.show_list(cx));
                    design::Nav::landed(depth, back, say!(email), show)
                }
                false => design::Nav::back(depth, back),
            }
        }
    };
    let controls = match &view.route {
        Route::First | Route::Inbox(_) => list::controls(view, look, cx),
        Route::Thread(..) => thread::controls(view, look, cx),
        _ => Vec::new(),
    };
    let page = design::page("email-page", title, nav, &look.ladder, &look.theme);
    let page = controls.into_iter().fold(page, design::Page::trailing);
    page.child(
        div()
            .id("email-page-body")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(held),
    )
    .into_any_element()
}
