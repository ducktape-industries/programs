//! An address's list: what its lock waits for, the addresses that appeared under it where it is an
//! ending, its threads with the newest mail first, and the way to the archive, the people of the
//! address and the other addresses.
use conversations_sealed::Entering;
use email_contract::{Mailbox, Name, Taking, Thread, ThreadId, Way};
use view::design::{self, Presses, Stand, placeholder};
use view::prelude::*;
use view::{Div, Stateful};

use super::{Cx, Look, framed, icon_button, quiet, refused, verb};
use crate::inbox::Inbox;
use crate::route::Route;
use crate::{Email, words};

const ROWS: &str = "email-rows";

pub(crate) fn row_id(thread: ThreadId) -> SharedString {
    format!("thread-{thread}").into()
}

fn goes(route: Route, cx: Cx) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<> {
    cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| view.go(route.clone(), cx))
}

pub(super) fn controls(view: &Email, look: &Look, cx: Cx) -> Vec<AnyElement> {
    let Some(at) = view.at() else {
        return Vec::new();
    };
    let people = goes(Route::People(at.id), cx);
    let people = icon_button("email-people", "users", say!(address_details), look, people);
    let people = people.into_any_element();
    let write = view.reads(at).then(|| {
        let write = goes(Route::Write(at.id, None), cx);
        let write = icon_button("email-new", "square-pen", say!(new_mail), look, write);
        write.into_any_element()
    });
    [people].into_iter().chain(write).collect()
}

pub(super) fn pane(view: &Email, look: &Look, cx: Cx) -> AnyElement {
    let Some(at) = view.at() else {
        return div().into_any_element();
    };
    let head = (!look.alone).then(|| head(view, at, look, cx));
    let lock = lock(view, at, look);
    let threads = match &view.inbox {
        Some(_) if view.key_is_coming(at.id) => vec![to_come("email-threads-reading", look)],
        Some(inbox) => threads(view, at, inbox, look, cx),
        None => vec![not_yours(at, look, cx)],
    };
    div()
        .id("email-list")
        .size_full()
        .flex()
        .flex_col()
        .children(head)
        .child(
            div()
                .id("email-scrolled")
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .overflow_y_scroll()
                .children(addresses(view, at, look, cx))
                .children(lock.map(|lock| div().p(design::space::BLOCK).child(lock)))
                .children(threads),
        )
        .child(div().flex_none().children(foot(view, at, look, cx)))
        .into_any_element()
}

fn head_box(look: &Look) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(design::space::XS)
        .min_h(look.ladder.header)
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .border_b_1()
        .border_color(look.theme.border)
}

/// The head while the addresses are read, as tall as the line of its title makes it.
pub(super) fn head_to_come(look: &Look) -> Div {
    head_box(look).child(div().h(look.ladder.title.line_h()))
}

fn head(view: &Email, at: &Mailbox, look: &Look, cx: Cx) -> Div {
    let title = match view.lists_archive {
        true => say!(archive).to_owned(),
        false => at.address.clone(),
    };
    head_box(look)
        .child(div().flex_1().min_w_0().truncate().child(design::heading(
            "email-address",
            title,
            1,
            &look.theme,
        )))
        .children(controls(view, look, cx))
}

fn plain_row(
    id: impl Into<ElementId>,
    glyph: &str,
    said: impl Into<SharedString>,
    is_here: bool,
    look: &Look,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let said: SharedString = said.into();
    let glyph = design::icon(glyph, look.ladder.icon_row).text_color(look.theme.muted);
    let row = design::row(id, &look.ladder, &look.theme);
    design::pressed(row, &look.ladder)
        .role(Role::Button)
        .aria_label(said.clone())
        .focusable()
        .when(is_here, |row| row.bg(look.theme.sidebar_raised))
        .on_click(click)
        .child(glyph)
        .child(design::row_title(said, &look.ladder, &look.theme))
}

/// The addresses its reader may go to from here. One that appeared under an ending stands on a page
/// over the ending's where there is room for one page.
fn addresses(view: &Email, at: &Mailbox, look: &Look, cx: Cx) -> Vec<Stateful<Div>> {
    let stands_over = look.alone && view.is_under_an_ending();
    if stands_over || view.mine().all(|mailbox| mailbox.id == at.id) {
        return Vec::new();
    }
    let mut rows = Vec::new();
    for mailbox in view.mine() {
        let id = SharedString::from(format!("mailbox-{}", mailbox.id));
        let (is_here, goes) = (mailbox.id == at.home(), goes(Route::Inbox(mailbox.id), cx));
        let address = mailbox.address.clone();
        rows.push(plain_row(id, "mail", address, is_here, look, goes).flex_none());
    }
    rows
}

