//! What the feeds view says of a feed, of what came of one and of a thing outside, beside the sentences of its
//! `pack/`.
use feeds_contract::{Feed, Headline, LinkedAt, REMOVED, Stands, Thing, Why, behind_from};
use view::design;

use crate::when;

/// How a feed is read, and whether that is something to mend.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Said {
    pub(crate) said: String,
    pub(crate) is_bad: bool,
}

pub(crate) fn quiet(said: String) -> Said {
    Said {
        said,
        is_bad: false,
    }
}

fn bad(said: String) -> Said {
    Said { said, is_bad: true }
}

pub(crate) fn account(number: u64, name: Option<&str>) -> String {
    name.map_or_else(|| say!(account_number, number), str::to_owned)
}

pub(crate) fn refused_of(what: &str, why: &str) -> String {
    format!("{what}: {why}")
}

/// Whether it is looked at no more until somebody changes it.
pub(crate) fn is_given_up(feed: &Feed) -> bool {
    feed.next.is_none() && feed.trouble.is_some()
}

/// Since when whoever follows it is to hand in its first page.
pub(crate) fn waits_for_its_page(feed: &Feed) -> Option<u64> {
    let handed_in = feed.handed_in.0?;
    handed_in.last.is_none().then_some(handed_in.since)
}

pub(crate) fn stands(feed: &Feed, now: u64) -> Said {
    let is_behind = |since: u64| now >= behind_from(since, feed.every);
    if let Some(since) = waits_for_its_page(feed) {
        return match is_behind(since) {
            true => bad(say!(
                nothing_handed_in_since,
                when = design::moment(since, now)
            )),
            false => quiet(say!(waits_to_be_handed_in).to_owned()),
        };
    }
    let handed_in = feed.handed_in.0.and_then(|handed_in| handed_in.last);
    let read = feed.read.or(handed_in);
    let when = read.map(|read| design::moment(read, now));
    match when {
        Some(when) if is_given_up(feed) => bad(say!(stopped_last_read, when)),
        None if is_given_up(feed) => bad(say!(stopped_never_read).to_owned()),
        Some(when) if read.is_some_and(is_behind) => bad(say!(not_read_since, when)),
        _ if feed.sample.0 => quiet(say!(waits_to_be_checked).to_owned()),
        None => quiet(say!(being_read_first_time).to_owned()),
        Some(when) => quiet(say!(every_and_read, every = every(feed.every), when)),
    }
}

fn every(minutes: u32) -> String {
    const HOUR: u32 = 60;
    const DAY: u32 = 24 * HOUR;
    match minutes {
        minutes if minutes.is_multiple_of(DAY) => say!(every_days, days = minutes / DAY),
        minutes if minutes.is_multiple_of(HOUR) => say!(every_hours, hours = minutes / HOUR),
        minutes => say!(every_minutes, minutes),
    }
}

/// What is offered to look every so many minutes.
pub(crate) fn offered(minutes: u32) -> &'static str {
    match minutes {
        10 => say!(ten_minutes),
        60 => say!(one_hour),
        240 => say!(four_hours),
        _ => say!(one_day),
    }
}

/// Why the last look came to nothing, and that nothing more is done about it.
pub(crate) fn trouble(feed: &Feed, now: u64) -> Option<String> {
    let why = came_to_nothing(&feed.trouble.as_ref()?.why, now);
    Some(match is_given_up(feed) {
        true => format!("{why} {}", say!(looked_at_no_more)),
        false => why,
    })
}

fn came_to_nothing(why: &Why, now: u64) -> String {
    match why {
        Why::Unfetched { said } => say!(no_answer_came, why = design::clause(said)),
        Why::Status { status } => say!(server_answered, status = status.to_string()),
        Why::AskedToWait { until } => {
            say!(server_asked_to_wait, when = design::moment(*until, now))
        }
        Why::NoFeed { said } => say!(what_came_is_no_feed, why = design::clause(said)),
        Why::TooLong => say!(page_is_too_long).to_owned(),
        Why::Unanswered => say!(no_answer_before_next_look).to_owned(),
        Why::BrokeOff { said } => say!(reading_broke_off, why = design::clause(said)),
    }
}

/// That more may have come than was read, which is no fault of the feed's.
pub(crate) fn overflowed(feed: &Feed, now: u64) -> Option<String> {
    let when = design::moment(feed.overflowed?, now);
    Some(say!(more_may_have_come, when))
}

