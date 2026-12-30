//! A list of mail: the head that opens the pane of inboxes, the tabs that lead from one list to another
//! or the field that looks through this one, what some of its addresses wait for, and its threads under
//! the day of their newest mail.
use std::rc::Rc;

use conversations_sealed::Entering;
use email_contract::{Mailbox, Taking, Thread, ThreadId, Way};
use email_sealed::Stands;
use view::design::{self, Presses, Stand, placeholder};
use view::prelude::*;
use view::{Div, Stateful};

use super::{Cx, Look, framed, icon_button, quiet, refused, verb};
use crate::codes::code_in;
use crate::inbox::Inbox;
use crate::inboxes::{OPENS, counted, is_an_ending};
use crate::keys::Keeper;
use crate::route::{Listed, Route};
use crate::{Email, words};

const ROWS: &str = "email-rows";
/// The field that looks through the list.
pub(crate) const LOOKS: &str = "email-search";
pub(crate) const OPENS_SEARCH: &str = "email-search-open";
/// How many of the addresses that wait for the same are named.
const NAMED: usize = 3;
const A_DAY: u64 = 86_400_000;

pub(crate) fn row_id(thread: ThreadId) -> SharedString {
    format!("thread-{thread}").into()
}

fn goes(route: Route, cx: Cx) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<> {
    cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| view.go(route.clone(), cx))
}

/// The one address whose mail the list holds.
fn only_of(view: &Email) -> Option<&Mailbox> {
    let of = view.listed.of.and_then(|of| view.mailbox(of));
    of.or_else(|| view.only_one().filter(|_| view.listed.of.is_none()))
}

pub(super) fn controls(view: &Email, look: &Look, cx: Cx) -> Vec<AnyElement> {
    let people = only_of(view).map(|of| goes(Route::People(of.id), cx));
    let people = people.map(|people| {
        icon_button("email-people", "users", say!(address_details), look, people).into_any_element()
    });
    let looks = view.inbox.is_some().then(|| {
        let is_open = view.looks.is_some();
        let looks = cx.listener(move |view: &mut Email, _: &ClickEvent, window, cx| {
            view.look_for_mail(!is_open, window, cx);
        });
        let looks = icon_button(OPENS_SEARCH, "search", say!(search_mail), look, looks);
        looks.opened(is_open).into_any_element()
    });
    let write = view.new_mail().map(|write| {
        let write = goes(write, cx);
        icon_button("email-new", "square-pen", say!(new_mail), look, write).into_any_element()
    });
    [people, looks, write].into_iter().flatten().collect()
}

pub(super) fn pane(view: &Email, look: &Look, cx: Cx) -> AnyElement {
    if view.pane.is_open() {
        return super::inboxes::pane(view, look, cx);
    }
    let head = (!look.alone).then(|| head(view, look, cx));
    let over = view.inbox.is_some().then(|| match &view.looks {
        Some(looks) => looks_through(&looks.field, look, cx).into_any_element(),
        None => tabs(view, look, cx),
    });
    let threads = match (&view.inbox, only_of(view)) {
        (Some(inbox), _) => threads(view, inbox, look, cx),
        (None, Some(of)) => vec![not_yours(of, look, cx)],
        (None, None) => Vec::new(),
    };
    div()
        .id("email-list")
        .size_full()
        .flex()
        .flex_col()
        .children(head)
        .children(over)
        .child(
            div()
                .id("email-scrolled")
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .overflow_y_scroll()
                .children(locks(view, look, cx))
                .children(threads),
        )
        .into_any_element()
}

