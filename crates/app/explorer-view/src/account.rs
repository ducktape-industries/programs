//! One account's page: the account whole, what it used, what it did a page at a time and day by
//! day, and under a finger the transactions behind its newest frames. It holds its own reads.
use activity_contract::{Frame, Used};
use futures::future::try_join_all;
use identity_role::{Account, Refusal};
use view::Paged;
use view::prelude::*;

use crate::LEAST_LIST;
use crate::chain::{self, TxRow};
use crate::days::Days;
use crate::queries;
use crate::tx::described;

const NEWEST: usize = queries::PAGE as usize;

pub(crate) struct OpenAccount {
    pub(crate) number: u64,
    pub(crate) whole: Reread<Option<Account>>,
    reader: Option<u64>,
    blocked: Reread<bool>,
    used: Reread<Vec<Used>>,
    pub(crate) acted: Paged<Frame, OpenAccount>,
    pub(crate) days: Days,
    pub(crate) rows: Loadable<Vec<TxRow>>,
    rows_of: Option<Vec<TxPlace>>,
    describing: Vec<Task<()>>,
    is_resting: bool,
}

fn frames(number: u64, cx: &mut Context<OpenAccount>) -> Paged<Frame, OpenAccount> {
    let frames = Paged::new(
        move |reading, after| queries::acted(reading.host(), number, after),
        |page: &mut OpenAccount| Some(&mut page.acted),
        cx,
    );
    frames.stays()
}

pub(crate) fn place_of(frame: &Frame) -> TxPlace {
    TxPlace {
        height: frame.height,
        position: frame.position,
    }
}

