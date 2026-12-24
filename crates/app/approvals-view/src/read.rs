//! Reads requests for the screen: who asked, when, and what each asks for. What never changes of
//! a request is read once and held.
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use approvals_contract::{
    Answered, AnsweredRequest, LinkAction, LinkStatus, OpenRequest, PageRequest, State, Target,
};
use futures::future::join_all;
use store::labels::LinkPreviews;
use view::accounts::Names;
use view::methods::{ChainFacts, FactsAsk};
use view::prelude::*;

use crate::alike::{self, Group};
use crate::describe::{Asks, Raw, Said};
use crate::words;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Asked {
    pub(crate) n: u64,
    pub(crate) asker: u64,
    pub(crate) why: String,
    pub(crate) from: Option<String>,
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
    pub(crate) by: u64,
    pub(crate) answered: Answered,
    pub(crate) height: u64,
    pub(crate) at: Option<u64>,
}

impl Shown {
    pub(crate) fn waits(&self) -> bool {
        self.open && !self.actions.is_empty()
    }

    pub(crate) fn signed(&self, reader: Option<u64>) -> Option<&Reply> {
        if !self.actions.is_empty() {
            return None;
        }
        let approved = || (self.answers.iter()).filter(|reply| words::approves(&reply.answered));
        let own = approved().find(|reply| Some(reply.by) == reader);
        own.or_else(|| approved().next())
    }
}

#[derive(Default)]
pub(crate) struct Held {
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

    async fn named(&self, asked: &[Asked]) -> Result<Names, Error> {
        let accounts: Vec<u64> = asked
            .iter()
            .flat_map(|asked| asked.asks.accounts())
            .collect();
        if accounts.is_empty() {
            return Ok(Names::empty());
        }
        view::accounts::named(&self.host, accounts).await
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

    async fn origins(&self, requests: &[u64]) -> Result<BTreeMap<u64, String>, Error> {
        if requests.is_empty() {
            return Ok(BTreeMap::new());
        }
        let paths: Vec<Vec<String>> = requests.iter().map(|n| vec![n.to_string()]).collect();
        let limit = Some(paths.len() as u64);
        let every = self.host.query_all(|after| {
            approvals_contract::ask::LinkOrigins(LinkPreviews {
                paths: paths.clone(),
                page: PageRequest { after, limit },
            })
        });
        let named = every.await?.into_iter().filter_map(|(path, from)| {
            let n = path.first()?.parse().ok()?;
            Some((n, from?))
        });
        Ok(named.collect())
    }

    pub(crate) async fn waiting(self, signer: u64) -> Result<Waiting, Error> {
        let every = self
            .host
            .query_all(|after| approvals_contract::ask::WaitingFor {
                signer,
                page: PageRequest { after, limit: None },
            });
        let every = every.await?;
        let numbers: Vec<u64> = every.iter().map(|request| request.n).collect();
        let each = join_all(every.into_iter().map(|request| self.waits(request)));
        let (asked, origins) = futures::join!(each, self.origins(&numbers));
        let asked: Result<Vec<Asked>, Error> = asked.into_iter().collect();
        let (mut asked, mut origins) = (asked?, origins?);
        for request in &mut asked {
            request.from = origins.remove(&request.n);
        }
        let names = self.named(&asked).await?;
        Ok(Waiting {
            groups: alike::requests(&names, &asked),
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
        let each = found.items.into_iter().map(|row| self.given(row));
        let given: Result<Vec<Given>, Error> = join_all(each).await.into_iter().collect();
        Ok((given?, found.next))
    }

    async fn asks_of(&self, n: u64) -> Result<Rc<Asks>, Error> {
        let held = self.held.borrow().asks.get(&n).cloned();
        if let Some(asks) = held {
            return Ok(asks);
        }
        let asked = approvals_contract::ask::Approval { n };
        Ok(match self.host.query(asked).await? {
            Some(approval) => self.asks(n, &approval.target).await,
            None => Rc::new(Asks::One(Said::Unread(Raw {
                why: words::GONE_HINT.to_owned(),
                ..Raw::default()
            }))),
        })
    }

    async fn waits(&self, request: OpenRequest) -> Result<Asked, Error> {
        Ok(Asked {
            at: self.time(request.height).await,
            asks: self.asks_of(request.n).await?,
            n: request.n,
            asker: request.asker,
            why: request.why,
            from: None,
        })
    }

    async fn given(&self, row: AnsweredRequest) -> Result<Given, Error> {
        let asks = self.asks_of(row.n).await?;
        let at = self.time(row.height).await;
        let asked = Asked {
            n: row.n,
            asker: row.asker,
            why: row.why,
            from: None,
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

    pub(crate) async fn shown(self, n: u64, reader: Option<u64>) -> Result<Option<Shown>, Error> {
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
        let asks = self.asks(n, &approval.target);
        let origins = self.origins(std::slice::from_ref(&n));
        let (status, actions, asks, origins) = futures::join!(status, actions, asks, origins);
        let mut answers = Vec::new();
        for answer in approval.answers {
            answers.push(Reply {
                by: answer.by,
                at: self.time(answer.height).await,
                height: answer.height,
                answered: answer.answered,
            });
        }
        Ok(Some(Shown {
            asked: Asked {
                n,
                asker: approval.asker,
                why: approval.why,
                from: origins?.remove(&n),
                at: None,
                asks,
            },
            open: approval.state == State::Open,
            status: status?,
            actions: actions?,
            answers,
        }))
    }
}
