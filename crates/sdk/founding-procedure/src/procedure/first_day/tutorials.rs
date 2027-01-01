//! The tutorials, in the order a founder reads them: one page for each thing to do, every one of them read,
//! pressed and tried on the network it stands in. What a program is and how it is used is its own manual's;
//! these say what a person does first, and what they allow by it.

use pages_contract::PageId;
use profile_trait::Publisher;
use serde_json::json;

use super::pictures;
use super::screen::{asked, fence, metric, read};
use super::switches::Switches;
use super::{Day, LIST, Links, Page};

const IDENTITY: &str = identity_contract::PROGRAM;

pub const FIRST_TASK: PageId = LIST + 1;
const TRACK_TASKS: PageId = LIST + 2;
pub const LETTING_AGENTS_WORK: PageId = LIST + 3;
pub const PEOPLE: PageId = LIST + 4;
const MORE_AGENTS: PageId = LIST + 5;
pub const TALKING: PageId = LIST + 6;
pub const UPDATES: PageId = LIST + 7;
const OTHER_PROVIDERS: PageId = LIST + 8;

pub fn pages(day: Day<'_>, links: &Links, switches: Option<&Switches<'_>>) -> [Page; 8] {
    [
        your_first_task(day, links),
        track_tasks(day, links),
        letting_agents_work(day, links),
        add_people(day, links),
        add_and_manage_agents(day, links),
        talking_to_another(day, links, switches),
        automatic_updates(day, links, switches),
        other_providers(day, links),
    ]
}

fn page(number: PageId, title: &str, parts: impl AsRef<[String]>) -> Page {
    Page {
        number,
        title: title.to_owned(),
        text: parts.as_ref().join("\n\n"),
    }
}

/// A link alone on its line, which the page shows as the thing it leads to.
fn alone(link: &str) -> String {
    format!("<{link}>")
}

fn your_first_task(day: Day<'_>, links: &Links) -> Page {
    let Day { network, .. } = day;
    let set_up = say!(set_up, network);
    page(
        FIRST_TASK,
        say!(your_first_task),
        [
            say!(first_task_intro, network),
            say!(
                takes_an_account_and_a_team,
                title = set_up,
                list = links.list
            ),
            say!(ask_chief_for_all_of_it).to_owned(),
            say!(start_a_channel, network),
            say!(put_your_notes_on_a_page).to_owned(),
            say!(give_chief_the_task).to_owned(),
        ],
    )
}

fn track_tasks(day: Day<'_>, links: &Links) -> Page {
    let Day { network, .. } = day;
    let first = say!(your_first_task);
    page(
        TRACK_TASKS,
        say!(track_tasks),
        [
            say!(track_tasks_intro, title = first, page = links.first_task),
            say!(ask_how_it_is_going).to_owned(),
            say!(find_the_task).to_owned(),
            pictures::TASK.shown(say!(picture_of_the_task)),
            say!(a_finished_task, network),
            say!(when_chief_needs_a_decision).to_owned(),
            pictures::REPLIES.shown(say!(picture_of_the_replies)),
            say!(a_question_in_now).to_owned(),
            pictures::NOW.shown(say!(picture_of_now)),
            say!(a_question_in_tasks).to_owned(),
            pictures::WAITING.shown(say!(picture_of_a_waiting_task)),
            say!(answer_the_question).to_owned(),
            say!(keep_the_page_with_the_conversation).to_owned(),
            say!(organize_several_channels, network),
        ],
    )
}

fn letting_agents_work(day: Day<'_>, links: &Links) -> Page {
    let Day { network, .. } = day;
    page(
        LETTING_AGENTS_WORK,
        say!(letting_agents_work),
        [
            say!(letting_agents_intro).to_owned(),
            say!(use_your_own_computer, network),
            say!(run_builds_and_tests, network),
            say!(check_who_has_access, network, nodes = links.nodes),
        ],
    )
}

