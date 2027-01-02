//! What Email draws: a list of mail beside the one that is open, and beside that the conversation with the
//! agent it is shown to, or one of them at a time on a phone and in a pane too narrow for two. It only
//! reads.
mod inboxes;
mod list;
mod parts;
mod proof;
mod show;
mod thread;
mod write;

use view::design::{self, Ladder};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::route::Route;
use crate::{Email, address, apps, people, shortcuts, words};

pub(crate) use list::{LOOKS, OPENS_SEARCH, row_id};
pub(crate) use parts::{
    coming, framed, holds_a_control, icon_button, picture_drawn, picture_with, quiet, refused, verb,
};
pub(crate) use thread::{addresses, called, copy_id};

const LIST_W: Rems = design::rem(384.);
const DETAIL_KEEPS: Rems = design::rem(360.);
/// How wide the conversation about a mail stands beside it. The list gives way where not all three fit.
const TALK_W: Rems = design::rem(380.);
/// How wide a mail stands for its head to have words beside its subject.
const HEAD_WORDS: Rems = design::rem(560.);

/// How everything on the screen is drawn: the sizes, the colours, and whether one page stands alone.
#[derive(Clone, Copy)]
pub(crate) struct Look {
    pub(crate) ladder: Ladder,
    pub(crate) theme: Theme,
    pub(crate) alone: bool,
    /// Whether the list stands beside the page that is open.
    pub(crate) lists: bool,
    /// Whether an open mail's head has room for its address and for whom it is shown to, in words.
    pub(crate) head_has_room: bool,
}

/// What of Email is on screen: the list, and the conversation about the mail that is open.
#[derive(Clone, Copy)]
pub(crate) struct Sees {
    pub(crate) list: bool,
    pub(crate) talk: bool,
}

/// Whether one page stands alone: on a phone, and in a pane with no room for a list beside one.
pub(crate) fn stands_alone(window: &Window, cx: &Context<Email>) -> bool {
    let one = cx.rem_size();
    let has_room = cx.measure(move |size| {
        let [list, detail] = [LIST_W, DETAIL_KEEPS].map(|rems| f32::from(rems.to_pixels(one)));
        design::docks(size.width.into(), list, detail)
    });
    window.touch() | !has_room
}

/// Whether the list stands beside a page in `width`, with the conversation about a mail there or not, and
/// whether an open mail's head has room for words beside its subject.
fn stands(width: f32, one: Pixels, has_talk: bool) -> (bool, bool) {
    let wide = |rems: Rems| f32::from(rems.to_pixels(one));
    let (list, detail) = (wide(LIST_W), wide(DETAIL_KEEPS));
    let talk = match has_talk {
        true => wide(TALK_W),
        false => 0.,
    };
    let lists = design::docks(width, list, detail + talk);
    let mail = match lists {
        true => width - talk - list,
        false => width - talk,
    };
    (lists, mail >= wide(HEAD_WORDS))
}

pub(crate) type Cx<'a, 'b> = &'a mut Context<'b, Email>;

pub(crate) fn is_by_keys(pressed: &ClickEvent) -> bool {
    matches!(pressed, ClickEvent::Keyboard(_))
}

