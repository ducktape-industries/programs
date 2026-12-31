//! A program that is an adapter and nothing else.

/// Makes `$adapter`, an `Adapter`, the whole program of the name `$program`: it takes no op, answers no
/// query of its own and keeps nothing. `$about` is what it tells the network it is for. An agent's settings
/// may name it as the provider, and it says then that whoever fills the role `harness-provider` takes the
/// turns. With `of_many_names` the code runs under other names too, each of them an adapter
/// (`Adapter::under`).
#[macro_export]
macro_rules! program {
    (@runs_as $runs_as:expr, $adapter:ty, $program:expr, $about:literal) => {
        impl $crate::harness_provider_trait::HarnessProvider for $adapter {
            fn through(
                ctx: &::program::QueryCtx,
            ) -> ::core::result::Result<
                ::core::option::Option<::program::ProgramId>,
                ::program::Error,
            > {
                $crate::harness_provider_trait::in_the_role(ctx).map(::core::option::Option::Some)
            }
        }

        impl ::program::Program for $adapter {
            const NAME: &'static str = $program;
            const RUNS_AS: ::core::option::Option<&'static str> = $runs_as;
            const IMPLEMENTS: ::core::option::Option<::program::implements::Implements> = {
                use $crate::harness_provider_trait;
                ::core::option::Option::Some(::program::implements::Implements {
                    roles: ::std::vec::Vec::new,
                    ..::program::implements!($adapter: model_adapter_trait, harness_provider_trait)
                })
            };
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
    ($adapter:ty, $program:expr, $about:literal) => {
        $crate::program!(@runs_as ::core::option::Option::Some($program), $adapter, $program, $about);
    };
    ($adapter:ty, $program:expr, $about:literal, of_many_names) => {
        $crate::program!(@runs_as ::core::option::Option::None, $adapter, $program, $about);
    };
}
