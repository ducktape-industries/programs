//! Whom a view asks, and for what. Each request a view can send a program leaves the program's name and
//! the request's in the view's data, where the linker keeps them only while the code that sends it is
//! kept, so what is left is what this view can send and no list says it. Pack reads it ([`of`]) and
//! writes it into the code the view is packed as ([`SECTION`]), as [`crate::schema::Calls`] beside those the
//! program itself calls, each with the part of the asked program's interface it needs
//! ([`crate::schema::part`]).
use std::collections::BTreeMap;
use std::marker::PhantomData;

use crate::answers::{self, Routes};
use crate::schema::Callee;
use crate::{Ask, Interface};

/// Whom the view in a code asks. Code with no view, or packed before views said it, has none.
pub const SECTION: &str = "ducktape.asks";

const MARK: [u8; 16] = *b"71c04ef8a92d5b36";
const MARKED: usize = 256;
const OP: &str = "op";
const QUERY: &str = "query";
const EVERY: &str = "*";
const NO_ROLE: &str = "-";
const END: u8 = b'\n';

/// What a view asks of one program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    /// The program, by the name its contract says.
    pub program: String,
    pub callee: Callee,
    /// Whether it sends the program ops: which of them, a view's code does not say.
    pub ops: bool,
    /// The queries it asks, each with the replies that answer it; none where it may ask any.
    pub queries: Option<Routes>,
}

struct Every<P>(PhantomData<P>);

impl<P: Interface> Every<P> {
    const OP: [u8; MARKED] = marked::<P>(OP, EVERY);
    const QUERY: [u8; MARKED] = marked::<P>(QUERY, EVERY);
}

struct One<A>(PhantomData<A>);

impl<A: Ask> One<A> {
    const QUERY: [u8; MARKED] = marked::<A::Program>(QUERY, A::ROUTE);
}

/// This code sends `P` ops.
pub fn every_op<P: Interface>() {
    leave(const { &Every::<P>::OP });
}

/// This code asks `P` a query that no type names, so it may be any.
pub fn every_query<P: Interface>() {
    leave(const { &Every::<P>::QUERY });
}

/// This code asks `A`.
pub fn query<A: Ask>() {
    leave(const { &One::<A>::QUERY });
}

fn leave(mark: &'static [u8; MARKED]) {
    core::hint::black_box(mark);
}

const fn marked<P: Interface>(kind: &str, asked: &str) -> [u8; MARKED] {
    let role = match P::ROLE {
        Some(role) => role,
        None => NO_ROLE,
    };
    let words = [kind, P::NAME, role, asked];
    let mut bytes = [0; MARKED];
    let mut at = 0;
    while at < MARK.len() {
        bytes[at] = MARK[at];
        at += 1;
    }
    let mut word = 0;
    while word < words.len() {
        let letters = words[word].as_bytes();
        let mut letter = 0;
        while letter < letters.len() {
            bytes[at] = letters[letter];
            at += 1;
            letter += 1;
        }
        word += 1;
        bytes[at] = if word == words.len() { END } else { b' ' };
        at += 1;
    }
    bytes
}

/// What the code of a view asks each program, by the marks it holds.
pub fn of(view: &[u8]) -> Result<Vec<Asked>, String> {
    let mut asked = BTreeMap::new();
    let marks = view.windows(MARK.len()).enumerate();
    for (at, _) in marks.filter(|(_, window)| *window == MARK) {
        let rest = &view[at + MARK.len()..];
        let said = rest.split(|byte| *byte == END).next().unwrap_or_default();
        read(said, &mut asked).ok_or_else(|| {
            let said = String::from_utf8_lossy(&said[..said.len().min(MARKED)]);
            format!("the view's code holds a mark of what it asks that says nothing: {said:?}")
        })?;
    }
    Ok(asked.into_values().collect())
}

fn read(said: &[u8], asked: &mut BTreeMap<String, Asked>) -> Option<()> {
    let mut words = str::from_utf8(said).ok()?.splitn(4, ' ');
    let (kind, program, role, request) =
        (words.next()?, words.next()?, words.next()?, words.next()?);
    let of_it = asked.entry(program.to_owned()).or_insert_with(|| Asked {
        program: program.to_owned(),
        callee: match role {
            NO_ROLE => Callee::Program(program.to_owned()),
            role => Callee::Role(role.to_owned()),
        },
        ops: false,
        queries: Some(Routes::new()),
    });
    match (kind, request) {
        (OP, EVERY) => of_it.ops = true,
        (QUERY, EVERY) => of_it.queries = None,
        (QUERY, route) => {
            let route = answers::read(route.as_bytes()).ok()?;
            if let Some(queries) = &mut of_it.queries {
                queries.extend(route);
            }
        }
        _ => return None,
    }
    Some(())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    struct Shop;

    impl Interface for Shop {
        const NAME: &'static str = "acme/shop";
        type Op = ();
        type Query = ();
        type Reply = u64;
    }

    macro_rules! asks {
        ($($name:ident, $route:literal;)*) => {$(
            struct $name;

            impl From<$name> for () {
                fn from(_: $name) {}
            }

            impl Ask for $name {
                type Program = Shop;
                type Reply = u64;
                const ROUTE: &'static str = $route;
                fn answer(reply: u64) -> Option<u64> {
                    Some(reply)
                }
                fn says_the_same(before: &u64, now: &u64) -> bool {
                    before == now
                }
            }
        )*};
    }

    asks! {
        Price, "Price Price";
        Stock, "Stock Stock Gone";
    }

    struct Clock;

    impl Interface for Clock {
        const NAME: &'static str = "clock";
        const ROLE: Option<&'static str> = Some("scheduler");
        type Op = ();
        type Query = ();
        type Reply = ();
    }

    fn routes(said: &str) -> Routes {
        answers::read(said.as_bytes()).unwrap()
    }

    #[test]
    fn a_views_code_says_whom_it_asks_by_the_marks_its_asks_leave() {
        assert_eq!(of(b"a view that asks nobody"), Ok(Vec::new()));
        let code = [
            &b"data"[..],
            &One::<Stock>::QUERY,
            b"more",
            &Every::<Clock>::QUERY,
            &One::<Price>::QUERY,
            &One::<Stock>::QUERY,
            &Every::<Clock>::OP,
        ];
        let shop = Asked {
            program: "acme/shop".to_owned(),
            callee: Callee::Program("acme/shop".to_owned()),
            ops: false,
            queries: Some(routes("Price Price\nStock Stock Gone\n")),
        };
        let clock = Asked {
            program: "clock".to_owned(),
            callee: Callee::Role("scheduler".to_owned()),
            ops: true,
            queries: None,
        };
        assert_eq!(of(&code.concat()), Ok(vec![shop, clock]));
    }

    #[test]
    fn a_mark_is_read_where_the_nothing_after_it_was_cut_away() {
        let mark = One::<Price>::QUERY;
        let end = mark.iter().position(|byte| *byte == END).unwrap();
        let code = [&mark[..=end], b"\x0b\x41other data"].concat();
        let queries = of(&code).unwrap().remove(0).queries;
        assert_eq!(queries, Some(routes("Price Price")));
    }

    #[test]
    fn a_mark_that_says_nothing_is_refused() {
        let broken = [&MARK[..], b"query acme/shop\n"].concat();
        assert!(of(&broken).unwrap_err().contains("query acme/shop"));
    }
}
