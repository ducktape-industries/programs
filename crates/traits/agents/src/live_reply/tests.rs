use model_wire::forming::line;

use super::*;

const HALL: &str = r#"{"resource":{"program":"chat","kind":"room","id":"hall"}}"#;

fn feed() -> LiveFeed {
    LiveFeed {
        conversation: 41,
        reply: 7,
        lane: "model".into(),
        node: vec![7; 32],
        ask: Vec::new(),
        posts_as: "harness-41-".into(),
    }
}

fn said(events: &[Event]) -> Vec<u8> {
    events.iter().flat_map(line).collect()
}

fn opened(index: u64, block: Block) -> Event {
    Event::Block { index, block }
}

fn grown(index: u64, text: &str) -> Event {
    let text = text.into();
    Event::Delta { index, text }
}

fn words(index: u64) -> Event {
    let block = Block::Text {
        text: String::new(),
        citations: Vec::new(),
    };
    opened(index, block)
}

fn call(index: u64, id: &str, name: &str) -> Event {
    let block = Block::ToolUse {
        id: id.into(),
        name: name.into(),
        input: String::new(),
    };
    opened(index, block)
}

fn posts_of(reply: &LiveReply) -> Vec<(String, String, bool)> {
    let posts = reply.posts();
    posts
        .map(|post| (post.message, post.text.to_owned(), post.is_over))
        .collect()
}

#[test]
fn a_reply_holds_its_words_and_each_post_written_in_it() {
    let mut reply = LiveReply::of(&feed());
    reply.hear(&said(&[
        words(0),
        grown(0, "I will say so."),
        Event::End { index: 0 },
    ]));
    assert_eq!(reply.number, 7);
    let words = Block::Text {
        text: "I will say so.".into(),
        citations: Vec::new(),
    };
    assert_eq!((reply.said(), reply.forming()), ([words].as_slice(), None));
    assert_eq!(posts_of(&reply), []);

    reply.hear(&said(&[call(1, "a", "post"), grown(1, "{\"at\":")]));
    assert_eq!(posts_of(&reply), []);
    reply.hear(&said(&[grown(1, &format!("{HALL},\"text\":\"On"))]));
    let first = |text: &str, is_over| ("harness-41-a".to_owned(), text.to_owned(), is_over);
    assert_eq!(posts_of(&reply), [first("On", false)]);
    reply.hear(&said(&[grown(1, " it\"}"), Event::End { index: 1 }]));
    assert_eq!(posts_of(&reply), [first("On it", true)]);

    let second = format!("{{\"at\":{HALL},\"text\":\"Done\"}}");
    reply.hear(&said(&[
        call(2, "b", "files_read"),
        grown(2, &second),
        Event::End { index: 2 },
        call(3, "c", "post"),
        grown(3, &second),
    ]));
    let last = ("harness-41-c".to_owned(), "Done".to_owned(), false);
    assert_eq!(posts_of(&reply), [first("On it", true), last]);
}

#[test]
fn a_reply_heard_in_pieces_cut_anywhere_is_the_one_heard_at_once() {
    let whole = format!("{{\"at\":{HALL},\"text\":\"한 줄\"}}");
    let bytes = said(&[
        call(0, "a", "post"),
        grown(0, &whole[..40]),
        grown(0, &whole[40..]),
        Event::End { index: 0 },
    ]);
    let mut at_once = LiveReply::of(&feed());
    at_once.hear(&bytes);
    assert_eq!(
        posts_of(&at_once),
        [("harness-41-a".to_owned(), "한 줄".to_owned(), true)]
    );
    let mut in_pieces = LiveReply::of(&feed());
    for piece in bytes.chunks(3) {
        in_pieces.hear(piece);
    }
    assert_eq!(posts_of(&in_pieces), posts_of(&at_once));
    assert_eq!(in_pieces.said(), at_once.said());
}

/// The text a turn may end on is under one id from its first word, whatever its provider runs between.
#[test]
fn a_reply_whose_text_answers_holds_what_it_wrote_last_as_a_post() {
    let hall = Address::of(crate::Resource::new("chat", "room", "hall"));
    let mut reply = LiveReply::answering(&feed(), "answer-3".into(), hall.clone());
    let shown = |reply: &LiveReply| {
        let [post] = <[LivePost; 1]>::try_from(reply.posts().collect::<Vec<_>>()).unwrap();
        assert_eq!(post.message, "harness-41-answer-3");
        assert_eq!(post.at, hall);
        assert!(post.may_give_way);
        post.text.to_owned()
    };
    reply.hear(&said(&[words(0), grown(0, "I will look it up.")]));
    assert_eq!(shown(&reply), "I will look it up.");
    let ran = Block::ServerToolUse {
        id: "s".into(),
        name: "web_search".into(),
        input: String::new(),
    };
    reply.hear(&said(&[
        Event::End { index: 0 },
        opened(1, ran),
        grown(1, "{}"),
        Event::End { index: 1 },
        words(2),
        grown(2, "\n"),
    ]));
    assert_eq!(shown(&reply), "I will look it up.");
    reply.hear(&said(&[grown(2, "It opens at 9.")]));
    assert_eq!(shown(&reply), "It opens at 9.");
}
