//! The network's own words on a `MockChain` beside ownership: who puts them, what a line has to fit,
//! and what a screen is answered as its reader's languages and its own come together.
use ::program::{Error, MockChain, MockHost, Origin, code};
use ownership::Op as OwnershipOp;
use ownership_role::{Letting, Party};
use profile_trait::{Has, Query as Asked, Reply as Answered, Screen};

use super::{EDDY, ORTHORY, TECH};
use crate::*;

fn key(account: u64) -> Vec<u8> {
    format!("key-{account}").into_bytes()
}

fn chain() -> MockChain {
    let mut chain = MockChain::default();
    chain.seat::<Profile>(PROGRAM);
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    identity_role::mock::answer_identity(&chain);
    chain.register(PROGRAM, 900);
    for account in [ORTHORY, EDDY, TECH] {
        chain.hold(key(account), account);
    }
    chain
}

fn owned() -> MockChain {
    let chain = chain();
    let owners = OwnershipOp::CreateGroup {
        name: "Owners".into(),
        manager: Party::Account(ORTHORY),
        members: vec![ORTHORY, EDDY],
    };
    let made = chain.submit(Origin::Signed(key(ORTHORY)), ownership::PROGRAM, &owners);
    let group = abi::decode(&made.unwrap()).unwrap();
    let named = OwnershipOp::NameOwners { group };
    let vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    chain.submit(vote, ownership::PROGRAM, &named).unwrap();
    chain
}

fn wording(name: &str, english: &str, line: &str) -> Wording {
    Wording {
        of: "a-view".into(),
        name: name.into(),
        english: english.into(),
        line: line.into(),
    }
}

fn say(chain: &MockChain, by: u64, language: &str, lines: Vec<Wording>) -> Result<(), Error> {
    let op = Op::Say {
        language: language.into(),
        lines,
    };
    chain
        .submit(Origin::Signed(key(by)), PROGRAM, &op)
        .map(drop)
}

fn spoken(chain: &MockChain, languages: &[&str], own: &[&str], of: &[&str]) -> Spoken {
    let owned = |tags: &[&str]| tags.iter().map(|tag| (*tag).to_owned()).collect();
    let asked = Query::Spoken {
        languages: owned(languages),
        own: owned(own),
        of: owned(of),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::Spoken(spoken) => spoken,
        other => panic!("{other:?}"),
    }
}

fn said(chain: &MockChain, language: &str) -> Vec<(String, String, String)> {
    let asked = Query::Said {
        language: language.into(),
        of: "a-view".into(),
        page: PageRequest::every(),
    };
    let Reply::Said(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Said answers a page");
    };
    let lines = page.items.into_iter();
    lines
        .map(|line| (line.name, line.english, line.line))
        .collect()
}

#[test]
fn an_owner_puts_the_first_words_and_then_whom_the_owners_let_in() {
    let chain = owned();
    let save = |line: &str| vec![wording("save", "Save", line)];
    let refused = |by| say(&chain, by, "ja", save("保存")).unwrap_err().code;
    assert_eq!(refused(TECH), code::UNAUTHORIZED);
    say(&chain, ORTHORY, "ja", save("保存")).unwrap();
    say(&chain, EDDY, "ja", save("保存する")).unwrap();
    assert_eq!(refused(TECH), code::UNAUTHORIZED);
    let let_in = OwnershipOp::LetWrite {
        program: PROGRAM.into(),
        key: SAY_KEY.into(),
        name: "Who words the screens".into(),
        to: Letting::Amended {
            add: vec![Party::Account(TECH)],
            remove: vec![],
        },
        like: None,
    };
    let by_eddy = Origin::Signed(key(EDDY));
    chain.submit(by_eddy, ownership::PROGRAM, &let_in).unwrap();
    say(&chain, TECH, "ja", save("保存")).unwrap();
    assert_eq!(
        said(&chain, "ja"),
        [("save".into(), "Save".into(), "保存".into())]
    );
}

