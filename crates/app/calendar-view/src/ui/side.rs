//! The event that is open: when it is, what it is about, what comes before it and after it, who is
//! in it, and what is said about it. Beside the days on a computer, a page of its own on a phone.
use calendar_contract::{Answer, Seat, Shown, Stands, Step, There, Whole, is_link};
use conversation::frame::{self, Given};
use view::design::{self, MenuOrigin, space};
use view::prelude::*;
use view::wire::TextChange;
use view::{Div, Hsla, fitted};

use super::{Look, block, here};
use crate::days::At;
use crate::drawn::is_done;
use crate::held::there;
use crate::offers::{Does, Menu, On};
use crate::private::{Stopped, Text, shut};
use crate::{Calendar, Route, words};

/// How much of the page the conversation keeps at least, under all that stands over it.
const TALK_KEEPS: f32 = 0.5;
const LEAD_W: f64 = 24.;

/// What leads a line, in a column of one width, so that the words of every line begin at one edge.
fn led(by: Option<impl IntoElement>) -> Div {
    div()
        .flex_none()
        .w(design::rem(LEAD_W))
        .flex()
        .items_center()
        .justify_center()
        .children(by)
}

pub(super) fn page(view: &Calendar, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let depth = view.route.depth();
    let back = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| view.step_back(cx));
    let under = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| view.step_under(cx));
    let nav = match view.visits.landed_on(depth) {
        true => design::Nav::landed(depth, back, say!(calendar), under),
        false => design::Nav::back(depth, back),
    };
    let page = design::page("calendar-page", say!(event), nav, look.ladder, look.theme);
    let page = match view.open.whole.ready() {
        Some(_) => page,
        None => page.still_read(),
    };
    let opens = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| {
        view.opens_menu(Menu::Event, cx);
    });
    let page = match has_a_menu(view) {
        true => page.drops(say!(what_to_do_with_it), view.has_open(Menu::Event), opens),
        false => page,
    };
    page.over_content(super::said(view, look, cx))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(body(view, look, cx)),
        )
        .into_any_element()
}

/// Whether whoever reads this can do something with the event.
fn has_a_menu(view: &Calendar) -> bool {
    !view.offers(Menu::Event).is_empty()
}

fn menu(view: &Calendar, look: Look, cx: &Context<Calendar>) -> Option<AnyElement> {
    let Look { ladder, theme, .. } = look;
    if !has_a_menu(view) {
        return None;
    }
    let glyph = design::icon("ellipsis", ladder.icon);
    let id = "calendar-event-menu";
    let words = say!(what_to_do_with_it);
    let opens = cx.listener(|view: &mut Calendar, _: &ClickEvent, window, cx| {
        view.opens_here((On::Open, id.into()), MenuOrigin::Button, window, cx);
    });
    let button = design::icon_button(id, glyph, words, ladder, theme, opens)
        .drops(here::is_of(view, &On::Open));
    let lies = here::lies(view, id, look, cx);
    let box_of_it = div().relative().child(button).children(lies);
    Some(box_of_it.into_any_element())
}

fn pane_head(view: &Calendar, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let closes = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| view.step_back(cx));
    let glyph = design::icon("x", ladder.icon);
    let close = design::icon_button(
        "calendar-side-close",
        glyph,
        say!(close),
        ladder,
        theme,
        closes,
    );
    let line = ladder.heading.line_h();
    let title = design::heading("calendar-side-title", view.open_title(), 2, theme)
        .text_type(ladder.heading);
    let icon = view.shown_open().map(leads);
    let icon = led(icon.map(|icon| design::icon(icon, ladder.icon))).h(line);
    div()
        .flex_none()
        .flex()
        .items_start()
        .gap(space::SM)
        .pt(space::SM)
        .pl(space::MD)
        .pr(space::SM)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_start()
                .gap(space::SM)
                .py((ladder.control - line) / 2.)
                .child(icon)
                .child(title.flex_1().min_w_0().whitespace_normal()),
        )
        .child(
            div()
                .flex_none()
                .h(ladder.control)
                .flex()
                .items_center()
                .children(menu(view, look, cx))
                .child(close),
        )
        .into_any_element()
}