pub(crate) fn render(view: &Email, window: &mut Window, cx: Cx) -> Stateful<Div> {
    let theme = *cx.global::<Theme>();
    let ladder = window.ladder();
    let one = cx.rem_size();
    let is_beside = view.beside().is_some();
    let alone = stands_alone(window, cx);
    let (lists, head_has_room) = cx.measure(move |size| stands(size.width.into(), one, is_beside));
    let has_talk = view.sees_beside(alone);
    let look = &Look {
        ladder,
        theme,
        alone,
        lists: !alone & lists,
        head_has_room: !alone & head_has_room,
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
    let said = match look.alone {
        true => said,
        false => said.or_else(|| led_nowhere(view, look, cx)),
    };
    let body = body(view, look, cx);
    let sees_list = look.lists || view.depth() == 0;
    let sees = Sees {
        list: sees_list,
        talk: has_talk,
    };
    let back = cx.listener(move |view: &mut Email, _: &BackEvent, window, cx| {
        view.step_back(sees, window, cx)
    });
    let proof = proof::sheet(view, look, cx);
    let pops = view.visits.pops(view.depth())
        | proof.is_some()
        | view.asking.is_some()
        | view.show.picking.is_some()
        | has_talk
        | (sees_list && view.has_over_the_list());
    let is_covered = view.menu.is_some() | proof.is_some() | (look.alone & has_talk);
    let screen = div()
        .size_full()
        .flex()
        .flex_col()
        .children(said)
        .child(body);
    let root = div()
        .id("email")
        .role(Role::Group)
        .aria_label(say!(email))
        .relative()
        .size_full()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(design::text::BODY)
        .when(pops, |root| root.on_back(back))
        .child(inboxes::under_the_menu(view, screen, look, cx))
        .children(proof);
    match is_covered {
        true => root,
        false => shortcuts::hears(root, sees_list, cx),
    }
}

pub(crate) fn empty(
    id: &'static str,
    title: impl Into<SharedString>,
    hint: impl Into<SharedString>,
    look: &Look,
) -> Stateful<Div> {
    design::empty_state(id, "mail", title, hint, &look.ladder, &look.theme)
}

fn body(view: &Email, look: &Look, cx: Cx) -> AnyElement {
    if let Some(nobody) = view.nobody() {
        let (ladder, theme) = (&look.ladder, &look.theme);
        let screen = nobody.screen("email-nobody", "mail", say!(your_mail), ladder, theme, cx);
        return page_or_bare(view, screen.into_any_element(), look, cx);
    }
    if let Some(refusal) = view.unread_addresses() {
        let retry = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| {
            view.read_addresses(cx);
            view.read_every_address(cx);
            view.read_named(cx);
        });
        let unread = refused(
            "email-addresses",
            say!(your_addresses_did_not_read),
            refusal,
            look,
            retry,
        );
        return page_or_bare(view, unread.into_any_element(), look, cx);
    }
    if view.is_reading_addresses() {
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
            false => beside(Some(list), div().into_any_element(), None, look),
        };
    }
    let mut talk = show::talk(view, look, cx);
    if let Some(page) = talk.take_if(|_| look.alone) {
        return page;
    }
    let detail = match &view.route {
        Route::AddAddress => Some(people::add_pane(view, look, cx)),
        Route::Manage | Route::ManageOne(_) | Route::ManageApp(..) => {
            Some(people::manage_pane(view, look, cx))
        }
        _ if is_nowhere(view) => Some(no_address(view, look, cx)),
        Route::People(_) => Some(address::pane(view, look, cx)),
        Route::App(..) => Some(apps::pane(view, look, cx)),
        Route::Write(..) => Some(write::pane(view, look, cx)),
        Route::Thread(..) => Some(thread::pane(view, look, cx)),
        Route::All | Route::AllArchive | Route::Inbox(_) | Route::Archive(_) => None,
    };
    match (look.alone, detail) {
        (true, Some(detail)) => page_or_bare(view, detail, look, cx),
        (true, None) => {
            let list = list::pane(view, look, cx);
            page_or_bare(view, list, look, cx)
        }
        (false, Some(detail)) if !has_a_list(view) => detail,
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
            let list = look.lists.then(|| list::pane(view, look, cx));
            beside(list, detail, talk, look)
        }
    }
}

/// Whether there is a list to draw: a reader of no address who opened none has nothing to list.
fn has_a_list(view: &Email) -> bool {
    match view.listed.of {
        Some(of) => view.mailbox(of).is_some(),
        None => view.mine().next().is_some(),
    }
}

/// Whether the page is of an address this account can't see, or its list has none it reads.
fn is_nowhere(view: &Email) -> bool {
    match view.route.mailbox() {
        Some(_) => view.at().is_none(),
        None => !has_a_list(view),
    }
}

fn beside(
    list: Option<AnyElement>,
    detail: AnyElement,
    talk: Option<AnyElement>,
    look: &Look,
) -> AnyElement {
    let list = list.map(|list| {
        div()
            .w(LIST_W)
            .flex_none()
            .h_full()
            .bg(look.theme.sidebar)
            .child(list)
    });
    let talk = talk.map(|talk| {
        div()
            .id("email-talk")
            .w(TALK_W)
            .flex_none()
            .h_full()
            .border_l_1()
            .border_color(look.theme.border)
            .child(talk)
    });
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
        .children(list)
        .child(detail)
        .children(talk)
        .into_any_element()
}

