//! The page that takes a founder through setting up. Each line is ticked by the program that knows, so
//! nobody moves it on: it asks of the founder by number, and somebody invited later reads how the
//! founder stands. The link's half is there only where the pack recommends a network.

use abi::role;
use crosspond_contract::{Decision, Op as Crosspond};
use serde_json::{Value, json};
use valset_contract as valset;

use super::super::pack::Recommended;
use super::requests::MESSAGING;
use super::screen::{
    Press, Whether, asked, button, column, fence, line, link, quiet, read, said, text, when,
};
use super::{CHAT, CONVERSATIONS, CROSSPOND, Day, HARNESS, LIST, Links, MODEL, PAGES, PUSH, Page};

const IDENTITY: &str = identity_contract::PROGRAM;

pub fn list(day: Day<'_>, links: &Links) -> Page {
    let mut parts = vec![say!(set_up_intro).to_owned(), here(day, links)];
    if let Some(linked) = day.linked {
        parts.push(format!("## {}", say!(your_link, linked = linked.name)));
        parts.push(over_the_link(day, linked, links));
    }
    parts.push(put_away());
    Page {
        number: LIST,
        title: say!(set_up, network = day.network),
        text: parts.join("\n\n"),
    }
}

fn one() -> Value {
    json!({ "limit": 1 })
}

fn here(day: Day<'_>, links: &Links) -> String {
    let Day { founder, .. } = day;
    let room = json!({
        "program": CHAT,
        "kind": "room",
        "id": super::super::team::room(),
    });
    let queries = json!({
        "/accounts": asked(MODEL, json!({ "accounts": { "page": one() } }), "/accounts/items"),
        "/agents": asked(HARNESS, json!({ "agents": { "page": one() } }), "/agents/items"),
        "/said": asked(
            CONVERSATIONS,
            json!({ "has_posted": { "account": founder, "resource": room } }),
            "/has_posted",
        ),
        "/people": asked(IDENTITY, json!({ "count": { "sort": "person" } }), "/count"),
        "/words": asked(
            IDENTITY,
            json!({ "recovery_keys": { "account": founder, "page": one() } }),
            "/recovery_keys/items",
        ),
    });
    let account = Whether::holds_any("/accounts");
    let team = Whether::holds_any("/agents");
    let words = Whether::holds_any("/words");
    let lines = vec![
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
        line(
            &Whether::above("/people", 1),
            say!(invite_someone),
            vec![text(say!(invite_someone_about))],
        ),
        line(
            &words,
            say!(recovery_words),
            vec![
                text(say!(recovery_words_about)),
                when(words.not.clone(), text(say!(recovery_words_to_make))),
                when(words.so.clone(), text(say!(recovery_words_are_made))),
            ],
        ),
    ];
    fence(queries, lines)
}