fn foot(view: &Email, at: &Mailbox, look: &Look, cx: Cx) -> Vec<Stateful<Div>> {
    let mut rows = Vec::new();
    if view.reads(at) {
        let (glyph, said, route) = match view.lists_archive {
            true => ("inbox", say!(inbox), Route::Inbox(at.id)),
            false => ("archive", say!(archive), Route::Archive(at.id)),
        };
        rows.push(plain_row(
            "email-archive",
            glyph,
            said,
            false,
            look,
            goes(route, cx),
        ));
    }
    if view.owns() {
        let manage = goes(Route::Manage, cx);
        let is_here = matches!(
            view.route,
            Route::Manage | Route::ManageOne(_) | Route::AddAddress
        );
        rows.push(plain_row(
            "email-manage",
            "settings",
            say!(manage_addresses),
            is_here,
            look,
            manage,
        ));
    }
    rows
}

fn not_yours(at: &Mailbox, look: &Look, cx: Cx) -> AnyElement {
    let people = goes(Route::People(at.id), cx);
    let people = design::button(
        "email-not-yours",
        say!(address_details),
        &look.ladder,
        &look.theme,
        people,
    );
    let title = words::not_yours(&at.address);
    super::empty(
        "email-unread",
        title,
        say!(its_details_say_who_decides),
        look,
    )
    .child(people.kind(design::Kind::Outline))
    .into_any_element()
}

pub(super) fn not_yours_pane(view: &Email, look: &Look, cx: Cx) -> AnyElement {
    match view.at() {
        Some(at) => not_yours(at, look, cx),
        None => div().into_any_element(),
    }
}

/// What stands between an address and its mail on this device: its lock being made or changed, or
/// this device waiting for it.
fn lock(view: &Email, at: &Mailbox, look: &Look) -> Option<Stateful<Div>> {
    let keeper = view.keepers.get(&at.home())?;
    let held = keeper.get();
    let card = |about: &str, said: &str| {
        framed("email-lock", about.to_owned(), look).child(quiet(said.to_owned(), look))
    };
    match &view.entering {
        Entering::Unsupported => {
            return Some(card(
                say!(this_device_cant_open_this),
                say!(this_app_cant_open_sealed),
            ));
        }
        Entering::Refused(why) => return Some(card(say!(this_device_cant_open_this), why)),
        Entering::Unread | Entering::Within | Entering::Waiting => {}
    }
    let refusal = match (&held.refused, &held.unread) {
        (Some(refusal), _) => Some((say!(this_addresss_lock_could_not), refusal)),
        (None, Some(refusal)) => Some((say!(this_addresss_lock_did_not), refusal)),
        (None, None) => None,
    };
    if let Some((what, refusal)) = refusal {
        let again = keeper.clone();
        let again = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            again.update(cx, |keeper, cx| keeper.follow(cx));
        };
        return Some(refused("email-lock", what, refusal, look, again).px_0());
    }
    let is_at_it = held
        .is_at_it()
        .then(|| design::under_way("email-lock-at-it", say!(changing_lock), &look.theme));
    let stands = held.stands.as_ref()?;
    if view.key_is_coming(at.id) {
        return None;
    }
    let waits = view.entering == Entering::Waiting;
    match (at.taking, stands.opens) {
        (Taking::Mail, true) => None,
        _ if waits => Some(card(
            say!(this_device_cant_open_this),
            say!(open_email_on_another_device),
        )),
        (Taking::Mail, false) => Some(card(
            say!(this_device_cant_open_this),
            say!(open_email_on_device_that),
        )),
        (Taking::NotYet, _) => Some(
            card(
                say!(making_this_addresss_lock),
                say!(mail_comes_in_once_that),
            )
            .children(is_at_it),
        ),
        (Taking::NewKeyOwed, _) => Some(
            card(
                say!(new_mail_is_waiting_outside),
                say!(someone_left_this_address_so),
            )
            .children(is_at_it),
        ),
    }
}

/// When a mail was kept: the clock today, the day before that.
fn when(now: u64, then: u64) -> String {
    let day = design::day(then);
    match day == design::day(now) {
        true => design::clock(then),
        false => day,
    }
}

/// What a row says of a thread: whom it is with, what it is about and what its newest mail begins
/// with.
struct Said {
    who: String,
    subject: String,
    first_words: String,
    has_files: bool,
}