fn add_people(day: Day<'_>, links: &Links) -> Page {
    let Day { network, .. } = day;
    let here = json!({ "count": { "sort": "person" } });
    let queries = json!({ "/people": asked(IDENTITY, here, "/count") });
    let people = metric(&say!(people_right_now, network), read("/people"));
    let download = Publisher::unless_named().download();
    let message = say!(message_for_them, network, download);
    let mut parts = vec![
        say!(add_people_intro, network),
        fence(queries, vec![people]),
        say!(how_to_invite, network),
        say!(what_to_tell_them).to_owned(),
        as_is!("```\n{}\n```", message),
        say!(sent_to_the_wrong_person, network),
        say!(when_they_arrive, network, page = links.letting_agents_work),
    ];
    if day.opens_from_anywhere {
        parts.push(say!(how_teammates_connect, network));
    }
    page(PEOPLE, say!(add_people), parts)
}

fn add_and_manage_agents(day: Day<'_>, links: &Links) -> Page {
    let Day { network, .. } = day;
    let (first, agents) = (say!(your_first_task), &links.agents);
    page(
        MORE_AGENTS,
        say!(add_and_manage_agents),
        [
            say!(
                add_an_agent,
                network,
                agents,
                title = first,
                page = links.first_task
            ),
            say!(what_else_to_ask_of_an_agent, network),
            say!(what_an_agent_remembers).to_owned(),
            say!(which_conversations_to_keep, agents),
        ],
    )
}

fn talking_to_another(day: Day<'_>, links: &Links, switches: Option<&Switches<'_>>) -> Page {
    let Day { network, .. } = day;
    let (updates, crosspond) = (say!(automatic_updates), &links.crosspond);
    let mut parts = vec![
        say!(talking_intro, network),
        say!(connecting_shares, title = updates, page = links.updates),
    ];
    if day.runs_push {
        parts.push(say!(notifications_through_a_connection).to_owned());
    }
    parts.push(say!(a_connection_does_not, network));
    if let Some(switches) = switches {
        parts.extend([
            say!(ask_who_makes_your_apps, linked = switches.linked()),
            alone(&switches.chat),
            say!(chat_when_on).to_owned(),
            say!(chat_when_off).to_owned(),
        ]);
    }
    parts.extend([
        say!(connect_to_another, network, crosspond),
        say!(copy_code, crosspond),
        say!(end_a_connection, crosspond),
    ]);
    if let Some(switches) = switches {
        parts.push(say!(end_the_first_one, linked = switches.linked()));
    }
    page(TALKING, say!(talking_to_another), parts)
}

fn automatic_updates(day: Day<'_>, links: &Links, switches: Option<&Switches<'_>>) -> Page {
    let Day { network, .. } = day;
    let in_software = |words: String| day.runs_updates.then_some(words);
    let (title, talking) = (say!(talking_to_another), &links.talking);
    let parts = match switches {
        Some(switches) => {
            let linked = switches.linked();
            vec![
                Some(say!(updates_come_from, network, linked)),
                in_software(say!(updates_until_then, network)),
                Some(alone(&switches.updates)),
                Some(say!(updates_bring_nothing_else, network, linked)),
                Some(say!(did_the_update_arrive, network, linked)),
                in_software(say!(updates_that_still_wait).to_owned()),
                in_software(say!(updates_to_review_first, network, linked)),
                Some(say!(updates_when_off, linked, title, page = talking)),
            ]
        }
        None => vec![
            Some(say!(updates_from_nobody).to_owned()),
            in_software(say!(updates_until_then, network)),
            Some(say!(
                updates_from_one_you_connect,
                network,
                title,
                page = talking
            )),
        ],
    };
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    page(UPDATES, say!(automatic_updates), parts)
}

fn other_providers(day: Day<'_>, links: &Links) -> Page {
    let Day { network, .. } = day;
    let mut parts = vec![
        say!(other_providers_intro, network),
        say!(connect_a_provider, network, accounts = links.models),
    ];
    if let Some(software) = &links.software {
        parts.push(say!(a_provider_not_listed, software));
    }
    parts.extend([
        say!(give_it_a_sign_in_or_a_key, network),
        say!(try_it_in_one_conversation).to_owned(),
        say!(use_it_for_new_conversations, agents = links.agents),
    ]);
    page(OTHER_PROVIDERS, say!(other_providers), parts)
}