fn over_the_link(day: Day<'_>, linked: Recommended, links: &Links) -> String {
    let Recommended {
        network: there,
        name: linked,
        ..
    } = linked;
    let network = day.network;
    let id = abi::hex(&there);
    let mut queries = json!({
        "/tie": asked(CROSSPOND, json!({ "linked_with": { "network": id } }), "/linked_with"),
        "/reaching": asked(CROSSPOND, json!({ "reaching": { "network": id } }), "/reaching"),
    });
    let (tied, open) = (Whether::answered("/tie"), Whether::answered("/tie/open"));
    let (sought, failed) = (
        Whether::answered("/reaching"),
        Whether::answered("/reaching/why"),
    );
    let gone = Whether {
        so: json!({ "$and": [tied.so, open.not, sought.not] }),
        not: json!({ "$or": [tied.not, open.so, sought.so] }),
    };
    let not_yet = vec![
        open.not,
        failed.not,
        json!({ "$or": [tied.not, sought.so] }),
    ];
    let mut parts = vec![column(
        "sm",
        vec![
            when(open.so, text(say!(link_is_open))),
            when(not_yet, text(say!(link_not_yet))),
            when(failed.so, text(say!(link_not_made, network, linked))),
            when(gone.so.clone(), text(say!(link_is_gone))),
            text(say!(linked_about, network, linked)),
        ],
    )];
    if let Some(software) = &links.software {
        parts.push(said(
            say!(updates),
            vec![
                text(say!(updates_about, network, linked)),
                link(say!(network_settings), &links.settings),
                link(say!(software), software),
            ],
        ));
    }
    if let Some(request) = &links.room_request {
        let taken = json!({ "role_from": { "network": id, "role": MESSAGING } });
        queries["/room"] = asked(CROSSPOND, taken, "/role_from");
        parts.push(shared_channel(linked, network, request, &gone));
    }
    if let Some(request) = &links.phone_request {
        queries["/waking"] = asked(PUSH, json!("waking"), "/waking");
        queries["/route"] = asked(PUSH, json!("routed"), "/routed");
        queries["/asked"] = asked(PUSH, json!("route_asked"), "/route_asked");
        parts.push(phone_notices(linked, network, &id, request, &gone));
    }
    let ends = Crosspond::Decide {
        network: there,
        decision: Decision::Part,
    };
    let vote = json!({ "vote": { "role": {
        "role": role::CROSSPOND,
        "op": abi::hex(&abi::encode(&ends)),
    }}});
    parts.push(text(say!(link_ends, network, linked)));
    parts.push(button(Press {
        label: say!(end_the_link),
        variant: "secondary",
        program: valset::PROGRAM,
        op: vote,
        title: &say!(end_the_link_with, linked),
        message: &say!(ending_the_link_stops, network, linked),
    }));
    fence(queries, parts)
}

fn shared_channel(linked: &str, network: &str, request: &str, gone: &Whether) -> Value {
    let (decided, open) = (
        Whether::there("/room/decided"),
        Whether::answered("/room/open"),
    );
    let waits = vec![decided.so, open.not.clone()];
    let to_open = vec![open.not.clone(), gone.not.clone()];
    line(
        &open,
        &say!(shared_channel, linked),
        vec![
            when(to_open, text(say!(shared_channel_about))),
            when(open.so.clone(), text(say!(shared_channel_open, linked))),
            when(
                gone.not.clone(),
                text(say!(shared_channel_lets_them, network, linked)),
            ),
            when(waits, quiet(&say!(shared_channel_waits, network, linked))),
            link(say!(see_the_request), request),
        ],
    )
}

/// Ticked while a notice does reach a closed app, by whichever relay. Somebody who switched the sender off
/// leaves the route behind it, which is how a stop is told from what was never asked for.
fn phone_notices(linked: &str, network: &str, id: &str, request: &str, gone: &Whether) -> Value {
    let for_a_link = Whether::is("/asked/stands", "for_a_link").so;
    let for_its_answer = Whether::there("/asked/stands/for_its_answer").so;
    let ended = Whether::there("/asked/stands/ended").so;
    let (on, routed) = (Whether::answered("/waking"), Whether::answered("/route"));
    let by_linked = Whether::is("/waking/through", id);
    let not_yet = vec![on.not.clone(), routed.not, gone.not.clone()];
    let none_comes = json!({ "$or": [routed.so, gone.so] });
    let stopped = vec![on.not.clone(), none_comes];
    let mut switched_off = stopped.clone();
    switched_off.push(Whether::answered("/tie/open").so);
    let another_way = vec![on.so.clone(), by_linked.not];
    line(
        &on,
        say!(phone_notices),
        vec![
            when(not_yet, text(say!(phone_notices_about, linked))),
            when(by_linked.so, text(say!(phone_notices_on, linked))),
            when(another_way, text(say!(phone_notices_on_already))),
            when(stopped, text(say!(phone_notices_stopped))),
            when(switched_off, text(say!(phone_notices_start_again))),
            when(
                for_a_link,
                quiet(&say!(phone_notices_wait, network, linked)),
            ),
            when(
                for_its_answer,
                quiet(&say!(phone_notices_asked, network, linked)),
            ),
            when(ended.clone(), text(say!(phone_notices_failed))),
            when(ended, text(read("/asked/stands/ended/why"))),
            link(say!(see_the_request), request),
        ],
    )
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