#[test]
fn no_one_puts_words_where_the_vote_named_no_owners() {
    let refused = say(
        &chain(),
        ORTHORY,
        "ja",
        vec![wording("save", "Save", "保存")],
    );
    assert!(refused.unwrap_err().message.contains("NameOwners"));
}

#[test]
fn a_line_is_kept_only_where_it_fits_the_english_it_is_put_for() {
    let chain = owned();
    let rooms = "{by} left {n, plural, one {# room} other {# rooms}}";
    let lines = vec![
        wording("save", "Save", "保存"),
        wording("left", rooms, "{by}が出ました"),
        wording("gone", "{by} is gone", "{who}はいません"),
        wording("", "Send", "送信"),
    ];
    let refused = say(&chain, ORTHORY, "ja", lines).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    for named in [
        "a-view, left: ",
        "leaves out {n}",
        "a-view, gone: ",
        "names its crate",
    ] {
        assert!(refused.message.contains(named), "{}", refused.message);
    }
    assert_eq!(said(&chain, "ja"), [], "all of an op's lines or none");
    let in_language = |tag: &str| {
        let refused = say(&chain, ORTHORY, tag, vec![wording("save", "Save", "x")]);
        refused.unwrap_err().message
    };
    assert!(in_language("PT_br").contains("is written \"pt-BR\""));
    assert!(in_language("japanese").contains("no language"));
}

#[test]
fn lines_for_two_versions_of_a_sentence_stand_side_by_side_until_each_is_taken_away() {
    let chain = owned();
    let put = |english: &str, line: &str| {
        say(&chain, ORTHORY, "ja", vec![wording("save", english, line)]).unwrap();
    };
    put("Save", "保存");
    put("Save changes", "変更を保存");
    assert_eq!(said(&chain, "ja").len(), 2);
    put("Save", "");
    assert_eq!(
        said(&chain, "ja"),
        [("save".into(), "Save changes".into(), "変更を保存".into())]
    );
    let speaks = || spoken(&chain, &["ja"], &[], &["a-view"]);
    assert_eq!(speaks().language, "ja");
    put("Save changes", "");
    assert_eq!(
        (speaks().language.as_str(), speaks().worded),
        ("en", vec![])
    );
}

#[test]
fn a_reader_is_spoken_to_in_the_first_language_the_screen_or_the_network_has() {
    let chain = owned();
    let line = |of: &str, line: &str| Wording {
        of: of.into(),
        ..wording("save", "Save", line)
    };
    say(
        &chain,
        ORTHORY,
        "ja",
        vec![line("a-view", "保存"), line("view", "保存")],
    )
    .unwrap();
    say(&chain, ORTHORY, "ko", vec![line("view", "담기")]).unwrap();
    let hears =
        |languages: &[&str]| spoken(&chain, languages, &["ko"], &["a-view", "view", "design"]);

    let japanese = hears(&["ja-JP", "ko"]);
    assert_eq!(japanese.language, "ja");
    assert_eq!(japanese.worded, [("a-view".into(), 1), ("view".into(), 1)]);
    assert_eq!(japanese.numbers.unwrap().between, ",");

    let korean = hears(&["fr", "ko-KR", "ja"]);
    assert_eq!(
        (korean.language.as_str(), korean.worded),
        ("ko", vec![("view".into(), 2)])
    );
    assert_eq!(hears(&["fr"]).language, "en");
    assert_eq!(hears(&[]).language, "en");
    let its_own_crate_has_none = spoken(&chain, &["ja"], &["ko"], &["design", "a-view"]);
    assert_eq!(its_own_crate_has_none.language, "en");
}

#[test]
fn a_line_that_says_what_stands_moves_nothing_and_a_page_lists_every_crate_with_words() {
    let chain = owned();
    let save = || vec![wording("save", "Save", "保存")];
    say(&chain, ORTHORY, "ja", save()).unwrap();
    say(&chain, ORTHORY, "ja", save()).unwrap();
    say(
        &chain,
        ORTHORY,
        "de",
        vec![wording("save", "Save", "Sichern")],
    )
    .unwrap();
    let asked = Query::Worded {
        page: PageRequest::every(),
    };
    let Reply::Worded(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Worded answers a page");
    };
    let worded = |language: &str, revision| Worded {
        of: "a-view".into(),
        language: language.into(),
        revision,
    };
    assert_eq!(page.items, [worded("de", 2), worded("ja", 1)]);
}

