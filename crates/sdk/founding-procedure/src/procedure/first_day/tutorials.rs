//! The tutorials: one page for each thing to do, every one of them read, pressed and tried on the
//! network it stands in, and the two tasks the last one gives. What a program is and how it is used
//! is its own manual's; these say what a person does first.

use pages_contract::PageId;
use serde_json::{Value, json};

use super::screen::{
    Press, Whether, asked, button, column, fence, link, metrics, quiet, read, table, text, when,
};
use super::{APPROVALS, CHAT, CONVERSATIONS, Day, LIST, Links, Page, TASK};

const IDENTITY: &str = identity_contract::PROGRAM;

const ASK: PageId = LIST + 1;
const LIVE: PageId = LIST + 2;
pub const APPROVE: PageId = LIST + 3;
const ADD: PageId = LIST + 4;
pub const TASKS: PageId = LIST + 5;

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

pub fn pages(day: Day<'_>, links: &Links) -> [Page; 5] {
    [
        ask_an_agent(day, links),
        pages_that_stay_current(day, links),
        approve_a_request(day, links),
        add_people_and_computers(day, links),
        try_two_tasks(links),
    ]
}

fn page<const N: usize>(number: PageId, title: &str, parts: [String; N]) -> Page {
    Page {
        number,
        title: title.to_owned(),
        text: parts.join("\n\n"),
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
            say!(this_button_asks).to_owned(),
            question,
            say!(what_takes_longer, network = day.network),
            say!(under_way_now).to_owned(),
            fence(json!({ "/tasks": under_way }), shown),
        ],
    )
}

fn people_here() -> Value {
    asked(IDENTITY, json!({ "count": { "sort": "person" } }), "/count")
}

/// How many tasks stand in one status, by its place in the order task answers them in.
fn tasks_in(status: usize) -> Value {
    asked(TASK, json!("counts"), &format!("/counts/{status}/1"))
}

pub const ACTIVE: usize = 1;
pub const DONE: usize = 3;

fn pages_that_stay_current(day: Day<'_>, links: &Links) -> Page {
    let queries = json!({
        "/people": people_here(),
        "/active": tasks_in(ACTIVE),
        "/done": tasks_in(DONE),
    });
    let numbers = metrics(&[
        (say!(people), read("/people")),
        (say!(tasks_under_way), read("/active")),
        (say!(tasks_done), read("/done")),
    ]);
    let asking = posting(
        links,
        say!(ask_for_a_page),
        say!(make_a_page_of_open_tasks),
        "first-day-page",
    );
    let examples = [say!(page_of_who_does_what), say!(page_of_finished_tasks)];
    let examples = examples.map(|example| format!("- {example}"));
    page(
        LIVE,
        say!(pages_that_stay_current),
        [
            say!(live_intro, network = day.network),
            fence(queries, vec![numbers]),
            say!(live_how).to_owned(),
            takes_agents(day, links),
            say!(live_copy_one).to_owned(),
            examples.join("\n"),
            say!(live_or_press).to_owned(),
            asking,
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
            say!(try_a_small_request, status, network = day.network),
            fence(queries, vec![sending, now]),
            say!(clearing_the_status, profile = links.profile),
        ],
    )
}

fn add_people_and_computers(day: Day<'_>, links: &Links) -> Page {
    let Day { network, .. } = day;
    let queries = json!({ "/people": people_here() });
    let numbers = metrics(&[(say!(people), read("/people"))]);
    let steps = [
        say!(phone_scans, network),
        say!(phone_shows_a_code).to_owned(),
        say!(phone_is_added).to_owned(),
    ];
    let steps: Vec<String> = (1..)
        .zip(steps)
        .map(|(nth, step)| format!("{nth}. {step}"))
        .collect();
    let to_nodes = link(say!(nodes), &links.nodes);
    page(
        ADD,
        say!(add_people_and_computers),
        [
            say!(add_intro, network),
            fence(queries, vec![numbers]),
            say!(add_someone).to_owned(),
            say!(add_your_phone).to_owned(),
            steps.join("\n"),
            say!(add_a_computer).to_owned(),
            fence(json!({}), vec![to_nodes]),
            say!(where_it_runs, network),
        ],
    )
}

fn try_two_tasks(links: &Links) -> Page {
    let card = |link: &str| format!("<{link}>");
    page(
        TASKS,
        say!(try_two_tasks),
        [
            say!(what_a_task_is).to_owned(),
            say!(first_task, task = say!(write_a_welcome)),
            card(&links.welcome),
            say!(second_task, task = say!(choose_your_picture)),
            card(&links.picture),
        ],
    )
}
