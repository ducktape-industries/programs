//! How a task is named on screen, the route that opens one and the task a link names.

use crate::Word;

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
