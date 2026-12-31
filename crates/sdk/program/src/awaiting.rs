//! Programs whose execute awaits other programs: [`Awaiting`], [`Placed`], the owned [`Ctx`],
//! the [`Call`] future a call is, [`all`] for calls awaited together, and the executor that polls
//! a frame and parks it while it waits.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::future::Future;
use std::ops::Deref;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use abi::role::halo::{Event, Heads};
use abi::role::reads;
use abi::{HostOp, HostReply};

use crate::since::{Ask, ask};
use borsh::{BorshDeserialize, BorshSerialize};

use crate::ctx::Frame;
use crate::implements::Called;
use crate::program::replied_or_delivered;
use crate::{
    AccountNumber, Env, Error, ExecCtx, Program, ProgramId, Ticket, features, wrong_state,
};

pub type Answer = Result<Vec<u8>, Error>;

pub trait Awaiting: Program<Op: 'static> {
    fn execute(ctx: Ctx, op: Self::Op) -> impl Future<Output = Result<(), Error>> + 'static;
}

pub trait Placed: Awaiting + Program<Op = Event> {
    const HEADS: Heads;
}

type Answers = Rc<RefCell<BTreeMap<Ticket, Answer>>>;

pub struct Ctx {
    exec: ExecCtx,
    answers: Answers,
}

impl Clone for Ctx {
    fn clone(&self) -> Ctx {
        Ctx {
            exec: self.exec.again(),
            answers: self.answers.clone(),
        }
    }
}

impl Deref for Ctx {
    type Target = ExecCtx;

    fn deref(&self) -> &ExecCtx {
        &self.exec
    }
}

impl Ctx {
    fn unsent(&self, ask: Ask) -> Call {
        Call {
            frame: self.exec.frame().clone(),
            answers: self.answers.clone(),
            state: State::Unsent(Some(ask)),
        }
    }

    pub fn call_raw(&self, target: impl Into<ProgramId>, payload: impl Into<Vec<u8>>) -> Call {
        self.unsent(ask!(HostOp::Await {
            target: target.into(),
            payload: payload.into(),
            acting: None,
        }))
    }

    pub fn call_raw_as(
        &self,
        account: AccountNumber,
        target: impl Into<ProgramId>,
        payload: impl Into<Vec<u8>>,
    ) -> Call {
        self.unsent(ask!(HostOp::Await {
            target: target.into(),
            payload: payload.into(),
            acting: Some(account),
        }))
    }

    pub fn carry_raw_as(
        &self,
        account: AccountNumber,
        target: impl Into<ProgramId>,
        payload: impl Into<Vec<u8>>,
    ) -> Call {
        self.unsent(ask!(HostOp::Carry {
            target: target.into(),
            payload: payload.into(),
            account,
        }))
    }

    pub async fn call<O: BorshSerialize, R: BorshDeserialize>(
        &self,
        target: impl Into<ProgramId>,
        op: &O,
    ) -> Result<R, Error> {
        let answer = self.call_raw(target, abi::encode(op)).await?;
        abi::decode(&answer).map_err(crate::kernel::error_from)
    }

    pub async fn call_as<O: BorshSerialize, R: BorshDeserialize>(
        &self,
        account: AccountNumber,
        target: impl Into<ProgramId>,
        op: &O,
    ) -> Result<R, Error> {
        let answer = self.call_raw_as(account, target, abi::encode(op)).await?;
        abi::decode(&answer).map_err(crate::kernel::error_from)
    }

    // `query`, answered by one validator outside the block, through `$reads`, where a query reads
    // what no block may: check an answer that must be true against what the chain keeps.
    pub async fn query_outside<Q: BorshSerialize, R: BorshDeserialize>(
        &self,
        target: impl Into<ProgramId>,
        query: &Q,
    ) -> Result<R, Error> {
        let answer = self.query_outside_raw(target, abi::encode(query)).await?;
        abi::decode(&answer).map_err(crate::kernel::error_from)
    }

    pub async fn query_outside_raw(
        &self,
        target: impl Into<ProgramId>,
        query: impl Into<Vec<u8>>,
    ) -> Answer {
        let asked = reads::Op::Read {
            target: target.into(),
            query: query.into(),
        };
        let mut reading = self.call_raw(reads::PROGRAM, abi::encode(&asked));
        let ticket = reading.ticket()?;
        let answered = reading.await?;
        let read: reads::Read = abi::decode(&answered).map_err(crate::kernel::error_from)?;
        let reply = self.blob_get(read.entry.id);
        self.blob_release_lines(crate::kernel::read_line(ticket));
        let reply = reply.ok_or_else(|| {
            Error::new(
                crate::code::NOT_FOUND,
                "the answer read outside the block is no longer held",
            )
        })?;
        Ok(reply.body)
    }
}

type Pending<F> = (Pin<Box<F>>, Option<<F as Future>::Output>);

