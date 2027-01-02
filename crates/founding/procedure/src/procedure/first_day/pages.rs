//! The page that takes a founder through setting up. Each line is ticked by the program that knows, so
//! nobody moves it on: it asks of the founder by number, and somebody invited later reads how the
//! founder stands.

use serde_json::{Value, json};

use super::screen::{Press, Whether, asked, button, fence, line, link, text, when};
use super::switches::Switches;
use super::{CHAT, CONVERSATIONS, Day, HARNESS, LIST, Links, MODEL, PAGES, Page};

const IDENTITY: &str = identity_contract::PROGRAM;

pub fn list(day: Day<'_>, links: &Links, switches: Option<&Switches<'_>>) -> Page {
    let parts = [
        say!(set_up_intro).to_owned(),
        here(day, links, switches),
        put_away(),
    ];
    Page {
        number: LIST,
        title: say!(set_up, network = day.network),
        text: parts.join("\n\n"),
    }
}

fn one() -> Value {
    json!({ "limit": 1 })
}

fn here(day: Day<'_>, links: &Links, switches: Option<&Switches<'_>>) -> String {
    let Day { founder, .. } = day;
    let room = json!({
        "program": CHAT,
        "kind": "room",
        "id": super::super::team::room(),
    });
    let mut queries = json!({
        "/accounts": asked(MODEL, json!({ "accounts": { "page": one() } }), "/accounts/items"),
        "/agents": asked(HARNESS, json!({ "agents": { "page": one() } }), "/agents/items"),
        "/said": asked(
            CONVERSATIONS,
            json!({ "has_posted": { "account": founder, "resource": room } }),
            "/has_posted",
        ),
        "/people": asked(IDENTITY, json!({ "count": { "sort": "person" } }), "/count"),
        "/keys": asked(
            IDENTITY,
            json!({ "get": { "number": founder } }),
            "/account/control/user/keys",
        ),
        "/words": asked(
            IDENTITY,
            json!({ "recovery_keys": { "account": founder, "page": one() } }),
            "/recovery_keys/items",
        ),
    });
    let account = Whether::holds_any("/accounts");
    let team = Whether::holds_any("/agents");
    let words = Whether::holds_any("/words");
    let mut lines = vec![
        line(
            &account,
            say!(connect_an_account),
            vec![
                when(account.not.clone(), text(say!(connect_an_account_about))),
                when(account.so.clone(), text(say!(account_is_there))),
                link(say!(models), &links.models),
            ],
        ),
        line(
            &team,
            say!(set_up_your_team),
            vec![
                when(team.not.clone(), text(say!(team_to_set_up))),
                when(team.so.clone(), text(say!(team_is_there))),
                link(say!(agents), &links.agents),
            ],
        ),
        line(
            &Whether::there("/said"),
            say!(say_what_you_want),
            vec![
                text(say!(say_what_you_want_about)),
                link(say!(open_founders), &links.room),
            ],
        ),
    ];
    if let Some(switches) = switches {
        queries["/updates"] = switches.followed();
        queries["/channel"] = switches.messages_role();
        lines.extend([
            updates(switches.linked(), links),
            shared_channel(day.network, switches.linked(), links),
        ]);
    }
    lines.extend([
        line(
            &Whether::above("/people", 1),
            say!(invite_someone),
            vec![
                text(say!(invite_someone_about)),
                link(say!(add_people), &links.people),
            ],
        ),
        phone(day.network),
    ]);
    if let Some((switches, request)) = switches.zip(links.phone.as_ref()) {
        lines.push(phone_notices(day.network, switches, request, &mut queries));
    }
    lines.push(line(
        &words,
        say!(recovery_words),
        vec![
            text(say!(recovery_words_about)),
            when(words.not.clone(), text(say!(recovery_words_to_make))),
            when(words.so.clone(), text(say!(recovery_words_are_made))),
        ],
    ));
    fence(queries, lines)
}

fn updates(linked: &str, links: &Links) -> Value {
    let come = Whether::is("/updates/state", "following");
    line(
        &come,
        say!(turn_on_updates),
        vec![
            when(come.not.clone(), text(say!(turn_on_updates_about))),
            when(come.so.clone(), text(say!(updates_from_are_on, linked))),
            link(say!(automatic_updates), &links.updates),
        ],
    )
}

fn shared_channel(network: &str, linked: &str, links: &Links) -> Value {
    let on = Whether::answered("/channel/open");
    line(
        &on,
        say!(talk_with_app_makers),
        vec![
            when(
                on.not.clone(),
                text(say!(talk_with_app_makers_about, linked, network)),
            ),
            when(on.so.clone(), text(say!(chat_with_is_on, linked))),
            link(say!(talking_to_another), &links.talking),
        ],
    )
}

fn phone(network: &str) -> Value {
    let another = Whether::holds_above("/keys", 1);
    let steps = [
        say!(phone_has_ducktape).to_owned(),
        say!(phone_scans, network),
        say!(phone_shows_a_code).to_owned(),
        say!(phone_is_added).to_owned(),
    ];
    let steps = steps.map(|step| when(another.not.clone(), text(step)));
    let there = when(another.so.clone(), text(say!(another_device_is_there)));
    let parts = steps.into_iter().chain([there]).collect();
    line(&another, say!(add_your_phone), parts)
}

/// A link stands beside what is read and never within it, so the request is there whatever became of it.
fn phone_notices(
    network: &str,
    switches: &Switches<'_>,
    request: &str,
    queries: &mut Value,
) -> Value {
    let (on, mut parts) = switches.phone_notices(queries);
    parts.extend([
        link(say!(see_the_request), request),
        text(say!(phone_notices_on_an_iphone, network)),
    ]);
    line(&on, say!(phone_notifications), parts)
}

fn put_away() -> String {
    let button = button(Press {
        label: say!(delete_this_list),
        variant: "secondary",
        program: PAGES,
        op: json!({ "remove_page": { "page": LIST } }),
        title: say!(delete_this_list_sure),
        message: say!(deleting_the_list_keeps),
    });
    fence(json!({}), vec![button])
}