fn said(view: &Email, inbox: &Inbox, thread: &Thread) -> Said {
    let Some(envelope) = inbox.envelope(thread) else {
        return Said {
            who: say!(sealed_mail).to_owned(),
            subject: say!(this_device_cant_open_this).to_owned(),
            first_words: String::new(),
            has_files: false,
        };
    };
    let subject = match envelope.subject.is_empty() {
        true => say!(no_subject).to_owned(),
        false => envelope.subject.clone(),
    };
    let (who, first_words) = match thread.newest.way {
        Way::In => (Some(&envelope.from), envelope.first_words.clone()),
        Way::Out { by, .. } => {
            let by = view.called(by);
            let first_words = words::written_by(&by, &envelope.first_words);
            (envelope.to.first(), first_words)
        }
    };
    Said {
        who: who.map(super::thread::called).unwrap_or_default(),
        subject,
        first_words,
        has_files: envelope.files > 0,
    }
}

fn thread_row(said: &Said, thread: &Thread, look: &Look) -> Div {
    let Look { ladder, theme, .. } = look;
    let is_unread = thread.unread();
    let dot = match is_unread {
        true => design::dot(design::Tone::Good, theme).bg(theme.foreground),
        false => design::dot(design::Tone::Quiet, theme).opacity(0.),
    };
    let who = design::row_title(said.who.clone(), ladder, theme)
        .flex_1()
        .min_w_0()
        .when(is_unread, |who| who.font_weight(design::weight::STRONG));
    let time = design::aged("when", thread.newest.kept.time, when);
    let time = div()
        .flex_none()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(time);
    let files = said
        .has_files
        .then(|| design::icon("paperclip", ladder.icon_row).text_color(theme.muted));
    let first = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(who)
        .child(time);
    let subject = div()
        .min_w_0()
        .truncate()
        .text_type(ladder.secondary)
        .child(said.subject.clone());
    let first_words = div()
        .flex_1()
        .min_w_0()
        .truncate()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(said.first_words.clone());
    let last = div()
        .flex()
        .items_center()
        .gap(design::space::XS)
        .child(first_words)
        .children(files);
    in_row(dot, [first, subject, last])
}

fn in_row(dot: Div, lines: [Div; 3]) -> Div {
    let lines = div().flex_1().min_w_0().flex().flex_col().children(lines);
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_start()
        .gap(design::space::SM)
        .child(div().flex_none().pt(design::space::SM).child(dot))
        .child(lines)
}

/// The threads of an address that are still read, each as tall as [`thread_row`] draws it.
pub(super) fn to_come(id: &'static str, look: &Look) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let fill = match look.alone {
        true => theme.surface_raised,
        false => theme.sidebar_raised,
    };
    let rows = (0..placeholder::PAGE).map(|at| {
        let lines = [
            placeholder::line(ladder.body, placeholder::title_at(at), fill),
            placeholder::line(ladder.secondary, placeholder::caption_at(at), fill),
            placeholder::line(ladder.caption, placeholder::caption_at(at + 1), fill),
        ];
        let dot = design::dot(design::Tone::Quiet, theme).opacity(0.);
        design::row(SharedString::from(format!("to-come-{at}")), ladder, theme)
            .opacity(placeholder::faint(at, placeholder::PAGE))
            .child(in_row(dot, lines))
    });
    placeholder::region(id, say!(reading), div().children(rows))
        .w_full()
        .min_h_0()
        .overflow_hidden()
        .into_any_element()
}

fn name_row(name: &Name, look: &Look, cx: Cx) -> Stateful<Div> {
    let Look { ladder, theme, .. } = look;
    let id = SharedString::from(format!("name-{}", name.mailbox));
    let address = SharedString::from(name.address.clone());
    let goes = name.clone();
    let open = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| {
        view.open_name(&goes, cx);
    });
    let time = div()
        .flex_none()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(design::aged("when", name.newest.time, when));
    let row = design::row(id, ladder, theme);
    design::pressed(row, ladder)
        .flex_none()
        .role(Role::Button)
        .aria_label(address.clone())
        .focusable()
        .on_click(open)
        .child(design::icon("inbox", ladder.icon_row).text_color(theme.muted))
        .child(design::row_title(address, ladder, theme).flex_1().min_w_0())
        .child(time)
}

