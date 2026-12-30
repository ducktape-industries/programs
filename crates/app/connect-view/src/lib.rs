//! Outside agents: the agent products a person already uses, what each needs to connect from here, and
//! the ones connected now, each with Disconnect (README).

#[macro_use(say)]
extern crate view as _;

use abi::AccountNumber;
use abi::open::Open;
use abi::role;
use computers_view::{Door, Row, door, yes_where_it_runs};
use connect_contract::{Connection, Contract as Connect, PROGRAM};
use futures::future::try_join_all;
use halo_role::ask::Slots;
use schedule_view::Reader;
use serde::{Deserialize, Serialize};
use view::methods::{HaloAt, HostSession, Session};
use view::prelude::*;
use vote_view::Undone;

#[cfg(test)]
mod tests;
mod ui;
mod ways;
mod words;

use ways::{Here, Mine, Part, Product, Vote, Why};

#[derive(Default, Serialize, Deserialize)]
pub struct Outside {
    #[serde(skip)]
    session: Session,
    #[serde(skip)]
    whose: view::Whose,
    /// Who runs the network's computers, whose screen puts connect on one.
    #[serde(skip)]
    computers: view::Seat,
    #[serde(skip)]
    node: Reread<Door>,
    #[serde(skip)]
    computer: Reread<Door>,
    #[serde(skip)]
    part: Reread<Part>,
    #[serde(skip)]
    connected: Reread<Vec<Connection>>,
    #[serde(skip)]
    opened: Opened,
    #[serde(skip)]
    answers: design::Answers,
    #[serde(skip)]
    address: TextField,
    #[serde(skip)]
    sending: Option<Task<()>>,
    #[serde(skip)]
    failed: Option<Act>,
    #[serde(skip)]
    results: design::Results,
}

#[derive(Default)]
enum Opened {
    #[default]
    Nothing,
    Product(Product),
    Leaving(AccountNumber),
}

impl Opened {
    fn offers(&self) -> Option<Act> {
        match self {
            Opened::Nothing => None,
            Opened::Product(_) => Some(Act::Allow),
            Opened::Leaving(account) => Some(Act::Disconnect(*account)),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Act {
    Allow,
    Disconnect(AccountNumber),
}

impl View for Outside {
    const NAME: &'static str = crate::sentences::outside_agents.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/bot.svg";
    const TINT: Tint = Tint::Teal;
    const GROUP: &'static str = crate::sentences::more.english();
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Host,
        Capability::Blob,
        Capability::Link,
        Capability::Clipboard,
    ];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.session_changed(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
    }
}

impl Outside {
    fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        let held = &self.session;
        let same_reader = (session.account, &session.chain_id, &session.signer)
            == (held.account, &held.chain_id, &held.signer);
        let same_door = session.endpoint == held.endpoint;
        if self.whose.changes(&session) {
            *self = Self {
                whose: std::mem::take(&mut self.whose),
                ..Self::default()
            };
        }
        self.session = session;
        if !(same_reader && same_door) {
            self.read_here_again(cx);
        }
        if !same_reader {
            self.read_connected_again(cx);
        }
    }

    fn read_part(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.part,
            |view, reading| part(reading.host(), Reader::of(&view.session)),
            Self::read_part,
            Self::read_doors,
        );
    }

    fn read_doors(&mut self, cx: &mut Context<Self>) {
        if self.part.ready().is_some_and(Part::needs_the_doors) {
            self.read_node(cx);
            self.read_computer(cx);
        }
    }

