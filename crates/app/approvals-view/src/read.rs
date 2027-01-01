//! Reads requests for the screen: who asked, when, and what each asks for. What never changes of
//! a request is read once and held.
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use abi::open::Later;
use approvals_contract::{
    LinkAction, LinkStatus, OpenRequest, PageRequest, PastAnswer, Response, State, Subject,
    Suggestion, Tone,
};
use futures::future::{join_all, try_join_all};
use identity_role::Ground;
use view::accounts::Names;
use view::methods::{ChainFacts, FactsAsk};
use view::prelude::*;

use crate::alike::{self, Group};
use crate::describe::{Asks, Raw, Said, Told};
use crate::items::{ItemNames, as_read};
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

    pub(crate) fn names(&self) -> impl Iterator<Item = u64> {
        self.asks.accounts().into_iter().chain([self.asker])
    }

    fn is_a_vote(&self) -> bool {
        self.asks.ops().iter().any(|said| said.vote().is_some())
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Waiting {
    pub(crate) asked: Vec<Asked>,
    pub(crate) groups: Vec<Group>,
}

impl Waiting {
    pub(crate) fn takes_ticks(&self) -> bool {
        self.asked
            .iter()
            .filter(|a| a.asks.decision().is_none())
            .nth(1)
            .is_some()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Given {
    pub(crate) asked: Asked,
    pub(crate) height: u64,
    pub(crate) at: Option<u64>,
    pub(crate) answered: Response,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shown {
    pub(crate) asked: Asked,
    /// Whether it is the reader's to answer: whoever is asked may decline it, even where nothing is
    /// left to approve, and its asker can only take it back.
    pub(crate) waits: bool,
    /// Whom an open request still waits on.
    pub(crate) waits_on: Vec<u64>,
    /// Who was asked first and handed it on.
    pub(crate) passed_on: Vec<u64>,
    pub(crate) status: Option<LinkStatus>,
    pub(crate) refused: Option<String>,
    /// What the reader may do. One the request's row offers holds nothing to send until the request
    /// is read.
    pub(crate) actions: Vec<LinkAction>,
    pub(crate) answers: Vec<Reply>,
    /// Whose requests go through unasked now, since a press on this card.
    pub(crate) agreed_to: Option<u64>,
    pub(crate) edition: crate::decision::Edition,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Reply {
    pub(crate) by: u64,
    pub(crate) answered: Response,
    pub(crate) at: Option<u64>,
}

impl Shown {
    pub(crate) fn by_its_row(asked: Asked, answers: Vec<Reply>) -> Shown {
        let waits = answers.is_empty() && asked.asks.decision().is_none();
        let ended = answers.last().filter(|_| !asked.is_a_vote());
        let status = ended.and_then(|reply| {
            let tone = match reply.answered {
                Response::Ran | Response::Approved | Response::Applied { .. } => Tone::Good,
                Response::Declined | Response::Failed { .. } => Tone::Danger,
                Response::Sent
                | Response::Decided { .. }
                | Response::Said { .. }
                | Response::Wrote { .. }
                | Response::Cleared => return None,
            };
            let (word, _) = words::answered(&reply.answered);
            Some(LinkStatus {
                word: word.to_owned(),
                tone,
            })
        });
        let offers = [approvals_contract::APPROVE, approvals_contract::DECLINE];
        let offers = offers
            .into_iter()
            .filter(|_| waits)
            .map(|label| LinkAction {
                label: label.to_owned(),
                sends: Vec::new(),
            });
        Shown {
            waits,
            waits_on: Vec::new(),
            passed_on: Vec::new(),
            status,
            actions: offers.collect(),
            asked,
            refused: None,
            answers,
            agreed_to: None,
            edition: Default::default(),
        }
    }

    pub(crate) fn names_beside_its_asker(&self) -> impl Iterator<Item = u64> {
        let answered = self.answers.iter().map(|reply| reply.by);
        let others = self.passed_on.iter().chain(&self.waits_on).copied();
        answered.chain(others)
    }

    /// The answer that ended it unapproved, which its status says whole.
    pub(crate) fn declined(&self) -> Option<&Reply> {
        let ended = self.status.is_some() && !self.asked.is_a_vote();
        let last = self.answers.last().filter(|_| ended)?;
        (last.answered == Response::Declined).then_some(last)
    }

    pub(crate) fn signed(&self, reader: Option<u64>) -> Option<&Reply> {
        if !self.actions.is_empty() {
            return None;
        }
        let signed = || (self.answers.iter()).filter(|reply| words::is_signed(&reply.answered));
        let own = signed().find(|reply| Some(reply.by) == reader);
        own.or_else(|| signed().next())
    }
}

#[derive(Default)]
pub(crate) struct Held {
    asks: HashMap<u64, Rc<Asks>>,
    origins: HashMap<u64, Option<String>>,
    /// What the things a signed request's ops name were called to its signer.
    called: HashMap<u64, ItemNames>,
    times: HashMap<u64, u64>,
}

impl Held {
    pub(crate) fn origin(&self, n: u64) -> Option<String> {
        self.origins.get(&n).cloned().flatten()
    }

    fn suggested(&self, n: u64, went_through: bool) -> Option<Suggested> {
        let called = self.called.get(&n);
        let lacks_names = went_through && called.is_none();
        if lacks_names {
            return None;
        }
        Some(Suggested {
            asks: self.asks.get(&n)?.clone(),
            from: self.origins.get(&n)?.clone(),
            called: called.cloned().unwrap_or_default(),
            passed_on: Vec::new(),
        })
    }
}

/// What a list draws of a request beside its words.
#[derive(Clone)]
struct Suggested {
    asks: Rc<Asks>,
    from: Option<String>,
    called: ItemNames,
    /// Who handed it on, as it was last read: a held one, which a list draws, tells nobody.
    passed_on: Vec<u64>,
}

impl Suggested {
    fn gone() -> Suggested {
        let gone = Said::Unread(Raw {
            why: say!(this_network_holds_no_approval).to_owned(),
            ..Raw::default()
        });
        Suggested {
            asks: Rc::new(Asks::One(gone)),
            from: None,
            called: ItemNames::new(),
            passed_on: Vec::new(),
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

    async fn asks(&self, n: u64, target: &Subject) -> Rc<Asks> {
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

    /// What each request suggests, by its number and whether it is signed: the things a signed one
    /// names are called as its signer read them.
    async fn suggested(
        &self,
        requests: impl Iterator<Item = (u64, bool)>,
    ) -> Result<HashMap<u64, Suggested>, Error> {
        let mut unread: BTreeMap<u64, bool> = requests.collect();
        let mut suggested: HashMap<u64, Suggested> = {
            let known = self.held.borrow();
            unread
                .iter()
                .filter_map(|(n, went_through)| Some((*n, known.suggested(*n, *went_through)?)))
                .collect()
        };
        unread.retain(|n, _| !suggested.contains_key(n));
        suggested.extend(self.suggestions(unread).await?);
        self.name(&mut suggested).await;
        Ok(suggested)
    }

    /// As [`Self::suggested`], of one request as it stands now.
    async fn suggested_now(&self, n: u64, went_through: bool) -> Result<Suggested, Error> {
        let mut suggested = self
            .suggestions(BTreeMap::from([(n, went_through)]))
            .await?;
        self.name(&mut suggested).await;
        Ok(suggested.remove(&n).unwrap_or_else(Suggested::gone))
    }

    async fn suggestions(
        &self,
        requests: BTreeMap<u64, bool>,
    ) -> Result<HashMap<u64, Suggested>, Error> {
        let numbers: Vec<u64> = requests.keys().copied().collect();
        let pages = numbers.chunks(store::LISTED as usize).map(|requests| {
            self.host.query(approvals_contract::ask::Numbered {
                requests: requests.to_vec(),
                page: PageRequest::first(store::LISTED),
            })
        });
        let pages = try_join_all(pages).await?.into_iter();
        let rows = pages.flat_map(|page| page.items);
        let rows = rows.filter_map(|row| row.read());
        let rows = rows.map(|row| {
            let went_through = requests
                .get(&row.n)
                .is_some_and(|went_through| *went_through);
            self.keep(row, went_through)
        });
        Ok(join_all(rows).await.into_iter().collect())
    }

    async fn name(&self, suggested: &mut HashMap<u64, Suggested>) {
        let each = suggested.values().map(|suggested| &*suggested.asks);
        let names = self.item_names(each).await;
        for suggested in suggested.values_mut() {
            suggested.asks = suggested.asks.called(&names).called(&suggested.called);
        }
    }

    async fn keep(&self, row: Suggestion, went_through: bool) -> (u64, Suggested) {
        let Suggestion {
            n,
            target,
            from,
            moved,
            called: Later(called),
            passed_on: Later(passed_on),
        } = row;
        let called = match went_through {
            true => as_read(called),
            false => ItemNames::new(),
        };
        {
            let mut held = self.held.borrow_mut();
            let time = moved.map(|moved| (moved.height, moved.time));
            held.times.extend(time);
            held.origins.insert(n, from.clone());
            if went_through {
                held.called.insert(n, called.clone());
            }
        }
        let asks = self.asks(n, &target).await;
        let suggested = Suggested {
            asks,
            from,
            called,
            passed_on: passed_on.into_iter().map(|pass| pass.by).collect(),
        };
        (n, suggested)
    }

    pub(crate) async fn waiting(self, signer: u64) -> Result<Waiting, Error> {
        let every =
            (self.host).query_all(|page| approvals_contract::ask::WaitingFor { signer, page });
        let every = every.await?;
        let suggested = self.suggested(every.iter().map(|request| (request.n, false)));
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
        let asked = approvals_contract::ask::Answers { signer, page };
        let found = self.host.query(asked).await?;
        let items: Vec<_> = found.items.into_iter().filter_map(|r| r.read()).collect();
        let rows = items.iter();
        let rows = rows.map(|row| (row.n, words::went_through(&row.answered)));
        let suggested = self.suggested(rows).await?;
        let each = items.into_iter().map(|row| {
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

    async fn given(&self, row: PastAnswer, suggested: Suggested) -> Given {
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

    pub(crate) async fn shown(
        self,
        n: u64,
        reader: Option<u64>,
        agrees_to: Option<u64>,
    ) -> Result<Option<Shown>, Error> {
        let Some(approval) = self
            .host
            .query(approvals_contract::ask::Request { n })
            .await?
            .and_then(|r| r.read())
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
        let is_open = approval.state == State::Open;
        let answered = |signer: &u64| approval.answers.iter().any(|answer| answer.by == *signer);
        let mut waits_on = approval.signers;
        waits_on.retain(|signer| is_open && !answered(signer));
        let mut answers = approval.answers.iter();
        let went_through = answers.any(|answer| words::went_through(&answer.answered));
        let source = &self;
        let answers = approval.answers.into_iter().map(|answer| async move {
            Reply {
                by: answer.by,
                at: source.time(answer.height).await,
                answered: answer.answered,
            }
        });
        let suggested_and_then_answers = async {
            let suggested = source.suggested_now(n, went_through).await;
            (suggested, join_all(answers).await)
        };
        let agreed_to = async {
            let (reader, by) = reader.zip(agrees_to)?;
            let (among, on) = (vec![reader], Ground::Agreed(by));
            let agreed = identity_role::ask::ActsAs { among, on };
            let agreed = source.host.query(agreed).await.ok()?;
            agreed.contains(&reader).then_some(by)
        };
        let edition = async {
            let Subject::Decision(d) = &approval.target else {
                return Ok::<_, Error>((None, Default::default()));
            };
            let (at, edition) = futures::join!(
                source.time(approval.height),
                crate::decision::Edition::read(&source.host, n, d, &approval.state)
            );
            Ok((at, edition?))
        };
        let (status, actions, (suggested, answers), agreed_to, edition) = futures::join!(
            status,
            actions,
            suggested_and_then_answers,
            agreed_to,
            edition
        );
        let (at, edition) = edition?;
        let actions = actions?;
        let suggested = suggested?;
        let waits = match &approval.target {
            Subject::Decision(_) => {
                reader.is_some_and(|who| waits_on.contains(&who)) && edition.next.is_none()
            }
            _ => {
                is_open
                    && actions
                        .iter()
                        .any(|a| a.label == approvals_contract::DECLINE)
            }
        };
        let refused = match approval.state {
            State::Decided { refused } => refused,
            _ => None,
        };
        Ok(Some(Shown {
            asked: Asked {
                n,
                asker: approval.asker,
                why: approval.why,
                from: suggested.from,
                at,
                asks: suggested.asks,
            },
            edition,
            waits,
            waits_on,
            passed_on: suggested.passed_on,
            status: status?,
            refused,
            actions,
            answers,
            agreed_to,
        }))
    }
}
