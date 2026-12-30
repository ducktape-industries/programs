//! What a view says to a reader whose language it does not bring, or whose network words it better: played by a reader's
//! languages and a network's answers, read off the screen.
use profile_trait::{Has, Numbers, Query, Reply, Said, Spoken, Wording};
use serde::{Deserialize, Serialize};

use crate::methods;
use crate::prelude::*;
use crate::sentence::{Given, Line, Pack, Written, said_with};
use crate::testing::{FakeHost, Standings, TestAppContext};
use crate::wire;

type Asked = methods::Query<profile_trait::Asked>;

const ENGLISH: Written<'static> = Written {
    plurals: "one: i = 1 and v = 0",
    between: ",",
    zero: '0',
    last: 3,
    others: 3,
    least: 1,
};
const KOREAN: Written<'static> = Written {
    plurals: "",
    ..ENGLISH
};
pub(crate) const OURS: Pack = Pack {
    of: "letters-view",
    languages: &[("en", ENGLISH), ("ko", KOREAN)],
    manifest: &[],
};
/// What the manifest of a view of [`OURS`] shows.
pub(crate) const IN_THE_MANIFEST: Pack = Pack {
    of: "letters-view/manifest",
    ..OURS
};
const KIT: Pack = Pack {
    of: "kit",
    languages: &[("en", ENGLISH), ("ko", KOREAN)],
    manifest: &[],
};
pub(crate) const SEND: Line = line(&OURS, "send", &["Send", "보내기"], true);
const SIGN: Line = line(&OURS, "sign", &["Sign", "서명"], false);
const LEFT: Line = line(
    &OURS,
    "left",
    &[
        "{n, plural, one {# letter} other {# letters}}",
        "편지 {n}통",
    ],
    true,
);
const CLOSE: Line = line(&KIT, "close", &["Close", "닫기"], true);

pub(crate) const fn line(
    pack: &'static Pack,
    name: &'static str,
    lines: &'static [&'static str],
    is_open: bool,
) -> Line {
    Line {
        pack,
        name,
        lines,
        is_open,
    }
}

/// A sentence its crate brings in English and Korean.
pub(crate) const fn in_both(lines: &'static [&'static str]) -> Words {
    Words::of(line(&OURS, "in_both", lines, true))
}

#[derive(Default, Serialize, Deserialize)]
struct Letters {}

impl View for Letters {
    const NAME: &'static str = "Letters";
    const PACK: Option<&'static Pack> = Some(&OURS);
    const CAPABILITIES: &'static [methods::Capability] = &[methods::Capability::Host];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.observe_self(|_, _, cx| cx.set_title(CLOSE.said()))
            .detach();
    }
}

impl Render for Letters {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .child(SEND.said())
            .child(SIGN.said())
            .child(said_with(LEFT, &[("n", Given::Number(3))]))
            .child(CLOSE.said())
    }
}

/// A network with Japanese for every sentence but the kit's, and each question it was asked.
#[derive(Clone)]
pub(crate) struct Network {
    lines: std::rc::Rc<std::cell::RefCell<Vec<Wording>>>,
    asked: std::rc::Rc<std::cell::RefCell<Vec<Query>>>,
}

fn wording(line: Line, says: &str) -> Wording {
    Wording {
        of: line.pack.of.into(),
        name: line.name.into(),
        english: line.english().into(),
        line: says.into(),
    }
}

impl Network {
    fn new(lines: &[Wording]) -> Self {
        Self {
            lines: std::rc::Rc::new(lines.to_vec().into()),
            asked: Default::default(),
        }
    }

    pub(crate) fn in_japanese() -> Self {
        Self::new(&[
            wording(SEND, "送信"),
            wording(SIGN, "拒否"),
            wording(LEFT, "手紙{n}通"),
        ])
    }

    pub(crate) fn answers(
        &self,
        host: &FakeHost,
        language: &'static str,
    ) -> Standings<profile_trait::Asked> {
        let network = self.clone();
        host.handle::<Asked>(move |query| Ok(network.answer(query, language)));
        host.stand::<profile_trait::Asked>()
    }

    fn answer(&self, query: Query, language: &str) -> Reply {
        self.asked.borrow_mut().push(query.clone());
        let Query::Said { screen, has, .. } = query else {
            panic!("the kit asks no {query:?}")
        };
        let lines = self.lines.borrow();
        let has_lines = |of: &String| lines.iter().any(|line| line.of == *of);
        let worded: Vec<(String, u64)> = (screen.of.into_iter().filter(has_lines))
            .map(|of| (of, lines.len() as u64))
            .collect();
        let had = has.filter(|has| has.language == language);
        let had = had.map(|has| has.worded).unwrap_or_default();
        let lacks = |line: &&Wording| {
            let mut moved = worded.iter().filter(|worded| !had.contains(worded));
            moved.any(|(of, _)| line.of == *of)
        };
        let items = lines.iter().filter(lacks).cloned().collect();
        Reply::Said(Said {
            spoken: Spoken {
                language: language.into(),
                numbers: Some(Numbers {
                    plurals: String::new(),
                    between: ",".into(),
                    zero: "0".into(),
                    last: 3,
                    others: 3,
                    least: 1,
                }),
                worded,
            },
            lines: store::PageRows { items, next: None },
        })
    }

    fn asked(&self) -> Vec<Query> {
        std::mem::take(&mut self.asked.borrow_mut())
    }
}

