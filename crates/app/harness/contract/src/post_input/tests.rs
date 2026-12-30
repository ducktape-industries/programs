use super::*;

const HALL: &str = r#"{"resource":{"program":"chat","kind":"room","id":"hall"}}"#;

fn hall(reply_to: Option<u64>) -> Destination {
    let resource = Resource {
        program: "chat".into(),
        kind: "room".into(),
        id: "hall".into(),
    };
    Destination::At(Place::of(Address::of(resource), reply_to))
}

fn read_by_char(input: &str) -> Vec<PostInput> {
    let mut post = PostInput::default();
    let ends = input.char_indices().map(|(at, c)| at + c.len_utf8());
    ends.map(|end| {
        post.read(&input[..end]);
        post.clone()
    })
    .collect()
}

#[test]
fn a_message_id_names_the_conversation_and_the_call_it_was_made_of() {
    for call in ["toolu_01Ab", "answer-7-2"] {
        assert_eq!(call_of(&message_id(41, call)), Some((41, call)));
    }
    for id in ["m1", "harness-41", "harness-x-toolu_01Ab"] {
        assert_eq!(call_of(id), None, "{id}");
    }
}

#[test]
fn an_input_read_a_character_at_a_time_reads_as_the_same_input_read_at_once() {
    let inputs = [
        format!(
            r#"{{"at":{HALL},"reply_to":12,"text":"보고서 \"done\" \u00e9 \ud83e\udd86\n✓ \\"}}"#
        ),
        format!(r#"{{ "text" : "first" , "at" : {HALL} , "reply_to" : 7 }}"#),
        format!(r#"{{"citations":[{{"text":"not this"}}],"at":{HALL},"text":"this"}}"#),
    ];
    for input in inputs {
        let mut whole = String::new();
        for (at, post) in read_by_char(&input).into_iter().enumerate() {
            whole = post.text().to_owned();
            let cut: String = input.chars().take(at + 1).collect();
            assert_eq!(post, PostInput::of(&cut), "{cut}");
        }
        let said: serde_json::Value = serde_json::from_str(&input).unwrap();
        assert_eq!(said["text"], whole);
    }
}

#[test]
fn a_text_only_ever_grows_and_an_escape_waits_until_it_is_whole() {
    let input = format!(r#"{{"at":{HALL},"text":"a\u00e9\ud83e\udd86\n\"b\""}}"#);
    let mut texts: Vec<String> = (read_by_char(&input).iter())
        .map(|post| post.text().to_owned())
        .collect();
    texts.dedup();
    assert_eq!(
        texts,
        [
            "",
            "a",
            "aé",
            "aé🦆",
            "aé🦆\n",
            "aé🦆\n\"",
            "aé🦆\n\"b",
            "aé🦆\n\"b\""
        ]
    );
}

#[test]
fn a_posts_place_is_said_from_the_start_of_its_input_alone() {
    let foot = format!(r#"{{"at":{HALL},"text":"Done"}}"#);
    let begun = foot.find(r#":"Done"#).unwrap() + 2;
    for (at, post) in read_by_char(&foot).iter().enumerate() {
        let expected = match at + 1 < begun {
            true => Destination::Unsaid,
            false => hall(None),
        };
        assert_eq!(post.destination(), expected, "{}", &foot[..=at]);
    }
    let thread = format!(r#"{{"at":{HALL},"reply_to":42,"#);
    assert_eq!(PostInput::of(&thread).destination(), hall(Some(42)));
}

#[test]
fn a_text_before_its_place_and_a_place_that_does_not_read_post_nowhere() {
    let text_first = r#"{"text":"hi"#;
    assert_eq!(
        PostInput::of(text_first).destination(),
        Destination::Nowhere
    );
    let misread = r#"{"at":{"room":"hall"},"#;
    assert_eq!(PostInput::of(misread).destination(), Destination::Nowhere);
    let whole = format!(r#"{{"text":"hi","at":{HALL}}}"#);
    let (place, text) = posting(POST, &whole).unwrap();
    assert_eq!((Destination::At(place), text), (hall(None), "hi".into()));
    assert_eq!(posting("chat_react", &whole), None);
}
