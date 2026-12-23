//! Outside agents: the agent products a person already uses, what each needs to connect from here, and
//! the ones connected now, each with Disconnect (README).
use abi::AccountNumber;
use abi::open::Open;
use connect_contract::{Connection, Contract as Connect, PROGRAM};
use hosting_view::{Door, Mine, Press, Row};
use schedule_view::Reader;
use serde::{Deserialize, Serialize};
use view::methods::{ClipboardWrite, HaloAt, HostSession, Session};
use view::prelude::*;

#[cfg(test)]
mod tests;
mod ui;
mod ways;
mod words;

use ways::{Here, Part, Product, Why};

#[derive(Default, Serialize, Deserialize)]
pub struct Outside {
    #[serde(skip)]
    session: Session,
    #[serde(skip)]
    node: Reread<Door>,
    #[serde(skip)]
    computer: Reread<Door>,
    #[serde(skip)]
    part: Reread<Part>,
    #[serde(skip)]
    connected: Reread<Vec<Connection>>,
    #[serde(skip)]
    opened: Option<Product>,
    #[serde(skip)]
    address: TextField,
    #[serde(skip)]
    copied: Option<String>,
    #[serde(skip)]
    leaving: Option<AccountNumber>,
    #[serde(skip)]
    sending: Option<Task<()>>,
    #[serde(skip)]
    failed: bool,
}

impl View for Outside {
    const NAME: &'static str = "Outside agents";
    const DESCRIPTION: &'static str = "Connects an agent product you already use, such as Claude, ChatGPT, Claude Code or Codex, to this network as an agent account of yours, and disconnects it.";
    const ICON: &'static str = "icons/bot.svg";
    const TINT: Tint = Tint::Teal;
    const GROUP: &'static str = "More";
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
        let of = |session: &Session| {
            (
                session.account,
                session.chain_id.clone(),
                session.endpoint.clone(),
            )
        };
        let same = of(&self.session) == of(&session);
        if same {
            self.session = session;
            return;
        }
        *self = Self {
            session,
            ..Self::default()
        };
        self.read_part(cx);
        self.read_connected(cx);
        cx.notify();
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
        let part = self.part.ready();
        let owns = part.is_some_and(|part| !part.mine().is_empty());
        if owns {
            self.read_node(cx);
            self.read_computer(cx);
        }
    }

    fn read_node(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.node,
            |_, reading| hosting_view::door(reading.host(), HaloAt::Node),
            Self::read_node,
        );
    }

    fn read_computer(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.computer,
            |_, reading| hosting_view::door(reading.host(), HaloAt::Computer),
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

    fn open(&mut self, product: Product, cx: &mut Context<Self>) {
        let shut = self.opened == Some(product);
        self.opened = (!shut).then_some(product);
        self.copied = None;
        self.failed = false;
        self.leaving = None;
        self.read_computer(cx);
        cx.notify();
    }

    fn copy(&mut self, given: String, cx: &mut Context<Self>) {
        cx.host().notify::<ClipboardWrite>(given.clone());
        self.copied = Some(given);
        cx.notify();
    }

    fn allow(&mut self, node: Mine, cx: &mut Context<Self>) {
        let sent = hosting_view::send(cx.host(), PROGRAM.to_owned(), Press::Run(node));
        self.send(sent, |_, _| {}, cx);
    }

    fn vote(&mut self, lacks: Vec<halo_contract::Op>, cx: &mut Context<Self>) {
        self.send(voted(cx.host(), lacks), |_, _| {}, cx);
    }

    fn leave(&mut self, account: Option<AccountNumber>, cx: &mut Context<Self>) {
        self.leaving = account;
        self.opened = None;
        self.failed = false;
        cx.notify();
    }

    fn disconnect(&mut self, account: AccountNumber, cx: &mut Context<Self>) {
        let host = cx.host();
        let op = connect_contract::Op::Disconnect { account };
        let sent = async move { Ok(design::failure(&host.ask::<Submit<Connect>>(op).await)) };
        self.send(sent, |view, cx| view.leave(None, cx), cx);
    }

    fn send(
        &mut self,
        sent: impl Future<Output = Result<Option<String>, Error>> + 'static,
        landed: fn(&mut Self, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) {
        self.failed = false;
        self.sending = Some(cx.land(sent, move |view, answer, cx| {
            view.sending = None;
            let problem = answer.unwrap_or_else(|refusal| Some(design::sentence(&refusal)));
            match problem {
                None => landed(view, cx),
                Some(problem) => {
                    cx.host().log(format!(
                        "{}: what was pressed did not land: {problem}",
                        Self::NAME
                    ));
                    view.failed = true;
                }
            }
            cx.notify();
        }));
        cx.notify();
    }
}

async fn part(host: Host, reader: Reader) -> Result<Part, Error> {
    let live = programs_contract::ask::Program(PROGRAM.to_owned());
    let (_, entry) = host.query(live).await?;
    let Some(entry) = entry else {
        return Ok(Part::Absent);
    };
    let code = schedule_view::code_id(&entry.code);
    let row = hosting_view::lacks(&host, PROGRAM, &code).await?;
    if let Some(row) = row.filter(ways::is_barred_by_the_vote) {
        return Ok(Part::Unallowed(waits(&host, &reader, row).await?));
    }
    let hosted = hosting_view::read(host, reader, PROGRAM.to_owned(), code).await?;
    Ok(hosted.map_or(Part::Absent, Part::Allowed))
}

async fn waits(host: &Host, reader: &Reader, row: Row) -> Result<Why, Error> {
    let voices = schedule_view::voices(host, reader).await?;
    let votes = row.votes();
    if [voices.is_empty(), votes.is_empty()].contains(&true) {
        return Ok(Why::Unvoted);
    }
    let (_, motions) = schedule_view::motions(host).await?;
    Ok(match row.standing(&voices, &motions).mine_are_in {
        true => Why::Voted,
        false => Why::Votes(votes),
    })
}

async fn voted(host: Host, lacks: Vec<halo_contract::Op>) -> Result<Option<String>, Error> {
    for row in &lacks {
        if let Err(problem) = hosting_view::vote(&host, row).await {
            return Ok(Some(problem));
        }
    }
    Ok(None)
}

async fn connected(host: Host, account: Option<AccountNumber>) -> Result<Vec<Connection>, Error> {
    let Some(by) = account else {
        return Ok(Vec::new());
    };
    let asked = |after| connect_contract::ask::Connected {
        by,
        page: connect_contract::PageRequest { after, limit: None },
    };
    let held = host.query_all(asked).await?;
    Ok(held.iter().filter_map(Open::read).collect())
}

export_view!(Outside);
