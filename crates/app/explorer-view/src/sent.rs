//! What one account sent one program: activity's rows, newest first and as far as they are drawn,
//! and how many it counts. It holds its own reads.
use activity_contract::{Sent, Used};
use view::Paged;
use view::prelude::*;

use crate::queries;

const NEWEST: usize = queries::PAGE as usize;

pub(crate) struct OpenSent {
    pub(crate) account: u64,
    pub(crate) program: String,
    pub(crate) rows: Paged<Sent, OpenSent>,
    used: Reread<Vec<Used>>,
    is_resting: bool,
}

fn rows(account: u64, program: &str, cx: &mut Context<OpenSent>) -> Paged<Sent, OpenSent> {
    let program = program.to_owned();
    let rows = Paged::new(
        move |reading, after| queries::sent_to(reading.host(), (account, program.clone()), after),
        |page: &mut OpenSent| Some(&mut page.rows),
        cx,
    );
    rows.stays()
}

impl OpenSent {
    pub(crate) fn open(account: u64, program: String, cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            account,
            rows: rows(account, &program, cx),
            program,
            used: Reread::default(),
            is_resting: false,
        };
        page.ask(cx);
        page
    }

    pub(crate) fn is_of(&self, account: u64, program: &str) -> bool {
        self.account == account && self.program == program
    }

    pub(crate) fn ask(&mut self, cx: &mut Context<Self>) {
        if self.used.failed().is_some() {
            self.used = Reread::default();
        }
        let is_long = self.rows.rows().len() > NEWEST;
        let was_resting = std::mem::take(&mut self.is_resting);
        let is_refused = self.rows.failed().is_some();
        match (was_resting, is_long) {
            (true, true) => self.rows = rows(self.account, &self.program, cx),
            (true, false) => self.rows.reread(cx),
            (false, _) if is_refused => self.rows.reread(cx),
            (false, _) => {}
        }
        cx.stand(
            self,
            |page| &mut page.used,
            activity_contract::ask::UsedBy {
                accounts: vec![self.account],
            },
            |used| used,
            |_, _| {},
        );
        cx.notify();
    }

    pub(crate) fn rest(&mut self) {
        self.rows.rest();
        self.used.rest();
        self.is_resting = true;
    }

    pub(crate) fn count(&self) -> Option<u64> {
        let mut used = self.used.ready()?.iter();
        let used = used.find(|used| used.program == self.program)?;
        Some(used.frames)
    }

    pub(crate) fn route_at(&self, index: usize) -> Option<crate::Route> {
        let sent = self.rows.rows().get(index)?;
        Some(crate::Route::Tx {
            height: sent.height,
            position: sent.position,
            by: Some(self.account),
        })
    }
}
