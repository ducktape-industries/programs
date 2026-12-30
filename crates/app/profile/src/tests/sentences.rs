//! What a running program's screen says as `Sentences` answers it: read out of the program's code through a fake
//! programs role, each beside the line this network has for it.
use ::program::{Env, MockHost, Program, code};
use programs_role::{Query as Asked, Section, mock};

use super::env;
use crate::state::WORDINGS;
use crate::*;

const TALLY: &str = "yourteam/tally";
const NO_SCREEN: &str = "yourteam/counter";
const CARRIED: &str = r#"{"closed":["give_away"],"languages":["en","ko"],"of":"tally-view","sentences":{"give_away":"Give it away","left":"{by} left","save":"Save"}}
{"closed":[],"languages":["en"],"of":"tally-view/manifest","sentences":{"tally":"Tally"}}
"#;

fn host() -> MockHost {
    let host = MockHost::default();
    host.borrow_mut().siblings.insert(
        MockHost::role(abi::role::PROGRAMS),
        Box::new(|_: Env, request: &[u8]| {
            let Asked::Carries {
                programs, sections, ..
            } = abi::decode(request).unwrap()
            else {
                panic!("profile asks programs only Carries");
            };
            assert_eq!(sections, ["ducktape.words"]);
            let carried = mock::carries(programs, |program| match program {
                TALLY => Some(vec![Section::Read(CARRIED.into())]),
                NO_SCREEN => Some(vec![Section::Absent]),
                _ => None,
            });
            Ok(abi::encode(&carried))
        }),
    );
    let place = |name: &str, english: &str| {
        let of = "tally-view".to_owned();
        ("ja".to_owned(), of, name.to_owned(), english.to_owned())
    };
    let ctx = host.exec(env());
    WORDINGS.put(&ctx, &place("save", "Save"), &"保存".to_owned());
    WORDINGS.put(&ctx, &place("left", "{by} went"), &"{by}退出".to_owned());
    host
}

fn asked(program: &str, of: Option<&str>, language: &str, page: PageRequest) -> Query {
    Query::Sentences {
        program: program.into(),
        of: of.map(str::to_owned),
        language: language.into(),
        page,
    }
}

fn answer(host: &MockHost, query: Query) -> Result<PageResponse<Sentence>, ::program::Error> {
    match Profile::query(&host.query(env()), query)? {
        Reply::Sentences(page) => Ok(page),
        other => panic!("{other:?}"),
    }
}

fn names(page: &PageResponse<Sentence>) -> Vec<&str> {
    page.items.iter().map(|said| said.name.as_str()).collect()
}

#[test]
fn a_screens_sentences_are_answered_as_text_with_the_line_that_stands_for_each() {
    let host = host();
    let all = answer(&host, asked(TALLY, None, "ja", PageRequest::every())).unwrap();
    let sentence = |of: &str, name: &str, english: &str, line: Option<&str>| Sentence {
        of: of.into(),
        name: name.into(),
        english: english.into(),
        line: line.map(str::to_owned),
        brought: false,
        closed: name == "give_away",
    };
    let own = "tally-view";
    let expected = [
        sentence(own, "give_away", "Give it away", None),
        sentence(own, "left", "{by} left", None),
        sentence(own, "save", "Save", Some("保存")),
        sentence("tally-view/manifest", "tally", "Tally", None),
    ];
    assert_eq!(all.items, expected, "a line for an earlier English is none");
    let korean = answer(&host, asked(TALLY, None, "ko", PageRequest::every())).unwrap();
    let brought: Vec<bool> = korean.items.iter().map(|said| said.brought).collect();
    assert_eq!(brought, [true, true, true, false], "each crate for itself");
}

#[test]
fn one_crates_sentences_come_a_page_at_a_time_until_none_is_left() {
    let host = host();
    let of_the_view = |page| asked(TALLY, Some("tally-view"), "ja", page);
    let first = answer(&host, of_the_view(PageRequest::first(2))).unwrap();
    assert_eq!(names(&first), ["give_away", "left"]);
    let rest = PageRequest::resume(first.next.clone(), 2);
    let second = answer(&host, of_the_view(rest)).unwrap();
    assert_eq!(names(&second), ["save"]);
    assert_eq!(second.next, None);
    let elsewhere = asked(TALLY, None, "ja", PageRequest::resume(first.next, 2));
    assert_eq!(answer(&host, elsewhere).unwrap_err().code, code::STALE);
}

#[test]
fn what_no_screen_says_is_refused_with_what_to_ask_instead() {
    let host = host();
    let refused = |program: &str, of: Option<&str>, language: &str| {
        let query = asked(program, of, language, PageRequest::every());
        answer(&host, query).unwrap_err()
    };
    let no_such_crate = refused(TALLY, Some("tally"), "ja");
    assert_eq!(no_such_crate.code, code::NOT_FOUND);
    let named = "tally-view, tally-view/manifest";
    assert!(no_such_crate.message.contains(named), "{no_such_crate:?}");
    assert_eq!(refused(NO_SCREEN, None, "ja").code, code::NOT_FOUND);
    let not_running = refused("tally", None, "ja").message;
    assert!(
        not_running.contains("no program tally runs"),
        "{not_running}"
    );
    assert_eq!(refused(TALLY, None, "JA").code, code::INVALID_INPUT);
}
