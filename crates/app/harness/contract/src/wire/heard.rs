//! The one text a heard input reads as to a model: a line of keys, each left out when it has no
//! value, then what was said.
use crate::UnansweredCall;
use crate::envelope::{Envelope, HeardInput, HeardWhy, Named, Spot, Via};
use ::program::Principal;

pub fn heard_words(items: &[HeardInput]) -> String {
    let told: Vec<String> = items.iter().map(told_words).collect();
    told.join("\n\n")
}

fn told_words(told: &HeardInput) -> String {
    let Envelope {
        author,
        name,
        client,
        why,
        place,
        seq,
        thread,
        threads,
        text,
        names,
    } = &told.envelope;
    let mut keys = vec!["heard".to_owned()];
    keys.extend(via_words(&told.via));
    keys.push(format!("from={}", who(author, name)));
    keys.extend(client.iter().map(|client| format!("client={client}")));
    keys.push(format!("why={}", why_words(why)));
    keys.extend(spot_words(place));
    keys.extend(seq.iter().map(|seq| format!("seq={seq}")));
    keys.extend(thread.iter().map(|root| format!("thread={root}")));
    if !threads {
        keys.push("threads=off".to_owned());
    }
    let mut said = keys.join(" ");
    if !text.is_empty() {
        said.push('\n');
        said.push_str(text);
    }
    if let Some(named) = names {
        said.push_str("\n\n");
        said.push_str(&named_words(named));
    }
    said
}

fn via_words(via: &Via) -> Vec<String> {
    match via {
        Via::Heard => Vec::new(),
        Via::Wait { wait } => vec![format!("wait={wait}")],
        Via::Queue { closed: None } => vec!["queued".to_owned()],
        Via::Queue {
            closed: Some(closed),
        } => vec![
            "queued".to_owned(),
            format!("closed={}", closed.thread),
            format!("by={}", quoted(&closed.by)),
            format!("block={}", closed.height),
        ],
        Via::Owed { owed, wait, closed } => {
            let mut keys = vec![format!("owed={owed}")];
            keys.extend(wait.iter().map(|wait| format!("wait={wait}")));
            if let Some(closed) = closed {
                keys.push(format!("closed={}", closed.thread));
                keys.push(format!("by={}", quoted(&closed.by)));
                keys.push(format!("block={}", closed.height));
            }
            keys
        }
    }
}

pub(super) fn owed_words(call: &UnansweredCall) -> String {
    let mut keys = vec![
        format!("owed={}", call.owed),
        format!("from={}", who(&call.author, &call.name)),
    ];
    keys.extend(spot_words(&call.place));
    keys.extend(call.seq.iter().map(|seq| format!("seq={seq}")));
    keys.join(" ")
}

fn named_words(named: &Named) -> String {
    let mut keys = vec![
        "names".to_owned(),
        format!("from={}", who(&named.author, &named.name)),
    ];
    keys.extend(spot_words(&named.place));
    keys.push(format!("seq={}", named.seq));
    format!("{}\n{}", keys.join(" "), named.text)
}

fn who(author: &Principal, name: &str) -> String {
    match author {
        Principal::Account(number) if name.is_empty() => quoted(&format!("account {number}")),
        Principal::Account(number) => quoted(&format!("{name} (account {number})")),
        Principal::Root => "network".to_owned(),
    }
}

fn why_words(why: &HeardWhy) -> String {
    match why {
        HeardWhy::Mention => "mention".to_owned(),
        HeardWhy::Direct => "direct".to_owned(),
        HeardWhy::Thread => "thread".to_owned(),
        HeardWhy::Listen => "listen".to_owned(),
        HeardWhy::Watch => "watch".to_owned(),
        HeardWhy::Waited => "waited".to_owned(),
        HeardWhy::Notice => "notice".to_owned(),
        HeardWhy::Reaction { emoji } => format!("reaction:{emoji}"),
        HeardWhy::Agents => "agents".to_owned(),
        HeardWhy::Turn => "turn".to_owned(),
    }
}

fn spot_words(spot: &Spot) -> Vec<String> {
    let named = spot
        .label
        .iter()
        .map(|label| format!("at={}", quoted(&label.title)));
    let mut keys: Vec<String> = named.collect();
    let link = spot.label.as_ref().and_then(|label| {
        let tail: Vec<&str> = label.path.iter().map(String::as_str).collect();
        ducklink::path(&spot.resource.program, &tail)
    });
    match (&spot.post, link) {
        (Some(post), _) => keys.push(format!("post={}", address_words(post))),
        (None, Some(link)) => keys.push(format!("link={link}")),
        (None, None) => keys.push(format!("of={}", resource_words(&spot.resource))),
    }
    keys
}

fn resource_words(resource: &::conversations_contract::Resource) -> String {
    format!("{}:{}:{}", resource.program, resource.kind, resource.id)
}

pub(super) fn address_words(address: &::conversations_contract::Address) -> String {
    let parts = address
        .anchor
        .iter()
        .map(|part| format!("/{}:{}", part.kind, part.id));
    let mut words = resource_words(&address.resource);
    words.extend(parts);
    words
}

pub(super) fn quoted(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_default()
}