fn leads(shown: &Shown) -> &'static str {
    match (shown.is_private, shown.due.is_some()) {
        (true, _) => "lock",
        (false, true) => "flag",
        (false, false) => "clock",
    }
}

pub(super) fn body(view: &Calendar, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let head = (!look.alone).then(|| pane_head(view, look, cx));
    let talk = view.open.whole().and_then(|whole| talk(view, whole));
    div()
        .id("calendar-event")
        .role(Role::Group)
        .aria_label(view.open_title())
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .children(head)
        .child(details(view, look, cx))
        .children(talk)
        .into_any_element()
}

fn details(view: &Calendar, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    if let Some(refused) = view.open.whole.failed() {
        let again = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| {
            view.read_open_again(cx);
        });
        let why = design::sentence(refused);
        return design::refused("calendar-event-refused", why, ladder, theme, again)
            .into_any_element();
    }
    let Some(whole) = view.open.whole() else {
        if view.open.whole.ready().is_some() {
            let (title, about) = (say!(no_such_event), "");
            let empty =
                design::empty_state("calendar-none", "calendar-x", title, about, ladder, theme);
            return empty.into_any_element();
        }
        let coming = design::coming("calendar-event-coming", say!(reading_it), ladder, theme);
        let coming = coming.said(3).build();
        let Some(shown) = view.shown_open() else {
            return coming.into_any_element();
        };
        return div()
            .flex_none()
            .flex()
            .flex_col()
            .children(title(view, look))
            .child(when(view, shown, None, look))
            .child(coming)
            .into_any_element();
    };
    let mut parts = Vec::new();
    parts.extend(title(view, look));
    parts.push(when(view, &whole.shown, Some(whole), look));
    parts.extend(at_hand(view, look, cx));
    parts.extend(kept_private(view, whole, look, cx));
    parts.extend(about(view, whole, look));
    parts.extend(who(view, whole, look, cx));
    parts.extend(things(view, whole, look, cx));
    parts.extend(steps(view, say!(before_it), &whole.before, look, cx));
    parts.extend(steps(view, say!(after_it), &whole.later, look, cx));
    parts.extend(adds(view, whole, look, cx));
    div()
        .flex_none()
        .flex()
        .flex_col()
        .pb(space::SM)
        .children(parts)
        .into_any_element()
}

/// Beside the days the name stands over the pane.
fn title(view: &Calendar, look: Look) -> Option<AnyElement> {
    look.alone.then(|| {
        design::heading("calendar-event-title", view.open_title(), 2, look.theme)
            .text_type(look.ladder.heading)
            .whitespace_normal()
            .px(space::MD)
            .pt(space::MD)
            .into_any_element()
    })
}