pub(super) fn head_box(look: &Look) -> Div {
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

fn head(view: &Email, look: &Look, cx: Cx) -> Div {
    let Look { ladder, theme, .. } = look;
    let said = view.list_said();
    let title = design::heading("email-address", said.clone(), 1, theme);
    let title = div().min_w_0().truncate().child(title);
    let title = match view.has_a_pane() {
        false => title.into_any_element(),
        true => {
            let open = cx.listener(|view: &mut Email, _: &ClickEvent, window, cx| {
                view.show_inboxes(true, window, cx);
            });
            let opens = div()
                .id(OPENS)
                .role(Role::Button)
                .aria_label(words::shows_inboxes(&said))
                .aria_expanded(false)
                .focusable()
                .on_click(open)
                .min_w_0()
                .flex()
                .items_center()
                .gap(design::space::XS)
                .child(title)
                .child(
                    design::icon("chevron-down", ladder.icon_row)
                        .flex_none()
                        .text_color(theme.muted),
                );
            design::pressed(opens, ladder).into_any_element()
        }
    };
    head_box(look)
        .child(div().flex_1().min_w_0().flex().child(title))
        .children(controls(view, look, cx))
}

/// The lists a press leads to from here, the open one marked, and the archive of that one.
fn tabs(view: &Email, look: &Look, cx: Cx) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    if view.shared.loading() {
        let strip = div().flex_none().min_h(ladder.strip);
        let strip = strip.border_b_1().border_color(theme.border);
        return strip.into_any_element();
    }
    let tabs = view.tabs();
    let Listed { of, archived } = view.listed;
    let at = match archived {
        true => tabs.len(),
        false => tabs.iter().position(|tab| tab.of == of).unwrap_or(0),
    };
    let archive = Listed { of, archived: true };
    let lists = tabs
        .iter()
        .map(|tab| Listed::inbox(tab.of))
        .chain([archive]);
    let lists: Rc<[Listed]> = lists.collect();
    let (moved, pressed) = (lists.clone(), lists.clone());
    let bar = design::composite("email-tabs", Role::TabList, say!(inboxes))
        .orientation(design::Orientation::Horizontal)
        .wrap()
        .active(at, lists.len())
        .on_move(cx.processor(move |view: &mut Email, to: usize, _, cx| {
            if let Some(listed) = moved.get(to) {
                view.open_list(*listed, cx);
            }
        }))
        .on_press(
            cx.listener(move |view: &mut Email, press: &design::Press, _, cx| {
                if let Some(listed) = pressed.get(press.index) {
                    view.open_list(*listed, cx);
                }
            }),
        );
    let items = bar.items();
    let is_alone = view.only_one().is_some();
    let drawn = tabs.into_iter().map(|tab| {
        let unread = match tab.of {
            Some(mailbox) => view.unread_in(mailbox),
            None if is_alone => view.unread_in_all(),
            None => 0,
        };
        let key = tab.of.map_or_else(|| "all".to_owned(), |of| of.to_string());
        (key, tab.said, counted(unread))
    });
    let archive = ("archive".to_owned(), say!(archive).to_owned(), None);
    let drawn = drawn.chain([archive]).enumerate();
    let drawn = drawn.map(|(index, (key, said, unread))| {
        let id = SharedString::from(format!("email-tab-{key}"));
        let count = unread.map(|count| {
            div()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(count)
        });
        let tab = design::tab(id, said, index == at, ladder, theme, items.click(index));
        let tab = tab.flex_none().gap(design::space::XS).children(count);
        items.placed(index, tab, Role::Tab)
    });
    let drawn: Vec<Stateful<Div>> = drawn.collect();
    design::strip(bar.build(), ladder, theme)
        .children(drawn)
        .into_any_element()
}