fn opened(languages: &[&str]) -> TestAppContext {
    let mut cx = TestAppContext::new();
    cx.simulate_locale(languages);
    cx
}

#[test]
fn a_reader_is_spoken_to_in_the_first_language_of_theirs_the_view_brings() {
    let said = |languages: &[&str]| {
        let mut cx = opened(languages);
        cx.open::<Letters>();
        cx.texts()
    };
    let korean = ["보내기", "서명", "편지 3통", "닫기"];
    let english = ["Send", "Sign", "3 letters", "Close"];
    assert_eq!(said(&["ko-KR", "en-US"]), korean);
    assert_eq!(said(&["ja", "ko"]), korean, "no network has Japanese here");
    assert_eq!(said(&["en-GB", "ko"]), english);
    assert_eq!(said(&["ja"]), english);
    assert_eq!(said(&[]), english);
}

#[test]
fn a_view_speaks_a_language_its_network_puts_and_no_line_of_a_sentence_no_network_may_word() {
    let network = Network::in_japanese();
    let mut cx = opened(&["ja-JP", "ko"]);
    let _stands = network.answers(&cx.host(), "ja");
    cx.open::<Letters>();
    assert_eq!(cx.texts(), ["送信", "Sign", "手紙3通", "Close"]);
}

#[test]
fn nothing_is_drawn_until_the_network_says_whether_it_has_the_language_and_any_answer_ends_that() {
    let network = Network::in_japanese();
    let mut cx = opened(&["ja"]);
    cx.host().never::<Asked>();
    cx.open::<Letters>();
    assert_eq!(cx.root(), &wire::Node::empty());
    let _stands = network.answers(&cx.host(), "ja");
    cx.host().answer_held::<Asked>();
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["送信", "Sign", "手紙3通", "Close"]);

    let mut cx = opened(&["ja"]);
    cx.host().never::<Asked>();
    cx.open::<Letters>();
    assert_eq!(cx.root(), &wire::Node::empty());
    (cx.host()).refuse::<Asked>(methods::refusal::NOT_CONNECTED, "no node");
    cx.host().answer_held::<Asked>();
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["Send", "Sign", "3 letters", "Close"]);

    let mut cx = opened(&["ko"]);
    cx.host().never::<Asked>();
    cx.open::<Letters>();
    assert_eq!(cx.texts(), ["보내기", "서명", "편지 3통", "닫기"]);
}

#[test]
fn a_view_goes_on_in_the_words_of_the_state_it_is_given_and_waits_where_that_has_none() {
    let mut older = opened(&["ja"]);
    older.open::<Letters>();
    let state = older.snapshot().unwrap();

    let network = Network::in_japanese();
    let mut cx = opened(&["ja"]);
    cx.host().never::<Asked>();
    cx.restore::<Letters>(&state).unwrap();
    assert_eq!(cx.root(), &wire::Node::empty());
    let _stands = network.answers(&cx.host(), "ja");
    cx.host().answer_held::<Asked>();
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["送信", "Sign", "手紙3通", "Close"]);
    let state = cx.snapshot().unwrap();

    let mut cx = opened(&["ja"]);
    cx.host().never::<Asked>();
    cx.host().never::<methods::StoreGet>();
    cx.restore::<Letters>(&state).unwrap();
    assert_eq!(cx.texts(), ["送信", "Sign", "手紙3通", "Close"]);

    let mut cx = opened(&["ko"]);
    cx.host().never::<Asked>();
    cx.restore::<Letters>(&state).unwrap();
    assert_eq!(cx.texts(), ["보내기", "서명", "편지 3통", "닫기"]);
}

#[test]
fn a_view_opens_in_the_words_it_closed_in_with_no_node_to_ask() {
    let network = Network::in_japanese();
    let mut cx = opened(&["ja"]);
    let stands = network.answers(&cx.host(), "ja");
    cx.open::<Letters>();
    cx.close();
    drop(stands);
    cx.host().never::<Asked>();
    cx.open::<Letters>();
    assert_eq!(cx.texts(), ["送信", "Sign", "手紙3通", "Close"]);
}

#[test]
fn a_line_the_network_puts_is_said_at_once_and_only_what_moved_is_read() {
    let network = Network::new(&[]);
    let mut cx = opened(&["ko"]);
    let stands = network.answers(&cx.host(), "ko");
    cx.open::<Letters>();
    let last_asked = || match network.asked().pop() {
        Some(Query::Said { screen, has, .. }) => (screen.of, has),
        other => panic!("{other:?}"),
    };
    let has = |worded: &[(&str, u64)]| {
        let worded = worded.iter().map(|(of, at)| ((*of).to_owned(), *at));
        Some(Has {
            language: "ko".into(),
            worded: worded.collect(),
        })
    };
    assert_eq!(last_asked().0, ["letters-view", "kit"]);
    network.lines.borrow_mut().push(wording(CLOSE, "접기"));
    stands.moved();
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["보내기", "서명", "편지 3통", "접기"]);
    assert_eq!(last_asked().1, has(&[]));
    network.lines.borrow_mut().clear();
    stands.moved();
    cx.run_until_parked();
    assert_eq!(last_asked().1, has(&[("kit", 1)]));
    assert_eq!(cx.texts(), ["보내기", "서명", "편지 3통", "닫기"]);
    assert_eq!(
        cx.host().requests::<methods::HostTitle>(),
        ["닫기", "접기", "닫기"],
        "what the app shows of the view elsewhere is said again too"
    );
}
