//! How a task, an account and a time are said on screen, the route that opens a task and the task a
//! link names.
use conversations_contract::document::{self, Mentions};
use conversations_contract::parse_message;
use view::App;
use view::accounts::Principal;
use view::design;
use view::faces::Faces;

use crate::Word;

const A_DAY: u64 = 86_400_000;

pub(crate) fn who(faces: &Faces, account: Option<u64>) -> String {
    let named = |number| faces.names().member(&Principal::Account(number));
    account.map_or_else(|| say!(no_one).to_owned(), named)
}

pub(crate) fn on_one_line(faces: &Faces, written: &str) -> String {
    document::one_line(&parse_message(written), faces.names())
}

pub(crate) fn whole(faces: &Faces, written: &str) -> Vec<markdown::Block> {
    document::read(&parse_message(written), faces.names(), Mentions::NameOnly)
}

pub(crate) fn ago(now: u64, then: u64) -> String {
    match now.saturating_sub(then) {
        0..60_000 => say!(now).to_owned(),
        _ => design::ago(now, then),
    }
}

pub(crate) fn long_ago(now: u64, then: u64) -> String {
    let minutes = now.saturating_sub(then) / 60_000;
    match minutes {
        0 => say!(just_now).to_owned(),
        _ => design::ago_in_words(now, then),
    }
}

/// `when` at the chain's time, which the part that asks hears.
pub(crate) fn when_at(time: u64, app: &App) -> String {
    let said = app.timed(move |now| when(now, time));
    said.unwrap_or_else(|| when(time, time))
}

fn when(now: u64, time: u64) -> String {
    let day = |time| design::local(time) / A_DAY;
    let clock = design::clock(time);
    match day(now).saturating_sub(day(time)) {
        0 => clock,
        1 => say!(yesterday_clock, clock),
        _ => format!("{} {clock}", design::day(time)),
    }
}

pub fn task_title(id: u32, title: &str) -> String {
    format!("T-{id} · {title}")
}

pub fn tab_title(status: Word, id: u32, title: &str) -> String {
    format!("{} {}", mark(status), task_title(id, title))
}

fn mark(status: Word) -> &'static str {
    match status {
        Word::Todo => "📝",
        Word::Active => "🛠️",
        Word::Waiting => "⏳",
        Word::Done => "🚢",
        Word::Cancelled => "🚫",
    }
}

pub fn landing_of(route: &str) -> Option<(u32, Option<u64>)> {
    let taken =
        view::wire::manifest::Taken::of_taken(route.trim_matches('/'), ::task_contract::TASK)?;
    Some((taken.id.parse().ok()?, taken.seq))
}

pub fn route_of(route: &str) -> Option<u32> {
    landing_of(route).map(|(task, _)| task)
}

pub(crate) fn change_named(link: &str) -> Option<String> {
    let link = ducklink::Link::parse(link).ok()?;
    let is_forges = link.program.rsplit('/').next() == Some("forge");
    let (repo, number) = forge_contract::change_link(&link.tail)?;
    is_forges.then(|| format!("{repo} #{number}"))
}

/// One visit to a task, as its place in the window's history names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Visit {
    pub(crate) task: u32,
    pub(crate) number: u64,
}

impl Visit {
    pub(crate) fn place(self) -> Vec<u8> {
        format!("{} {}", self.task, self.number).into_bytes()
    }

    pub(crate) fn at(place: &[u8]) -> Option<Self> {
        let place = std::str::from_utf8(place).ok()?;
        let named_before_numbers = (place, "0");
        let (task, number) = place.split_once(' ').unwrap_or(named_before_numbers);
        let (task, number) = (task.parse().ok()?, number.parse().ok()?);
        Some(Self { task, number })
    }
}

pub fn item_of(route: &str) -> String {
    route_of(route).map_or_else(String::new, |task| task.to_string())
}

pub fn on_this_chain(link: &str, chain: &str) -> Option<ducklink::Link> {
    let link = ducklink::Link::parse(link).ok()?;
    let is_here = chain.parse::<ducklink::ChainId>().ok()? == link.chain;
    is_here.then_some(link)
}

pub fn task_linked(link: &str, chain: &str) -> Option<u32> {
    let link = on_this_chain(link, chain)?;
    let [number] = link.tail.as_slice() else {
        return None;
    };
    let names_a_task = link.program == ::task_contract::PROGRAM;
    number.parse().ok().filter(|_| names_a_task)
}

/// The task an address of its own, or of its conversation, names, and the message there.
fn talked_in(link: &str, chain: &str) -> Option<(u32, Option<u64>)> {
    let link = on_this_chain(link, chain)?;
    let tail: Vec<&str> = link.tail.iter().map(String::as_str).collect();
    if link.program == ::task_contract::PROGRAM {
        let task = tail.first()?.parse().ok()?;
        let message = tail.get(1).and_then(|message| message.parse().ok());
        return Some((task, message));
    }
    if link.program != conversations_contract::PROGRAM {
        return None;
    }
    let (at, message) = conversations_contract::link::of(&tail)?;
    let is_a_tasks = at.resource.kind == ::task_contract::TASK
        && at.resource.program == ::task_contract::PROGRAM;
    let task = at.resource.id.parse().ok().filter(|_| is_a_tasks)?;
    Some((task, message))
}