/// The addresses that appeared under an ending, the one with the newest mail first.
fn names(held: &Inbox, inbox: &Entity<Inbox>, look: &Look, cx: Cx) -> Vec<AnyElement> {
    let Some(names) = &held.names else {
        return Vec::new();
    };
    let rows = names.rows().iter().map(|name| name_row(name, look, cx));
    let mut rows: Vec<AnyElement> = rows.map(IntoElement::into_any_element).collect();
    if names.goes_on() {
        let further = inbox.clone();
        let further = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            further.update(cx, |inbox, cx| inbox.more_names(cx));
        };
        let more = design::button(
            "email-more-names",
            say!(more_addresses),
            &look.ladder,
            &look.theme,
            further,
        );
        let more = more.kind(design::Kind::Quiet).busy(names.is_reading_more());
        rows.push(
            verb(look)
                .flex_none()
                .p(design::space::BLOCK)
                .child(more)
                .into_any_element(),
        );
    }
    rows
}

fn threads(
    view: &Email,
    at: &Mailbox,
    inbox: &Entity<Inbox>,
    look: &Look,
    cx: Cx,
) -> Vec<AnyElement> {
    let held = inbox.get();
    if let Some(refusal) = held.failed() {
        let again = inbox.clone();
        let again = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            again.update(cx, |inbox, cx| inbox.read_again(cx));
        };
        let unread = refused(
            "email-threads",
            say!(this_mail_did_not_read),
            refusal,
            look,
            again,
        );
        return vec![unread.into_any_element()];
    }
    if held.is_loading() {
        return vec![to_come("email-threads-reading", look)];
    }
    let mut parts = names(&held, inbox, look, cx);
    let rows = held.threads.rows();
    if rows.is_empty() && !parts.is_empty() {
        return parts;
    }
    if rows.is_empty() {
        let empty = match held.archived {
            true => super::empty(
                "email-none",
                say!(nothing_in_archive),
                say!(what_you_archive_waits_here),
                look,
            ),
            false => {
                let hint = match held.names {
                    Some(_) => words::no_names_hint(&at.address),
                    None => words::no_mail_hint(&at.address),
                };
                super::empty("email-none", say!(no_mail_yet), hint, look)
            }
        };
        return vec![empty.into_any_element()];
    }
    let presses = rows.iter().map(|thread| {
        let id = thread.id;
        let pick = cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| view.select(id, cx));
        Presses::of(row_id(id)).press(pick)
    });
    let presses: Vec<Presses> = presses.collect();
    let moved = cx.processor(|view: &mut Email, stand: Stand, _, cx| {
        view.stand = stand;
        cx.notify();
    });
    let title = match held.archived {
        true => say!(archive),
        false => say!(inbox),
    };
    let list = design::options(ROWS, title, &view.stand, presses, moved);
    let (list, made) = design::partly(list, held.threads.goes_on());
    let open = view.route.thread();
    let drawn = rows.iter().enumerate().map(|(at, thread)| {
        let said = said(view, &held, thread);
        let is_open = open == Some(thread.id);
        let heard = [
            said.who.clone(),
            said.subject.clone(),
            said.first_words.clone(),
        ];
        let marks = [
            thread.unread().then(|| say!(unread).to_owned()),
            said.has_files.then(|| say!(has_files).to_owned()),
        ];
        let heard = heard.into_iter().chain(marks.into_iter().flatten());
        let row = design::row(row_id(thread.id), &look.ladder, &look.theme)
            .aria_label(design::heard(heard))
            .when_some(view.link_to(thread.id), |row, address| {
                row.resource(address)
            })
            .when(is_open, |row| row.bg(look.theme.sidebar_raised))
            .when(made.is_lit(at), |row| row.bg(look.theme.hover))
            .child(thread_row(&said, thread, look));
        made.option(at, row, is_open)
    });
    let list = list.flex().flex_col().children(drawn);
    parts.push(list.into_any_element());
    if held.threads.goes_on() {
        parts.extend(more(&held, inbox, look));
    }
    parts
}

fn more(held: &Inbox, inbox: &Entity<Inbox>, look: &Look) -> Vec<AnyElement> {
    let further = inbox.clone();
    let further = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
        further.update(cx, |inbox, cx| inbox.more(cx));
    };
    if let Some(refusal) = held.threads.refused() {
        let unread = refused(
            "email-more",
            say!(older_mail_did_not_read),
            refusal,
            look,
            further,
        );
        return vec![unread.into_any_element()];
    }
    let said = match held.threads.is_reading_more() {
        true => say!(reading_older_mail),
        false => say!(older_mail),
    };
    let more = design::button("email-more", said, &look.ladder, &look.theme, further)
        .kind(design::Kind::Quiet)
        .turns([say!(older_mail), say!(reading_older_mail)])
        .busy(held.threads.is_reading_more());
    let more = verb(look).p(design::space::BLOCK).child(more);
    vec![more.into_any_element()]
}
