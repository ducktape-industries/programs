//! The program that fills release's role on a network, whatever name it runs by: what a page asks and
//! tells it (README).
use std::collections::BTreeMap;

use program::{Ask, asks};
use release_contract::{
    Checksum, Contract as Release, Op, PageRequest, PageResponse, Query, ROLE, Reply,
};
use serde::{Deserialize, Serialize};
use view::host::{all_pages, known, malformed};
use view::methods::{Call, NamedQuery, decode, encode};
use view::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Releaser {
    pub program: String,
}

/// The checksum each code came with, by code.
pub type Checksums = BTreeMap<String, Checksum>;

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

    pub async fn ask<A>(&self, host: &Host, ask: A) -> Result<A::Reply, Error>
    where
        A: Ask<Program = Release>,
    {
        asks::query::<A>();
        self.ask_unmarked(host, ask).await
    }

    async fn ask_unmarked<A>(&self, host: &Host, ask: A) -> Result<A::Reply, Error>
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
        asks::query::<A>();
        self.pages_unmarked(host, ask).await
    }

    /// Every page of a question the page does without, as [`Host::query_where_known`] has it.
    pub async fn all_where_known<T, A>(
        &self,
        host: &Host,
        ask: impl Fn(PageRequest) -> A,
    ) -> Result<Option<Vec<T>>, Error>
    where
        A: Ask<Program = Release, Reply = PageResponse<T>>,
    {
        known(self.pages_unmarked(host, ask).await)
    }

    async fn pages_unmarked<T, A>(
        &self,
        host: &Host,
        ask: impl Fn(PageRequest) -> A,
    ) -> Result<Vec<T>, Error>
    where
        A: Ask<Program = Release, Reply = PageResponse<T>>,
    {
        all_pages(|after| {
            let asked = self.ask_unmarked(host, ask(every(after)));
            async move {
                let page = asked.await?;
                Ok((page.items, page.next))
            }
        })
        .await
    }

    pub async fn checksums(&self, host: &Host, codes: Vec<String>) -> Result<Checksums, Error> {
        let named = codes.into_iter();
        let named = named.filter_map(|code| schedule_view::code_of(&code).map(|id| (code, id)));
        let (codes, ids): (Vec<_>, Vec<_>) = named.unzip();
        let asked = release_contract::ask::Checksums { codes: ids };
        let texts = self.ask(host, asked).await?;
        let came_with = codes.into_iter().zip(texts);
        let came_with = came_with.filter_map(|(code, text)| Some((code, text?)));
        came_with
            .map(|(code, text)| Ok((code, Checksum::read(&text).map_err(malformed)?)))
            .collect()
    }

    pub fn call(&self, op: &Op) -> Call {
        Call::op::<Release>(self.program.clone(), op)
    }
}

pub async fn here(host: &Host) -> Result<Option<Releaser>, Error> {
    let roles = schedule_view::roles(host).await?;
    Ok(Releaser::among(&roles))
}
