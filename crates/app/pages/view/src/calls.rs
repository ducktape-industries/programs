//! A call at the page shown (call-view): what starts one or joins the one on, and the line that says who
//! talks there.
use call_view::ui::{self, Shown};
use call_view::{Address, Calls, Shows};
use pages_contract::discussed;
use view::prelude::*;

use crate::{Cx, Kit, Pages};

impl Shows for Pages {
    fn calls(&mut self) -> &mut Calls {
        &mut self.calls
    }

    fn reader(&self) -> Option<u64> {
        self.me.filter(|_| !self.only_reads())
    }

    fn chain(&self) -> &str {
        &self.chain
    }
}

impl Pages {
    fn called_at(&self) -> Option<Address> {
        let page = self.shown_page().filter(|_| !self.in_a_card)?;
        Some(Address::of(discussed::resource(page)))
    }

    pub(crate) fn settle_calls(&mut self, cx: Cx) {
        let shown: Vec<Address> = self.called_at().into_iter().collect();
        call_view::settle(self, shown, cx);
    }

    /// What a call at the page is offered as, where the reader can come into one.
    pub(crate) fn call_offered(&self) -> Option<Words> {
        ui::called(&self.calls, &self.called_at()?)
    }

    pub(crate) fn open_call(&mut self, cx: Cx) {
        if let Some(at) = self.called_at() {
            call_view::open(self, at, cx);
        }
    }

    pub(crate) fn call_button(&self, cx: Cx, k: &Kit) -> Option<AnyElement> {
        ui::button(&self.calls, &self.called_at()?, &k.ladder, &k.theme, cx)
    }

    pub(crate) fn call_line(&self, cx: Cx, k: &Kit) -> Option<AnyElement> {
        let shown = Shown {
            accounts: &self.accounts,
            ladder: &k.ladder,
            theme: &k.theme,
        };
        ui::line(&self.calls, &self.called_at()?, shown, cx)
    }
}