fn looks_through(sought: &TextField, look: &Look, cx: Cx) -> Div {
    let changed = cx.listener(|view: &mut Email, _: &view::wire::TextChange, _, cx| {
        view.looks_changed(cx);
    });
    let submit = cx.listener(|_: &mut Email, _: &(), window, _| window.focus(ROWS));
    let input = Input::new(LOOKS, sought, say!(search_mail))
        .placeholder(say!(search_mail))
        .on_change(changed)
        .on_submit(submit);
    let field = design::field(input, &look.ladder, &look.theme).lead("search");
    let close = cx.listener(|view: &mut Email, _: &ClickEvent, window, cx| {
        view.look_for_mail(false, window, cx)
    });
    let close = (!look.alone)
        .then(|| icon_button("email-search-close", "x", say!(close_search), look, close));
    let line = div()
        .flex()
        .items_center()
        .gap(design::space::XS)
        .child(div().flex_1().min_w_0().child(field))
        .children(close);
    let looks_at = div()
        .text_type(look.ladder.caption)
        .text_color(look.theme.muted)
        .child(say!(what_search_looks_at));
    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .border_b_1()
        .border_color(look.theme.border)
        .child(line)
        .child(looks_at)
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
#[derive(PartialEq)]
struct Lock {
    about: &'static str,
    said: String,
    is_at_it: bool,
    /// Whether a press opens the mail here.
    opens_here: bool,
}

fn lock(view: &Email, at: &Mailbox) -> Option<Lock> {
    let keeper = view.keepers.get(&at.home())?.get();
    if at.taking == Taking::Mail && keeper.opens() {
        return None;
    }
    let says = |about: &'static str, said: &str| {
        Some(Lock {
            about,
            said: said.to_owned(),
            is_at_it: false,
            opens_here: false,
        })
    };
    match &view.entering {
        Entering::Unsupported => {
            return says(
                say!(this_device_cant_open_this),
                say!(this_app_cant_open_sealed),
            );
        }
        Entering::Refused(why) => return says(say!(this_device_cant_open_this), why),
        Entering::Unread | Entering::Within | Entering::Waiting | Entering::Taken => {}
    }
    if keeper.stands.is_none() || view.key_is_coming(at.id) {
        return None;
    }
    let is_taken = keeper.stands.as_ref().is_some_and(Stands::is_taken);
    if is_taken || view.entering == Entering::Taken {
        return says(
            say!(this_device_cant_open_this),
            say!(another_device_has_the_same_key),
        )
        .map(|lock| Lock {
            is_at_it: view.is_opening || keeper.is_at_it(),
            opens_here: true,
            ..lock
        });
    }
    let under_way = |lock: Lock| Lock {
        is_at_it: keeper.is_at_it(),
        ..lock
    };
    let waits = view.entering == Entering::Waiting;
    match at.taking {
        _ if waits => says(
            say!(this_device_cant_open_this),
            say!(open_email_where_you_read),
        ),
        Taking::Mail => says(
            say!(this_device_cant_open_this),
            say!(open_email_where_it_is_read),
        ),
        Taking::NotYet => says(
            say!(making_this_addresss_lock),
            say!(mail_comes_in_once_that),
        )
        .map(under_way),
        Taking::NewKeyOwed => says(
            say!(new_mail_is_waiting_outside),
            say!(someone_left_this_address_so),
        )
        .map(under_way),
    }
}

/// What the network refused of an address's lock, with the press that tries again.
fn lock_refused(view: &Email, at: &Mailbox, look: &Look) -> Option<Stateful<Div>> {
    let keeper = view.keepers.get(&at.home())?;
    let held = keeper.get();
    let unread = held.unread.as_ref().filter(|_| !held.opens());
    let (what, refusal) = match (&held.refused, unread) {
        (Some(refusal), _) => (say!(this_addresss_lock_could_not), refusal),
        (None, Some(refusal)) => (say!(this_addresss_lock_did_not), refusal),
        (None, None) => return None,
    };
    let again = keeper.clone();
    let again = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
        again.update(cx, Keeper::press);
    };
    let id = format!("email-lock-refused-{}", at.home());
    Some(refused(&id, what, refusal, look, again).px_0())
}

/// Addresses as a line names them: the first few, and how many more there are.
fn some_of(addresses: &[&str]) -> String {
    let (named, more) = addresses.split_at(addresses.len().min(NAMED));
    let named = named.join(", ");
    match more.len() {
        0 => named,
        count => say!(addresses_and_more, addresses = named, count),
    }
}

