//! The tutorials: one page for each thing to do, every one of them read, pressed and tried on the
//! network it stands in, and the two tasks the last one gives. What a program is and how it is used
//! is its own manual's; these say what a person does first, and what they allow by it.

use pages_contract::PageId;
use profile_trait::Publisher;
use serde_json::json;

use super::screen::{
    Press, Whether, asked, button, column, fence, link, metric, quiet, read, table, text, when,
};
use super::switches::Switches;
use super::{APPROVALS, CHAT, CONVERSATIONS, Day, LIST, Links, Page, Phone, TASK};

const IDENTITY: &str = identity_contract::PROGRAM;

const ASK: PageId = LIST + 1;
pub const APPROVE: PageId = LIST + 2;
pub const UPDATES: PageId = LIST + 3;
pub const CONNECTING: PageId = LIST + 4;
pub const PEOPLE: PageId = LIST + 5;
const COMPUTERS: PageId = LIST + 6;
pub const LETTING_AGENTS_WORK: PageId = LIST + 7;
pub const TASKS: PageId = LIST + 8;
pub const PHONE: PageId = LIST + 9;

pub struct Task {
    pub title: String,
    pub now: String,
    pub brief: String,
}

/// Neither names anybody, so nobody is told of one and no agent starts on it.
pub fn tasks(day: Day<'_>) -> [Task; 2] {
    let Day { network, name, .. } = day;
    [
        Task {
            title: say!(write_a_welcome).to_owned(),
            now: say!(write_a_welcome_now).to_owned(),
            brief: say!(write_a_welcome_brief, network, founder = name),
        },
        Task {
            title: say!(choose_your_picture).to_owned(),
            now: say!(choose_your_picture_now).to_owned(),
            brief: say!(choose_your_picture_brief).to_owned(),
        },
    ]
}

pub fn pages(day: Day<'_>, links: &Links, switches: Option<&Switches<'_>>) -> Vec<Page> {
    let phone = switches.zip(links.phone.as_ref());
    let phone = phone.map(|(switches, phone)| phone_notifications(day, links, switches, phone));
    let first = [ask_an_agent(day, links), approve_a_request(day, links)];
    let rest = [
        receiving_updates(day, links, switches),
        connecting(day, links, switches),
        add_people(day, links),
        computers(day, links),
        letting_agents_work(day, links),
        try_two_tasks(day, links),
    ];
    first.into_iter().chain(phone).chain(rest).collect()
}

fn page(number: PageId, title: &str, parts: impl AsRef<[String]>) -> Page {
    Page {
        number,
        title: title.to_owned(),
        text: parts.as_ref().join("\n\n"),
    }
}

fn takes_agents(day: Day<'_>, links: &Links) -> String {
    let title = say!(set_up, network = day.network);
    say!(takes_an_account_and_a_team, title, list = links.list)
}

/// A button that posts `words` in the first room, in the name of whoever presses it, and says so once
/// they stand there: they are posted once, whoever presses again.
fn posting(links: &Links, label: &str, words: &str, message_id: &str) -> String {
    let room = json!({ "program": CHAT, "kind": "room", "id": super::super::team::room() });
    let post = json!({ "post_text": {
        "at": { "resource": room, "anchor": [] },
        "message_id": message_id,
        "text": words,
    }});
    let press = button(Press {
        label,
        variant: "primary",
        program: CONVERSATIONS,
        op: post,
        title: say!(post_in_founders),
        message: words,
    });
    let posted = json!({ "message_by_id": { "message_id": message_id } });
    let queries = json!({ "/posted": asked(CONVERSATIONS, posted, "/message") });
    let stands = Whether::answered("/posted").so;
    let parts = vec![
        press,
        when(stands, text(say!(the_message_is_there))),
        link(say!(open_founders), &links.room),
    ];
    fence(queries, vec![column("sm", parts)])
}

