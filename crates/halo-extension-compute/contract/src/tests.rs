//! What a body and an event read as: a body that says more than this build knows is refused by the
//! name it says it under, and an event of a build that knows more reads as what this one knows.
use abi::BlobId;

use crate::{
    Alive, Body, Cache, Ended, File, Forge, Id, Input, Keep, Logged, Note, Outcome, Outputs,
    Source, Target, Told, Turn, stream, toolchain_of, turn_of,
};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

fn refused(body: &str) -> String {
    match Body::read(body.as_bytes()) {
        Ok(body) => panic!("{body:?} was taken"),
        Err(why) => why,
    }
}

#[test]
fn a_field_compute_does_not_know_is_refused_by_its_name_wherever_it_stands() {
    let bodies = [
        (r#"{"command":["make"],"toolchian":"rust"}"#, "toolchian"),
        (
            r#"{"command":["make"],"inputs":[{"path":"a","forge":{"repo":"a","commit":"1","dept":1}}]}"#,
            "dept",
        ),
        (
            r#"{"command":["make"],"inputs":[{"path":"a","blob":"abababababababababababababababababababababababababababababababab","exec":true}]}"#,
            "exec",
        ),
        (r#"{"command":["make"],"keep":{"to":"/shared/a"}}"#, "to"),
        (
            r#"{"command":["make"],"cache":{"line":"a","writes":true,"for":1}}"#,
            "for",
        ),
    ];
    for (body, named) in bodies {
        let why = refused(body);
        assert!(why.contains(&format!("unknown field `{named}`")), "{why}");
    }
}

#[test]
fn a_value_that_is_not_what_its_field_takes_is_refused_and_never_dropped() {
    for body in [
        r#"{"command":["make",1]}"#,
        r#"{"command":["make"],"toolchain":1}"#,
        r#"{"command":["make"],"env":{"A":1}}"#,
        r#"{"command":["make"],"keep":{"outputs":"zip"}}"#,
        r#"{"command":[]}"#,
        r#"{}"#,
    ] {
        refused(body);
    }
    let two = r#"{"command":["make"],"inputs":[{"path":"a","chunks":[],"blob":"abababababababababababababababababababababababababababababababab"}]}"#;
    let none = r#"{"command":["make"],"inputs":[{"path":"a"}]}"#;
    let digest = r#"{"command":["make"],"inputs":[{"path":"a","blob":{"sha1":"abab"}}]}"#;
    refused(two);
    assert!(refused(none).contains("exactly one of"));
    assert!(refused(digest).contains("20-byte hex digest"));
}

#[test]
fn an_optional_field_left_null_reads_as_one_left_out() {
    let null = r#"{"command":["make"],"label":null,"toolchain":null,"env":null,"workdir":null,
        "inputs":null,"keep":null,"cache":null}"#;
    let bare = Body {
        command: vec!["make".into()],
        ..Body::default()
    };
    assert_eq!(Body::read(null.as_bytes()), Ok(bare));
}

#[test]
fn a_body_written_reads_back_whatever_its_inputs_come_from() {
    let sha256 = Id(BlobId::Sha256([0xab; 32]));
    let sha1 = Id(BlobId::Sha1([1; 20]));
    let forge = Forge {
        repo: "core".into(),
        commit: COMMIT.into(),
        depth: std::num::NonZeroU32::new(2),
        target: Some(Target {
            branch: "main".into(),
            commit: COMMIT.into(),
            depth: None,
        }),
    };
    let file = File {
        path: "/shared/a".into(),
        snapshot: Some(sha256),
    };
    let sources = [
        Source::Forge(forge),
        Source::Files(file),
        Source::Chunks(vec![sha256]),
        Source::Blob(sha1),
    ];
    let inputs = (1..).zip(sources).map(|(n, source)| Input {
        path: format!("in/{n}"),
        source,
    });
    let body = Body {
        label: Some("check 7".into()),
        toolchain: Some("rust-1.96.1".into()),
        command: vec!["make".into()],
        env: [("A".to_owned(), "1".to_owned())].into(),
        workdir: Some("core".into()),
        inputs: inputs.collect(),
        keep: Keep {
            outputs: Some(Outputs::Blobs),
            kind: Some("program".into()),
        },
        cache: Some(Cache {
            line: "core".into(),
            writes: false,
        }),
        ahead: None,
        turn: Some(Turn::First),
    };
    assert_eq!(Body::read(&body.written()), Ok(body.clone()));
    assert_eq!(
        toolchain_of(&body.written()).as_deref(),
        Some("rust-1.96.1")
    );
}

#[test]
fn a_blob_is_named_by_its_bare_sha256_digest_too() {
    let digest = "ab".repeat(32);
    let body = format!(r#"{{"command":["make"],"inputs":[{{"path":"a","blob":"{digest}"}}]}}"#);
    let read = Body::read(body.as_bytes()).unwrap();
    let named = Source::Blob(Id(BlobId::Sha256([0xab; 32])));
    assert_eq!(read.inputs[0].source, named);
}

#[test]
fn a_body_kept_before_unknown_fields_were_refused_still_names_its_toolchain() {
    let kept = br#"{"command":["make"],"toolchain":"rust","cores":4}"#;
    assert!(Body::read(kept).is_err());
    assert_eq!(toolchain_of(kept).as_deref(), Some("rust"));
}

#[test]
fn what_a_run_tells_reads_back_as_it_was_told() {
    let alive = Told::Alive(Alive {
        run: 7,
        log: Some(Logged {
            bytes: 9,
            line: "Compiling".into(),
        }),
    });
    let ended = Told::Ended(Ended {
        run: 7,
        outcome: Outcome::Cancelled,
        exit_code: None,
        line: "run 7 ended".into(),
        tail: None,
        kept: None,
        outputs: None,
        node: Some("07".repeat(32)),
    });
    for told in [alive, Told::Note(Note::default()), ended] {
        assert_eq!(Told::read(&told.event()), Ok(Some(told)));
    }
}

#[test]
fn a_later_builds_event_reads_as_what_this_build_knows_of_it() {
    let later = stream::event("measured", r#"{"run":7}"#);
    assert_eq!(Told::read(&later), Ok(None));
    let ended = r#"{"run":7,"outcome":"preempted","line":"run 7 ended","cost":{"seconds":3}}"#;
    let Ok(Some(Told::Ended(ended))) = Told::read(&stream::event(stream::ENDED, ended)) else {
        panic!("an end that says more is no end");
    };
    assert_eq!(ended.outcome, Outcome::Errored, "neither passed nor failed");
    assert_eq!(ended.node, None, "an older build names no node");
    let unread = Told::read(&stream::event(stream::ENDED, "{}")).unwrap_err();
    assert!(unread.contains("`ended`"), "{unread}");
}

#[test]
fn a_body_says_its_turn_once_and_ahead_is_the_earlier_word_for_it() {
    let turns = [
        (r#"{"command":["make"]}"#, Turn::Usual),
        (r#"{"command":["make"],"ahead":false}"#, Turn::Usual),
        (r#"{"command":["make"],"ahead":true}"#, Turn::Ahead),
        (r#"{"command":["make"],"turn":"last"}"#, Turn::Last),
    ];
    for (body, turn) in turns {
        assert!(Body::read(body.as_bytes()).is_ok(), "{body}");
        assert_eq!(turn_of(body.as_bytes()), turn, "{body}");
    }
    let both = br#"{"command":["make"],"ahead":true,"turn":"first"}"#;
    let refused = Body::read(both).unwrap_err();
    assert!(refused.ends_with("say turn alone"), "{refused}");
}
