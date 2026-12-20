//! Typed provider dispatch and the query-to-reply relation exported with it.
use crate::{Ask, Error, Program, QueryCtx};

pub trait Respond<A: Ask> {
    fn respond(ctx: &QueryCtx, request: A) -> Result<A::Reply, Error>;
}

pub struct Answers<Q, R> {
    pub dispatch: fn(&QueryCtx, Q) -> Result<R, Error>,
    pub routes: &'static [u8],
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

#[macro_export]
macro_rules! answers {
    ($query:ty) => {
        const ANSWERS: Option<$crate::answers::Answers<Self::Query, Self::Reply>> =
            Some(<$query>::answers::<Self>());

        fn query(ctx: &$crate::QueryCtx, query: Self::Query) -> Result<Self::Reply, $crate::Error> {
            (<$query>::answers::<Self>().dispatch)(ctx, query)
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