/// What the addresses of the list wait for, said once for those that wait for the same: which they are
/// goes with it where not all of them do.
fn locks(view: &Email, look: &Look, cx: Cx) -> Vec<Div> {
    let homes = view.homes_listed().into_iter();
    let homes: Vec<&Mailbox> = homes.filter_map(|home| view.mailbox(home)).collect();
    let mut said: Vec<(Lock, Vec<&str>)> = Vec::new();
    let mut cards = Vec::new();
    for home in &homes {
        if let Some(refused) = lock_refused(view, home, look) {
            cards.push(refused);
            continue;
        }
        let Some(lock) = lock(view, home) else {
            continue;
        };
        match said.iter_mut().find(|(other, _)| *other == lock) {
            Some((_, addresses)) => addresses.push(&home.address),
            None => said.push((lock, vec![&home.address])),
        }
    }
    let said = said.into_iter().enumerate().map(|(at, (lock, addresses))| {
        let id = match at {
            0 => "email-lock".to_owned(),
            at => format!("email-lock-{at}"),
        };
        let is_of_all = addresses.len() == homes.len();
        let of = (!is_of_all).then(|| quiet(some_of(&addresses), look));
        let at_it = (lock.is_at_it && !lock.opens_here)
            .then(|| design::under_way(format!("{id}-at-it"), say!(changing_lock), &look.theme));
        let opens = lock.opens_here.then(|| {
            let opens = cx.listener(|view: &mut Email, _: &ClickEvent, _, cx| view.open_here(cx));
            let id = format!("{id}-open");
            let opens = design::button(id, say!(open_it_here), &look.ladder, &look.theme, opens);
            let opens = opens.kind(design::Kind::Outline).busy(lock.is_at_it);
            verb(look).child(opens)
        });
        framed(SharedString::from(id), lock.about, look)
            .children(of)
            .child(quiet(lock.said, look))
            .children(at_it)
            .children(opens)
    });
    cards.extend(said);
    let cards = cards.into_iter();
    cards
        .map(|card| div().flex_none().p(design::space::BLOCK).child(card))
        .collect()
}

/// When a mail was kept: the clock today, the day before that.
pub(super) fn clock_or_day(now: u64, then: u64) -> String {
    let day = design::day(then);
    match day == design::day(now) {
        true => design::clock(then),
        false => day,
    }
}

/// The day over the mail of it: by its name for today and the day before, and with its year where that
/// is another than this one.
fn named_day(now: u64, then: u64) -> String {
    let day = design::day(then);
    if day == design::day(now) {
        return say!(today).to_owned();
    }
    if day == design::day(now.saturating_sub(A_DAY)) {
        return say!(yesterday).to_owned();
    }
    let year = |time: u64| design::first_day_of_its_year(time / A_DAY);
    match year(now) == year(then) {
        true => design::day_and_month(then),
        false => day,
    }
}

/// What a row says of a thread: whom it is with, at which address where the list holds several, what
/// it is about and what its newest mail begins with, or the answer that is being written, or the code
/// that mail brings.
struct Said {
    who: String,
    address: Option<String>,
    subject: String,
    first_words: String,
    draft: Option<String>,
    code: Option<String>,
    has_files: bool,
}

fn draft_of(view: &Email, thread: &Thread) -> Option<String> {
    let written_at = Route::Thread(thread.mailbox, thread.id).letter();
    let draft = view.drafts.get(&written_at)?;
    (!draft.is_untouched()).then(|| draft.text.first_words())
}

/// Whose mail a thread is, where the list holds that of several.
fn at_which(view: &Email, thread: &Thread) -> Option<String> {
    let of_one = only_of(view).filter(|of| !is_an_ending(&of.address));
    of_one.is_none().then(|| view.short(&thread.address.0))
}