/// When it is and how far it is where it is something due, which the days tell already, and once the
/// whole of it is read how often it takes place and by whose clock.
fn when(view: &Calendar, shown: &Shown, whole: Option<&Whole>, look: Look) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let span = At::read(&shown.starts).zip(At::read(&shown.ends));
    let when = span.map(|(starts, ends)| words::when(starts, ends, view.today));
    let when = when.unwrap_or_default();
    let when = match shown.due.is_some() {
        true => say!(by_that_day, day = when),
        false => when,
    };
    let mut lines: Vec<(String, Hsla)> = Vec::new();
    match shown.stands {
        Stands::On => {}
        Stands::NoLonger if whole.is_none_or(|whole| whole.event.off.is_none()) => {
            lines.push((say!(it_no_longer_takes_place).to_owned(), theme.muted))
        }
        _ => lines.push((say!(called_off).to_owned(), theme.danger)),
    }
    if let Some(due) = shown.due.as_ref().and_then(|due| due.read()) {
        let (tone, stands) = view.of_due(shown, &due);
        let is_late = tone == crate::drawn::Tone::Late;
        let words = match (is_late, due.by_the_thing, stands) {
            (true, _, Some(stands)) => say!(late_and, stands),
            (true, _, None) => say!(late).to_owned(),
            (false, _, Some(stands)) => stands,
            (false, true, None) => say!(done_as_its_thing_is).to_owned(),
            (false, false, None) => String::new(),
        };
        let colour = if is_late { theme.danger } else { theme.muted };
        lines.push((words, colour));
    }
    if shown.is_early {
        lines.push((say!(it_comes_too_early).to_owned(), theme.danger));
    }
    let goes_on = whole.and_then(|whole| whole.goes_on.as_ref());
    if let Some(often) = goes_on.and_then(|when| words::repeats(when, view.today)) {
        lines.push((often, theme.muted));
    }
    let zone = goes_on.and_then(|when| when.zone.as_deref());
    let zone = zone.filter(|_| !shown.is_whole_days);
    if let Some(zone) = zone.filter(|zone| Some(*zone) != view.zone()) {
        lines.push((
            say!(by_the_clock_of, place = words::place(zone)),
            theme.muted,
        ));
    }
    let changed = whole.and_then(|whole| whole.changed.as_ref());
    if let Some(changed) = changed.filter(|_| shown.is_moved) {
        lines.push((
            say!(who_moved_it, who = view.named(changed.by)),
            theme.muted,
        ));
    }
    let lines = lines.into_iter().filter(|(words, _)| !words.is_empty());
    let lines = lines.map(|(words, colour)| {
        div()
            .text_type(ladder.secondary)
            .text_color(colour)
            .child(words)
    });
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(space::HAIR)
        .child(div().text_type(ladder.body).child(when))
        .children(lines);
    // beside the days the icon stands before the title
    let icon = look
        .alone
        .then(|| design::icon(leads(shown), ladder.icon).text_color(theme.muted));
    div()
        .flex()
        .items_start()
        .gap(space::SM)
        .px(space::MD)
        .pt(if look.alone { space::SM } else { space::HAIR })
        .pb(space::SM)
        .child(led(icon).h(ladder.body.line_h()))
        .child(words)
        .into_any_element()
}

/// What the event is opened for stands on it, and not only in its menu: what is due is marked done,
/// and what was called off by mistake is brought back.
fn at_hand(view: &Calendar, look: Look, cx: &Context<Calendar>) -> Option<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let mut offers = view.offers(Menu::Event).into_iter();
    let (id, offer) = offers.find_map(|offer| match offer.does {
        Does::BringsBack(..) => Some(("calendar-bring-back", offer)),
        Does::Finishes(..) => Some(("calendar-finish", offer)),
        _ => None,
    })?;
    let does = offer.does;
    let presses = cx.listener(move |view: &mut Calendar, _: &ClickEvent, window, cx| {
        view.does(does.clone(), window, cx);
    });
    let button = design::button(id, offer.words, ladder, theme, presses);
    Some(
        div()
            .flex()
            .px(space::MD)
            .pb(space::SM)
            .child(button.small())
            .into_any_element(),
    )
}

fn about(view: &Calendar, whole: &Whole, look: Look) -> Option<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let words = view.words(&whole.event)?;
    let place = words.place.trim();
    let place = (!place.is_empty() & !is_link(place)).then(|| {
        let icon = design::icon("map-pin", ladder.icon_row).text_color(theme.muted);
        div()
            .flex()
            .items_center()
            .gap(space::SM)
            .child(led(Some(icon)))
            .child(design::beside(div().child(place.to_owned())))
    });
    let about = (!words.about.trim().is_empty()).then(|| div().child(words.about.clone()));
    let is_empty = place.is_none() & about.is_none();
    (!is_empty).then(|| {
        div()
            .flex()
            .flex_col()
            .gap(space::SM)
            .px(space::MD)
            .pb(space::SM)
            .children(place)
            .children(about)
            .into_any_element()
    })
}

