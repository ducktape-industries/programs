//! Whichever program fills a role: `programs`, under that name, says who does, and what a view asks or
//! sends by the role's own crate or its trait goes there. The answer stands in a read that asks by one, so
//! the read runs again when the role changes hands; `cx.follow_seat` keeps the program at hand for a link
//! a view draws, frames or copies ([`Seat::mint`]), since a link names a program and never a role.
use std::future::Future;

use programs_role::ask;
use serde::{Deserialize, Serialize};

use crate::asks::{Alike, Memory};
use crate::host::{Ended, Error, Host};
use crate::methods::{BulkStep, Call, Method, NamedSubmit, Query, Submitted};
use crate::standing::{answered, says_the_same};
use crate::wire;
use crate::{Context, Reread};
use program::{Act, Ask, Interface};

/// A question as a view holds it: its call, which names a program, or the role whose program is asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Addressed {
    call: Vec<u8>,
    seat: Option<&'static str>,
}

impl Addressed {
    pub(crate) fn of<A: Ask>(ask: A) -> Addressed {
        let query: <A::Program as Interface>::Query = ask.into();
        Addressed {
            call: Query::<A::Program>::encode_request(&query),
            seat: seat_of::<A::Program>(),
        }
    }
}

/// The role whose program is asked what `P` is; none for a program asked by its own name.
pub(crate) const fn seat_of<P: Interface>() -> Option<&'static str> {
    match (P::TRAIT, P::BY_ROLE) {
        (None, false) => None,
        _ => P::ROLE,
    }
}

/// `call` for `program`, in place of the role it names.
fn to(call: &[u8], program: &str) -> Result<Vec<u8>, Error> {
    let call: Call = wire::decode_asked(call).map_err(crate::host::malformed)?;
    Ok(wire::encode(&Call {
        target: program.to_owned(),
        ..call
    }))
}

impl Memory {
    /// What was last heard of a question such as `A`, from whichever program filled its role by then.
    pub(crate) fn said_of<A: Ask>(&self) -> Vec<A::Reply> {
        let filled = self.said_by(abi::role::PROGRAMS);
        let mut filled = (filled.iter()).filter_map(|said| answered::<ask::Filled>(said).ok());
        let seats = filled.next().unwrap_or_default();
        let seat = seats
            .into_iter()
            .find(|filled| Some(filled.role.as_str()) == seat_of::<A::Program>());
        let said = seat.map(|seat| self.said_by(&seat.program));
        let said = said.unwrap_or_default();
        (said.iter())
            .filter_map(|said| answered::<A>(said).ok())
            .collect()
    }
}