impl OpenAccount {
    pub(crate) fn open(number: u64, cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            number,
            whole: Reread::default(),
            reader: None,
            blocked: Reread::default(),
            used: Reread::default(),
            acted: frames(number, cx),
            days: Days::default(),
            rows: Loadable::Idle,
            rows_of: None,
            describing: Vec::new(),
            is_resting: false,
        };
        page.ask(cx);
        cx.observe_self(|page, _, cx| page.settle(cx)).detach();
        page
    }

    pub(crate) fn ask(&mut self, cx: &mut Context<Self>) {
        let number = self.number;
        if self.whole.failed().is_some() {
            self.whole = Reread::default();
        }
        if self.used.failed().is_some() {
            self.used = Reread::default();
        }
        if self.rows.failed().is_some() {
            self.rows_of = None;
        }
        let is_long = self.acted.rows().len() > NEWEST;
        let was_resting = std::mem::take(&mut self.is_resting);
        if was_resting && is_long {
            self.acted = frames(number, cx);
        } else if was_resting || self.acted.failed().is_some() {
            self.acted.reread(cx);
        }
        cx.stand(
            self,
            |page| &mut page.whole,
            identity_role::ask::Get { number },
            |account| account,
            |_, _| {},
        );
        cx.stand(
            self,
            |page| &mut page.used,
            activity_contract::ask::UsedBy {
                accounts: vec![number],
            },
            |used| used,
            |_, _| {},
        );
        self.read_days(cx);
        cx.notify();
    }

    /// Whether the reader blocks this account, asked anew for another reader.
    pub(crate) fn read_by(&mut self, reader: Option<u64>, cx: &mut Context<Self>) {
        let reader = reader.filter(|reader| *reader != self.number);
        if self.reader != reader {
            self.reader = reader;
            self.blocked = Reread::default();
            cx.notify();
        }
        let Some(reader) = reader else {
            return;
        };
        cx.stand(
            self,
            |page| &mut page.blocked,
            identity_role::ask::Refuses {
                pairs: vec![(reader, self.number)],
                why: Refusal::Blocked,
            },
            |held| held == [true],
            |_, _| {},
        );
    }

    pub(crate) fn is_blocked(&self) -> bool {
        self.blocked.ready() == Some(&true)
    }

    /// Whether the reader is offered to write to this account: not before it is known that they
    /// don't block it, unless that was refused.
    pub(crate) fn may_be_written(&self) -> bool {
        self.blocked.ready() == Some(&false) || self.blocked.failed().is_some()
    }

    pub(crate) fn rest(&mut self) {
        self.whole.rest();
        self.blocked.rest();
        self.used.rest();
        self.acted.rest();
        self.days.rest();
        self.is_resting = true;
    }

    pub(crate) fn account(&self) -> Option<&Account> {
        self.whole.ready()?.as_ref()
    }

    pub(crate) fn is_no_one(&self) -> bool {
        matches!(self.whole.ready(), Some(None))
    }

    pub(crate) fn sent(&self) -> Option<u64> {
        let used = self.used.ready()?;
        Some(used.iter().map(|used| used.frames).sum())
    }

    pub(crate) fn programs_used(&self) -> Vec<(&str, u64)> {
        let used = self.used.ready().map_or(&[][..], Vec::as_slice);
        let counted = used.iter().map(|used| (used.program.as_str(), used.frames));
        let mut counted: Vec<(&str, u64)> = counted.collect();
        counted.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        counted
    }

    pub(crate) fn reads_used(&self) -> bool {
        self.used.ready().is_none() & self.used.failed().is_none()
    }

    pub(crate) fn knows_activity(&self) -> bool {
        !self.acted.is_loading() & self.acted.failed().is_none()
    }

    pub(crate) fn last_signed(&self, key: &[u8]) -> Option<u64> {
        let frame = self.acted.known().find(|frame| frame.signer == key);
        frame.map(|frame| frame.time)
    }

    pub(crate) fn newest(&self) -> impl Iterator<Item = &Frame> {
        self.acted.rows().iter().take(NEWEST)
    }

    pub(crate) fn tx_at(&self, place: TxPlace) -> Option<&TxRow> {
        self.rows.ready()?.iter().find(|tx| tx.place() == place)
    }

    pub(crate) fn settle(&mut self, cx: &mut Context<Self>) {
        if self.days.keep_midnights() {
            cx.notify();
        }
        self.read_rows(cx);
    }

    fn read_rows(&mut self, cx: &mut Context<Self>) {
        let is_drawn_as_rows = design::one_page(LEAST_LIST, cx);
        if !(self.knows_activity() & is_drawn_as_rows) {
            return;
        }
        let places: Vec<TxPlace> = self.newest().map(place_of).collect();
        if self.rows_of.as_ref() == Some(&places) {
            return;
        }
        self.rows_of = Some(places.clone());
        let held = self.rows.ready().cloned().unwrap_or_default();
        let host = cx.host();
        let read = async move {
            let rows = places.into_iter().map(|place| {
                let held = held.iter().find(|held| held.place() == place).cloned();
                let at = TxAsk {
                    tx: TxRef::At {
                        height: place.height,
                        position: place.position,
                    },
                    most: view::described::MOST_READ_FOR_A_ROW,
                };
                let host = &host;
                async move {
                    let Some(held) = held else {
                        return Ok(host.ask::<ChainTx>(at).await?.map(chain::located));
                    };
                    Ok::<_, Error>(Some(held))
                }
            });
            let rows = try_join_all(rows).await?.into_iter().flatten().collect();
            Ok::<Vec<TxRow>, Error>(rows)
        };
        cx.load_then(self, read, |page| &mut page.rows, Self::describe_rows);
    }

    fn describe_rows(&mut self, cx: &mut Context<Self>) {
        let rows = self.rows.ready().map_or(&[][..], Vec::as_slice);
        let unsaid = rows.iter().filter(|row| row.op().is_none());
        let unsaid: Vec<TxRow> = unsaid.cloned().collect();
        let mut describing = Vec::with_capacity(unsaid.len());
        for mut row in unsaid {
            let Some(payload) = row.payload.take() else {
                continue;
            };
            let (host, place) = (cx.host(), row.place());
            let says = async move {
                let ran = row.receipt.as_ref();
                Ok::<_, Error>(described(&host, &row.target, payload, ran).await)
            };
            describing.push(cx.land(says, move |page, said, cx| {
                let mut rows = page.rows.ready_mut().into_iter().flatten();
                let row = rows.find(|row| row.place() == place);
                if let (Some(row), Ok(op)) = (row, said) {
                    row.say(op);
                    cx.notify();
                }
            }));
        }
        self.describing = describing;
    }
}
