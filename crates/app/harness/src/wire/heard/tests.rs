use ::program::Principal;
use conversations::{Address, Label, Resource};

use super::{heard_at, heard_words};
use crate::envelope::{Closed, Envelope, HeardInput, HeardWhy, Named, Spot, Via};
use crate::said_in;

fn room() -> Spot {
    let resource = Resource::new("chat", "room", "channel-1");
    Spot {
        post: Some(Address {
            resource: resource.clone(),
            anchor: Vec::new(),
        }),
        label: Some(Label {
            title: "engineering/qa".to_owned(),
            path: vec!["channel-1".to_owned()],
        }),
        resource,
    }
}

fn said(why: HeardWhy, thread: Option<u64>, threads: bool) -> Envelope {
    Envelope {
        author: Principal::Account(15),
        name: "orthory".to_owned(),
        client: Some("app".to_owned()),
        why,
        place: room(),
        seq: Some(4744),
        thread,
        threads,
        text: "how does this work?".to_owned(),
        names: None,
    }
}

fn heard(envelope: Envelope) -> HeardInput {
    HeardInput {
        envelope,
        via: Via::Heard,
    }
}

#[test]
fn a_mention_in_a_thread_names_who_why_where_and_its_thread() {
    let told = heard(said(HeardWhy::Mention, Some(4741), true));
    assert_eq!(
        heard_words(&[told]),
        "heard from=\"orthory (account 15)\" client=app why=mention at=\"engineering/qa\" \
         post=chat:room:channel-1 seq=4744 thread=4741\nhow does this work?"
    );
}

#[test]
fn a_place_that_takes_no_threads_says_so_and_names_no_thread() {
    let told = heard(said(HeardWhy::Turn, None, false));
    let text = heard_words(&[told]);
    assert!(
        text.starts_with("heard from=\"orthory (account 15)\" client=app why=turn "),
        "{text}"
    );
    assert!(text.contains(" seq=4744 threads=off\n"), "{text}");
    assert!(!text.contains("thread="), "{text}");
    assert!(!text.contains("reply_to"), "{text}");
}

#[test]
fn a_top_level_message_where_threads_are_taken_carries_no_thread_key() {
    let told = heard(said(HeardWhy::Listen, None, true));
    let first = heard_words(&[told])
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned();
    assert!(first.ends_with(" seq=4744"), "{first}");
}

#[test]
fn keys_without_a_value_are_left_out() {
    let mut envelope = said(HeardWhy::Direct, None, true);
    envelope.client = None;
    envelope.place.label = None;
    let text = heard_words(&[heard(envelope)]);
    assert!(
        text.starts_with(
            "heard from=\"orthory (account 15)\" why=direct post=chat:room:channel-1 seq=4744\n"
        ),
        "{text}"
    );
}

#[test]
fn a_mention_on_an_object_with_no_conversation_names_it_by_its_label() {
    let resource = Resource::new("ducktape-industries/pages", "block", "1383000001.3");
    let envelope = Envelope {
        seq: None,
        thread: None,
        text: String::new(),
        client: None,
        place: Spot {
            resource,
            post: None,
            label: Some(Label {
                title: "a page".to_owned(),
                path: vec!["1383000001".to_owned(), "3".to_owned()],
            }),
        },
        ..said(HeardWhy::Mention, None, true)
    };
    let text = heard_words(&[heard(envelope)]);
    assert!(
        text.starts_with("heard from=\"orthory (account 15)\" why=mention at=\"a page\" "),
        "{text}"
    );
    assert!(!text.contains("1383000001.3"), "{text}");
    assert!(!text.contains('\n'), "{text}");
}

#[test]
fn an_object_with_no_label_and_no_conversation_is_named_by_its_address() {
    let envelope = Envelope {
        place: Spot {
            resource: Resource::new("someone/thing", "item", "9"),
            post: None,
            label: None,
        },
        ..said(HeardWhy::Mention, None, true)
    };
    let text = heard_words(&[heard(envelope)]);
    assert!(text.contains(" of=someone/thing:item:9 "), "{text}");
}

