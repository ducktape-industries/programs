//! The program that fills the network's `runner` role here, as any might that keeps the trait: it
//! says a machine has what it is asked to run, but where the run wants a busy one, keeps the call
//! open while it has it, and ends it when the test says so.
use awaits_contract::Resolve as _;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use pending_trait::{Delivery, Event, Pending};
use program::{Awaiting, Ctx, Program, QueryCtx, Reply, Ticket, invalid, schema};
use runner_trait::{Accepted, Ended, Id, KeptAt, Note, Outcome, Put, Run, Runner, Told};

use super::{CheckOffer, Error, Op as Said, Query, Reply as Answered};

pub const MACHINE: &str = "machine";
pub const MACHINE_ACCOUNT: u64 = 904;

const UNKNOWN_LABEL: &str = "moon";
const BUSY_LABEL: &str = "busy";

#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum ToldMachine {
    /// Tell ci this of the run it is about, in a run's own words, and let go of it where it ended.
    Say(Said),
    /// Let go of a check with nothing said.
    LetGo { check: u64 },
}

#[derive(Clone, Debug, PartialEq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Asked {
    Run(Run),
    Withdrawn { check: u64 },
}

const HELD: store::Map<u64, Ticket> = store::Map::new("held/");
const ASKED: store::Item<Vec<Asked>> = store::Item::new("asked");

pub struct Machine;

impl Program for Machine {
    const NAME: &'static str = MACHINE;
    const TABLES: &'static [schema::Table] = &[HELD.table(), ASKED.table()];
    const IMPLEMENTS: Option<program::implements::Implements> =
        Some(program::implements!(Machine: runner_trait, pending_trait));
    type Op = ToldMachine;
    type Query = ();
    type Reply = Vec<Asked>;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Asked>, Error> {
        Ok(ASKED.get(ctx)?.unwrap_or_default())
    }
}

impl Awaiting for Machine {
    async fn execute(ctx: Ctx, told: ToldMachine) -> Result<(), Error> {
        match told {
            ToldMachine::Say(said) => {
                let (check, words) = in_a_runs_words(said);
                let over = matches!(words, Told::Ended(_));
                tell(&ctx, check, &words);
                match over {
                    true => let_go(&ctx, check, Ok(Vec::new())),
                    false => Ok(()),
                }
            }
            ToldMachine::LetGo { check } => let_go(&ctx, check, Ok(Vec::new())),
        }
    }
}

impl Runner for Machine {
    fn run(ctx: &Ctx, run: Run) -> impl Future<Output = Result<(), Error>> + 'static {
        std::future::ready(take(ctx, run))
    }
}

impl Pending for Machine {
    fn rejoin(_: &Ctx, _: Delivery) -> Result<(), Error> {
        Err(invalid("nobody waits on a machine's run again"))
    }

    fn withdraw(
        ctx: &Ctx,
        delivery: Delivery,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        std::future::ready(stop(ctx, delivery))
    }
}

fn asked(ctx: &Ctx, one: Asked) -> Result<(), Error> {
    let mut all = ASKED.get(ctx)?.unwrap_or_default();
    all.push(one);
    ASKED.put(ctx, &all);
    Ok(())
}

fn check_of(deliver: &[u8]) -> u64 {
    let (_, check) = deliver.split_last_chunk().expect("a check's number");
    u64::from_le_bytes(*check)
}

fn deliver(check: u64) -> Vec<u8> {
    [vec![16], abi::encode(&check)].concat()
}

fn tell(ctx: &Ctx, check: u64, told: &Told) {
    let event = Event {
        id: check,
        seq: 0,
        data: told.event(),
    };
    ctx.emit_raw(
        forge_ci::PROGRAM,
        event.payload(&deliver(check)),
        Reply::None,
    );
}

fn note(accepted: Option<Accepted>) -> Told {
    Told::Note(Note {
        line: "said".into(),
        accepted,
        ..Note::default()
    })
}

fn in_a_runs_words(said: Said) -> (u64, Told) {
    match said {
        Said::Claim { check, .. } => (check, note(None)),
        Said::Untaken { check, why } => {
            let waits = Accepted {
                run: check,
                at: None,
                waits: Some(why),
            };
            (check, note(Some(waits)))
        }
        Said::Report {
            check,
            ended,
            summary,
            log,
            outputs,
        } => {
            let put = outputs.into_iter().map(|output| Put {
                path: output.path,
                blob: Id(output.blob),
                size: output.size,
            });
            let ended = Ended {
                run: check,
                outcome: match ended {
                    super::Ended::Passed => Outcome::Passed,
                    super::Ended::Failed => Outcome::Failed,
                    super::Ended::Errored | super::Ended::Superseded => Outcome::Errored,
                },
                exit_code: None,
                line: summary,
                tail: None,
                kept: log.map(|log| KeptAt {
                    path: log.trim_end_matches("/log").to_owned(),
                    snapshot: Id(abi::BlobId::Sha256([0; 32])),
                }),
                outputs: Some(put.collect()),
                node: None,
            };
            (check, Told::Ended(ended))
        }
        other => panic!("a run says no such thing: {other:?}"),
    }
}

fn take(ctx: &Ctx, run: Run) -> Result<(), Error> {
    let check = check_of(&run.deliver);
    let wants = |wanted: &str| run.labels.iter().any(|label| label == wanted);
    let (unknown, busy) = (wants(UNKNOWN_LABEL), wants(BUSY_LABEL));
    asked(ctx, Asked::Run(run))?;
    if unknown {
        return Err(invalid(format!("no machine carries {UNKNOWN_LABEL}")));
    }
    HELD.put(ctx, &check, &ctx.defer()?);
    let accepted = Accepted {
        run: check,
        at: Some(format!("{MACHINE}/run/{check}")),
        waits: None,
    };
    tell(ctx, check, &note(Some(accepted)));
    if !busy {
        tell(ctx, check, &note(None));
    }
    Ok(())
}

fn stop(ctx: &Ctx, delivery: Delivery) -> Result<(), Error> {
    let Delivery::Events { deliver } = delivery else {
        return Err(invalid("a run is stopped by how it is told of"));
    };
    let check = check_of(&deliver);
    asked(ctx, Asked::Withdrawn { check })?;
    let stopped = Error::new(pending_trait::WITHDRAWN, "the run was withdrawn");
    let_go(ctx, check, Err(stopped))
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

    pub fn handed(&self) -> Vec<Run> {
        let run = self.asked().into_iter().filter_map(|asked| match asked {
            Asked::Run(run) => Some(run),
            Asked::Withdrawn { .. } => None,
        });
        run.collect()
    }

    /// The checks the machine was asked to run that still go, each as an account would be offered it.
    pub fn offers(&self) -> Vec<CheckOffer> {
        let offers = self.handed().into_iter().filter_map(|run| {
            let check = check_of(&run.deliver);
            let Answered::Offer(offer) = self.ask(&Query::Offer { check }) else {
                panic!("forge-ci answers what a check is offered as");
            };
            offer.map(|offer| super::read(&offer))
        });
        offers.collect()
    }

    pub fn offer(&self, job: &str) -> CheckOffer {
        let mut offers = self.offers();
        offers.retain(|offer| offer.job == job);
        assert_eq!(offers.len(), 1, "one offer of {job}");
        offers.remove(0)
    }

    pub fn machine(&self, told: &ToldMachine) {
        self.by(super::OWNER.0, MACHINE, told).unwrap();
    }
}
