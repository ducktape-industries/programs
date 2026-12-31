//! A program that is an adapter and nothing else.

/// Makes `$adapter`, an `Adapter`, the whole program of the name `$program`: it takes no op, answers no
/// query of its own and keeps nothing. `$about` is what it tells the network it is for. An agent's settings
/// name it as the provider, and it says then that whoever fills the role `acp` takes the turns.
#[macro_export]
macro_rules! program {
    ($adapter:ty, $program:expr, $about:literal) => {
        impl $crate::harness_provider_trait::HarnessProvider for $adapter {
            fn through(
                ctx: &::program::QueryCtx,
            ) -> ::core::result::Result<
                ::core::option::Option<::program::ProgramId>,
                ::program::Error,
            > {
                $crate::acp(ctx).map(::core::option::Option::Some)
            }
        }

        impl ::program::Program for $adapter {
            const NAME: &'static str = $program;
            const IMPLEMENTS: ::core::option::Option<::program::implements::Implements> = {
                use $crate::harness_provider_trait;
                ::core::option::Option::Some(::program::implements::Implements {
                    roles: ::std::vec::Vec::new,
                    ..::program::implements!($adapter: acp_adapter_trait, harness_provider_trait)
                })
            };
            const ASKS: ::program::implements::Traits = ::program::asks!();
            const REQUIRES: ::program::requires::Requires = ::program::requires::Requires {
                programs: &[],
                roles: &[$crate::SPOKEN_BY],
                halo: ::core::option::Option::None,
            };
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

        #[cfg(test)]
        #[test]
        fn the_file_it_is_set_up_by_has_a_name_it_is_known_by() {
            use ::acp_adapter_trait::Adapter as _;
            let setup = <$adapter>::set_up("/home/ada/agents/garden", "ducktape");
            let file = match setup {
                Ok(setup) => setup.file,
                Err(why) => {
                    assert_eq!(why.code, ::program::code::WRONG_STATE, "{why}");
                    return;
                }
            };
            let name = file.rsplit('/').next().unwrap_or_default().to_owned();
            assert!(<$adapter>::about().files.contains(&name), "{file}");
        }
    };
}