pub async fn all<F: Future>(futures: impl IntoIterator<Item = F>) -> Vec<F::Output> {
    let mut pending: Vec<Pending<F>> = futures
        .into_iter()
        .map(|future| (Box::pin(future), None))
        .collect();
    std::future::poll_fn(|context| {
        for (future, output) in pending.iter_mut() {
            let waiting = output.is_none();
            if waiting && let Poll::Ready(ready) = future.as_mut().poll(context) {
                *output = Some(ready);
            }
        }
        let every = pending.iter().all(|(_, output)| output.is_some());
        match every {
            true => Poll::Ready(()),
            false => Poll::Pending,
        }
    })
    .await;
    pending
        .into_iter()
        .filter_map(|(_, output)| output)
        .collect()
}

pub struct Call {
    frame: Rc<Frame>,
    answers: Answers,
    state: State,
}

enum State {
    Unsent(Option<Ask>),
    Waiting(Ticket),
}

impl Call {
    pub fn ticket(&mut self) -> Result<Ticket, Error> {
        let unsent = match &mut self.state {
            State::Waiting(ticket) => return Ok(*ticket),
            State::Unsent(ask) => ask.take(),
        };
        let ask = unsent.ok_or_else(|| crate::wrong_state("a refused call is not sent again"))?;
        let ticket = match self.frame.host(ask) {
            HostReply::Ticket(ticket) => ticket,
            HostReply::Refused(refusal) => return Err(crate::kernel::error_from(refusal)),
            other => panic!("host answered {other:?} where a ticket was expected"),
        };
        self.state = State::Waiting(ticket);
        Ok(ticket)
    }
}

impl Future for Call {
    type Output = Answer;

    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Answer> {
        let this = self.get_mut();
        let ticket = match this.ticket() {
            Ok(ticket) => ticket,
            Err(refused) => return Poll::Ready(Err(refused)),
        };
        match this.answers.borrow_mut().remove(&ticket) {
            Some(answer) => Poll::Ready(answer),
            None => Poll::Pending,
        }
    }
}

/// The work of one frame, to its end.
pub type Root = Pin<Box<dyn Future<Output = Result<(), Error>>>>;

pub struct Suspended {
    root: Root,
    frame: Rc<Frame>,
    answers: Answers,
}

pub enum Step {
    Done(Result<(), Error>),
    Parked(Suspended),
}

enum Asked<O> {
    ByTrait(Called),
    Op(O),
}

pub fn start<A: Awaiting>(exec: ExecCtx, payload: &[u8]) -> Step {
    if let Some(done) = replied_or_delivered::<A>(&exec, payload) {
        return Step::Done(done);
    }
    let env = exec.env();
    let asked = match Called::read(payload) {
        Some(called) => Asked::ByTrait(called),
        None => match features::op::<A>(&env.program, payload) {
            Ok(op) => Asked::Op(op),
            Err(refused) => return Step::Done(Err(refused)),
        },
    };
    let frame = exec.frame().clone();
    let answers = Answers::default();
    let ctx = Ctx {
        exec,
        answers: answers.clone(),
    };
    let root = match asked {
        Asked::ByTrait(called) => crate::implements::take::<A>(&ctx, &called),
        Asked::Op(op) => root::<A>(ctx, op),
    };
    poll(Suspended {
        root,
        frame,
        answers,
    })
}

#[cfg(target_arch = "wasm32")]
fn root<A: Awaiting>(ctx: Ctx, op: A::Op) -> Root {
    Box::pin(<A as Awaiting>::execute(ctx, op))
}

#[cfg(not(target_arch = "wasm32"))]
fn root<A: Awaiting>(ctx: Ctx, op: A::Op) -> Root {
    let named = crate::ends::variant(&op);
    let frame = ctx.exec.frame().clone();
    Box::pin(async move {
        <A as Awaiting>::execute(ctx, op).await?;
        crate::ends::hold::<A>(&named, &frame);
        crate::owns::hold::<A>(&frame);
        Ok(())
    })
}

/// A call by a trait to a program that awaits nothing, over as it was made.
pub(crate) fn at_once<P: Program>(exec: &ExecCtx, called: &Called) -> Result<(), Error> {
    let ctx = Ctx {
        exec: exec.again(),
        answers: Answers::default(),
    };
    let mut root = crate::implements::take::<P>(&ctx, called);
    match root.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(done) => done,
        Poll::Pending => Err(wrong_state(format!(
            "{} answers {} by awaiting another program, and only an `Awaiting` program waits",
            P::NAME,
            called.of
        ))),
    }
}

pub fn resume(suspended: Suspended, env: Env, ticket: Ticket, answer: Answer) -> Step {
    suspended.frame.move_to(env);
    suspended.answers.borrow_mut().insert(ticket, answer);
    poll(suspended)
}

fn poll(mut suspended: Suspended) -> Step {
    let mut context = Context::from_waker(Waker::noop());
    match suspended.root.as_mut().poll(&mut context) {
        Poll::Ready(done) => Step::Done(done),
        Poll::Pending => Step::Parked(suspended),
    }
}