/// Whom to ask about it: whoever follows it, and in whose word one trusts where they hand its page in.
pub(crate) fn followed_by(feed: &Feed, who: &str, now: u64) -> String {
    let when = design::moment(feed.followed, now);
    match feed.handed_in.0.is_some() {
        true => say!(handed_in_by, who, when),
        false => say!(followed_by, who, when),
    }
}

/// Who wrote an entry, and when, by its author where the page says so.
pub(crate) fn from_whom(head: &Headline, now: u64) -> Said {
    let when = design::moment(head.written.unwrap_or(head.came), now);
    quiet(match head.author.as_str() {
        "" => when,
        author => format!("{author}, {when}"),
    })
}

/// What its source calls how it stands. Where that is no word, only that it is over is told.
fn state(stands: &Stands) -> Option<String> {
    match stands.state.as_str() {
        REMOVED => Some(say!(taken_away).to_owned()),
        "" | "true" | "false" => stands.over.then(|| say!(it_is_over).to_owned()),
        said => Some(said.to_owned()),
    }
}

fn changed(stands: &Stands, now: u64) -> Option<String> {
    let when = design::moment(stands.moved?, now);
    Some(say!(changed_at, when))
}

fn in_a_line(parts: impl IntoIterator<Item = Option<String>>) -> Option<String> {
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

pub(crate) fn how_it_stands(head: &Headline, now: u64) -> Option<String> {
    let stands = head.stands.0.as_ref()?;
    in_a_line([state(stands), changed(stands, now)])
}

/// Where a thing outside is, who brought it here and when: `Figma, Kiri added it 28 Dec 2026 9:14 AM`.
pub(crate) fn brought_in(thing: &Thing, who: &str, now: u64) -> String {
    let when = design::moment(thing.since, now);
    say!(brought_in_by, site = &thing.site, who, when)
}

/// What the button says that opens a thing where it is: in a service that has a name, on any other site.
pub(crate) fn open_at(site: &str) -> String {
    match site.contains('.') {
        true => say!(open_on_host, host = site),
        false => say!(open_in_site, site),
    }
}

/// Whether feeds reads how it stands at its service, so that it can be asked to look again.
pub(crate) fn is_read_where_it_is(thing: &Thing) -> bool {
    thing.read.is_some() || thing.next.is_some() || thing.trouble.is_some()
}

/// What is known of how a thing stands, a line each: how, until when, in the word of `who` where an account
/// said it, and what is in the way of reading it.
pub(crate) fn of_a_thing(thing: &Thing, who: &str, now: u64) -> Vec<Said> {
    let stands = thing.stands.as_ref();
    let how = stands.and_then(|stands| in_a_line([state(stands), changed(stands, now)]));
    let due = stands.and_then(|stands| stands.at.as_ref());
    let due = due.map(|at| say!(due_at, when = when::takes_place(at, now)));
    let called = thing.called.as_ref().filter(|_| thing.read.is_none());
    let whose = called.map(|called| {
        let when = design::moment(called.at, now);
        say!(in_the_word_of, who, when)
    });
    let trouble = thing.trouble.as_ref().map(|trouble| match trouble.why {
        Why::Status { status: 404 | 410 } => say!(service_has_no_such_thing, site = &thing.site),
        ref why => came_to_nothing(why, now),
    });
    let said = [how, due, whose].into_iter().flatten().map(quiet);
    said.chain(trouble.map(bad)).collect()
}

/// Who linked a thing in a place, and when.
pub(crate) fn linked_by(linked: &LinkedAt, who: &str, now: u64) -> String {
    let when = design::moment(linked.when, now);
    say!(linked_by, who, when)
}

/// An entry in a line: how it stands, and when it takes place, or else whose words it is and since when.
pub(crate) fn of_an_entry(head: &Headline, now: u64) -> Said {
    let stands = head.stands.0.as_ref();
    let at = stands.and_then(|stands| stands.at.as_ref());
    let when = at.map_or_else(
        || from_whom(head, now).said,
        |at| when::takes_place(at, now),
    );
    let said = in_a_line([
        stands.and_then(state),
        Some(when),
        stands.and_then(|stands| changed(stands, now)),
    ]);
    quiet(said.unwrap_or_default())
}

/// The site a link of an entry leads to, for one the app opens. A browser takes `\` as `/`.
pub(crate) fn host_of(link: &str) -> Option<&str> {
    let host = link
        .strip_prefix("https://")?
        .split(['/', '\\', '?', '#'])
        .next()?;
    let host = host.rsplit('@').next()?;
    (!host.is_empty()).then_some(host)
}
