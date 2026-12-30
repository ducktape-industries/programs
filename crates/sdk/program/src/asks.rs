//! Whom a view asks, and for what. Each request a view can send a program leaves the program's name and
//! the request's in the view's data, where the linker keeps them only while the code that sends it is
//! kept, so what is left is what this view can send and no list says it. Pack reads it ([`of`],
//! [`by_trait`]) and writes it into the code the view is packed as ([`SECTION`]), as
//! [`crate::schema::Calls`] beside those the program itself calls: each program with the part of its
//! interface the view needs ([`crate::schema::part`]), a role by the part of its own crate's, and each role
//! asked by its trait with the ops and queries of it that the view sends.
use std::collections::{BTreeMap, BTreeSet};
use std::marker::PhantomData;

use crate::answers::{self, Routes};
use crate::schema::Callee;
use crate::within::method;
use crate::{Act, Ask, Interface};

/// Whom the view in a code asks. Code with no view, or packed before views said it, has none.
pub const SECTION: &str = "ducktape.asks";

const MARK: [u8; 16] = *b"71c04ef8a92d5b36";
const MARKED: usize = 256;
pub(crate) const OP: &str = "op";
pub(crate) const QUERY: &str = "query";
const OP_BY_TRAIT: &str = "trait-op";
const QUERY_BY_TRAIT: &str = "trait-query";
/// The name of an [`Act`] that may be any of its enum's.
pub const EVERY: &str = "*";
const NO_ROLE: &str = "-";
const END: u8 = b'\n';

/// What a view, or a program that keeps a question somebody gave it, asks of one program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    /// The program, by the name its contract says; a role's own crate says the crate's.
    pub program: String,
    pub callee: Callee,
    /// The ops it sends; none where it may send any.
    pub ops: Option<BTreeSet<String>>,
    /// The queries it asks, each with the replies that answer it; none where it may ask any.
    pub queries: Option<Routes>,
}

struct Every<P>(PhantomData<P>);

impl<P: Interface> Every<P> {
    const OP: [u8; MARKED] = marked::<P>(Kind::Op, EVERY);
    const QUERY: [u8; MARKED] = marked::<P>(Kind::Query, EVERY);
}

struct One<A>(PhantomData<A>);

impl<A: Ask> One<A> {
    const QUERY: [u8; MARKED] = marked::<A::Program>(Kind::Query, A::ROUTE);
}

struct Does<A>(PhantomData<A>);

impl<A: Act> Does<A> {
    const OP: [u8; MARKED] = {
        let names_one = !matches!(A::NAME.as_bytes(), b"*");
        assert!(
            names_one || A::Program::TRAIT.is_none(),
            "a trait's op is sent as its own type, act::.., so that the view's code says which it is"
        );
        marked::<A::Program>(Kind::Op, A::NAME)
    };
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

/// This code sends the op `A` of a trait or a role.
pub fn act<A: Act>() {
    leave(const { &Does::<A>::OP });
}

fn leave(mark: &'static [u8; MARKED]) {
    core::hint::black_box(mark);
}

#[derive(Clone, Copy)]
enum Kind {
    Op,
    Query,
}

const fn marked<P: Interface>(kind: Kind, asked: &str) -> [u8; MARKED] {
    let kind = match (kind, P::TRAIT) {
        (Kind::Op, None) => OP,
        (Kind::Query, None) => QUERY,
        (Kind::Op, Some(_)) => OP_BY_TRAIT,
        (Kind::Query, Some(_)) => QUERY_BY_TRAIT,
    };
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

/// One mark as it reads: the kind of the request, whom it is asked of by the name their contract or their
/// trait says and by the role, and the request.
struct Mark<'a> {
    kind: &'a str,
    of: &'a str,
    role: Option<&'a str>,
    request: &'a str,
}

fn marks(view: &[u8]) -> Result<Vec<Mark<'_>>, String> {
    let at = view.windows(MARK.len()).enumerate();
    let at = at.filter(|(_, window)| *window == MARK).map(|(at, _)| at);
    at.map(|at| {
        let rest = &view[at + MARK.len()..];
        let said = rest.split(|byte| *byte == END).next().unwrap_or_default();
        read(said).ok_or_else(|| says_nothing(said))
    })
    .collect()
}

fn says_nothing(said: &[u8]) -> String {
    let said = String::from_utf8_lossy(&said[..said.len().min(MARKED)]);
    format!("the view's code holds a mark of what it asks that says nothing: {said:?}")
}

fn read(said: &[u8]) -> Option<Mark<'_>> {
    let mut words = str::from_utf8(said).ok()?.splitn(4, ' ');
    Some(Mark {
        kind: words.next()?,
        of: words.next()?,
        role: words.next().map(|role| (role != NO_ROLE).then_some(role))?,
        request: words.next()?,
    })
}

