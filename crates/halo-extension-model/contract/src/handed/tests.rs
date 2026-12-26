use super::*;

fn work() -> Work {
    Work {
        prompt: "Which of these tests reads a clock?".into(),
        model: "gemini-4-hydrogen-high".into(),
        code: Some(Code {
            remote: "duck://example-0a1b2c3d/@ducktape-industries/forge/tools".into(),
            node: Some("https://node.example".into()),
            commit: "a".repeat(40),
        }),
    }
}

fn with_code(change: impl Fn(&mut Code)) -> Work {
    let mut work = work();
    work.code.iter_mut().for_each(change);
    work
}

#[test]
fn work_is_refused_where_a_command_line_would_read_it_as_something_else() {
    assert_eq!(work().checked(), Ok(()));
    let refused = [
        Work {
            prompt: " \n".into(),
            ..work()
        },
        Work {
            model: "claude-opus-5-5-high".into(),
            ..work()
        },
        Work {
            model: "gemini-4 --dangerously-skip-permissions".into(),
            ..work()
        },
        with_code(|code| code.remote = "ext::sh -c id".into()),
        with_code(|code| code.remote = "--upload-pack=id".into()),
        with_code(|code| code.remote = "https://example.com/a b".into()),
        with_code(|code| code.node = Some("file:///etc".into())),
        with_code(|code| code.commit = "main".into()),
        with_code(|code| code.commit = "abc123".into()),
        with_code(|code| code.commit = "g".repeat(40)),
    ];
    for work in refused {
        assert!(work.checked().is_err(), "{work:?}");
    }
}

#[test]
fn a_handed_provider_answers_no_turn_and_is_told_from_google_by_its_base() {
    assert_eq!(provider_of(BASE), Some(PROVIDER));
    assert_eq!(Provider::named(PROVIDER), None);
    assert_eq!(Provider::serving(BASE), None);
    assert_eq!(
        provider_of("https://generativelanguage.googleapis.com"),
        Provider::serving("https://generativelanguage.googleapis.com").map(Provider::word)
    );
    assert_eq!(provider_of("https://example.com"), None);
    assert_eq!(providers().filter(|word| *word == PROVIDER).count(), 1);
}
