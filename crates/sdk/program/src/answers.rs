//! Which replies answer each query. The relation is the contract's, from its `#[ask]`s; the SDK refuses
//! a handler's reply that is another, and exports the relation as the `ducktape.answers` section.
use borsh::BorshDeserialize;

pub use crate::schema::diff::Routes;
use crate::{Ask, Error, Program, QueryCtx, code};

pub const SECTION: &str = "ducktape.answers";

pub trait Respond<A: Ask> {
    fn respond(ctx: &QueryCtx, request: A) -> Result<A::Reply, Error>;
}

pub struct Answers<Q, R> {
    pub said: fn(&Q) -> Option<Said<R>>,
    pub routes: &'static [u8],
}

pub struct Said<R> {
    pub route: &'static str,
    pub answers: fn(&R) -> bool,
}

impl<R> Said<R> {
    pub(crate) fn hold(self, reply: R) -> Result<R, Error> {
        match (self.answers)(&reply) {
            true => Ok(reply),
            false => Err(Error::new(
                code::UNEXPECTED_REPLY,
                format!(
                    "a query was answered by another reply than its contract says: {}",
                    self.route
                ),
            )),
        }
    }
}

pub fn carried<Q: BorshDeserialize, R>(
    asked: &[u8],
    said: fn(&Q) -> Option<Said<R>>,
) -> Option<Said<R>> {
    borsh::from_slice(asked).ok().and_then(|asked| said(&asked))
}

pub const fn routes<P: Program>() -> &'static [u8] {
    match P::ANSWERS {
        Some(answers) => answers.routes,
        None => &[],
    }
}

pub const fn section<P: Program, const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    bytes.copy_from_slice(routes::<P>());
    bytes
}

pub fn read(section: &[u8]) -> Result<Routes, Error> {
    let unread = || {
        crate::invalid(format!(
            "the {SECTION} section names a query twice or not at all on a line"
        ))
    };
    let mut routes = Routes::new();
    for line in str::from_utf8(section).map_err(|_| unread())?.lines() {
        let mut words = line.split(' ').map(str::to_owned);
        let query = words.next().filter(|query| !query.is_empty());
        let before = routes.insert(query.ok_or_else(unread)?, words.collect());
        if before.is_some() {
            return Err(unread());
        }
    }
    Ok(routes)
}

#[macro_export]
macro_rules! answers {
    ($query:ty) => {
        const ANSWERS: Option<$crate::answers::Answers<Self::Query, Self::Reply>> =
            Some(<$query>::ANSWERS);

        fn query(ctx: &$crate::QueryCtx, query: Self::Query) -> Result<Self::Reply, $crate::Error> {
            <$query>::respond::<Self>(ctx, query)
        }
    };
}

#[macro_export]
macro_rules! respond {
    ($provider:ty; $($name:ident($ctx:ident, $request:pat_param) => $body:expr),* $(,)?) => {
        $(
            impl $crate::answers::Respond<ask::$name> for $provider {
                fn respond(
                    $ctx: &$crate::QueryCtx,
                    $request: ask::$name,
                ) -> Result<<ask::$name as $crate::Ask>::Reply, $crate::Error> {
                    $body
                }
            }
        )*
    };
}

#[macro_export]
macro_rules! export_answers {
    ($program:ty) => {
        #[cfg(target_arch = "wasm32")]
        const _: () = {
            const LEN: usize = $crate::answers::routes::<$program>().len();
            #[unsafe(link_section = "ducktape.answers")]
            #[used]
            static ANSWERS: [u8; LEN] = $crate::answers::section::<$program, LEN>();
        };
    };
}