#[cfg(target_arch = "wasm32")]
pub mod exports {
    use std::cell::RefCell;

    use abi::{Invocation, ProgramCall, ProgramReply, Refusal, reason};

    use super::{Awaiting, Step, Suspended, resume, start};
    use crate::{
        Error, ExecCtx, QueryCtx, Upgrade, access, carried, carried_access, code, hook, hooks,
        kernel_answered, query, resource,
    };

    #[link(wasm_import_module = "ducktape")]
    unsafe extern "C" {
        fn host_park();
    }

    thread_local! {
        static PARKED: RefCell<Option<Suspended>> = const { RefCell::new(None) };
    }

    pub fn call<A: Awaiting>(ptr: u32, len: u32) -> u64 {
        let request = unsafe { Vec::from_raw_parts(ptr as *mut u8, len as usize, len as usize) };
        let reply = match abi::decode::<Invocation>(&request) {
            Ok(invocation) => dispatch::<A>(invocation),
            Err(fault) => Err(Refusal::new(reason::PROTOCOL, fault.sentence)),
        };
        crate::exports::leak(abi::encode(&reply))
    }

    fn dispatch<A: Awaiting>(Invocation { env, call }: Invocation) -> ProgramReply {
        let env = env.into();
        let reply = match call {
            ProgramCall::Init(params) => A::init(&ExecCtx::new(env), &params),
            ProgramCall::Execute(payload) => park(start::<A>(ExecCtx::new(env), &payload)),
            ProgramCall::Resume { ticket, answer } => {
                let answer = answer.map_err(crate::kernel::error_from);
                match PARKED.with(|parked| parked.borrow_mut().take()) {
                    Some(suspended) => park(resume(suspended, env, ticket, answer)),
                    None => Err(Error::new(code::PROTOCOL, "nothing is parked")),
                }
            }
            ProgramCall::Query(request) => query::<A>(&QueryCtx::new(env), &request),
            ProgramCall::Access(payload) => access::<A>(&QueryCtx::new(env), &payload),
            ProgramCall::Resource(key) => resource::<A>(&QueryCtx::new(env), &key),
            ProgramCall::Hook(record) => hook::<A>(&ExecCtx::new(env), record),
            ProgramCall::Hooks(records) => hooks::<A>(&ExecCtx::new(env), records),
            ProgramCall::Session(call) => A::session(&ExecCtx::new(env), call),
            ProgramCall::Renamed { from, to } => A::renamed(&ExecCtx::new(env), &from, &to),
            ProgramCall::Upgraded { from } => A::upgraded(Upgrade::new(ExecCtx::new(env), from)),
            ProgramCall::Carrier(act) => A::carrier(&ExecCtx::new(env), act),
            ProgramCall::Read(read) => carried::<A>(&QueryCtx::new(env), read),
            ProgramCall::CarrierAccess(act) => carried_access::<A>(&QueryCtx::new(env), &act),
            ProgramCall::Kernel(ask) => A::kernel(&ExecCtx::new(env), ask),
            ProgramCall::KernelRead(read) => kernel_answered::<A>(&QueryCtx::new(env), read),
            other => Err(crate::kernel_unasked(&other)),
        };
        reply.map_err(crate::kernel::refusal_from)
    }

    fn park(step: Step) -> Result<(), Error> {
        match step {
            Step::Done(done) => done,
            Step::Parked(suspended) => {
                PARKED.with(|parked| *parked.borrow_mut() = Some(suspended));
                unsafe { host_park() };
                Ok(())
            }
        }
    }
}

#[macro_export]
macro_rules! export_awaiting {
    ($program:ty) => {
        $crate::export_answers!($program);
        $crate::export_ends!($program);
        $crate::export_owns!($program);

        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        pub extern "C" fn alloc(len: u32) -> u32 {
            $crate::exports::alloc(len)
        }

        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        pub extern "C" fn call(ptr: u32, len: u32) -> u64 {
            $crate::awaiting::exports::call::<$program>(ptr, len)
        }

        #[cfg(target_arch = "wasm32")]
        const _: () = {
            #[unsafe(no_mangle)]
            pub extern "C" fn hooks() {}

            #[unsafe(no_mangle)]
            pub extern "C" fn renamed() {}

            #[unsafe(no_mangle)]
            pub extern "C" fn upgraded() {}
        };
    };
}

#[macro_export]
macro_rules! export_halo {
    ($program:ty) => {
        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        pub extern "C" fn halo_call(ptr: u32, len: u32) -> u64 {
            $crate::awaiting::exports::call::<$program>(ptr, len)
        }

        const _: () = {
            #[cfg_attr(target_arch = "wasm32", unsafe(link_section = "ducktape.halo.heads"))]
            #[used]
            static HEADS: [u8; 1] = [<$program as $crate::Placed>::HEADS as u8];
        };
    };
}