/// Who reads what a private event says, why this device shows none of it, and what was written here
/// and doesn't stand yet.
fn kept_private(
    view: &Calendar,
    whole: &Whole,
    look: Look,
    cx: &Context<Calendar>,
) -> Option<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let shown = &whole.shown;
    if !shown.is_private {
        return None;
    }
    let mut lines = vec![say!(only_its_people_read_it).to_owned()];
    let is_in = view.is_in(shown);
    let draft = view.private.draft(shown.event);
    let stopped = draft.map(|draft| draft.stopped.as_ref());
    match (view.private.text(shown.event), stopped) {
        (_, Some(None)) => lines.push(say!(your_words_are_on_their_way).to_owned()),
        (_, Some(Some(Stopped::Behind))) => lines.push(say!(somebody_wrote_meanwhile).to_owned()),
        (_, Some(Some(Stopped::Refused(why)))) => lines.push(why.clone()),
        (Some(Text::Waits), None) => lines.push(say!(this_device_waits_for_the_key).to_owned()),
        (Some(Text::Shut(why)), None) if is_in => lines.push(shut(why)),
        _ => {}
    }
    let verbs = stopped.flatten().map(|stopped| {
        let again = match stopped {
            Stopped::Behind => say!(put_mine_in_its_place),
            Stopped::Refused(_) => say!(try_again),
        };
        let puts = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| {
            view.puts_the_draft_in(cx);
        });
        let drops = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| {
            view.drops_the_draft(cx);
        });
        let puts = design::button("calendar-draft-puts", again, ladder, theme, puts);
        let words = say!(drop_what_i_wrote);
        let drops = design::button("calendar-draft-drops", words, ladder, theme, drops);
        div()
            .flex()
            .flex_wrap()
            .gap(space::SM)
            .child(puts.small())
            .child(drops.kind(design::Kind::Quiet).small())
    });
    let lines = lines.into_iter().map(|line| design::quiet(line, theme));
    Some(
        div()
            .id("calendar-private")
            .flex()
            .flex_col()
            .gap(space::XS)
            .px(space::MD)
            .pb(space::SM)
            .children(lines)
            .children(verbs)
            .into_any_element(),
    )
}

fn section(name: &'static str, look: Look) -> impl IntoElement + use<> {
    div()
        .id(name)
        .role(Role::Heading)
        .aria_level(3)
        .aria_label(name)
        .px(space::MD)
        .pt(space::SM)
        .pb(space::XXS)
        .text_type(look.ladder.secondary)
        .text_color(look.theme.muted)
        .child(name)
}

/// A line of what belongs to it: what it is called, and what there is to tell of it at its end, or
/// under it on a phone.
struct Line {
    id: String,
    lead: AnyElement,
    name: String,
    told: String,
    colour: Hsla,
}

fn line(
    line: Line,
    look: Look,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let label = match line.told.is_empty() {
        true => line.name.clone(),
        false => format!("{}, {}", line.name, line.told),
    };
    let row_h = match (look.alone, line.told.is_empty()) {
        (true, true) => ladder.row,
        (true, false) => ladder.row_tall,
        (false, _) => design::rem(28.),
    };
    let told = (!line.told.is_empty()).then(|| {
        div()
            .min_w_0()
            .whitespace_normal()
            .text_type(ladder.secondary)
            .text_color(line.colour)
            .child(line.told)
    });
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(div().whitespace_normal().child(line.name))
        .children(told);
    let hover = theme.hover;
    let row = div()
        .id(SharedString::from(line.id))
        .role(Role::Button)
        .aria_label(label)
        .focusable()
        .on_click(press)
        .w_full()
        .flex_none()
        .min_h(row_h)
        .flex()
        .items_center()
        .gap(space::SM)
        .px(space::MD)
        .py(space::XXS)
        .hover(move |style| style.bg(hover))
        .child(led(Some(line.lead)))
        .child(words);
    let row = design::focus_shown(row, theme, |style| style);
    design::pressed_row(row, ladder).into_any_element()
}