impl Host {
    /// The program that fills `role`, for what a view does without where none does here.
    pub fn seated(
        &self,
        role: &'static str,
    ) -> impl Future<Output = Result<Option<String>, Error>> + 'static + use<> {
        program::asks::query::<ask::Filled>();
        let call = Addressed::of(ask::Filled).call;
        let filled = self.answer(call, Alike::Typed(says_the_same::<ask::Filled>));
        async move {
            let filled = answered::<ask::Filled>(&filled.await?)?;
            let seat = filled.into_iter().find(|filled| filled.role == role);
            Ok(seat.map(|filled| filled.program))
        }
    }

    /// The program that fills `role`, or a refusal where none does here.
    pub fn seat(
        &self,
        role: &'static str,
    ) -> impl Future<Output = Result<String, Error>> + 'static + use<> {
        let seated = self.seated(role);
        async move {
            seated.await?.ok_or_else(|| {
                Error::new(
                    ::error::code::UNSUPPORTED,
                    format!("no program here fills the role {role}"),
                )
            })
        }
    }

    pub(crate) fn answer_to(
        &self,
        asked: Addressed,
        alike: Alike,
    ) -> impl Future<Output = Result<Vec<u8>, Error>> + 'static + use<> {
        let host = self.clone();
        let at_once = match asked.seat {
            None => Ok(self.answer(asked.call.clone(), alike.clone())),
            Some(role) => Err(self.seat(role)),
        };
        async move {
            match at_once {
                Ok(answer) => answer.await,
                Err(seat) => {
                    let call = to(&asked.call, &seat.await?)?;
                    host.answer(call, alike).await
                }
            }
        }
    }

    /// Asks `program`, which an address names, by a trait of whatever an address names
    /// (`resource_trait`). It may implement no such trait, which it then refuses as unsupported.
    pub fn query_of<A: Ask + 'static>(
        &self,
        program: &str,
        ask: A,
    ) -> impl Future<Output = Result<A::Reply, Error>> + 'static + use<A> {
        let call = to(&Addressed::of(ask).call, program);
        let host = self.clone();
        async move {
            let alike = Alike::Typed(says_the_same::<A>);
            answered::<A>(&host.answer(call?, alike).await?)
        }
    }

    /// Sends an op of a role, by its own crate or its trait, to the program that fills the role.
    pub fn send<A: Act>(
        &self,
        act: A,
    ) -> impl Future<Output = Result<Submitted, Error>> + 'static + use<A> {
        let sent = self.sent(act);
        async move { sent.await.1 }
    }

    /// Sends an op of a role, and says how it ended, as [`Self::ended`] does.
    pub fn act<A: Act>(&self, act: A) -> impl Future<Output = Ended> + 'static + use<A> {
        let (host, sent) = (self.clone(), self.sent(act));
        async move {
            let (program, answer) = sent.await;
            host.ended(&program, answer).await
        }
    }

    /// Sends an op of a role to `program`, which keeps what the op names whoever fills the role by now.
    pub fn send_to<A: Act>(
        &self,
        program: &str,
        act: A,
    ) -> impl Future<Output = Result<Submitted, Error>> + 'static + use<A> {
        program::asks::act::<A>();
        let op: <A::Program as Interface>::Op = act.into();
        self.ask::<NamedSubmit>(Call::unmarked::<A::Program>(program, &op))
    }

    /// An op of a role as a step of one bulk ([`crate::bulk::send`]).
    pub fn step<A: Act>(
        &self,
        act: A,
    ) -> impl Future<Output = Result<BulkStep, Error>> + 'static + use<A> {
        let addressed = self.addressed(act);
        async move { addressed.await.map(BulkStep::from) }
    }

    /// An op of a role as the call of whichever program fills it, for a method of the host's that sends
    /// one itself.
    pub fn addressed<A: Act>(
        &self,
        act: A,
    ) -> impl Future<Output = Result<Call, Error>> + 'static + use<A> {
        const { assert!(seat_of::<A::Program>().is_some()) };
        program::asks::act::<A>();
        let role = seat_of::<A::Program>().unwrap_or_default();
        let op: <A::Program as Interface>::Op = act.into();
        let call = Call::unmarked::<A::Program>(role, &op);
        let seat = self.seat(role);
        async move {
            let target = seat.await?;
            Ok(Call { target, ..call })
        }
    }

    /// The program an op of a role went to, and what became of it.
    fn sent<A: Act>(
        &self,
        act: A,
    ) -> impl Future<Output = (String, Result<Submitted, Error>)> + 'static + use<A> {
        let (host, addressed) = (self.clone(), self.addressed(act));
        async move {
            match addressed.await {
                Ok(call) => {
                    let program = call.target.clone();
                    (program, host.ask::<NamedSubmit>(call).await)
                }
                Err(refusal) => (String::new(), Err(refusal)),
            }
        }
    }
}

/// The program that fills a role, for what a view draws: none while that is unread, or where none does.
/// A view kept as it stood holds it, so what it draws by it is in its first picture again.
#[derive(Default, Serialize, Deserialize)]
pub struct Seat {
    program: Reread<Option<String>>,
}

impl Seat {
    pub fn program(&self) -> Option<&str> {
        self.program.ready()?.as_deref()
    }

    /// A link to what the program that fills the role shows at `tail`: none while that is unread, or where
    /// none does.
    pub fn mint(&self, chain: &str, tail: &[&str]) -> Option<String> {
        ducklink::mint(chain, self.program()?, tail)
    }

    /// Whether it was read, and no program fills the role here.
    pub fn stands_empty(&self) -> bool {
        self.program.ready() == Some(&None)
    }
}

impl<V: 'static> Context<'_, V> {
    /// The view is drawn anew where another program fills the role; `then` does what else hangs on it.
    pub fn follow_seat(
        &mut self,
        view: &mut V,
        role: &'static str,
        of: fn(&mut V) -> &mut Seat,
        then: fn(&mut V, &mut Context<V>),
    ) {
        self.stand(
            view,
            move |view| &mut of(view).program,
            ask::Filled,
            move |filled| {
                let seat = filled.into_iter().find(|filled| filled.role == role);
                seat.map(|filled| filled.program)
            },
            then,
        );
    }
}

#[cfg(test)]
mod tests;
