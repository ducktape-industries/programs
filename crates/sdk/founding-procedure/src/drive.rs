//! The founding_next export: the answer goes into a slot, the procedure is polled once, and the
//! request it parked in the slot goes back with its progress.

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use abi::founding::{Answer, Next, Request, Step};

use crate::port::Port;
use crate::words::Tongue;

#[derive(Debug, PartialEq, Eq)]
pub enum Stop {
    Failed(String),
    Recover(String),
}

impl From<String> for Stop {
    fn from(why: String) -> Self {
        Self::Failed(why)
    }
}

type Procedure = Pin<Box<dyn Future<Output = Result<(), Stop>>>>;

#[derive(Default)]
struct Slot {
    request: Option<Request>,
    answer: Option<Answer>,
    progress: Vec<Step>,
}

/// The port the procedure is given: each call parks its request and waits for the next answer.
#[derive(Clone, Default)]
pub struct Driven {
    slot: Rc<RefCell<Slot>>,
    tongue: Tongue,
}

struct Exchange {
    slot: Rc<RefCell<Slot>>,
    request: Option<Request>,
}

impl Future for Exchange {
    type Output = Answer;

    fn poll(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Answer> {
        if let Some(request) = self.request.take() {
            self.slot.borrow_mut().request = Some(request);
            return Poll::Pending;
        }
        match self.slot.borrow_mut().answer.take() {
            Some(answer) => Poll::Ready(answer),
            None => Poll::Pending,
        }
    }
}

impl Port for Driven {
    fn call(&self, request: Request) -> impl Future<Output = Answer> {
        Exchange {
            slot: self.slot.clone(),
            request: Some(request),
        }
    }

    fn tongue(&self) -> Tongue {
        self.tongue
    }

    fn show(&self, progress: Vec<Step>) {
        self.slot.borrow_mut().progress = progress;
    }
}

/// One founding as the node drives it: the procedure it runs and the port it runs over.
pub struct Running {
    port: Driven,
    procedure: Procedure,
}

impl Running {
    pub fn start<I, P, F>(tongue: Tongue, start: I, procedure: P) -> (Running, Next)
    where
        P: FnOnce(Driven, I) -> F,
        F: Future<Output = Result<(), Stop>> + 'static,
    {
        let port = Driven {
            tongue,
            ..Driven::default()
        };
        let procedure = Box::pin(procedure(port.clone(), start));
        let mut running = Running { port, procedure };
        let next = running.poll();
        (running, next)
    }

    pub fn answer(&mut self, answer: Answer) -> Next {
        self.port.slot.borrow_mut().answer = Some(answer);
        self.poll()
    }

    fn poll(&mut self) -> Next {
        let mut context = Context::from_waker(Waker::noop());
        let polled = self.procedure.as_mut().poll(&mut context);
        let mut slot = self.port.slot.borrow_mut();
        let request = match polled {
            Poll::Ready(Ok(())) => Request::Done,
            Poll::Ready(Err(Stop::Failed(why))) => Request::Failed(why),
            Poll::Ready(Err(Stop::Recover(why))) => Request::Recover(why),
            Poll::Pending => match slot.request.take() {
                Some(request) => request,
                None => Request::Failed(self.port.tongue.say(
                    "The founding waited on nothing it asked for.",
                    "만드는 일이 묻지도 않은 답을 기다리고 있습니다.",
                )),
            },
        };
        Next {
            progress: slot.progress.clone(),
            request,
        }
    }
}

#[cfg(test)]
mod tests {
    use abi::founding::{Answer, Progress, Request, Step};

    use super::{Running, Tongue};
    use crate::port::Port;

    fn step(title: &str) -> Step {
        Step {
            title: title.to_owned(),
            caption: String::new(),
            progress: Progress::Running,
            about: String::new(),
            parts: Vec::new(),
        }
    }

    #[test]
    fn each_request_waits_for_its_answer_and_the_end_is_done() {
        let (mut running, first) = Running::start(Tongue::English, (), |port, _| async move {
            port.show(vec![step("ask")]);
            let answer = port
                .call(Request::FounderKey {
                    network: "n".into(),
                })
                .await;
            match answer {
                Answer::Keyed(_) => Ok(()),
                other => Err(format!("{other:?}").into()),
            }
        });
        assert_eq!(
            first.request,
            Request::FounderKey {
                network: "n".into()
            }
        );
        assert_eq!(first.progress, vec![step("ask")]);
        let key = abi::founding::Key {
            founded: 1,
            scheme: abi::Scheme::MlDsa65,
            founder: vec![2],
        };
        let last = running.answer(Answer::Keyed(key));
        assert_eq!(last.request, Request::Done);
    }

    #[test]
    fn a_procedure_that_stops_says_why() {
        let start =
            |stop: super::Stop| Running::start(Tongue::English, (), |_, ()| async { Err(stop) }).1;
        let next = start("no".to_owned().into());
        assert_eq!(next.request, Request::Failed("no".into()));
        let next = start(super::Stop::Recover("limit".into()));
        assert_eq!(next.request, Request::Recover("limit".into()));
    }
}