/// The pages, tasks, files and rooms it is about, each by its own app's icon and what that app
/// tells of it.
fn things(view: &Calendar, whole: &Whole, look: Look, cx: &Context<Calendar>) -> Vec<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let links = view.links_of(&whole.event);
    if links.is_empty() {
        return Vec::new();
    }
    let name = match whole.shown.due.is_some() {
        true => say!(what_its_about),
        false => say!(in_it),
    };
    let mut lines = vec![section(name, look).into_any_element()];
    for link in links {
        let (icon, name) = view.shows_link(&link);
        let icon = design::icon(&icon, ladder.icon_row).text_color(theme.muted);
        let shown = Line {
            id: format!("calendar-holds-{link}"),
            lead: icon.into_any_element(),
            name,
            told: view.told_of(&link).unwrap_or_default(),
            colour: theme.muted,
        };
        let opens = cx.listener(move |_: &mut Calendar, _: &ClickEvent, _, cx| {
            cx.host().open_link(&link);
        });
        lines.push(line(shown, look, opens));
    }
    lines
}

fn steps(
    view: &Calendar,
    name: &'static str,
    steps: &[abi::open::Open<Step>],
    look: Look,
    cx: &Context<Calendar>,
) -> Vec<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let steps: Vec<Step> = steps.iter().filter_map(|step| step.read()).collect();
    if steps.is_empty() {
        return Vec::new();
    }
    let mut lines = vec![section(name, look).into_any_element()];
    for step in steps {
        let lead = match (&step.due, step.people.first()) {
            (None, Some(first)) => block::face(view, *first, look).into_any_element(),
            _ => {
                let icon = if step.due.is_some() {
                    "flag"
                } else {
                    "calendar"
                };
                let icon = design::icon(icon, ladder.icon_row);
                icon.text_color(theme.muted).into_any_element()
            }
        };
        let when = At::read(&step.starts);
        let told = when.map(|at| match is_done(&step) {
            true => say!(day_and_done, day = words::day_beside(at.day)),
            false => words::at(at, view.today),
        });
        let first = step.people.first();
        let is_an_agents = first.is_some_and(|first| view.everybody.is_agent(*first));
        let name = view.name_of(step.event, &step.title);
        let shown = Line {
            id: format!("calendar-step-{}", step.event),
            lead,
            name,
            told: told.unwrap_or_default(),
            colour: if is_an_agents & !step.is_over {
                theme.highlight
            } else {
                theme.muted
            },
        };
        let route = Route::at(step.event, step.time);
        let opens = cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| {
            view.go(route.clone(), cx);
        });
        lines.push(line(shown, look, opens));
    }
    lines
}

/// The field a link is pasted into: another event comes before this one, anything else is held by
/// it.
fn adds(view: &Calendar, whole: &Whole, look: Look, cx: &Context<Calendar>) -> Option<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let takes = view.may_write() & !whole.shown.is_private & whole.event.off.is_none();
    if !takes {
        return None;
    }
    let changed = cx.listener(|_: &mut Calendar, _: &TextChange, _, cx| cx.notify());
    let sends = cx.listener(|view: &mut Calendar, _: &(), _, cx| view.adds_to_the_open(cx));
    let input = Input::new("calendar-adds", &view.open.adds, say!(paste_a_link_to_add))
        .placeholder(say!(paste_a_link_to_add))
        .autocorrect(false)
        .on_change(changed)
        .on_submit(sends);
    let input = design::field(input, ladder, theme).lead("plus");
    let input = if ladder.touch { input } else { input.small() };
    Some(
        div()
            .px(space::MD)
            .pt(space::SM)
            .child(input)
            .into_any_element(),
    )
}

