//! A program that is an adapter and nothing else.

/// Makes `$adapter`, an `Adapter`, the whole program of the name `$program`: it takes no op, answers no
/// query of its own and keeps nothing. `$about` is what it tells the network it is for.
#[macro_export]
macro_rules! program {
    ($adapter:ty, $program:expr, $about:literal) => {
        impl ::program::Program for $adapter {
            const NAME: &'static str = $program;
            const IMPLEMENTS: ::core::option::Option<::program::implements::Implements> =
                ::core::option::Option::Some(::program::implements!($adapter: model_adapter_trait));
            const ASKS: ::program::implements::Traits = ::program::asks!();
            const TABLES: &'static [::program::schema::Table] = &[];
            type Op = ::program::within::Nothing;
            type Query = ();
            type Reply = ();

            fn calls() -> ::core::option::Option<::program::schema::Calls> {
                ::program::calls!()
            }

            fn tools() -> ::program::tools::Tools {
                ::program::tools::Tools {
                    about: $about,
                    ..::core::default::Default::default()
                }
            }

            fn execute(
                _: &::program::ExecCtx,
                op: Self::Op,
            ) -> ::core::result::Result<(), ::program::Error> {
                match op {}
            }

            fn query(
                _: &::program::QueryCtx,
                (): (),
            ) -> ::core::result::Result<(), ::program::Error> {
                ::core::result::Result::Ok(())
            }
        }
    };
}