fn ask_an_agent(day: Day<'_>, links: &Links) -> Page {
    let question = posting(
        links,
        say!(ask_what_you_can_do),
        say!(what_can_you_do),
        "first-day-question",
    );
    let under_way = json!({ "newest_in_status": { "status": "active", "page": {} } });
    let mut under_way = asked(TASK, under_way, "/tasks/items");
    under_way["each"] = json!([{ "$item": "title" }, { "$item": "now" }]);
    let some = Whether::holds_any("/tasks");
    let columns = [say!(task), say!(where_it_stands)];
    let shown = vec![
        when(some.so, table(&columns, "/tasks")),
        when(some.not, quiet(say!(nothing_is_under_way))),
    ];
    page(
        ASK,
        say!(ask_an_agent),
        [
            say!(ask_an_agent_intro).to_owned(),
            takes_agents(day, links),
            say!(write_what_you_want).to_owned(),
            say!(ask_for_one_of_these).to_owned(),
            say!(this_button_asks).to_owned(),
            question,
            say!(what_takes_longer, network = day.network),
            say!(under_way_now).to_owned(),
            fence(json!({ "/tasks": under_way }), shown),
        ],
    )
}

fn approve_a_request(day: Day<'_>, links: &Links) -> Page {
    let Day { founder, .. } = day;
    let status = say!(setting_things_up);
    let sets = identity_contract::Op::SetStatus {
        account: founder,
        text: Some(status.to_owned()),
    };
    let why = [
        say!(status_request, status),
        say!(status_if_approved, network = day.network),
        say!(status_if_declined).to_owned(),
        say!(status_taken_back).to_owned(),
    ];
    let asks = json!({ "ask_from": {
        "target": { "op": {
            "program": IDENTITY,
            "payload": abi::hex(&abi::encode(&sets)),
        }},
        "why": why.join("\n"),
        "signers": [founder],
        "from": links.approving,
    }});
    let sending = button(Press {
        label: say!(send_me_the_request),
        variant: "primary",
        program: APPROVALS,
        op: asks,
        title: say!(send_yourself_the_request),
        message: say!(sending_changes_nothing),
    });
    let queries = json!({
        "/status": asked(IDENTITY, json!({ "status": { "account": founder } }), "/status"),
    });
    let set = Whether::there("/status/text");
    let now = column(
        "sm",
        vec![
            quiet(say!(your_status_now)),
            when(set.so, text(read("/status/text"))),
            when(set.not, text(say!(no_status_yet))),
        ],
    );
    page(
        APPROVE,
        say!(approve_a_request),
        [
            say!(approve_intro).to_owned(),
            say!(what_a_request_says).to_owned(),
            say!(try_a_small_request, status),
            say!(request_steps, network = day.network, status),
            fence(queries, vec![sending, now]),
            say!(clearing_the_status, profile = links.profile),
        ],
    )
}

fn phone_notifications(
    day: Day<'_>,
    links: &Links,
    switches: &Switches<'_>,
    phone: &Phone,
) -> Page {
    let (network, linked) = (day.network, switches.linked());
    let set_up = say!(set_up, network);
    page(
        PHONE,
        say!(phone_notifications),
        [
            say!(phone_notifications_intro).to_owned(),
            say!(phone_notifications_for_everyone, network, linked),
            switches.phone_notices(&phone.request),
            say!(
                allow_them_on_your_phone,
                network,
                title = set_up,
                list = links.list
            ),
            say!(try_a_phone_notification).to_owned(),
            say!(what_reaches_a_phone).to_owned(),
            say!(when_a_phone_stays_quiet, network),
        ],
    )
}

fn receiving_updates(day: Day<'_>, links: &Links, switches: Option<&Switches<'_>>) -> Page {
    let Day { network, .. } = day;
    let in_software = |words: String| day.runs_updates.then_some(words);
    let (title, connecting) = (say!(connecting), &links.connecting);
    let parts = match switches {
        Some(switches) => {
            let linked = switches.linked();
            vec![
                Some(say!(updates_come_from, network, linked)),
                in_software(say!(updates_until_then, network)),
                Some(say!(updates_take_trust, network, linked)),
                Some(switches.updates()),
                Some(say!(how_updates_stand, network, linked)),
                in_software(say!(updates_that_still_wait).to_owned()),
                Some(say!(updates_bring_nothing_else, network, linked)),
                in_software(say!(updates_to_review_first, network, linked)),
                Some(say!(
                    updates_when_off,
                    network,
                    linked,
                    title,
                    page = connecting
                )),
            ]
        }
        None => vec![
            Some(say!(updates_from_nobody).to_owned()),
            in_software(say!(updates_until_then, network)),
            Some(say!(
                updates_from_one_you_connect,
                network,
                title,
                page = connecting
            )),
        ],
    };
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    page(UPDATES, say!(receiving_updates), parts)
}