#[test]
fn each_language_the_network_has_lines_in_is_listed_with_its_line_for_the_sentence_asked() {
    let chain = owned();
    let calls_itself = |line: &str| wording("this_language", "English", line);
    let save = |line: &str| wording("save", "Save", line);
    let japanese = vec![calls_itself("日本語"), save("保存")];
    say(&chain, ORTHORY, "ja", japanese).unwrap();
    say(&chain, ORTHORY, "de", vec![save("Sichern")]).unwrap();
    let of_another = Wording {
        of: "view".into(),
        ..save("Enregistrer")
    };
    say(&chain, ORTHORY, "fr", vec![of_another]).unwrap();
    let asked = Query::Languages {
        of: "a-view".into(),
        name: "this_language".into(),
    };
    let languages = vec![
        ("de".to_owned(), None),
        ("fr".to_owned(), None),
        ("ja".to_owned(), Some("日本語".to_owned())),
    ];
    let reply: Reply = chain.query(PROGRAM, &asked).unwrap();
    assert_eq!(reply, Reply::Languages(languages));
}

/// How often each crate was worded, the lines of a page, and where the next one starts.
type SaidOn = (Vec<(String, u64)>, Vec<String>, Option<Vec<u8>>);

fn said_on(chain: &MockChain, has: Option<Has>, page: PageRequest) -> SaidOn {
    let screen = Screen {
        languages: vec!["ja".into()],
        own: vec!["ko".into()],
        of: vec!["view".into(), "a-view".into(), "kit".into()],
    };
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let asked = Asked::Said { screen, has, page };
    let Ok(Answered::Said(said)) = profile_trait::answer::<Profile>(&ctx, asked) else {
        panic!("Said answers what a screen says");
    };
    assert_eq!(said.spoken.language, "ja");
    let lines = said.lines.items.into_iter().map(|line| line.line);
    (said.spoken.worded, lines.collect(), said.lines.next)
}

#[test]
fn a_screen_is_answered_the_lines_of_each_crate_it_has_not_as_they_stand() {
    let chain = owned();
    let of = |of: &str, name: &str, line: &str| Wording {
        of: of.into(),
        ..wording(name, "Save", line)
    };
    let first = vec![
        of("a-view", "save", "保存"),
        of("view", "keep", "残す"),
        of("view", "save", "保存する"),
    ];
    say(&chain, ORTHORY, "ja", first).unwrap();
    let (worded, lines, next) = said_on(&chain, None, PageRequest::every());
    assert_eq!(lines, ["保存", "残す", "保存する"]);
    assert_eq!(next, None);

    let mut paged = Vec::new();
    let mut after = None;
    loop {
        let (_, lines, next) = said_on(&chain, None, PageRequest::resume(after, 1));
        paged.extend(lines);
        after = next;
        if after.is_none() {
            break;
        }
    }
    assert_eq!(paged, lines, "a line at a time");

    let has = |language: &str| {
        let language = language.to_owned();
        let worded = worded.clone();
        Some(Has { language, worded })
    };
    let every = PageRequest::every;
    assert!(said_on(&chain, has("ja"), every()).1.is_empty());
    assert_eq!(said_on(&chain, has("ko"), every()).1, lines);
    say(&chain, ORTHORY, "ja", vec![of("a-view", "save", "記録")]).unwrap();
    assert_eq!(said_on(&chain, has("ja"), every()).1, ["記録"]);
}

#[test]
fn the_item_the_owners_let_others_in_at_is_named_by_the_contract() {
    assert_eq!(crate::state::SAY.key(), SAY_KEY.as_bytes());
    assert_eq!(SAY_KEY, "say");
    assert_eq!(MockHost::role(abi::role::OWNERSHIP), ownership::PROGRAM);
}