/// Who comes and who doesn't, in a sentence.
pub(crate) fn comes(view: &Calendar, people: &[There]) -> String {
    let who = |answer: Option<Answer>| -> Vec<u64> {
        let who = people.iter().filter(|there| there.answer == answer);
        who.map(|there| there.account).collect()
    };
    let (yes, maybe, no) = (
        who(Some(Answer::Yes)),
        who(Some(Answer::Maybe)),
        who(Some(Answer::No)),
    );
    if (yes.len() == people.len()) & (people.len() > 2) {
        return say!(all_are_coming).to_owned();
    }
    let unsaid = who(None);
    let told = |who: &[u64], one: fn(String) -> String| {
        (!who.is_empty()).then(|| one(view.all_named(who, who.len())))
    };
    let count = |who: &[u64]| who.len() as u64;
    let yes = (!yes.is_empty()).then(|| {
        say!(
            are_coming,
            names = view.all_named(&yes, yes.len()),
            n = count(&yes)
        )
    });
    let unsaid = (!unsaid.is_empty()).then(|| {
        say!(
            havent_said,
            names = view.all_named(&unsaid, unsaid.len()),
            n = count(&unsaid)
        )
    });
    let maybe = told(&maybe, |names| say!(may_come, names));
    let no = told(&no, |names| say!(cant_come, names));
    let all = [yes, maybe, no, unsaid].into_iter().flatten();
    all.collect::<Vec<String>>().join(", ")
}

/// Whether people say if they come: nobody comes to what was called off, whatever they said before, and
/// what is due is done by those in it rather than gone to.
pub(crate) fn is_gone_to(shown: &Shown) -> bool {
    (shown.stands == Stands::On) & shown.due.is_none()
}

/// The faces of those in it, and who of them comes where people go to it.
pub(crate) fn everyone_in(
    view: &Calendar,
    people: &[There],
    (of, is_gone_to): (usize, bool),
    ladder: &design::Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    let look = Look {
        ladder,
        theme,
        alone: false,
    };
    let accounts: Vec<u64> = people.iter().map(|there| there.account).collect();
    let faces = block::faces(view, &accounts, of, block::FACES, look)?;
    let words = is_gone_to.then(|| view.who_comes(people, of));
    let words = words.unwrap_or_else(|| view.all_named(&accounts, of));
    let words = div().text_type(ladder.secondary).child(words);
    let line = div().flex().items_center().gap(space::SM).child(faces);
    Some(line.child(design::beside(words)).into_any_element())
}

fn who(view: &Calendar, whole: &Whole, look: Look, cx: &Context<Calendar>) -> Option<AnyElement> {
    let Look { ladder, theme, .. } = look;
    let all = there(&whole.shown.people);
    let (work, people): (Vec<There>, Vec<There>) =
        all.into_iter().partition(|one| one.does.is_some());
    let accounts: Vec<u64> = people.iter().map(|there| there.account).collect();
    let is_gone_to = is_gone_to(&whole.shown);
    let is_ahead = !whole.shown.is_over & is_gone_to;
    let me = view
        .account
        .and_then(|me| people.iter().find(|there| there.account == me));
    let answers = me
        .filter(|_| is_ahead)
        .map(|me| answers(view, whole, me.answer, look, cx));
    let takes_more = view.may_write() & is_ahead & !whole.shown.is_private;
    let joins = (takes_more & me.is_none() & !accounts.is_empty()).then(|| {
        let joins = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| view.joins(cx));
        let button = design::button("calendar-join", say!(i_come_too), ladder, theme, joins);
        div().flex().child(button.small())
    });
    let of = whole.shown.in_it as usize - work.len();
    let people = everyone_in(view, &people, (of, is_gone_to), ladder, theme);
    let work = work.iter().map(|there| works(view, whole, there, look));
    let work: Vec<AnyElement> = work.collect();
    if people.is_none() & work.is_empty() {
        return None;
    }
    Some(
        div()
            .id("calendar-who")
            .role(Role::Group)
            .aria_label(say!(who))
            .px(space::MD)
            .py(space::SM)
            .flex()
            .flex_col()
            .gap(space::SM)
            .children(answers)
            .children(people)
            .children(joins)
            .children(work)
            .into_any_element(),
    )
}