fn connecting(day: Day<'_>, links: &Links, switches: Option<&Switches<'_>>) -> Page {
    let Day { network, .. } = day;
    let updates = say!(receiving_updates);
    let mut parts = vec![
        say!(connecting_intro).to_owned(),
        say!(connecting_shares, title = updates, page = links.updates),
    ];
    if let Some((switches, phone)) = switches.zip(links.phone.as_ref()) {
        let (linked, title) = (switches.linked(), say!(phone_notifications));
        let page = &phone.page;
        parts.push(say!(phone_notices_come_through, linked, title, page));
    }
    if let Some(switches) = switches {
        parts.extend([
            say!(ask_who_makes_your_apps, linked = switches.linked()),
            switches.chat(),
            say!(chat_when_on, linked = switches.linked()),
            say!(chat_when_off).to_owned(),
        ]);
    }
    parts.push(say!(copy_code).to_owned());
    parts.push(say!(connect_to_another, network));
    parts.push(say!(end_a_connection).to_owned());
    if let Some(switches) = switches {
        parts.push(say!(end_the_first_one, linked = switches.linked()));
        parts.push(switches.end());
    }
    page(CONNECTING, say!(connecting), parts)
}

fn add_people(day: Day<'_>, links: &Links) -> Page {
    let Day { network, .. } = day;
    let here = json!({ "count": { "sort": "person" } });
    let queries = json!({ "/people": asked(IDENTITY, here, "/count") });
    let people = metric(&say!(people_right_now, network), read("/people"));
    let download = Publisher::unless_named().download();
    let message = say!(message_for_them, network, download);
    page(
        PEOPLE,
        say!(add_people),
        [
            fence(queries, vec![people]),
            say!(how_to_invite, network),
            say!(what_to_tell_them).to_owned(),
            as_is!("```text\n{}\n```", message),
            say!(sent_to_the_wrong_person).to_owned(),
            say!(when_they_arrive, network, page = links.letting_agents_work),
        ],
    )
}

fn computers(day: Day<'_>, links: &Links) -> Page {
    let Day { network, .. } = day;
    let nodes = &links.nodes;
    let allowing = say!(letting_agents_work);
    page(
        COMPUTERS,
        say!(computers),
        [
            say!(computers_keep_it, network),
            say!(see_whats_running, network),
            say!(keep_a_second_copy, network),
            say!(who_can_use_a_computer, network, nodes),
            say!(
                does_an_agent_need_it,
                title = allowing,
                page = links.letting_agents_work
            ),
            say!(how_to_add_a_computer, network, nodes),
        ],
    )
}

fn letting_agents_work(day: Day<'_>, links: &Links) -> Page {
    let Day { network, .. } = day;
    let nodes = &links.nodes;
    let asking = posting(
        links,
        say!(ask_how_much_space),
        say!(how_much_space),
        "first-day-computer",
    );
    page(
        LETTING_AGENTS_WORK,
        say!(letting_agents_work),
        [
            say!(letting_agents_intro).to_owned(),
            say!(what_you_allow, network),
            say!(choose_an_agent, network, nodes),
            say!(check_the_free_space).to_owned(),
            asking,
            say!(open_a_folder).to_owned(),
            say!(turn_workspace_off).to_owned(),
        ],
    )
}

fn try_two_tasks(day: Day<'_>, links: &Links) -> Page {
    let Day { network, .. } = day;
    let card = |link: &str| format!("<{link}>");
    page(
        TASKS,
        say!(try_two_tasks),
        [
            say!(what_a_task_is, network),
            say!(first_task, network, task = say!(write_a_welcome)),
            card(&links.welcome),
            say!(second_task, task = say!(choose_your_picture)),
            card(&links.picture),
        ],
    )
}
