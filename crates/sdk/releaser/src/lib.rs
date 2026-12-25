//! The program that fills release's role on a network, whatever name it runs by: what a page asks and
//! tells it (README).
use program::Ask;
use release_contract::{Contract as Release, Op, PageRequest, PageResponse, Query, ROLE, Reply};
use schedule_view::Step;
use serde::{Deserialize, Serialize};
use view::host::{all_pages, malformed};
use view::methods::{Call, NamedQuery, NamedSubmit, decode, encode};
use view::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Releaser {
    pub program: String,
}

fn every(after: Option<Vec<u8>>) -> PageRequest {
    PageRequest {
        after,
        ..PageRequest::every()
    }
}

impl Releaser {
    pub fn among(roles: &[(String, String)]) -> Option<Self> {
        let (_, program) = roles.iter().find(|(role, _)| role == ROLE)?;
        Some(Self {
            program: program.clone(),
        })
    }

    async fn ask<A>(&self, host: &Host, ask: A) -> Result<A::Reply, Error>
    where
        A: Ask<Program = Release>,
    {
        let query: Query = ask.into();
        let asked = Call {
            target: self.program.clone(),
            body: encode(&query),
        };
        let answered = host.ask::<NamedQuery>(asked).await?;
        let reply = decode::<Reply>(&answered).map_err(malformed)?;
        let answers_another = || malformed(format!("{} answered another question", self.program));
        A::answer(reply).ok_or_else(answers_another)
    }

    pub async fn all<T, A>(
        &self,
        host: &Host,
        ask: impl Fn(PageRequest) -> A,
    ) -> Result<Vec<T>, Error>
    where
        A: Ask<Program = Release, Reply = PageResponse<T>>,
    {
        all_pages(|after| {
            let asked = self.ask(host, ask(every(after)));
            async move {
                let page = asked.await?;
                Ok((page.items, page.next))
            }
        })
        .await
    }

    pub fn call(&self, op: &Op) -> Call {
        Call {
            target: self.program.clone(),
            body: encode(op),
        }
    }
}

pub async fn here(host: &Host) -> Result<Option<Releaser>, Error> {
    let roles = schedule_view::roles(host).await?;
    Ok(Releaser::among(&roles))
}

pub async fn send(host: Host, bulks: bool, calls: Vec<Call>) -> Result<Vec<String>, Error> {
    let go_as_one = bulks && calls.len() > 1;
    if go_as_one {
        let steps = calls.into_iter();
        let steps = steps.map(|call| Step::Own(schedule_view::step(&call.target, call.body)));
        let sent = schedule_view::send_whole(&host, steps.collect(), Vec::new()).await;
        return Ok(sent.err().map(|undone| undone.why).into_iter().collect());
    }
    let mut problems = Vec::new();
    for call in calls {
        problems.extend(design::failure(&host.ask::<NamedSubmit>(call).await));
    }
    Ok(problems)
}
