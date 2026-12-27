use super::*;
use crate::design::wanted::Wanted;
use crate::methods::{Capability, HostRandom};
use crate::testing::TestAppContext;
use serde::{Deserialize, Serialize};

const WORDS: u32 = 1;
const NAMES_IN_THEM: u32 = 2;
const WHO_IS_HERE: u32 = 3;

type Read = Loadable<Vec<u8>>;

/// A page that reads its words and beside them who is on it, and as it draws its words asks who is
/// named in them.
#[derive(Default, Serialize, Deserialize)]
struct Paper {
    #[serde(skip)]
    opens: CardOpens,
    #[serde(skip)]
    words: Read,
    #[serde(skip)]
    names: Read,
    #[serde(skip)]
    draws_names: Wanted<bool>,
    #[serde(skip)]
    here: Read,
}

impl Paper {
    fn asks(what: u32, slot: fn(&mut Self) -> &mut Read, cx: &mut Context<Self>) -> Read {
        let asked = cx.host().ask::<HostRandom>(what);
        Loadable::Loading(cx.land(asked, move |paper: &mut Self, read, cx| {
            *slot(paper) = Loadable::from(read);
            cx.notify();
        }))
    }

    fn settle(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let linked = match (self.words.ready(), self.words.failed()) {
            (Some(_), _) => Linked::Read,
            (None, Some(_)) => Linked::Missing,
            (None, None) => Linked::ToBeRead,
        };
        (self.opens).settle(linked, |paper: &mut Self| Some(&mut paper.opens), cx);
    }
}

impl View for Paper {
    const NAME: &'static str = "Paper";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host];
    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.words = Self::asks(WORDS, |paper| &mut paper.words, cx);
        self.here = Self::asks(WHO_IS_HERE, |paper| &mut paper.here, cx);
        let draws_names = self.draws_names.clone();
        cx.heed(&draws_names, |paper, _, cx| {
            paper.names = Self::asks(NAMES_IN_THEM, |paper| &mut paper.names, cx);
        })
        .detach();
        cx.observe_self(Self::settle).detach();
    }
}

impl Render for Paper {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let lacks_names = self.words.ready().is_some() & self.names.is_idle();
        if lacks_names {
            self.draws_names
                .note(|wanted| !std::mem::replace(wanted, true));
        }
        let says = |read: &Read, says: &'static str| read.ready().map(|_| says);
        let card = div()
            .id("card")
            .children(says(&self.words, "words"))
            .children(says(&self.names, "names"))
            .children(says(&self.here, "here"))
            .children(self.words.failed().map(|_| "it is gone"));
        self.opens.shows("card", card)
    }
}

fn answers_only(cx: &TestAppContext, answered: &'static [u32]) {
    cx.host().handle_or_hold::<HostRandom>(move |what| {
        let is_answered = answered.contains(&what);
        is_answered.then(|| Ok(Vec::new()))
    });
}

fn answers_what_is_held(cx: &mut TestAppContext, answered: &'static [u32]) {
    answers_only(cx, answered);
    cx.host().answer_held::<HostRandom>();
    cx.run_until_parked();
}

#[test]
fn a_card_opens_once_with_all_that_was_asked_for_it_and_stays_open() {
    let mut cx = TestAppContext::new();
    answers_only(&cx, &[]);
    let paper = cx.open::<Paper>();
    for answered in [&[][..], &[WORDS], &[WHO_IS_HERE]] {
        answers_what_is_held(&mut cx, answered);
        assert!(cx.texts().is_empty(), "{answered:?}: {:?}", cx.texts());
    }
    answers_what_is_held(&mut cx, &[NAMES_IN_THEM]);
    assert_eq!(cx.texts(), ["words", "names", "here"]);
    answers_only(&cx, &[]);
    cx.update(&paper, |paper, _, cx| {
        paper.here = Paper::asks(WHO_IS_HERE, |paper| &mut paper.here, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(
        cx.texts(),
        ["words", "names"],
        "it is read again in the card"
    );
}

#[test]
fn a_card_of_what_is_gone_says_so_and_waits_for_nothing_beside_it() {
    let mut cx = TestAppContext::new();
    answers_only(&cx, &[]);
    cx.open::<Paper>();
    cx.run_until_parked();
    assert!(cx.texts().is_empty());
    cx.host().handle_or_hold::<HostRandom>(|what| {
        let refusal = crate::host::Error::new("not_found", "there is none");
        (what == WORDS).then_some(Err(refusal))
    });
    cx.host().answer_held::<HostRandom>();
    cx.run_until_parked();
    assert_eq!(cx.texts(), ["it is gone"]);
}

#[test]
fn whatever_order_the_answers_land_in_it_opens_in_one_move() {
    for is_last_first in [false, true] {
        let mut cx = TestAppContext::new();
        answers_only(&cx, &[]);
        cx.open::<Paper>();
        answers_only(&cx, &[WORDS, NAMES_IN_THEM, WHO_IS_HERE]);
        cx.host().answer_held::<HostRandom>();
        cx.opens_in_one_move(is_last_first);
        assert_eq!(cx.texts(), ["words", "names", "here"]);
    }
}
