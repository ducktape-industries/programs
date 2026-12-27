//! Reads requests for the screen: who asked, when, and what each asks for. What never changes of
//! a request is read once and held.
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use approvals_contract::{
    Answered, AnsweredRequest, LinkAction, LinkStatus, OpenRequest, PageRequest, State, Suggestion,
    Target,
};
use futures::future::{join_all, try_join_all};
use store::labels::LinkPreviews;
use view::accounts::Names;
use view::methods::{ChainFacts, FactsAsk};
use view::prelude::*;

use crate::alike::{self, Group};
use crate::describe::{Asks, Raw, Said, Told};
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

impl Asked {
    pub(crate) fn told(&self) -> Option<&Told> {
        self.asks.told()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Waiting {
    pub(crate) asked: Vec<Asked>,
    pub(crate) groups: Vec<Group>,
}

impl Waiting {
    pub(crate) fn takes_ticks(&self) -> bool {
        self.asked.len() > 1
    }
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
    /// Whether it is the reader's to answer: whoever is asked may decline it, even where nothing is
    /// left to approve, and its asker can only take it back.
    pub(crate) waits: bool,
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
    pub(crate) fn by_its_row(asked: Asked, answers: Vec<Reply>) -> Shown {
        Shown {
            asked,
            waits: answers.is_empty(),
            status: None,
            actions: Vec::new(),
            answers,
        }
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
    origins: HashMap<u64, Option<String>>,
    times: HashMap<u64, u64>,
}

impl Held {
    pub(crate) fn origin(&self, n: u64) -> Option<String> {
        self.origins.get(&n).cloned().flatten()
    }

    fn suggested(&self, n: u64) -> Option<Suggested> {
        Some(Suggested {
            asks: self.asks.get(&n)?.clone(),
            from: self.origins.get(&n)?.clone(),
        })
    }
}

/// What a list draws of a request beside its words.
#[derive(Clone)]
struct Suggested {
    asks: Rc<Asks>,
    from: Option<String>,
}

impl Suggested {
    fn gone() -> Suggested {
        let gone = Said::Unread(Raw {
            why: words::GONE_HINT.to_owned(),
            ..Raw::default()
        });
        Suggested {
            asks: Rc::new(Asks::One(gone)),
            from: None,
        }
    }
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

    async fn origin(&self, n: u64) -> Result<Option<String>, Error> {
        let held = self.held.borrow().origins.get(&n).cloned();
        if let Some(from) = held {
            return Ok(from);
        }
        let asked = approvals_contract::ask::LinkOrigins(LinkPreviews {
            paths: vec![vec![n.to_string()]],
            page: PageRequest::first(1),
        });
        let page = self.host.query(asked).await?;
        let from = page.items.into_iter().find_map(|(_, from)| from);
        self.held.borrow_mut().origins.insert(n, from.clone());
        Ok(from)
    }

    async fn suggested(
        &self,
        requests: impl Iterator<Item = u64>,
    ) -> Result<HashMap<u64, Suggested>, Error> {
        let requests: BTreeSet<u64> = requests.collect();
        let mut suggested: HashMap<u64, Suggested> = {
            let known = self.held.borrow();
            requests
                .iter()
                .filter_map(|n| Some((*n, known.suggested(*n)?)))
                .collect()
        };
        let unread: Vec<u64> = (requests.into_iter())
            .filter(|n| !suggested.contains_key(n))
            .collect();
        let pages = unread.chunks(store::LISTED as usize).map(|requests| {
            self.host.query(approvals_contract::ask::Numbered {
                requests: requests.to_vec(),
                page: PageRequest::first(store::LISTED),
            })
        });
        let pages = try_join_all(pages).await?.into_iter();
        let rows = pages.flat_map(|page| page.items);
        let rows = rows.filter_map(|row| row.read());
        suggested.extend(join_all(rows.map(|row| self.keep(row))).await);
        let each = suggested.values().map(|suggested| &*suggested.asks);
        let names = self.item_names(each).await;
        for suggested in suggested.values_mut() {
            suggested.asks = suggested.asks.called(&names);
        }
        Ok(suggested)
    }

    async fn keep(&self, row: Suggestion) -> (u64, Suggested) {
        let Suggestion {
            n,
            target,
            from,
            moved,
        } = row;
        {
            let mut held = self.held.borrow_mut();
            let time = moved.map(|moved| (moved.height, moved.time));
            held.times.extend(time);
            held.origins.insert(n, from.clone());
        }
        let asks = self.asks(n, &target).await;
        (n, Suggested { asks, from })
    }

    pub(crate) async fn waiting(self, signer: u64) -> Result<Waiting, Error> {
        let every =
            (self.host).query_all(|page| approvals_contract::ask::WaitingFor { signer, page });
        let every = every.await?;
        let suggested = self.suggested(every.iter().map(|request| request.n));
        let mut suggested = suggested.await?;
        let each = every.into_iter().map(|request| {
            let suggestion = suggested.remove(&request.n);
            self.waits(request, suggestion.unwrap_or_else(Suggested::gone))
        });
        let asked = join_all(each).await;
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
        let suggested = self.suggested(found.items.iter().map(|row| row.n)).await?;
        let each = found.items.into_iter().map(|row| {
            let suggestion = suggested.get(&row.n).cloned();
            self.given(row, suggestion.unwrap_or_else(Suggested::gone))
        });
        Ok((join_all(each).await, found.next))
    }

    async fn waits(&self, request: OpenRequest, suggested: Suggested) -> Asked {
        Asked {
            n: request.n,
            asker: request.asker,
            why: request.why,
            from: suggested.from,
            at: self.time(request.height).await,
            asks: suggested.asks,
        }
    }

    async fn given(&self, row: AnsweredRequest, suggested: Suggested) -> Given {
        let asked = Asked {
            n: row.n,
            asker: row.asker,
            why: row.why,
            from: None,
            at: None,
            asks: suggested.asks,
        };
        Given {
            asked,
            height: row.height,
            at: self.time(row.height).await,
            answered: row.answered,
        }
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
        let target = &approval.target;
        let asks = async {
            let asks = self.asks(n, target).await;
            let names = self.item_names([&*asks]).await;
            asks.called(&names)
        };
        let source = &self;
        let answers = join_all(approval.answers.into_iter().map(|answer| async move {
            Reply {
                by: answer.by,
                at: source.time(answer.height).await,
                height: answer.height,
                answered: answer.answered,
            }
        }));
        let (status, actions, asks, from, answers) =
            futures::join!(status, actions, asks, self.origin(n), answers);
        let actions = actions?;
        let is_open = approval.state == State::Open;
        let answers_it = |action: &LinkAction| action.label == approvals_contract::DECLINE;
        Ok(Some(Shown {
            asked: Asked {
                n,
                asker: approval.asker,
                why: approval.why,
                from: from?,
                at: None,
                asks,
            },
            waits: is_open && actions.iter().any(answers_it),
            status: status?,
            actions,
            answers,
        }))
    }
}
