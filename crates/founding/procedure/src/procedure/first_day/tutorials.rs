//! The tutorials, in the order a founder reads them: one page for each thing to do, every one of them read,
//! pressed and tried on the network it stands in. What a program is and how it is used is its own manual's;
//! these say what a person does first, and what they allow by it.

use pages_contract::PageId;
use profile_trait::Publisher;
use serde_json::json;

use super::pictures;
use super::screen::{asked, fence, metric, read};
use super::switches::{Code, Switches};
use super::{Day, LIST, Links, Page};

const IDENTITY: &str = identity_contract::PROGRAM;

pub const FIRST_TASK: PageId = LIST + 1;
pub const TRACK_TASKS: PageId = LIST + 2;
pub const LETTING_AGENTS_WORK: PageId = LIST + 3;
pub const PEOPLE: PageId = LIST + 4;
const MORE_AGENTS: PageId = LIST + 5;
pub const TALKING: PageId = LIST + 6;
pub const UPDATES: PageId = LIST + 7;
pub const OTHER_PROVIDERS: PageId = LIST + 8;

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

/// One paragraph of those of `said` that hold here.
fn sentences<const N: usize>(said: [Option<String>; N]) -> String {
    said.into_iter().flatten().collect::<Vec<_>>().join(" ")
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
            say!(make_a_channel_and_a_page, network),
            say!(turn_your_notes_into_a_checklist).to_owned(),
            say!(next_find_the_task, page = links.track_tasks),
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
            say!(plan_a_change_together, network),
        ],
    )
}

fn letting_agents_work(day: Day<'_>, links: &Links) -> Page {
    let Day { network, .. } = day;
    page(
        LETTING_AGENTS_WORK,
        say!(letting_agents_work),
        [
            say!(letting_agents_intro, network),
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
        say!(add_people_intro).to_owned(),
        fence(queries, vec![people]),
        say!(how_to_invite, network, page = links.letting_agents_work),
        say!(what_to_tell_them).to_owned(),
        as_is!("```\n{}\n```", message),
        say!(sent_to_the_wrong_person, network),
        say!(when_they_arrive, network),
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
            say!(add_an_agent, agents, title = first, page = links.first_task),
            say!(give_kit_more_context, network, page = links.other_providers),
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
        say!(
            connecting_shares,
            network,
            title = updates,
            page = links.updates
        ),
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
        parts.extend(
            switches
                .code
                .iter()
                .flat_map(|code| its_code(day, switches, code)),
        );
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

fn its_code(day: Day<'_>, switches: &Switches<'_>, code: &Code) -> [String; 4] {
    let (network, linked) = (day.network, switches.linked());
    [
        say!(see_how_your_apps_are_made, network, linked),
        alone(&code.switch),
        say!(code_when_on, linked, copy = code.copy),
        say!(code_when_off).to_owned(),
    ]
}

fn automatic_updates(day: Day<'_>, links: &Links, switches: Option<&Switches<'_>>) -> Page {
    let Day { network, .. } = day;
    let in_software = |words: String| day.runs_updates.then_some(words);
    let (title, talking) = (say!(talking_to_another), &links.talking);
    let ask = Some(say!(ask_whether_updates_are_on).to_owned());
    let software = links.software.as_ref();
    let waits = software.map(|software| say!(see_what_waits_in_software, software));
    let with_ducktape = say!(updates_that_come_with_ducktape, network);
    let starts_off = sentences([Some(say!(updates_start_off).to_owned()), waits]);
    let parts = match switches {
        Some(switches) => {
            let linked = switches.linked();
            vec![
                Some(sentences([
                    Some(say!(updates_come_from, network, linked)),
                    ask,
                ])),
                Some(starts_off),
                Some(say!(let_updates_install, linked)),
                Some(alone(&switches.updates)),
                Some(say!(updates_bring_nothing_else, network, linked)),
                Some(say!(did_the_update_arrive, network, linked)),
                in_software(say!(compare_with_software).to_owned()),
                in_software(sentences([
                    Some(say!(updates_that_still_wait).to_owned()),
                    Some(with_ducktape),
                ])),
                in_software(say!(updates_to_review_first, network, linked)),
                Some(say!(updates_when_off, linked, title, page = talking)),
            ]
        }
        None => vec![
            Some(sentences([Some(say!(updates_from_nobody).to_owned()), ask])),
            Some(starts_off),
            in_software(with_ducktape),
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
    let software = links.software.as_ref();
    let not_listed = software.map(|software| say!(a_provider_not_listed, software));
    let mut parts = vec![
        say!(other_providers_intro).to_owned(),
        sentences([
            Some(say!(connect_a_provider, network, accounts = links.models)),
            not_listed,
        ]),
    ];
    parts.extend([
        say!(give_it_a_sign_in_or_a_key, network),
        say!(try_it_in_one_conversation).to_owned(),
        say!(use_it_for_new_conversations, agents = links.agents),
    ]);
    page(OTHER_PROVIDERS, say!(other_providers), parts)
}
