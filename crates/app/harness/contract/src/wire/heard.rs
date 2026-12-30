//! The one text a heard input reads as to a model: a line of keys, each left out when it has no
//! value, then what was said.
use crate::UnansweredCall;
use crate::envelope::{Envelope, HeardInput, HeardWhy, Named, Spot, Via};
use ::program::Principal;
use identity_role::name_and_number;
use resource_trait::Resource;

pub fn heard_words(items: &[HeardInput]) -> String {
    let told: Vec<String> = items.iter().map(told_words).collect();
    told.join("\n\n")
}

/// Where a message told in these words was said, and where the one it names was: none where they are no
/// such words, or a line of them names its place by a link alone. What is kept as words is known by them.
pub fn said_in(words: &str) -> Option<Vec<Resource>> {
    let mut lines = words.lines();
    let heard = lines.next().filter(|line| line.starts_with("heard "))?;
    let names = lines.filter(|line| line.starts_with("names from="));
    [heard].into_iter().chain(names).map(spot_in).collect()
}

/// A name or a title may hold anything and stands before the place, so the last of these keys is its.
fn spot_in(line: &str) -> Option<Resource> {
    let keys = [" post=", " of=", " link="];
    let keys = keys.iter().filter_map(|key| Some((line.rfind(key)?, *key)));
    let (at, key) = keys.max().filter(|(_, key)| *key != " link=")?;
    let place = line[at + key.len()..].split(' ').next()?;
    let mut words = place.splitn(3, ':');
    let (program, kind, id) = (words.next()?, words.next()?, words.next()?);
    let mut parts = id.split('/');
    let id = parts.next()?;
    let names_parts_alone = parts.all(|part| part.contains(':'));
    names_parts_alone.then(|| Resource::new(program, kind, id))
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
    if let Some(to_say) = to_say_words(told) {
        said.push('\n');
        said.push_str(&to_say);
        said.push('\n');
    }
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

/// What a conversation is told to do with words of its agent's that another one wrote.
fn to_say_words(told: &HeardInput) -> Option<String> {
    let HeardWhy::ToSay {
        conversation,
        opened_for,
    } = &told.envelope.why
    else {
        return None;
    };
    let opened_for = opened_for
        .as_ref()
        .map(|place| format!(", opened for {},", place.words()));
    let mut said = format!(
        "Your conversation {conversation}{} wrote what stands below to be said here. {TO_SAY}",
        opened_for.unwrap_or_default()
    );
    if let Via::Owed { owed, .. } = &told.via {
        let closes = serde_json::json!({ "leave_unsaid": { "owed": owed } });
        said.push_str(&format!(
            " Where it was said already or is of no use to anybody now, close it with harness {closes}."
        ));
    }
    Some(said)
}

const TO_SAY: &str = "You are the one who talks here, so say it here now as your own words: whole, with the attachments and citations it lists, and this number in `owed` where you post it. Change only what the talk since has made untrue. What is answered to it comes to you, and what you can't answer yourself you ask that conversation (harness hand).";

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
        Principal::Account(number) => quoted(&name_and_number(name, *number)),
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
        HeardWhy::ToSay { .. } => "to-say".to_owned(),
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

fn resource_words(resource: &Resource) -> String {
    format!("{}:{}:{}", resource.program, resource.kind, resource.id)
}

pub(super) fn address_words(address: &::resource_trait::Address) -> String {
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