fn answers(
    view: &Calendar,
    whole: &Whole,
    mine: Option<Answer>,
    look: Look,
    cx: &Context<Calendar>,
) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let all = [Answer::Yes, Answer::Maybe, Answer::No];
    let picked = all.iter().position(|answer| Some(*answer) == mine);
    let choices = all.map(|answer| {
        let words = words::answer(answer);
        (
            ElementId::Name(format!("calendar-answer-{answer:?}").into()),
            words.into(),
        )
    });
    let picks = cx.processor(move |view: &mut Calendar, at: usize, _, cx| {
        view.answers_whether(all[at], true, cx);
    });
    let mut seats = whole.event.people.iter().filter_map(|seat| seat.read());
    let my_seat = seats.find(|seat| Some(seat.account) == view.account);
    let invited_by = my_seat
        .map(|seat| seat.by)
        .filter(|by| Some(*by) != view.account);
    let label = match invited_by {
        Some(by) => say!(asked_you_to_come, who = view.named(by)),
        None => say!(do_you_come).to_owned(),
    };
    let id = "calendar-answers";
    let picker = design::segmented(id, label.clone(), ladder, theme, picked, choices, picks);
    let for_all = mine.filter(|_| whole.shown.repeats).map(|mine| {
        let says = cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| {
            view.answers_whether(mine, false, cx);
        });
        design::button(
            "calendar-answer-all",
            say!(for_every_time),
            ladder,
            theme,
            says,
        )
        .kind(design::Kind::Quiet)
        .small()
        .enabled(!view.sends.is_out())
    });
    let proposes = invited_by.filter(|_| view.takes_proposals() & !whole.shown.is_private);
    let proposes = proposes.map(|by| {
        let asks = cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| {
            view.asks_which_time(by, cx);
        });
        let words = say!(propose_another_time);
        design::button("calendar-propose", words, ladder, theme, asks)
            .kind(design::Kind::Quiet)
            .small()
    });
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::SM)
        .child(div().w_full().child(label))
        .child(
            div()
                .flex_none()
                .when(ladder.touch, Styled::w_full)
                .child(picker.when(ladder.touch, Styled::w_full)),
        )
        .children(for_all)
        .children(proposes)
        .into_any_element()
}

/// An agent, with what it does there and what came of it.
fn works(view: &Calendar, whole: &Whole, there: &There, look: Look) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let seats = whole.event.people.iter().filter_map(|seat| seat.read());
    let seat: Option<Seat> = seats.into_iter().find(|seat| seat.account == there.account);
    let does = there
        .does
        .clone()
        .or_else(|| Some(seat?.work?.read()?.does))
        .unwrap_or_default();
    let name = view.named(there.account);
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(space::HAIR)
        .child(div().font_weight(theme.strong).child(name))
        .child(
            div()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(does),
        );
    div()
        .flex()
        .gap(space::SM)
        .child(block::face(view, there.account, look))
        .child(words)
        .into_any_element()
}

/// What is said at this one time of it. A private event has nowhere to say something in private
/// yet.
fn talk(view: &Calendar, whole: &Whole) -> Option<AnyElement> {
    let shown = &whole.shown;
    if shown.is_private {
        return None;
    }
    let link = view.talk_link(shown.event, shown.time)?;
    // the day stands over it already, in the reader's own language
    let given = Given {
        writes_to: Some(view.called(shown)),
        ..Given::default()
    };
    let id = SharedString::from(format!("calendar-talk-{}-{:?}", shown.event, shown.time));
    let frame = view::embed(id, link)
        .body()
        .shares_layer()
        .given(frame::encode(&given))
        .w_full()
        .flex_1();
    let frame = fitted(frame, |size, style| style.min_h(size.height * TALK_KEEPS));
    Some(frame.into_any_element())
}
