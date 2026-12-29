//! Whatever way a founding goes, each word its founder reads is in their language: Korean for who
//! reads Korean, English for everyone else. What came from elsewhere stands under a sentence of theirs.

use super::welcome::Welcome;
use super::*;
use crate::procedure::team;

const REFUSED: &str = "the provider refused the key";

fn unpooled(said: Vec<Reply>) -> Fake {
    Fake {
        unpooled: true,
        said: RefCell::new(said.into()),
        ..Fake::default()
    }
}

fn welcomed(welcome: Welcome) -> Fake {
    let fake = Fake::default();
    fake.chain.borrow_mut().welcome = welcome;
    fake
}

fn foundings() -> Vec<Fake> {
    let typed = |text: &str| Reply::Text(text.to_owned());
    vec![
        Fake::default(),
        unpooled(vec![choose("later")]),
        unpooled(vec![choose(KEY), typed(" "), typed("sk-ant-example")]),
        unpooled(vec![choose("anthropic/claude"), typed("")]),
        unpooled(vec![choose("openai"), choose("openai/chatgpt")]),
        unpooled(vec![choose("nobody")]),
        Fake {
            leaves_out: vec![WORKSPACE],
            allows_said: RefCell::new([choose("nobody")].into()),
            ..unpooled(vec![choose("later")])
        },
        Fake {
            leaves_out: vec![model::PROGRAM, egress_contract::PROGRAM],
            ..Fake::default()
        },
        Fake {
            alone: Some(true),
            ..unpooled(vec![choose("acme"), choose("later")])
        },
        Fake {
            alone: Some(false),
            ..unpooled(vec![choose("later")])
        },
        Fake {
            refuses: Some(REFUSED),
            ..unpooled(vec![choose(KEY), typed("sk-old"), choose("later")])
        },
        Fake {
            fails: Some(REFUSED),
            said: RefCell::new([choose("again"), choose("later")].into()),
            ..Fake::default()
        },
        Fake {
            full: Some(60_000),
            said: RefCell::new([choose("later")].into()),
            ..Fake::default()
        },
        Fake {
            alone_votes: true,
            packs_web: true,
            ..Fake::default()
        },
        Fake {
            declines: Some("valset"),
            ..Fake::default()
        },
        welcomed(Welcome::Failed),
        welcomed(Welcome::Silent),
        welcomed(Welcome::Closed),
    ]
}

fn a_name(text: &str) -> bool {
    let known = ["pond", "Ada", "Claude", "ChatGPT", "Acme"];
    known.contains(&text)
        || team::names().contains(&text)
        || team::rooms().iter().any(|room| room == text)
}

fn every_word(fake: &Fake) -> Vec<String> {
    let stopped = run(fake, new()).err();
    let mut words: Vec<String> = stopped.into_iter().collect();
    for step in fake.showings.borrow_mut().drain(..).flatten() {
        words.extend([step.title, step.caption, step.about]);
        words.extend(step.parts.into_iter().map(|part| part.title));
    }
    let allows = fake.allows.take();
    for input in allows.into_iter().chain(fake.asked.take()) {
        words.extend([input.title, input.caption]);
        if let InputKind::Choose { choices, .. } = input.kind {
            let rows = choices.into_iter();
            words.extend(rows.flat_map(|row| [row.title, row.caption]));
        }
    }
    words.append(&mut fake.chain.borrow_mut().notices);
    words.retain(|text| !text.is_empty() && !a_name(text));
    words
}

fn hangul(text: &str) -> bool {
    text.chars().any(|c| ('가'..='힣').contains(&c))
}

#[test]
fn every_word_is_in_the_language_the_founder_reads() {
    for (nth, fake) in foundings().into_iter().enumerate() {
        for text in every_word(&fake) {
            assert!(!hangul(&text), "founding {nth} in English says {text:?}");
        }
    }
    for (nth, fake) in foundings().into_iter().enumerate() {
        let fake = Fake {
            language: "ko",
            ..fake
        };
        for text in every_word(&fake) {
            assert!(hangul(&text), "founding {nth} in Korean says {text:?}");
        }
    }
}

#[test]
fn what_a_provider_or_a_program_said_is_kept_under_a_korean_sentence() {
    let korean = |fake: Fake| Fake {
        language: "ko",
        ..fake
    };
    let failed = korean(welcomed(Welcome::Failed));
    assert_eq!(
        run(&failed, new()).unwrap_err(),
        "AI의 답을 받지 못했습니다: No model account available"
    );
    let declined = korean(Fake {
        declines: Some("valset"),
        ..Fake::default()
    });
    assert_eq!(
        run(&declined, new()).unwrap_err(),
        "valset 프로그램이 받아들이지 않았습니다: no such row"
    );
    let refused = korean(Fake {
        refuses: Some(REFUSED),
        ..unpooled(vec![
            choose(KEY),
            Reply::Text("sk-old".into()),
            choose("later"),
        ])
    });
    run(&refused, new()).unwrap();
    let asked = refused.asked.borrow();
    let told = format!("로그인하지 못했습니다: {REFUSED}. ");
    assert!(asked[2].caption.starts_with(&told), "{}", asked[2].caption);
}