/// None while the key that opens the thread is still read.
fn said(view: &Email, inbox: &Inbox, thread: &Thread) -> Option<Said> {
    let address = at_which(view, thread);
    let draft = draft_of(view, thread);
    let Some(envelope) = inbox.envelope(thread) else {
        let is_closed = !view.key_is_coming(thread.home());
        return is_closed.then(|| Said {
            who: say!(sealed_mail).to_owned(),
            address,
            subject: say!(this_device_cant_open_this).to_owned(),
            first_words: String::new(),
            draft,
            code: None,
            has_files: false,
        });
    };
    let subject = match envelope.subject.is_empty() {
        true => say!(no_subject).to_owned(),
        false => envelope.subject.clone(),
    };
    let (who, first_words, code) = match thread.newest.way {
        Way::In => {
            let words = envelope.first_words.clone();
            (Some(&envelope.from), words, code_in(envelope))
        }
        Way::Out { by, .. } => {
            let by = view.called(by);
            let first_words = words::written_by(&by, &envelope.first_words);
            (envelope.to.first(), first_words, None)
        }
    };
    Some(Said {
        who: who.map(super::thread::called).unwrap_or_default(),
        address,
        subject,
        first_words,
        code: code.filter(|_| draft.is_none()),
        draft,
        has_files: envelope.files > 0,
    })
}

fn caption(look: &Look) -> Div {
    div()
        .text_type(look.ladder.caption)
        .text_color(look.theme.muted)
        .whitespace_nowrap()
}

fn unread_dot(thread: &Thread, look: &Look) -> Div {
    let theme = &look.theme;
    match thread.unread() {
        true => design::dot(design::Tone::Good, theme).bg(theme.foreground),
        false => design::dot(design::Tone::Quiet, theme).opacity(0.),
    }
}

/// The first line of a thread's row: whom it is with, at which address, and when.
fn first_line(who: Div, address: Option<String>, thread: &Thread, look: &Look) -> Div {
    let address = address.map(|address| {
        caption(look)
            .flex_shrink(1.)
            .min_w_0()
            .truncate()
            .child(address)
    });
    let time = caption(look)
        .flex_none()
        .child(design::clock(thread.newest.kept.time));
    div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(who.flex_1().min_w_0())
        .children(address)
        .child(time)
}

fn thread_row(said: &Said, thread: &Thread, look: &Look) -> Div {
    let Look { ladder, theme, .. } = look;
    let is_unread = thread.unread();
    let who = design::row_title(said.who.clone(), ladder, theme)
        .when(is_unread, |who| who.font_weight(design::weight::STRONG));
    let first = first_line(who, said.address.clone(), thread, look);
    let files = said.has_files.then(|| {
        design::icon("paperclip", ladder.icon_row)
            .flex_none()
            .text_color(theme.muted)
    });
    let subject = div()
        .min_w_0()
        .truncate()
        .text_type(ladder.secondary)
        .when(is_unread, |subject| {
            subject.font_weight(design::weight::STRONG)
        })
        .child(said.subject.clone());
    let draft = (said.draft.is_some()).then(|| {
        caption(look)
            .flex_none()
            .text_color(theme.primary)
            .child(say!(draft))
    });
    let words = said.draft.as_ref().unwrap_or(&said.first_words).clone();
    let last = div()
        .flex()
        .items_center()
        .gap(design::space::XS)
        .children(draft)
        .child(caption(look).flex_1().min_w_0().truncate().child(words))
        .children(files);
    let last = said.code.is_none().then_some(last);
    in_row(
        unread_dot(thread, look),
        [first, subject].into_iter().chain(last),
    )
}

/// The lines of a row that is still read, the one at this place of its list.
fn lines_to_come(at: usize, look: &Look) -> [Div; 3] {
    let Look { ladder, theme, .. } = look;
    let fill = match look.alone {
        true => theme.surface_raised,
        false => theme.sidebar_raised,
    };
    [
        placeholder::line(ladder.body, placeholder::title_at(at), fill),
        placeholder::line(ladder.secondary, placeholder::caption_at(at), fill),
        placeholder::line(ladder.caption, placeholder::caption_at(at + 1), fill),
    ]
}

/// A thread whose key is still read, as tall as [`thread_row`] draws it: what the network says of it
/// stands already.
fn row_to_come((thread, address): (&Thread, Option<String>), at: usize, look: &Look) -> Div {
    let [who, subject, words] = lines_to_come(at, look);
    let first = first_line(div().child(who), address, thread, look);
    in_row(unread_dot(thread, look), [first, subject, words])
}

