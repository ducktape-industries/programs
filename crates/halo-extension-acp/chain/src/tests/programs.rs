//! The programs of a test's network: what the programs role says runs, and adapters of coding agents
//! nobody makes.
use acp_adapter_trait::{Adapter as Knows, Called, Later, Open, Opening, Reads, Value};
use programs_contract::{Entry, Holder, Query as Asked, Reply as Told, Running};
use store::PageRows;

use super::*;

pub(super) const OURS: &str = "ducktape-industries/acp-adapter-gardener";
pub(super) const COOKS: &str = "ducktape-industries/acp-adapter-cook";
pub(super) const THEIRS: &str = "harbor/gardeners";
/// The account that holds acp's name, and one that doesn't.
pub(super) const HOLDER: AccountNumber = 70;
pub(super) const ANOTHER: AccountNumber = 71;

/// Adapters as they run: the name, the first byte of the code, and who holds it.
type Runs = Vec<(String, u8, AccountNumber)>;

const RUNS: Item<Runs> = Item::new("runs");

/// The programs role, which answers the adapters a test says run, and any program that is none as one that
/// runs under acp's holder.
pub(super) struct Listed;

pub(super) fn code_of(byte: u8) -> BlobId {
    BlobId::Sha256([byte; 32])
}

impl Program for Listed {
    const NAME: &'static str = "programs";
    type Op = Runs;
    type Query = Asked;
    type Reply = Told;

    fn execute(ctx: &ExecCtx, runs: Runs) -> Result<(), Error> {
        RUNS.put(ctx, &runs);
        Ok(())
    }

    fn query(ctx: &QueryCtx, asked: Asked) -> Result<Told, Error> {
        let height = ctx.env().height;
        let runs = RUNS.get(ctx)?.unwrap_or_default();
        let named = |name: &str| {
            let adapter = runs.iter().find(|(program, ..)| program == name);
            let runs = adapter.map(|(_, code, holder)| (code_of(*code), *holder));
            let is_none = !name.contains(FAMILY) && name != THEIRS;
            runs.or_else(|| is_none.then_some((programs_contract::mock::ROSTERED, HOLDER)))
        };
        Ok(match asked {
            Asked::Program(program) => Told::Program {
                height,
                entry: named(&program).map(|(code, _)| Entry {
                    program,
                    code,
                    params: Vec::new(),
                }),
            },
            Asked::CarriedBy { sections, .. } => {
                programs_contract::mock::carried_by(ctx, &sections)
            }
            Asked::Owner(name) => Told::Owner {
                height,
                holder: named(&name).map(|(_, holder)| Holder::Account(holder)),
            },
            Asked::Programs { .. } => {
                let running = runs.iter().map(|(program, code, _)| Running {
                    program: program.clone(),
                    code: code_of(*code),
                });
                Told::Running(PageRows {
                    items: running.collect(),
                    next: None,
                })
            }
            Asked::Renames(_) => Told::Renames(Vec::new()),
            other => {
                let why = format!("a test's programs answers no {other:?}");
                return Err(Error::new(code::UNSUPPORTED, why));
            }
        })
    }
}

/// What the models of every coding agent here are shown.
pub(super) fn reads() -> Reads {
    Reads {
        media: vec!["video/mp4".into()],
        most: 4096,
        how: None,
    }
}

fn about(product: &str, file: &str, sign_in: &str) -> acp_adapter_trait::About {
    acp_adapter_trait::About {
        product: product.into(),
        name: "Gardener".into(),
        maker: "Harbor".into(),
        terms: "Free for everyone.".into(),
        tried: None,
        sign_ins: vec![sign_in.into()],
        reads: Later(Some(Open::of(&reads()))),
        files: vec![file.into()],
    }
}

macro_rules! knows {
    ($module:ident, $program:ident, $product:literal, $file:literal, $sign_in:literal) => {
        pub(super) use $module::$program;

        mod $module {
            use super::*;

            pub(in crate::tests) struct $program;

            acp_adapter_trait::program!($program, OURS, "A test's.");

            impl Knows for $program {
                fn about() -> acp_adapter_trait::About {
                    about($product, $file, $sign_in)
                }

                fn set_up(folder: &str, server: &str) -> acp_adapter_trait::SetUp {
                    acp_adapter_trait::SetUp {
                        install: format!("get gardener {folder}"),
                        sign_in: format!("gardener login {folder}"),
                        file: format!("{folder}/bin/{}", $file),
                        words: vec![server.into()],
                        parts: None,
                        folder: format!("{folder}/home"),
                        connect: vec![443],
                    }
                }

                fn opens(_: &Value, _: &str) -> Option<Opening> {
                    None
                }

                fn calls(_: &Value, _: &str) -> Option<Called> {
                    None
                }
            }
        }
    };
}

knows!(gardener, Gardener, "gardener", "gardener", "gd-key-");
knows!(cook, Cook, "cook", "cook", "ck-key-");
knows!(hasty, Hasty, "gardener", "gardener", "g-");

pub(super) fn runs_now(chain: &MockChain, adapters: &[(&str, u8, AccountNumber)]) {
    let adapters = adapters.iter();
    let runs: Runs = adapters
        .map(|(name, code, by)| ((*name).to_owned(), *code, *by))
        .collect();
    chain.submit(the_vote(), "programs", &runs).unwrap();
}
