//! What a program answers of each key of a set that changes as the view goes: a query of many keys,
//! answered of each in the order asked, asked some keys at a time. Each of those questions stands on
//! the node by itself.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::stamped::Stamped;
use crate::{Context, Standing};

/// The slot of the view that holds it.
pub type Of<V, K, T> = fn(&mut V) -> &mut Each<K, T>;

struct Page<K> {
    keys: Rc<[K]>,
    _stands: Standing,
}

pub struct Each<K, T> {
    heard: Stamped<BTreeMap<K, T>>,
    pages: Vec<Page<K>>,
}

impl<K: Ord, T> Default for Each<K, T> {
    fn default() -> Self {
        Each {
            heard: Stamped::default(),
            pages: Vec::new(),
        }
    }
}

impl<K: Ord + Clone + 'static, T: PartialEq + 'static> Each<K, T> {
    /// What was heard of each key so far; one asked and not answered yet is not in it.
    pub fn heard(&self) -> &BTreeMap<K, T> {
        &self.heard
    }

    /// Another number once anything heard is otherwise.
    pub fn stamp(&self) -> u64 {
        self.heard.stamp()
    }

    /// Follows `keys` and no others, `limit` to a question. A question that is refused leaves its keys
    /// as they were heard.
    pub fn follow<V: 'static, A>(
        &mut self,
        keys: &BTreeSet<K>,
        limit: usize,
        cx: &mut Context<V>,
        ask: impl Fn(Vec<K>) -> A,
        of: Of<V, K, T>,
    ) where
        A: program::Ask<Reply = Vec<T>> + 'static,
    {
        let lets_go = self.heard.keys().any(|key| !keys.contains(key));
        if lets_go {
            self.heard.retain(|key, _| keys.contains(key));
        }
        let held = std::mem::take(&mut self.pages);
        let asked = |page: &[K]| {
            let page: Rc<[K]> = page.into();
            let asked = page.clone();
            let stands = cx.watch(ask(page.to_vec()), move |view, answer, cx| {
                let landed = answer.is_ok_and(|answers| of(view).landed(&asked, answers));
                if landed {
                    cx.notify();
                }
            });
            Page {
                keys: page,
                _stands: stands,
            }
        };
        self.pages = paged(keys, limit, held, |page| &page.keys, asked);
    }

    fn landed(&mut self, asked: &[K], answers: Vec<T>) -> bool {
        let is_news = |(key, now): &(K, T)| self.heard.get(key) != Some(now);
        let answered = asked.iter().cloned().zip(answers);
        let news: Vec<(K, T)> = answered.filter(is_news).collect();
        let moved = !news.is_empty();
        if moved {
            self.heard.extend(news);
        }
        moved
    }
}