    fn read_node(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.node,
            |_, reading| door(reading.host(), HaloAt::Node),
            Self::read_node,
        );
    }

    fn read_computer(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.computer,
            |_, reading| door(reading.host(), HaloAt::Computer),
            Self::read_computer,
        );
    }

    fn read_connected(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.connected,
            |view, reading| connected(reading.host(), view.session.account),
            Self::read_connected,
        );
    }

    fn read_connected_again(&mut self, cx: &mut Context<Self>) {
        self.connected = Reread::default();
        self.read_connected(cx);
        cx.notify();
    }

    fn read_here_again(&mut self, cx: &mut Context<Self>) {
        self.part = Reread::default();
        self.node = Reread::default();
        self.computer = Reread::default();
        cx.follow_seat(self, role::HALO, |view| &mut view.computers, |_, _| {});
        self.read_part(cx);
        cx.notify();
    }

    fn here(&self) -> Here {
        let refused = [
            self.part.failed(),
            self.computer.failed(),
            self.node.failed(),
        ];
        let unread = match refused.iter().any(Option::is_some) {
            true => Here::Unread,
            false => Here::Reading,
        };
        let Some(part) = self.part.ready() else {
            return unread;
        };
        match ways::here(part, self.node.ready(), self.computer.ready()) {
            Here::Reading => unread,
            settled => settled,
        }
    }

    fn is_open(&self, shown: Product) -> bool {
        matches!(self.opened, Opened::Product(product) if product == shown)
    }

    fn is_leaving(&self, shown: AccountNumber) -> bool {
        matches!(self.opened, Opened::Leaving(account) if account == shown)
    }

    fn press(&mut self, product: Product, cx: &mut Context<Self>) {
        let opened = match self.is_open(product) {
            true => Opened::Nothing,
            false => Opened::Product(product),
        };
        self.turn_to(opened, cx);
        self.read_computer(cx);
    }

    fn turn_to(&mut self, opened: Opened, cx: &mut Context<Self>) {
        let left = self.opened.offers();
        self.failed.take_if(|failed| Some(*failed) == left);
        self.opened = opened;
        self.answers.rest();
        cx.notify();
    }

    fn copy(&mut self, given: String, cx: &mut Context<Self>) {
        design::copies(given.clone(), given, |view| &mut view.answers, cx);
    }

    fn vote(&mut self, vote: Vote, done: &'static str, cx: &mut Context<Self>) {
        let host = cx.host();
        let sent = async move {
            let Vote { lets, yes, waits } = vote;
            let voted = computers_view::vote(&host, &lets, yes, &waits).await;
            voted.map(|_| ())
        };
        self.send(Act::Allow, done.to_owned(), sent, cx);
    }

    fn disconnect(&mut self, account: AccountNumber, done: String, cx: &mut Context<Self>) {
        let host = cx.host();
        let op = connect_contract::Op::Disconnect { account };
        let sent = async move {
            let answer = host.ask::<Submit<Connect>>(op).await;
            let ended = host.ended(PROGRAM, answer).await;
            Undone::at_the_end(&ended).map_or(Ok(()), Err)
        };
        self.send(Act::Disconnect(account), done, sent, cx);
    }

    fn send(
        &mut self,
        act: Act,
        done: String,
        sent: impl Future<Output = Result<(), Undone>> + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.sending.is_some() {
            return;
        }
        self.failed = None;
        self.sending = Some(cx.hear(sent, move |view, sent, cx| match sent {
            Ok(()) => {
                let shown = cx.once_read_anew(move |view, cx| {
                    view.sending = None;
                    view.landed(act, done);
                    cx.notify();
                });
                view.sending = Some(shown);
            }
            Err(undone) => {
                view.sending = None;
                if !undone.is_declined {
                    cx.host().log(format!(
                        "{}: what was pressed did not land: {}",
                        Self::NAME,
                        undone.why
                    ));
                    view.failed = Some(act);
                }
                cx.notify();
            }
        }));
        cx.notify();
    }

    fn landed(&mut self, act: Act, done: String) {
        self.results.say(done);
        let of_the_open_question =
            matches!(act, Act::Disconnect(account) if self.is_leaving(account));
        if of_the_open_question {
            self.opened = Opened::Nothing;
        }
    }
}

async fn part(host: Host, reader: Reader) -> Result<Part, Error> {
    let live = programs_role::ask::Program(PROGRAM.to_owned());
    let (_, entry) = host.query(live).await?;
    let Some(entry) = entry else {
        return Ok(Part::Absent);
    };
    let code = schedule_view::code_id(&entry.code);
    let row = computers_view::unvoted(&host, PROGRAM, &code).await?;
    if let Some(row) = row.filter(Row::lacks_a_need) {
        return Ok(Part::Unallowed(waits(&host, &reader, &row).await?));
    }
    Ok(Part::Allowed(mine(&host, reader.account).await?))
}

async fn waits(host: &Host, reader: &Reader, row: &Row) -> Result<Why, Error> {
    let voices = schedule_view::voices(host, reader).await?;
    let Some(lets) = row.vote().filter(|_| !voices.is_empty()) else {
        return Ok(Why::Unvoted);
    };
    let open = schedule_view::motions(host).await?;
    if row.standing(&voices, &open.waiting).mine_are_in {
        return Ok(Why::Voted);
    }
    Ok(Why::Votes(Box::new(Vote {
        lets: lets.clone(),
        yes: yes_where_it_runs(host, reader.account, lets).await?,
        waits: open.waits,
    })))
}

async fn mine(host: &Host, account: Option<AccountNumber>) -> Result<Vec<Mine>, Error> {
    let Some(owner) = account else {
        return Ok(Vec::new());
    };
    let keys = computers_view::owned(host, owner).await?;
    try_join_all(keys.into_iter().map(|key| there(host, key))).await
}

async fn there(host: &Host, key: Vec<u8>) -> Result<Mine, Error> {
    let asked = Slots {
        program: PROGRAM.to_owned(),
        node: Some(key.clone()),
        taking: None,
        after: None,
        limit: None,
    };
    let (slots, _) = host.query(asked).await?;
    Ok(Mine {
        key,
        runs: !slots.is_empty(),
    })
}

async fn connected(host: Host, account: Option<AccountNumber>) -> Result<Vec<Connection>, Error> {
    let Some(by) = account else {
        return Ok(Vec::new());
    };
    let held = host.query_all(|page| connect_contract::ask::Connected { by, page });
    let held = held.await?;
    Ok(held.iter().filter_map(Open::read).collect())
}

export_view!(Outside);

view::sentences!();
