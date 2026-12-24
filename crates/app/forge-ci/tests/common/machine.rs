//! The program forge-ci's params name, as any runner that keeps `forge_ci_contract::runner` might
//! be: it claims what it is offered, but where a job asks for a busy machine, keeps the call open
//! while it has it, and ends it when the test says so.
use awaits_contract::Resolve as _;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Awaiting, Ctx, Program, QueryCtx, Reply, Ticket, invalid, schema, section};

use super::{Asked, CheckOffer, Error, Op as Said, Runner};

pub const MACHINE: &str = "machine";
pub const MACHINE_ACCOUNT: u64 = 904;

const UNKNOWN_LABEL: &str = "moon";
const BUSY_LABEL: &str = "busy";

pub fn runner() -> Runner {
    Runner {
        program: MACHINE.into(),
        deliver: vec![0],
    }
}

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Told {
    Asked(Asked),
    /// Say this to ci, and let go of the check it is about.
    Say(Said),
    /// Let go of a check with nothing said.
    LetGo {
        check: u64,
    },
}

pub fn module_that_declares_its_interface() -> Vec<u8> {
    let interface = borsh::to_vec(&schema::interface::<Machine>()).unwrap();
    let name = schema::SECTION.as_bytes();
    let body = [&leb(name.len())[..], name, &interface].concat();
    [section::MODULE, &[section::CUSTOM], &leb(body.len()), &body].concat()
}

fn leb(mut n: usize) -> Vec<u8> {
    let mut out = Vec::new();
    while n > 0x7f {
        out.push(n as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
    out
}

const HELD: store::Map<u64, Ticket> = store::Map::new("held/");
const ASKED: store::Item<Vec<Asked>> = store::Item::new("asked");

pub struct Machine;

impl Program for Machine {
    const NAME: &'static str = MACHINE;
    const TABLES: &'static [schema::Table] = &[HELD.table(), ASKED.table()];
    type Op = Told;
    type Query = ();
    type Reply = Vec<Asked>;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Asked>, Error> {
        Ok(ASKED.get(ctx)?.unwrap_or_default())
    }
}

impl Awaiting for Machine {
    async fn execute(ctx: Ctx, told: Told) -> Result<(), Error> {
        match told {
            Told::Asked(asked) => {
                let mut all = ASKED.get(&ctx)?.unwrap_or_default();
                all.push(asked.clone());
                ASKED.put(&ctx, &all);
                match asked {
                    Asked::Offered(offer) => take(&ctx, super::read(&offer)),
                    Asked::Withdrawn { check, .. } => {
                        let stopped = Error::new("withdrawn", "the run was withdrawn");
                        let_go(&ctx, check, Err(stopped))
                    }
                }
            }
            Told::Say(said) => {
                ctx.emit(forge_ci::PROGRAM, &said, Reply::None);
                match said {
                    Said::Report { check, .. } => let_go(&ctx, check, Ok(Vec::new())),
                    _ => Ok(()),
                }
            }
            Told::LetGo { check } => let_go(&ctx, check, Ok(Vec::new())),
        }
    }
}

fn take(ctx: &Ctx, offer: CheckOffer) -> Result<(), Error> {
    let asks_for = |wanted: &str| offer.runs_on.iter().any(|label| label == wanted);
    if asks_for(UNKNOWN_LABEL) {
        return Err(invalid(format!("no machine carries {UNKNOWN_LABEL}")));
    }
    HELD.put(ctx, &offer.check, &ctx.defer()?);
    if asks_for(BUSY_LABEL) {
        return Ok(());
    }
    let claim = Said::Claim {
        check: offer.check,
        at: Some(format!("{MACHINE}/run/{}", offer.check)),
    };
    ctx.emit(forge_ci::PROGRAM, &claim, Reply::None);
    Ok(())
}

fn let_go(ctx: &Ctx, check: u64, answer: Result<Vec<u8>, Error>) -> Result<(), Error> {
    let Some(ticket) = HELD.get(ctx, &check)? else {
        return Ok(());
    };
    HELD.remove(ctx, &check);
    ctx.resolve(ticket, answer).map(drop)
}

impl super::World {
    pub fn asked(&self) -> Vec<Asked> {
        self.chain.query(MACHINE, &()).unwrap()
    }

    pub fn offers(&self) -> Vec<CheckOffer> {
        let offered = self.asked().into_iter().filter_map(|asked| match asked {
            Asked::Offered(offer) => Some(super::read(&offer)),
            Asked::Withdrawn { .. } => None,
        });
        offered.collect()
    }

    pub fn offer(&self, job: &str) -> CheckOffer {
        let mut offers = self.offers();
        offers.retain(|offer| offer.job == job);
        assert_eq!(offers.len(), 1, "one offer of {job}");
        offers.remove(0)
    }

    pub fn machine(&self, told: &Told) {
        self.by(super::OWNER.0, MACHINE, told).unwrap();
    }
}
