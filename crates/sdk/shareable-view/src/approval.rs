//! Whose approval a link takes on a network whose vote opens one, and how each that was asked for stands:
//! who has yet to answer, who declined, and where the link then is (README).
use view::design::{self, space};
use view::prelude::*;
use view::{Div, FontWeight};
use vote_view::open::{Person, Request, Vote};
use vote_view::voters::{is_the_reader, named};

use crate::ui::{Drawn, day};
use crate::{Asks, OpenLinks, Ways};

const FACES: usize = 3;

/// Faces beside what is said of the people who wear them.
fn row(on: Drawn, people: &[Person], title: String, under: String) -> Div {
    let Drawn { faces, shown, .. } = on;
    let faces = people.iter().take(FACES).map(|person| {
        design::face(faces.of(person.account), shown.ladder.avatar, shown.theme).flex_none()
    });
    let title = div()
        .text_type(shown.ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .child(title);
    let words = div()
        .flex_1()
        .min_w_0()
        .child(title)
        .child(design::quiet(under, shown.theme));
    div()
        .flex()
        .items_center()
        .gap(space::MD)
        .children(faces)
        .child(words)
}

/// Who has to approve a link before it opens, or did ahead.
pub(crate) fn who(on: Drawn, ways: &Ways) -> Div {
    let reader = on.shown.reader;
    let network = design::network_called(on.shown.chain);
    let needed = ways.votes.needed;
    let title = ways.voters.have_to_approve(needed, reader);
    let people = ways.voters.whose(needed);
    let under = match people.len() {
        0 | 1 => say!(nothing_opens_without_approval, network),
        _ => named(people, reader),
    };
    row(on, people, title, under)
}

/// What a press that asks for a link comes to, and where the link is then.
pub(crate) fn comes_of_it(ways: &Ways, reader: Option<u64>) -> String {
    let asked = ways.voters.are_asked(reader);
    format!("{asked} {}", once_approved(ways))
}

/// Where whoever asked for a link gets it, and what brings them back to it.
fn once_approved(ways: &Ways) -> &'static str {
    match ways.tells {
        true => say!(a_notice_leads_here),
        false => say!(once_approved_copy_it_here),
    }
}

/// The same of a press that asks for an open link to be ended.
pub(crate) fn ends_later(ways: &Ways, reader: Option<u64>) -> String {
    let asked = ways.voters.are_asked(reader);
    format!("{asked} {}", say!(link_stays_open_until_then))
}

/// Every ask about the links that still matters: none for a link whose time went by, and what was
/// declined only while nothing came after it.
pub(crate) fn asks<'a>(links: &'a OpenLinks, ways: &'a Ways) -> Vec<(Asks<'a>, &'a Vote)> {
    let is_ahead = |asks: &Asks| match asks {
        Asks::Opens { until } => *until > ways.now,
        Asks::Ends(_) => true,
    };
    let mut each = links.asked(&ways.votes.votes);
    each.retain(|(asks, _)| is_ahead(asks));
    let is_first = !links.has_an_open_one() && !waits_for_a_link(&each);
    let declined = links.asked(&ways.votes.declined).into_iter();
    each.extend(declined.filter(|(asks, _)| match asks {
        Asks::Opens { .. } => is_first && is_ahead(asks),
        Asks::Ends(_) => true,
    }));
    each
}

/// Whether one of `asks` may still open a link.
pub(crate) fn waits_for_a_link(asks: &[(Asks, &Vote)]) -> bool {
    let opens =
        |(asks, vote): &(Asks, &Vote)| matches!(asks, Asks::Opens { .. }) && !vote.was_declined();
    asks.iter().any(opens)
}

pub(crate) fn stands(on: Drawn, (asks, vote): (Asks, &Vote), ways: &Ways) -> Div {
    let shown = on.shown;
    let request = vote.request.as_ref();
    let is_hers = request.is_some_and(|request| Some(request.by.account) == shown.reader);
    let (people, title) = answers(vote, shown.reader);
    let asked = asked_for(&asks, request, shown.reader, ways.now);
    let needed = ways.votes.needed;
    let under = match needed > 1 {
        true => {
            let agreed = vote_view::ui::agreed(vote.voters.len(), needed);
            format!("{agreed}. {asked}")
        }
        false => asked,
    };
    let comes = is_hers.then(|| comes_to(&asks, vote, ways));
    div()
        .flex()
        .flex_col()
        .gap(space::MD)
        .child(row(on, people, title, under))
        .children(comes.map(|comes| design::quiet(comes, shown.theme)))
        .children(vote_view::ui::approves(vote, shown))
        .children(vote_view::ui::unasked(vote, shown))
}

/// Whose answers say how a vote stands, and how it does.
fn answers(vote: &Vote, reader: Option<u64>) -> (&[Person], String) {
    let Some(request) = &vote.request else {
        return (&[], say!(waiting_for_approval).to_owned());
    };
    if vote.was_declined() {
        let people = request.declined.as_slice();
        let title = match is_the_reader(people, reader) {
            true => say!(you_declined_it).to_owned(),
            false => say!(names_declined_it, names = named(people, reader)),
        };
        return (people, title);
    }
    let people = request.waits_on.as_slice();
    let title = match (vote.waits_on(reader), people) {
        (true, _) => say!(waiting_for_you_to_approve).to_owned(),
        (false, []) => say!(waiting_for_approval).to_owned(),
        (false, people) => say!(waiting_for_names_to_approve, names = named(people, reader)),
    };
    (people, title)
}

pub(crate) fn asked_for(
    asks: &Asks,
    request: Option<&Request>,
    reader: Option<u64>,
    now: u64,
) -> String {
    let by = request.map(|request| &request.by);
    let is_hers = by.is_some_and(|by| Some(by.account) == reader);
    match (asks, by) {
        (Asks::Opens { until }, None) => say!(opens_link_until, day = day(*until, now)),
        (Asks::Opens { until }, Some(_)) if is_hers => {
            say!(you_asked_for_link_until, day = day(*until, now))
        }
        (Asks::Opens { until }, Some(by)) => {
            say!(
                name_asked_for_link_until,
                name = by.name,
                day = day(*until, now)
            )
        }
        (Asks::Ends(_), None) => say!(ends_link).to_owned(),
        (Asks::Ends(_), Some(_)) if is_hers => say!(you_asked_to_end_link).to_owned(),
        (Asks::Ends(_), Some(by)) => say!(name_asked_to_end_link, name = by.name),
    }
}

/// What whoever asked does next.
fn comes_to(asks: &Asks, vote: &Vote, ways: &Ways) -> &'static str {
    match (asks, vote.was_declined()) {
        (Asks::Opens { .. }, false) => once_approved(ways),
        (Asks::Opens { .. }, true) => say!(nothing_opened_ask_again),
        (Asks::Ends(_), false) => say!(link_stays_open_until_then),
        (Asks::Ends(_), true) => say!(link_stays_open_ask_again),
    }
}