fn in_row(dot: Div, lines: impl IntoIterator<Item = Div>) -> Div {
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
    let rows = (0..placeholder::PAGE).map(|at| {
        let dot = design::dot(design::Tone::Quiet, theme).opacity(0.);
        design::row(SharedString::from(format!("to-come-{at}")), ladder, theme)
            .opacity(placeholder::faint(at, placeholder::PAGE))
            .child(in_row(dot, lines_to_come(at, look)))
    });
    placeholder::region(id, say!(reading), div().children(rows))
        .w_full()
        .min_h_0()
        .overflow_hidden()
        .into_any_element()
}

/// A thread as an option of the list, and under it the code its newest mail brings, whose press copies
/// it and opens nothing.
fn drawn(
    view: &Email,
    (said, thread): (Option<Said>, &Thread),
    (made, at): (&design::Rows, usize),
    look: &Look,
    cx: Cx,
) -> Div {
    let Look { ladder, theme, .. } = look;
    let is_open = view.route.thread() == Some(thread.id);
    let unread = thread.unread().then(|| say!(unread).to_owned());
    let (heard, held) = match &said {
        Some(said) => {
            let heard = [
                Some(said.who.clone()),
                said.address.clone(),
                Some(said.subject.clone()),
                said.draft.is_some().then(|| say!(draft).to_owned()),
                Some(said.first_words.clone()),
                unread,
                said.has_files.then(|| say!(has_files).to_owned()),
            ];
            let heard = design::heard(heard.into_iter().flatten());
            (heard, thread_row(said, thread, look))
        }
        None => {
            let address = at_which(view, thread);
            let heard = [Some(say!(reading).to_owned()), address.clone(), unread];
            let heard = design::heard(heard.into_iter().flatten());
            (heard, row_to_come((thread, address), at, look))
        }
    };
    let row = design::row(row_id(thread.id), ladder, theme)
        .aria_label(heard)
        .aria_busy(said.is_none())
        .when_some(
            view.link_to(Some(thread.mailbox), Some(thread.id)),
            |row, address| row.resource(address),
        )
        .when(made.is_lit(at), |row| row.bg(theme.hover))
        .child(held);
    let row = made.option(at, row, is_open);
    let code = said.and_then(|said| said.code).map(|code| {
        let id = format!("email-code-{}", thread.id);
        let code = design::value_to_copy(id, say!(sign_in_code), code, ladder, theme).mono();
        let code = code.copies(&view.copied, |view: &mut Email| &mut view.copied, cx);
        div()
            .px(design::space::XL)
            .pb(design::space::SM)
            .child(code)
    });
    let beside = is_open.then(|| {
        div()
            .absolute()
            .left_0()
            .top_0()
            .bottom_0()
            .w(px(2.))
            .bg(theme.foreground)
    });
    div()
        .relative()
        .flex_none()
        .when(is_open, |held| held.bg(theme.sidebar_raised))
        .child(row)
        .children(code)
        .children(beside)
}

fn over_a_day(thread: &Thread, look: &Look) -> Stateful<Div> {
    let id = SharedString::from(format!("email-day-{}", thread.id));
    let day = design::aged("day", thread.newest.kept.time, named_day);
    div()
        .id(id)
        .flex_none()
        .role(Role::Heading)
        .aria_level(2)
        .px(design::space::BLOCK)
        .pt(design::space::MD)
        .pb(design::space::XXS)
        .text_type(look.ladder.caption)
        .text_color(look.theme.muted)
        .child(day)
}