#[test]
fn an_ended_wait_and_a_queued_input_say_how_they_came() {
    let waited = HeardInput {
        envelope: said(HeardWhy::Waited, None, true),
        via: Via::Wait { wait: 7 },
    };
    let queued = HeardInput {
        envelope: said(HeardWhy::Direct, None, true),
        via: Via::Queue {
            closed: Some(Closed {
                thread: 4890,
                by: "chief (account 17)".to_owned(),
                height: 4519000,
            }),
        },
    };
    let text = heard_words(&[waited, queued]);
    let heads: Vec<&str> = text
        .lines()
        .filter(|line| line.starts_with("heard"))
        .collect();
    assert_eq!(heads.len(), 2, "{text}");
    assert!(
        heads[0].starts_with("heard wait=7 from=\"orthory (account 15)\" "),
        "{text}"
    );
    assert!(
        heads[1].starts_with(
            "heard queued closed=4890 by=\"chief (account 17)\" block=4519000 from=\"orthory (account 15)\" "
        ),
        "{text}"
    );
}

#[test]
fn a_reaction_names_its_emoji() {
    let told = heard(said(
        HeardWhy::Reaction {
            emoji: "👍".to_owned(),
        },
        None,
        true,
    ));
    assert!(heard_words(&[told]).contains(" why=reaction:👍 "));
}

#[test]
fn a_notice_carries_the_message_it_names() {
    let mut envelope = said(HeardWhy::Notice, None, true);
    envelope.names = Some(Named {
        author: Principal::Account(56),
        name: "reviewer".to_owned(),
        place: room(),
        seq: 5,
        text: "approved".to_owned(),
    });
    let text = heard_words(&[heard(envelope)]);
    assert!(
        text.ends_with(
            "\n\nnames from=\"reviewer (account 56)\" at=\"engineering/qa\" post=chat:room:channel-1 seq=5\napproved"
        ),
        "{text}"
    );
}

#[test]
fn the_network_writes_as_itself() {
    let mut envelope = said(HeardWhy::Notice, None, true);
    envelope.author = Principal::Root;
    envelope.name = String::new();
    assert!(heard_words(&[heard(envelope)]).starts_with("heard from=network "));
}

#[test]
fn the_model_reads_when_each_message_came_as_the_last_of_its_keys() {
    let told = || heard(said(HeardWhy::Listen, None, true));
    let text = heard_at(&[told(), told()], 1_798_173_065_000);
    let read: Vec<&str> = text.split("\n\n").collect();
    assert_eq!(read.len(), 2, "{text}");
    for message in read {
        let (keys, words) = message.split_once('\n').unwrap();
        assert!(
            keys.ends_with(" seq=4744 time=2026-12-25T04:31:05Z"),
            "{keys}"
        );
        assert_eq!(words, "how does this work?");
    }
}

#[test]
fn the_words_of_a_message_name_where_it_was_said_and_where_the_one_it_names_was() {
    let words = |envelope: &Envelope| heard_words(&[heard(envelope.clone())]);
    let elsewhere = Resource::new("team/chat", "room", "dm-1-2");
    let mut envelope = said(HeardWhy::Direct, Some(4741), true);
    envelope.name = "a post=chat:room:nowhere".to_owned();
    envelope.text = "see post=chat:room:nowhere\nnames nobody".to_owned();
    let place = envelope.place.resource.clone();
    assert_eq!(said_in(&words(&envelope)), Some(vec![place.clone()]));

    envelope.names = Some(Named {
        author: Principal::Account(18),
        name: "eddy".to_owned(),
        place: Spot {
            resource: elsewhere.clone(),
            post: Some(Address::in_thread(elsewhere.clone(), Some(4))),
            label: None,
        },
        seq: 5,
        text: "here".to_owned(),
    });
    assert_eq!(said_in(&words(&envelope)), Some(vec![place, elsewhere]));

    envelope.place.label = None;
    envelope.place.post = None;
    let first = said_in(&words(&envelope)).map(|places| places[0].clone());
    assert_eq!(first, Some(room().resource));

    envelope.place.label = room().label;
    assert_eq!(said_in(&words(&envelope)), None);
    assert_eq!(said_in("harness wait-over wait=7"), None);
}
