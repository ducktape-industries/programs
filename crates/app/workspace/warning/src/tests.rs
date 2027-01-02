use super::*;

const SCOUT: AccountNumber = 21;

fn in_words(op: &Op) -> Vec<Vec<String>> {
    let part = |part: &Value| match part {
        Value::Text(text) => text.clone(),
        Value::Account(account) => format!("<{account}>"),
        Value::Key(key) => format!("key {}", key.len()),
        other => panic!("{other:?}"),
    };
    let line = |line: &Value| match line {
        Value::List(parts) => parts.iter().map(part).collect::<String>(),
        other => part(other),
    };
    let languages = warning(op).fields.into_iter().map(|field| {
        let Value::List(lines) = &field.value else {
            panic!("a warning is a list of lines, not {:?}", field.value);
        };
        lines.iter().map(line).collect()
    });
    languages.collect()
}

fn reaches(reach: Option<Reach>) -> Op {
    Op::Reach {
        node: vec![7; 2],
        agent: SCOUT,
        reach,
    }
}

fn photos(writable: bool) -> Opened {
    Opened {
        path: "/home/mina/photos".into(),
        writable,
    }
}

#[test]
fn the_card_names_the_agent_and_each_folder_it_would_reach() {
    let op = Op::ChangeReach {
        node: vec![7; 2],
        agent: SCOUT,
        open: vec![photos(false)],
        close: vec!["/home/mina/work".into()],
        connect: vec![5432],
        disconnect: vec![8080],
    };
    let said = in_words(&op);
    let english = [
        "Let <21> do this on your computer?",
        "Remove access to “/home/mina/work”.",
        "Remove permission to connect to TCP port 8080.",
        "Allow read-only access to “/home/mina/photos”.",
        "It can connect to port 5432 of that computer.",
        "The computer is key 2.",
    ];
    assert_eq!(said[0], english);
    for lines in &said {
        assert_eq!(lines.len(), english.len(), "{lines:?}");
        assert!(lines[3].contains("/home/mina/photos"), "{lines:?}");
    }
    let opened = vec![photos(true)];
    let whole = in_words(&reaches(Some(Reach::Confined { opened })));
    assert!(whole[0][1].contains("network"));
    assert_eq!(
        whole[0][2],
        "Allow reading and writing in “/home/mina/photos”."
    );
    let every = in_words(&reaches(Some(Reach::Unconfined)));
    assert!(every[0][1].contains("every file you can"), "{every:?}");
}

#[test]
fn what_opens_nothing_asks_nothing() {
    let closes = Op::ChangeReach {
        node: vec![7; 2],
        agent: SCOUT,
        open: vec![],
        close: vec!["/home/mina/photos".into()],
        connect: vec![],
        disconnect: vec![5432],
    };
    let shut = Some(Reach::Confined { opened: vec![] });
    for op in [closes, reaches(None), reaches(shut)] {
        assert!(in_words(&op).is_empty(), "{op:?}");
    }
}
