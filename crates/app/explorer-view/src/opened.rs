//! The page on show: asked for what it lacks as the reader arrives, at rest once they leave, and
//! brought up to what the explorer reads of the chain and the network while it is open. The last
//! page of each kind is kept, so going back draws it at once.
use view::accounts::Holder;
use view::prelude::*;

use crate::account::OpenAccount;
use crate::accounts::AccountList;
use crate::block::OpenBlock;
use crate::chain::{self, TxRow};
use crate::program::OpenProgram;
use crate::sent::OpenSent;
use crate::state::Route;
use crate::tx::OpenTx;
use crate::txs::{Sight, TxList};
use crate::{BlockRow, Explorer};

impl Explorer {
    pub(crate) fn account_page(&self, number: u64) -> Option<&Entity<OpenAccount>> {
        let page = self.open_account.as_ref();
        page.filter(|page| page.get().number == number)
    }

    pub(crate) fn block_page(&self, height: u64) -> Option<&Entity<OpenBlock>> {
        let page = self.open_block.as_ref();
        page.filter(|page| page.get().is_at(height))
    }

    pub(crate) fn sent_page(&self, account: u64, program: &str) -> Option<&Entity<OpenSent>> {
        let page = self.open_sent.as_ref();
        page.filter(|page| page.get().is_of(account, program))
    }

    pub(crate) fn sent_on_show(&self) -> Option<&Entity<OpenSent>> {
        match self.pages.top() {
            Route::Sent { account, program } => self.sent_page(*account, program),
            _ => None,
        }
    }

    pub(crate) fn tx_page(&self, place: TxPlace, by: Option<u64>) -> Option<&Entity<OpenTx>> {
        let page = self.open_tx.as_ref();
        page.filter(|page| page.get().is_at(place, by))
    }

    pub(crate) fn program_page(&self, name: &str) -> Option<&Entity<OpenProgram>> {
        let page = self.open_program.as_ref();
        page.filter(|page| page.get().name == name)
    }

    pub(crate) fn program_on_show(&self) -> Option<&Entity<OpenProgram>> {
        match self.pages.top() {
            Route::Program(name) => self.program_page(name),
            _ => None,
        }
    }

    pub(crate) fn block(&self, height: u64) -> Option<BlockRow> {
        if let Some(block) = self.chain.block(height) {
            return Some(block.clone());
        }
        let page = self.block_page(height)?.get();
        page.read.ready()?.clone()
    }

    pub(crate) fn rest_pages(&mut self, cx: &mut Context<Self>) {
        if let Some(list) = &self.account_list {
            list.update(cx, |list, _| list.rest());
        }
        if let Some(page) = &self.open_account {
            page.update(cx, |page, _| page.rest());
        }
        if let Some(page) = &self.open_sent {
            page.update(cx, |page, _| page.rest());
        }
        if let Some(page) = &self.open_tx {
            page.update(cx, |page, _| page.rest());
        }
        if let Some(page) = &self.open_program {
            page.update(cx, |page, _| page.rest());
        }
        if let Some(txs) = &self.txs {
            txs.update(cx, |txs, _| txs.rest());
        }
    }

    pub(crate) fn ask_page(&mut self, cx: &mut Context<Self>) {
        match self.pages.top().clone() {
            Route::Accounts => match &self.account_list {
                Some(list) => list.update(cx, AccountList::ask),
                None => self.account_list = Some(cx.new(AccountList::open)),
            },
            Route::Account(number) => {
                match self.account_page(number) {
                    Some(page) => page.update(cx, OpenAccount::ask),
                    None => {
                        let page = cx.new(|cx| OpenAccount::open(number, cx));
                        self.open_account = Some(page);
                    }
                }
                self.tell_who_reads(cx);
            }
            Route::Sent { account, program } => match self.sent_page(account, &program) {
                Some(page) => page.update(cx, OpenSent::ask),
                None => {
                    let page = cx.new(|cx| OpenSent::open(account, program, cx));
                    self.open_sent = Some(page);
                }
            },
            Route::Tx {
                height,
                position,
                by,
            } => {
                let place = TxPlace { height, position };
                match self.tx_page(place, by) {
                    Some(page) => page.update(cx, OpenTx::ask),
                    None => self.show_tx((place, by), self.acted_tx(place), cx),
                }
            }
            Route::Block(height) => {
                if let Some(page) = self.block_page(height) {
                    page.update(cx, OpenBlock::ask);
                }
            }
            Route::Programs => self.ask_programs(cx),
            Route::Program(name) => {
                self.ask_programs(cx);
                match self.program_page(&name) {
                    Some(page) => page.update(cx, |page, _| page.ask()),
                    None => self.open_program = Some(cx.new(|_| OpenProgram::open(name))),
                }
            }
            Route::Transactions(Some(_)) => self.follow_newest(cx),
            Route::Overview | Route::Blocks | Route::Transactions(None) => {}
        }
        if self.shows_window() {
            self.pull(cx);
        }
        cx.notify();
    }

