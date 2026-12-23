//! Reads requests for the screen: who asked, when, and what each asks for. What never changes of
//! a request is read once and held.
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use approvals_contract::{
    Answered, AnsweredRequest, Approval, LinkAction, LinkStatus, PageRequest, State, Target,
};
use futures::future::join_all;
use view::methods::{ChainFacts, FactsAsk};
use view::prelude::*;

use crate::alike::{self, Group};
use crate::describe::{Asks, Raw, Said};
use crate::words;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Person {
    pub(crate) number: u64,
    pub(crate) name: String,
    pub(crate) agent: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Asked {
    pub(crate) n: u64,
    pub(crate) asker: Person,
    pub(crate) why: String,
    pub(crate) at: Option<u64>,
    pub(crate) asks: Rc<Asks>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Waiting {
    pub(crate) asked: Vec<Asked>,
    pub(crate) groups: Vec<Group>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Given {
    pub(crate) asked: Asked,
    pub(crate) height: u64,
    pub(crate) at: Option<u64>,
    pub(crate) answered: Answered,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shown {
    pub(crate) asked: Asked,
    pub(crate) open: bool,
    pub(crate) status: Option<LinkStatus>,
    pub(crate) actions: Vec<LinkAction>,
    pub(crate) answers: Vec<Reply>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Reply {
    pub(crate) by: Person,
    pub(crate) answered: Answered,
    pub(crate) height: u64,
    pub(crate) at: Option<u64>,
}

impl Shown {
    pub(crate) fn signed(&self, reader: Option<u64>) -> Option<&Reply> {
        if !self.actions.is_empty() {
            return None;
        }
        let approved = || (self.answers.iter()).filter(|reply| words::approves(&reply.answered));
        let own = approved().find(|reply| Some(reply.by.number) == reader);
        own.or_else(|| approved().next())
    }
}

#[derive(Default)]
pub(crate) struct Held {
    people: HashMap<u64, Person>,
    asks: HashMap<u64, Rc<Asks>>,
    times: HashMap<u64, u64>,
}

#[derive(Clone)]
pub(crate) struct Source {
    pub(crate) host: Host,
    held: Rc<RefCell<Held>>,
}

impl Source {
    pub(crate) fn new(reading: &Reading, held: Rc<RefCell<Held>>) -> Source {
        Source {
            host: reading.host(),
            held,
        }
    }

    pub(crate) async fn person(&self, number: u64) -> Person {
        let held = self.held.borrow().people.get(&number).cloned();
        if let Some(person) = held {
            return person;
        }
        let unnamed = Person {
            number,
            name: words::account(number),
            agent: false,
        };
        let person = match self
            .host
            .query(identity_contract::ask::Profile { number })
            .await
        {
            Ok(Some(profile)) => Person {
                number,
                name: profile.name,
                agent: matches!(profile.kind, identity_contract::Kind::Program { .. }),
            },
            Ok(None) => unnamed,
            Err(_) => return unnamed,
        };
        self.held.borrow_mut().people.insert(number, person.clone());
        person
    }

    async fn time(&self, height: u64) -> Option<u64> {
        let held = self.held.borrow().times.get(&height).copied();
        if held.is_some() {
            return held;
        }
        let asked = FactsAsk {
            before: height.checked_add(1),
            limit: 1,
        };
        let page = self.host.ask::<ChainFacts>(asked).await.ok()?;
        let mut blocks = page.blocks.into_iter();
        let time = blocks.find(|block| block.height == height)?.time;
        self.held.borrow_mut().times.insert(height, time);
        Some(time)
    }

    async fn asks(&self, n: u64, target: &Target) -> Rc<Asks> {
        let held = self.held.borrow().asks.get(&n).cloned();
        if let Some(asks) = held {
            return asks;
        }
        let asks = Rc::new(self.read(target).await);
        if asks.is_read() {
            self.held.borrow_mut().asks.insert(n, asks.clone());
        }
        asks
    }

    async fn asked(&self, approval: &Approval, at: Option<u64>) -> Asked {
        Asked {
            n: approval.n,
            asker: self.person(approval.asker).await,
            why: approval.why.clone(),
            at,
            asks: self.asks(approval.n, &approval.target).await,
        }
    }

    async fn meet(&self, accounts: impl Iterator<Item = u64>) {
        for account in accounts {
            self.person(account).await;
        }
    }

    pub(crate) async fn waiting(self, signer: u64) -> Result<Waiting, Error> {
        let every = self
            .host
            .query_all(|after| approvals_contract::ask::Waiting {
                signer,
                page: PageRequest { after, limit: None },
            });
        let every = every.await?;
        self.meet(every.iter().map(|approval| approval.asker)).await;
        let each = every.iter().map(async |approval| {
            let at = self.time(approval.height).await;
            self.asked(approval, at).await
        });
        let asked = join_all(each).await;
        Ok(Waiting {
            groups: alike::requests(&asked),
            asked,
        })
    }

    pub(crate) async fn history(
        self,
        signer: u64,
        after: Option<Vec<u8>>,
    ) -> Result<(Vec<Given>, Option<Vec<u8>>), Error> {
        let page = PageRequest { after, limit: None };
        let asked = approvals_contract::ask::History { signer, page };
        let found = self.host.query(asked).await?;
        self.meet(found.items.iter().map(|row| row.asker)).await;
        let each = found.items.into_iter().map(|row| self.given(row));
        let given: Result<Vec<Given>, Error> = join_all(each).await.into_iter().collect();
        Ok((given?, found.next))
    }

    async fn given(&self, row: AnsweredRequest) -> Result<Given, Error> {
        let held = self.held.borrow().asks.get(&row.n).cloned();
        let asks = match held {
            Some(asks) => asks,
            None => match self
                .host
                .query(approvals_contract::ask::Approval { n: row.n })
                .await?
            {
                Some(approval) => self.asks(row.n, &approval.target).await,
                None => Rc::new(Asks::One(Said::Unread(Raw {
                    why: words::GONE_HINT.to_owned(),
                    ..Raw::default()
                }))),
            },
        };
        let at = self.time(row.height).await;
        let asked = Asked {
            n: row.n,
            asker: self.person(row.asker).await,
            why: row.why,
            at: None,
            asks,
        };
        Ok(Given {
            asked,
            height: row.height,
            at,
            answered: row.answered,
        })
    }

    pub(crate) async fn shown(
        self,
        opened: Option<u64>,
        reader: Option<u64>,
    ) -> Result<Option<Shown>, Error> {
        let Some(n) = opened else {
            return Ok(None);
        };
        let Some(approval) = self
            .host
            .query(approvals_contract::ask::Approval { n })
            .await?
        else {
            return Ok(None);
        };
        let path = vec![n.to_string()];
        let status = self
            .host
            .query(approvals_contract::ask::LinkStatus { path: path.clone() });
        let actions = async {
            match reader {
                Some(reader) => {
                    let asked = approvals_contract::ask::LinkActions { path, reader };
                    self.host.query(asked).await
                }
                None => Ok(Vec::new()),
            }
        };
        let asked = self.asked(&approval, None);
        let (status, actions, asked) = futures::join!(status, actions, asked);
        let mut answers = Vec::new();
        for answer in approval.answers {
            answers.push(Reply {
                by: self.person(answer.by).await,
                at: self.time(answer.height).await,
                height: answer.height,
                answered: answer.answered,
            });
        }
        Ok(Some(Shown {
            asked,
            open: approval.state == State::Open,
            status: status?,
            actions: actions?,
            answers,
        }))
    }
}