/// What stands where the route's address is none this account can open: they read none yet, or this
/// one is not among theirs.
fn no_address(view: &Email, look: &Look, cx: Cx) -> AnyElement {
    let reads_one = view.mine().next().is_some();
    let owns = view.owns();
    let (title, hint) = match (reads_one, owns) {
        (true, _) => (say!(you_cant_open_this_address), say!(it_was_closed_or_you)),
        (false, true) => (
            say!(you_have_no_address_yet),
            say!(add_one_like_support_example),
        ),
        (false, false) => (
            say!(you_have_no_address_yet),
            say!(people_who_own_this_network),
        ),
    };
    let goes = |id: &'static str, said: &'static str, route: Route| {
        let go = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
            view.go(route.clone(), cx);
        });
        design::button(id, said, &look.ladder, &look.theme, go)
    };
    let first = match (reads_one, owns) {
        (true, _) => Some(goes("email-first", say!(inbox), Route::All)),
        (false, true) => Some(goes("email-add", say!(add_address), Route::AddAddress)),
        (false, false) => None,
    };
    let has_some = owns && !view.mailboxes().is_empty();
    let manage = has_some.then(|| goes("email-manage", say!(manage_addresses), Route::Manage));
    empty("email-no-address", title, hint, look)
        .children(first.map(|first| first.kind(design::Kind::Primary)))
        .children(manage.map(|manage| manage.kind(design::Kind::Outline)))
        .into_any_element()
}

fn led_nowhere(view: &Email, look: &Look, cx: &Context<Email>) -> Option<Div> {
    let (ladder, theme) = (&look.ladder, &look.theme);
    view.visits
        .led_nowhere(|view| &mut view.visits, ladder, theme, cx)
}

/// The page a phone or a narrow pane shows, under its title; a wide pane draws its own heads.
fn page_or_bare(view: &Email, held: AnyElement, look: &Look, cx: Cx) -> AnyElement {
    if !look.alone {
        return held;
    }
    let title = match &view.route {
        _ if view.route.listed().is_some() && view.pane.is_open() => say!(inboxes).to_owned(),
        Route::All | Route::AllArchive | Route::Inbox(_) | Route::Archive(_) => view.list_said(),
        Route::AddAddress => say!(add_address).to_owned(),
        Route::Manage => say!(manage_addresses).to_owned(),
        Route::ManageOne(_) | Route::ManageApp(..) if view.detailed().is_none() => {
            say!(manage_addresses).to_owned()
        }
        Route::Write(..) => say!(new_mail).to_owned(),
        Route::People(_) | Route::ManageOne(_) => say!(address_details).to_owned(),
        Route::App(_, app) | Route::ManageApp(_, app) => view.app_called(app),
        Route::Thread(..) => thread::title(view),
    };
    let depth = view.depth();
    let sees_list = depth == 0;
    let back = cx.listener(move |view: &mut Email, _: &ClickEvent, window, cx| {
        let sees = Sees {
            list: sees_list,
            talk: false,
        };
        view.step_back(sees, window, cx)
    });
    let nav = match sees_list {
        true if view.has_over_the_list() => {
            design::Nav::back(usize::from(view.pane.is_open()), back)
        }
        true => design::Nav::Child,
        false if view.visits.landed_on(depth) => {
            let show = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| view.show_list(cx));
            design::Nav::landed(depth, back, say!(email), show)
        }
        false => design::Nav::back(depth, back),
    };
    let controls = match &view.route {
        _ if view.route.listed().is_some() => match view.pane.is_open() {
            true => Vec::new(),
            false => list::controls(view, look, cx),
        },
        Route::Thread(..) => thread::controls(view, look, cx),
        _ => Vec::new(),
    };
    let drops = view.route.listed().is_some() && !view.pane.is_open() && view.has_a_pane();
    let said = words::shows_inboxes(&title);
    let page = design::page("email-page", title, nav, &look.ladder, &look.theme);
    let opens = cx.listener(|view: &mut Email, _: &ClickEvent, window, cx| {
        view.show_inboxes(true, window, cx);
    });
    let page = page.when(drops, |page| page.drops(said, false, opens));
    let page = controls.into_iter().fold(page, design::Page::trailing);
    let page = page.over_content(led_nowhere(view, look, cx));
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