/// What the code of a view asks each program by the program's own ops and queries, by the marks it holds.
pub fn of(view: &[u8]) -> Result<Vec<Asked>, String> {
    let mut asked = BTreeMap::new();
    let by_trait = [OP_BY_TRAIT, QUERY_BY_TRAIT];
    let marks = marks(view)?.into_iter();
    for mark in marks.filter(|mark| !by_trait.contains(&mark.kind)) {
        let Mark {
            kind, of, request, ..
        } = mark;
        noted(&mark, &mut asked)
            .ok_or_else(|| says_nothing(format!("{kind} {of} {request}").as_bytes()))?;
    }
    Ok(asked.into_values().collect())
}

fn noted(mark: &Mark<'_>, asked: &mut BTreeMap<String, Asked>) -> Option<()> {
    let of_it = asked.entry(mark.of.to_owned()).or_insert_with(|| Asked {
        program: mark.of.to_owned(),
        callee: match mark.role {
            None => Callee::Program(mark.of.to_owned()),
            Some(role) => Callee::Role(role.to_owned()),
        },
        ops: Some(BTreeSet::new()),
        queries: Some(Routes::new()),
    });
    match (mark.kind, mark.request) {
        (OP, EVERY) => of_it.ops = None,
        (OP, name) => {
            if let Some(ops) = &mut of_it.ops {
                ops.insert(name.to_owned());
            }
        }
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

/// What the code of a view asks by a trait, by the role whose program it asks: the trait, and each op and
/// query of it that the view sends, as [`within::methods`](crate::within::methods) names them. A trait asked
/// of the program an address names is not among them, since nobody knows here which program that is.
pub fn by_trait(view: &[u8]) -> Result<BTreeMap<String, BTreeSet<String>>, String> {
    let mut asked: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for mark in marks(view)? {
        let kind = match mark.kind {
            OP_BY_TRAIT => OP,
            QUERY_BY_TRAIT => QUERY,
            _ => continue,
        };
        let Some(role) = mark.role else {
            continue;
        };
        let of_it = asked.entry(role.to_owned()).or_default();
        of_it.insert(mark.of.to_owned());
        let name = mark.request.split(' ').next().unwrap_or_default();
        if name != EVERY {
            of_it.insert(method(mark.of, kind, name));
        }
    }
    Ok(asked)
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
            ops: Some(BTreeSet::new()),
            queries: Some(routes("Price Price\nStock Stock Gone\n")),
        };
        let clock = Asked {
            program: "clock".to_owned(),
            callee: Callee::Role("scheduler".to_owned()),
            ops: None,
            queries: None,
        };
        assert_eq!(of(&code.concat()), Ok(vec![shop, clock]));
    }

    struct Votes;

    impl Interface for Votes {
        const NAME: &'static str = "council-role";
        const ROLE: Option<&'static str> = Some("council");
        const BY_ROLE: bool = true;
        type Op = ();
        type Query = ();
        type Reply = ();
    }

    macro_rules! acts {
        ($($name:ident, $said:literal;)*) => {$(
            struct $name;

            impl From<$name> for () {
                fn from(_: $name) {}
            }

            impl Act for $name {
                type Program = Votes;
                const NAME: &'static str = $said;
            }
        )*};
    }

    acts! {
        Propose, "Propose";
        Vote, "Vote";
        AnyOfThem, "*";
    }

    #[test]
    fn a_view_says_which_ops_of_a_role_it_sends_unless_it_may_send_any() {
        let council = |ops: Option<&[&str]>| Asked {
            program: "council-role".to_owned(),
            callee: Callee::Role("council".to_owned()),
            ops: ops.map(|ops| ops.iter().map(|op| (*op).to_owned()).collect()),
            queries: Some(Routes::new()),
        };
        let named = [Does::<Propose>::OP, Does::<Vote>::OP, Does::<Propose>::OP];
        let asked = of(&named.concat()).unwrap();
        assert_eq!(asked, [council(Some(&["Propose", "Vote"]))]);
        let any = [Does::<Vote>::OP, Does::<AnyOfThem>::OP, Does::<Propose>::OP];
        assert_eq!(of(&any.concat()).unwrap(), [council(None)]);
    }

    struct Keeps;

    impl Interface for Keeps {
        const NAME: &'static str = "files";
        const ROLE: Option<&'static str> = Some("files");
        const TRAIT: Option<&'static str> = Some("files");
        type Op = ();
        type Query = ();
        type Reply = ();
    }

    struct Commit;

    impl From<Commit> for () {
        fn from(_: Commit) {}
    }

    impl Act for Commit {
        type Program = Keeps;
        const NAME: &'static str = "Commit";
    }

    #[test]
    fn what_a_view_asks_by_a_trait_is_named_apart_from_what_it_asks_a_program() {
        let code = [
            &Does::<Commit>::OP[..],
            &Every::<Keeps>::QUERY,
            &One::<Price>::QUERY,
        ];
        let code = code.concat();
        let named = ["files", "files/op/Commit"].map(str::to_owned);
        let by_trait = BTreeMap::from([("files".to_owned(), BTreeSet::from(named))]);
        assert_eq!(super::by_trait(&code), Ok(by_trait));
        let programs: Vec<String> = (of(&code).unwrap().into_iter())
            .map(|asked| asked.program)
            .collect();
        assert_eq!(programs, ["acme/shop"]);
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
