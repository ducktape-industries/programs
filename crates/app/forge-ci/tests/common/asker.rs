//! A program that sends an op for an agent and asks awaits for its end, as harness does, and keeps how
//! each one went.
use awaits_contract::{AwaitedCall, CallBrought, CallCame, Ends as _, Ticket, WorkEnd};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Awaiting, Ctx, Error, Program, QueryCtx};

pub const ASKER: &str = "asker";

const SENT: store::Map<Ticket, Sent> = store::Map::new("sent/");

/// An op it sent: the address of the work that goes on after the answer, and how that ended.
#[derive(Clone, Debug, PartialEq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sent {
    pub goes_on: bool,
    pub about: Option<String>,
    pub ended: Option<WorkEnd>,
}

#[derive(Debug, BorshSerialize, BorshDeserialize)]
pub enum Ask {
    Send {
        agent: u64,
        program: String,
        op: Vec<u8>,
    },
    Came {
        brought: CallBrought,
    },
}

pub struct Asker;

impl Program for Asker {
    const NAME: &'static str = ASKER;
    type Op = Ask;
    type Query = ();
    type Reply = Vec<Sent>;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<Sent>, Error> {
        Ok(SENT.all(ctx)?.into_iter().map(|(_, sent)| sent).collect())
    }
}

impl Awaiting for Asker {
    async fn execute(ctx: Ctx, ask: Ask) -> Result<(), Error> {
        match ask {
            Ask::Send { agent, program, op } => {
                let mut call = ctx.call_raw_as(agent, program.clone(), op);
                let ticket = call.ticket()?;
                let me = CallBrought::to_op(|brought| Ask::Came { brought });
                ctx.hold(AwaitedCall { program, ticket }, me)?;
                let answer = call.await?;
                let later = ctx.ends_later(ticket)?;
                let sent = Sent {
                    goes_on: later.is_some(),
                    about: later.and_then(|later| later.about),
                    ended: None,
                };
                SENT.put(&ctx, &ticket, &sent);
                ctx.set_return_data(answer);
            }
            Ask::Came { brought } => {
                let ticket = brought.call.ticket;
                let sent = SENT.get(&ctx, &ticket)?.expect("an op it sent");
                let CallCame::End(outcome) = brought.came else {
                    panic!("the answer reached the run that asked");
                };
                assert!(sent.ended.is_none(), "one end each");
                let ended = Some(outcome);
                SENT.put(&ctx, &ticket, &Sent { ended, ..sent });
            }
        }
        Ok(())
    }
}