pub(crate) fn is_within_the_task(link: &str, chain: &str, task: u32) -> bool {
    talked_in(link, chain).is_some_and(|(talked_in, _)| talked_in == task)
}

pub(crate) fn message_of_the_task(link: &str, chain: &str, task: u32) -> Option<u64> {
    let (talked_in, message) = talked_in(link, chain)?;
    message.filter(|_| talked_in == task)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_route_to_a_task_names_its_number_as_the_item() {
        for route in ["1169", "/1169/", "1169/620", "task:1169/620"] {
            assert_eq!(item_of(route), "1169", "{route}");
        }
    }

    #[test]
    fn a_route_to_no_task_names_no_item() {
        for route in ["", "tasks", "room:1169/620", "channel-1"] {
            assert_eq!(item_of(route), "", "{route}");
        }
    }

    #[test]
    fn a_time_is_said_by_its_age_and_by_the_clock() {
        const NOON: u64 = 1_798_200_000_000 / A_DAY * A_DAY + A_DAY / 2;
        assert_eq!(ago(NOON, NOON - 59_000), say!(now));
        assert_eq!(ago(NOON, NOON - 120_000), "2m");
        assert_eq!(long_ago(NOON, NOON - 30_000), say!(just_now));
        assert_eq!(long_ago(NOON, NOON - 60_000), "1 minute ago");
        assert_eq!(long_ago(NOON, NOON - 17 * 3_600_000), "17 hours ago");
        assert_eq!(long_ago(NOON, NOON - 3 * A_DAY), "3 days ago");
        assert_eq!(when(NOON, NOON - 60_000), "11:59 AM");
        assert_eq!(when(NOON, NOON - A_DAY), "Yesterday 12:00 PM");
        assert!(when(NOON, NOON - 2 * A_DAY).ends_with(" 12:00 PM"));
    }

    #[test]
    fn a_task_reads_as_its_number_and_title_and_its_route_is_its_number() {
        assert_eq!(task_title(1111, "Op cards"), "T-1111 · Op cards");
        assert_eq!(route_of("1111"), Some(1111));
        assert_eq!(route_of("/1112/"), Some(1112));
        assert_eq!(route_of(""), None);
        assert_eq!(route_of("tasks"), None);
        assert_eq!(route_of("1169/620"), Some(1169));
        assert_eq!(route_of("task:1169/620"), Some(1169));
        assert_eq!(route_of("room:1169/620"), None);
        assert_eq!(landing_of("task:1169/620"), Some((1169, Some(620))));
        assert_eq!(landing_of("1169"), Some((1169, None)));
    }

    #[test]
    fn a_link_to_a_task_of_this_network_alone_names_its_number() {
        let at = "duck://duckpond-725bcad1/@ducktape-industries";
        let here = |tail: &str| task_linked(&format!("{at}/{tail}"), "duckpond-725bcad1");
        assert_eq!(here("task/1624"), Some(1624));
        for elsewhere in ["task/1624/9", "pages/1624", "task/x"] {
            assert_eq!(here(elsewhere), None);
        }
        let task = format!("{at}/task/1624");
        assert_eq!(task_linked(&task, "dachshund-00000000"), None);
        let within =
            |tail: &str| is_within_the_task(&format!("{at}/{tail}"), "duckpond-725bcad1", 1624);
        let talk = "conversations/%40ducktape-industries/task/task/1624";
        for its_own in ["task/1624", "task/1624/9", talk, &format!("{talk}/9")] {
            assert!(within(its_own), "{its_own}");
        }
        let anothers = talk.replace("1624", "1625");
        let a_pages = talk.replace("task/task", "pages/page");
        for other in ["task/1625", "pages/1624", &anothers, &a_pages] {
            assert!(!within(other), "{other}");
        }
    }

    #[test]
    fn a_change_is_called_by_its_repository_and_number_and_nothing_else_is() {
        let at = "duck://duckpond-725bcad1/@ducktape-industries";
        let named = |tail: &str| change_named(&format!("{at}/{tail}"));
        assert_eq!(
            named("forge/programs/change/2783").as_deref(),
            Some("programs #2783")
        );
        for other in ["forge/programs", "task/2783", "chat/qa/9"] {
            assert_eq!(named(other), None, "{other}");
        }
    }

    #[test]
    fn tasks_takes_its_task_conversations() {
        let taken = view::wire::manifest::taken_type(task::PROGRAM, task::TASK);
        assert_eq!(<crate::Tasks as view::View>::TAKES, [taken.as_str()]);
    }

    #[test]
    fn a_tab_title_leads_with_its_status() {
        assert_eq!(
            tab_title(Word::Active, 1111, "Op cards"),
            "🛠️ T-1111 · Op cards"
        );
        assert_eq!(
            tab_title(Word::Done, 1105, "Design boards"),
            "🚢 T-1105 · Design boards"
        );
        assert_eq!(tab_title(Word::Todo, 1, "a"), "📝 T-1 · a");
        assert_eq!(tab_title(Word::Waiting, 1, "a"), "⏳ T-1 · a");
        assert_eq!(tab_title(Word::Cancelled, 1, "a"), "🚫 T-1 · a");
    }
}