/// `keys`, `limit` to a question. A full page all of whose keys are still asked stays the question it
/// is, so a key that comes or goes asks its own page and the last one.
pub(crate) fn paged<K: Ord + Clone, P>(
    keys: &BTreeSet<K>,
    limit: usize,
    held: Vec<P>,
    keys_of: impl Fn(&P) -> &[K],
    mut asked: impl FnMut(&[K]) -> P,
) -> Vec<P> {
    let stays = |page: &P| {
        let page = keys_of(page);
        page.len() == limit && page.iter().all(|key| keys.contains(key))
    };
    let (mut pages, mut others): (Vec<P>, Vec<P>) = held.into_iter().partition(stays);
    let placed: BTreeSet<&K> = pages.iter().flat_map(&keys_of).collect();
    let rest = keys.iter().filter(|key| !placed.contains(key));
    let rest: Vec<K> = rest.cloned().collect();
    for page in rest.chunks(limit) {
        let same = others.iter().position(|other| keys_of(other) == page);
        pages.push(match same {
            Some(at) => others.swap_remove(at),
            None => asked(page),
        });
    }
    pages
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::methods::{Capability, Query};
    use crate::testing::TestAppContext;
    use crate::{IntoElement, ParentElement, Render, View, Window};
    use borsh::{BorshDeserialize, BorshSerialize};
    use serde::{Deserialize, Serialize};
    use std::cell::RefCell;

    pub struct Shelves;

    impl program::Program for Shelves {
        const NAME: &'static str = "shelves";
        type Op = ();
        type Query = Asked;
        type Reply = Said;

        fn execute(_: &program::ExecCtx, _: Self::Op) -> Result<(), program::Error> {
            unreachable!()
        }

        fn query(_: &program::QueryCtx, _: Self::Query) -> Result<Self::Reply, program::Error> {
            unreachable!()
        }
    }

    #[derive(Clone, Debug, BorshSerialize, BorshDeserialize, ::program::Ask)]
    #[ask(Shelves)]
    pub enum Asked {
        #[ask(Said::Holding(Vec<String>))]
        Holding { books: Vec<u64> },
    }

    #[derive(Clone, Debug, BorshSerialize, BorshDeserialize)]
    pub enum Said {
        Holding(Vec<String>),
    }

    #[derive(Default, Serialize, Deserialize)]
    struct Reader {
        #[serde(skip)]
        shelves: Each<u64, String>,
    }

    impl Reader {
        fn follow(&mut self, books: &[u64], cx: &mut Context<Self>) {
            let books = books.iter().copied().collect();
            let ask = |books| ask::Holding { books };
            (self.shelves).follow(&books, 2, cx, ask, |view| &mut view.shelves);
        }
    }

    impl View for Reader {
        const NAME: &'static str = "Reader";
        const CAPABILITIES: &'static [Capability] = &[Capability::Program, Capability::Host];
        fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
            self.follow(&[1, 2, 3, 4, 5], cx);
        }
    }

    impl Render for Reader {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let heard = self.shelves.heard();
            let said = heard.iter().map(|(book, shelf)| format!("{book} {shelf}"));
            crate::div().child(said.collect::<Vec<_>>().join(", "))
        }
    }

    /// The shelf each book is on, and the book it refuses to say anything of.
    #[derive(Default)]
    struct Library {
        shelf: BTreeMap<u64, &'static str>,
        refuses: Option<u64>,
    }

    fn library(cx: &mut TestAppContext) -> Rc<RefCell<Library>> {
        let library = Rc::new(RefCell::new(Library::default()));
        let answers = library.clone();
        cx.host()
            .handle::<Query<Shelves>>(move |Asked::Holding { books }| {
                let library = answers.borrow();
                if books.iter().any(|book| Some(*book) == library.refuses) {
                    return Err(crate::host::Error {
                        code: "forbidden".into(),
                        message: "this account may not read it".into(),
                    });
                }
                let on = |book| library.shelf.get(&book).copied().unwrap_or("A");
                let held = books.into_iter().map(|book| on(book).to_owned());
                Ok(Said::Holding(held.collect()))
            });
        library
    }

    fn asked(cx: &TestAppContext) -> Vec<Vec<u64>> {
        let asked = cx.host().requests::<Query<Shelves>>().into_iter();
        asked.map(|Asked::Holding { books }| books).collect()
    }

    #[test]
    fn a_key_that_comes_or_goes_asks_its_own_page_and_the_last_one_alone() {
        let mut cx = TestAppContext::new();
        library(&mut cx);
        let _node = cx.host().stand::<Shelves>();
        let view = cx.open::<Reader>();
        cx.run_until_parked();
        assert_eq!(asked(&cx), [vec![1, 2], vec![3, 4], vec![5]]);
        assert_eq!(cx.texts(), ["1 A, 2 A, 3 A, 4 A, 5 A"]);
        let follow = |cx: &mut TestAppContext, books: &[u64]| {
            let before = asked(cx).len();
            cx.update(&view, |view, _, cx| view.follow(books, cx));
            let drawn = cx.texts();
            cx.run_until_parked();
            (asked(cx).split_off(before), drawn)
        };
        let (came, meanwhile) = follow(&mut cx, &[1, 2, 3, 4, 5, 6]);
        assert_eq!(came, [[5, 6]]);
        assert_eq!(
            meanwhile,
            ["1 A, 2 A, 3 A, 4 A, 5 A"],
            "5 stays as it was heard while its page is asked"
        );
        let (went, _) = follow(&mut cx, &[1, 3, 4, 5, 6]);
        assert_eq!(went, [[1]]);
        let (as_before, _) = follow(&mut cx, &[1, 3, 4, 5, 6]);
        assert_eq!(as_before, Vec::<Vec<u64>>::new());
        cx.update(&view, |_, _, cx| cx.notify());
        cx.run_until_parked();
        assert_eq!(cx.texts(), ["1 A, 3 A, 4 A, 5 A, 6 A"]);
    }

    #[test]
    fn a_page_that_is_refused_leaves_its_keys_as_they_were_heard_and_the_others_move_on() {
        let mut cx = TestAppContext::new();
        let library = library(&mut cx);
        let node = cx.host().stand::<Shelves>();
        let view = cx.open::<Reader>();
        cx.run_until_parked();
        let stamp = view.read(|view| view.shelves.stamp());
        node.moved();
        cx.run_until_parked();
        view.read(|view| assert_eq!(view.shelves.stamp(), stamp, "nothing is otherwise"));
        library.borrow_mut().shelf = BTreeMap::from([(1, "B"), (3, "C")]);
        library.borrow_mut().refuses = Some(4);
        node.moved();
        cx.run_until_parked();
        assert_eq!(cx.texts(), ["1 B, 2 A, 3 A, 4 A, 5 A"]);
        library.borrow_mut().refuses = None;
        node.moved();
        cx.run_until_parked();
        assert_eq!(cx.texts(), ["1 B, 2 A, 3 C, 4 A, 5 A"]);
        view.read(|view| assert_ne!(view.shelves.stamp(), stamp));
    }
}
