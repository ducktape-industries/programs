//! Compute: every node's offer of confined runs, the runs each node runs now and the runs no node
//! claimed yet, each with who asked and what it runs, re-read whenever compute writes.
use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use view::Task;
use view::prelude::*;

#[cfg(test)]
mod tests;
mod ui;

pub const PAGE: u64 = 20;

#[derive(Serialize, Deserialize)]
pub struct Compute {
    board: Reread<Board>,
    shown: u64,
    selected: Option<String>,
    run: Option<u64>,
    opened: bool,
    #[serde(skip)]
    names: HashMap<u64, Option<String>>,
    #[serde(skip)]
    naming: HashMap<u64, Task<()>>,
    #[serde(skip)]
    unnamed: bool,
}

impl Default for Compute {
    fn default() -> Self {
        Compute {
            board: Reread::default(),
            shown: PAGE,
            selected: None,
            run: None,
            opened: false,
            names: HashMap::new(),
            naming: HashMap::new(),
            unnamed: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Board {
    pub height: u64,
    pub offers: Vec<Offer>,
    pub more: bool,
    pub queued: Vec<Run>,
    pub queued_more: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    pub node: String,
    pub labels: Vec<String>,
    pub reserved: bool,
    pub toolchains: Vec<String>,
    pub read: Vec<String>,
    pub connect: Option<Vec<u16>>,
    pub running: Vec<Run>,
}

impl Offer {
    pub fn short(&self) -> &str {
        self.node.get(..8).unwrap_or(&self.node)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Placed {
    #[default]
    Queued,
    Running,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub id: u64,
    pub account: Option<u64>,
    pub requester: String,
    pub placed: Placed,
    pub since: u64,
    pub node: Option<String>,
    pub what: What,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct What {
    pub label: Option<String>,
    pub toolchain: Option<String>,
    pub command: Vec<String>,
    pub inputs: Vec<String>,
    pub env: Vec<String>,
    pub kept: Option<String>,
    pub unread: Option<String>,
}

pub fn what_of(body: &[u8]) -> What {
    let body: Value = match serde_json::from_slice(body) {
        Ok(body) => body,
        Err(error) => {
            return What {
                unread: Some(error.to_string()),
                ..What::default()
            };
        }
    };
    let words = |value: &Value| -> Vec<String> {
        value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|word| word.as_str().map(str::to_owned))
            .collect()
    };
    let text = |value: &Value| value.as_str().map(str::to_owned);
    What {
        label: text(&body["label"]),
        toolchain: text(&body["toolchain"]),
        command: words(&body["command"]),
        inputs: (body["inputs"].as_array().into_iter().flatten())
            .filter_map(|input| text(&input["path"]))
            .collect(),
        env: (body["env"].as_object().into_iter().flatten())
            .map(|(name, _)| name.clone())
            .collect(),
        kept: text(&body["keep"]["to"]),
        unread: None,
    }
}

pub fn run_of(id: u64, requester: String, ask: &[u8], placed: Placed, since: u64) -> Run {
    let (account, what) = match abi::decode::<compute_contract::Run>(ask) {
        Ok(run) => (Some(run.account), what_of(&run.body)),
        Err(fault) => {
            let what = What {
                unread: Some(fault.sentence),
                ..What::default()
            };
            (None, what)
        }
    };
    Run {
        id,
        account,
        requester,
        placed,
        since,
        node: None,
        what,
    }
}

impl View for Compute {
    const NAME: &'static str = "Compute";
    const DESCRIPTION: &'static str = "Each node's offer of confined runs, the runs each node runs now and the runs no node claimed yet, with what each runs and who asked.";
    const ICON: &'static str = "icons/cpu.svg";
    const TINT: Tint = Tint::Green;
    const GROUP: &'static str = "Monitor";
    const CAPABILITIES: &'static [Capability] = &[Capability::Host, Capability::Program];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<Changes<compute_contract::Contract>>((), |view, change, cx| match change {
            Ok(_) => view.reread(cx),
            Err(refusal) => cx.log_refused("compute's changes", &refusal),
        })
        .detach();
        self.reread(cx);
    }
}

export_view!(Compute);

impl Compute {
    fn reread(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.unnamed) {
            cx.notify();
        }
        cx.reread(
            self,
            |view| &mut view.board,
            |view, cx| read_board(cx.host(), view.shown),
            Self::reread,
        );
    }

    fn show_more(&mut self, cx: &mut Context<Self>) {
        self.shown += PAGE;
        cx.notify();
        self.reread(cx);
    }

    fn select(&mut self, node: String, cx: &mut Context<Self>) {
        self.selected = Some(node);
        self.opened = true;
        self.run = None;
        cx.notify();
    }

    fn who(&mut self, account: Option<u64>, cx: &mut Context<Self>) -> String {
        let Some(account) = account else {
            return "no account".to_owned();
        };
        let number = format!("account {account}");
        match self.names.get(&account) {
            Some(Some(name)) => return format!("{name} · {number}"),
            Some(None) => return number,
            None => {}
        }
        if let std::collections::hash_map::Entry::Vacant(slot) = self.naming.entry(account) {
            let host = cx.host();
            slot.insert(cx.spawn(async move |this, cx| {
                let asked = identity_contract::ask::Profile { number: account };
                let read = host.query(asked).await;
                let _ = this.update(cx, |view, cx| {
                    view.naming.remove(&account);
                    match read {
                        Ok(profile) => {
                            view.names
                                .insert(account, profile.map(|profile| profile.name));
                            cx.notify();
                        }
                        Err(_) => view.unnamed = true,
                    }
                });
            }));
        }
        number
    }

    fn close_offer(&mut self, cx: &mut Context<Self>) {
        self.opened = false;
        self.run = None;
        cx.notify();
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        match self.run {
            Some(_) => self.pick_run(None, cx),
            None => self.close_offer(cx),
        }
    }

    fn pick_run(&mut self, run: Option<u64>, cx: &mut Context<Self>) {
        self.run = run;
        cx.notify();
    }
}

fn first(limit: u64) -> compute_contract::PageRequest {
    compute_contract::PageRequest {
        after: None,
        limit: Some(limit),
    }
}

async fn read_board(host: Host, shown: u64) -> Result<Board, Error> {
    let offers = host
        .query(compute_contract::ask::Offers { page: first(shown) })
        .await?;
    let mut board = Board {
        height: offers.height,
        more: offers.next.is_some(),
        ..Board::default()
    };
    for (node, offer) in offers.items {
        let page = first(u64::from(abi::role::halo::MAX_PAGE));
        let asked = compute_contract::ask::Handed {
            node: node.clone(),
            page,
        };
        let pending = host.query(asked).await?;
        let terms = host
            .query(compute_contract::ask::Terms { node: node.clone() })
            .await?;
        let key = abi::hex(&node);
        let running = (pending.items.iter())
            .map(|row| {
                let requester = row.requester.to_string();
                let run = run_of(row.id, requester, &row.ask, Placed::Running, row.assigned);
                Run {
                    node: Some(key.clone()),
                    ..run
                }
            })
            .collect();
        board.offers.push(Offer {
            node: key,
            labels: terms.labels,
            reserved: terms.reserved,
            toolchains: offer.toolchains.into_iter().map(|(name, _)| name).collect(),
            read: offer.read,
            connect: offer.connect,
            running,
        });
    }
    let queued = host
        .query(compute_contract::ask::Queued { page: first(PAGE) })
        .await?;
    board.queued_more = queued.next.is_some();
    board.queued = (queued.items.iter())
        .map(|queued| {
            let requester = queued.requester.to_string();
            run_of(
                queued.id,
                requester,
                &queued.ask,
                Placed::Queued,
                queued.made,
            )
        })
        .collect();
    Ok(board)
}