/// What stands where the list holds nothing to show.
fn none(view: &Email, held: &Inbox, look: &Look) -> AnyElement {
    let mut unopened = (held.threads.rows().iter()).filter(|row| held.envelope(row).is_none());
    if unopened.any(|thread| view.key_is_coming(thread.home())) {
        return to_come("email-threads-reading", look);
    }
    if held.is_looking() {
        let said = match held.threads.is_reading_more() {
            true => say!(looking_further_back),
            false => say!(no_mail_matches),
        };
        let said = quiet(said, look).id("email-none-found");
        return said.p(design::space::BLOCK).into_any_element();
    }
    let (title, hint) = match (held.listed.archived, only_of(view)) {
        (true, _) => (
            say!(nothing_in_archive),
            say!(what_you_archive_waits_here).to_owned(),
        ),
        (false, None) => (say!(no_mail_yet), say!(what_people_write_to_you).to_owned()),
        (false, Some(of)) if is_an_ending(&of.address) => {
            (say!(no_mail_yet), words::no_names_hint(&of.address))
        }
        (false, Some(of)) => (say!(no_mail_yet), words::no_mail_hint(&of.address)),
    };
    super::empty("email-none", title, hint, look).into_any_element()
}

fn threads(view: &Email, inbox: &Entity<Inbox>, look: &Look, cx: Cx) -> Vec<AnyElement> {
    let held = inbox.get();
    if let Some(refusal) = held.threads.failed() {
        let unread = refused(
            "email-threads",
            say!(this_mail_did_not_read),
            refusal,
            look,
            further(inbox),
        );
        return vec![unread.into_any_element()];
    }
    if held.threads.is_loading() {
        return vec![to_come("email-threads-reading", look)];
    }
    let shown: Vec<&Thread> = held.shown().collect();
    if shown.is_empty() {
        let none = none(view, &held, look);
        return std::iter::once(none)
            .chain(more(&held, inbox, look))
            .collect();
    }
    let presses = shown.iter().map(|thread| {
        let id = thread.id;
        let pick =
            cx.listener(move |view: &mut Email, _: &ClickEvent, _, cx| view.open_row(id, cx));
        Presses::of(row_id(id)).press(pick)
    });
    let presses: Vec<Presses> = presses.collect();
    let moved = cx.processor(|view: &mut Email, stand: Stand, _, cx| {
        view.stand = stand;
        cx.notify();
    });
    let title = match held.listed.archived {
        true => say!(archive),
        false => say!(inbox),
    };
    let list = design::options(ROWS, title, &view.stand, presses, moved);
    let (list, made) = design::partly(list, held.threads.goes_on());
    let mut rows = Vec::new();
    let mut day = None;
    for (at, thread) in shown.into_iter().enumerate() {
        let its_day = Some(design::day(thread.newest.kept.time));
        if its_day != day {
            rows.push(over_a_day(thread, look).into_any_element());
            day = its_day;
        }
        let said = said(view, &held, thread);
        let row = drawn(view, (said, thread), (&made, at), look, cx);
        rows.push(row.into_any_element());
    }
    let list = list.flex().flex_col().children(rows).into_any_element();
    std::iter::once(list)
        .chain(more(&held, inbox, look))
        .collect()
}

fn further(inbox: &Entity<Inbox>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<> {
    let inbox = inbox.clone();
    move |_, _, cx| inbox.update(cx, |inbox, cx| inbox.more(cx))
}

fn more(held: &Inbox, inbox: &Entity<Inbox>, look: &Look) -> Option<AnyElement> {
    if !held.threads.goes_on() {
        return None;
    }
    if let Some(refusal) = held.threads.refused() {
        let what = say!(older_mail_did_not_read);
        let unread = refused("email-more", what, refusal, look, further(inbox));
        return Some(unread.into_any_element());
    }
    let turns = match held.is_looking() {
        true => [say!(look_further_back), say!(looking_further_back)],
        false => [say!(older_mail), say!(reading_older_mail)],
    };
    let is_reading = held.threads.is_reading_more();
    let said = turns[usize::from(is_reading)];
    let more = design::button(
        "email-more",
        said,
        &look.ladder,
        &look.theme,
        further(inbox),
    )
    .kind(design::Kind::Quiet)
    .turns(turns)
    .busy(is_reading);
    let more = verb(look).flex_none().p(design::space::BLOCK).child(more);
    Some(more.into_any_element())
}