    pub(crate) fn tell_who_reads(&self, cx: &mut Context<Self>) {
        let Route::Account(number) = self.pages.top() else {
            return;
        };
        if let Some(page) = self.account_page(*number) {
            page.update(cx, |page, cx| page.read_by(self.reader.account, cx));
        }
    }

    fn ask_programs(&mut self, cx: &mut Context<Self>) {
        if self.built.failed().is_some() {
            self.built = Reread::default();
        }
        if self.built.rests() {
            self.read_built(cx);
        }
        if self.changers.failed().is_some() {
            self.changers = Reread::default();
        }
        if self.changers.rests() {
            self.read_changers(cx);
        }
    }

    pub(crate) fn hold_tx(&mut self, located: Located, cx: &mut Context<Self>) {
        let tx = chain::located(located);
        self.show_tx((tx.place(), None), Some(tx), cx);
    }

    fn show_tx(
        &mut self,
        (place, by): (TxPlace, Option<u64>),
        held: Option<TxRow>,
        cx: &mut Context<Self>,
    ) {
        self.open_tx = Some(cx.new(|cx| OpenTx::open(place, by, held, cx)));
        self.hear_tx(cx);
    }

    pub(crate) fn hear_tx(&mut self, cx: &mut Context<Self>) {
        let page = self.open_tx.as_ref();
        self.hearing_tx = page.map(|page| cx.observe(page, |_, _, cx| cx.notify()));
    }

    fn acted_tx(&self, place: TxPlace) -> Option<TxRow> {
        let page = self.open_account.as_ref()?.get();
        page.tx_at(place).cloned()
    }

    pub(crate) fn place_of(&self, hash: &[u8; 32]) -> Option<TxPlace> {
        let is_it = |tx: &&TxRow| tx.hash == *hash;
        let listed = self.txs.as_ref().and_then(|txs| {
            let txs = txs.get();
            txs.rows().iter().find(is_it).map(TxRow::place)
        });
        let opened = || {
            let page = self.open_tx.as_ref()?.get();
            page.tx().filter(is_it).map(TxRow::place)
        };
        let acted = || {
            let page = self.open_account.as_ref()?.get();
            page.rows.ready()?.iter().find(is_it).map(TxRow::place)
        };
        listed.or_else(opened).or_else(acted)
    }

    pub(crate) fn settle(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.look(cx);
        match self.pages.top().clone() {
            Route::Overview => {
                let latest = 0..crate::ui::LATEST.min(self.chain.transactions());
                let sight = Sight {
                    list: Some(TxList::Window),
                    rows: vec![latest],
                };
                self.want(sight, cx);
            }
            Route::Block(height) => self.settle_block(height, cx),
            Route::Tx {
                height,
                position,
                by,
            } => self.settle_signer((TxPlace { height, position }, by), cx),
            Route::Transactions(Some(program)) => {
                let list = TxList::To(program);
                if self.shown_to_come(&list) {
                    let first = 0..design::placeholder::PAGE;
                    let sight = Sight {
                        list: Some(list),
                        rows: vec![first],
                    };
                    self.want(sight, cx);
                }
            }
            Route::Account(number) => {
                if let Some(page) = self.account_page(number) {
                    page.update(cx, OpenAccount::settle);
                }
            }
            Route::Program(name) => {
                if let (Some(page), Some(code)) = (self.program_page(&name), self.code_of(&name)) {
                    page.update(cx, |page, cx| page.runs(code, cx));
                }
            }
            Route::Blocks
            | Route::Transactions(None)
            | Route::Accounts
            | Route::Sent { .. }
            | Route::Programs => {}
        }
    }

    fn settle_block(&mut self, height: u64, cx: &mut Context<Self>) {
        let is_held = self.chain.block(height).is_some() || self.block_page(height).is_some();
        if is_held {
            return;
        }
        self.open_block = Some(cx.new(|cx| OpenBlock::open(height, cx)));
        cx.notify();
    }

    fn settle_signer(&mut self, (place, by): (TxPlace, Option<u64>), cx: &mut Context<Self>) {
        let Some(page) = self.tx_page(place, by) else {
            return;
        };
        let signer = page.get().tx().map(|tx| tx.signer.clone());
        if let Some(Holder::Account(number)) = signer.map(|key| self.holder(&key)) {
            page.update(cx, |page, cx| page.signed_by(number, cx));
        }
    }
}
