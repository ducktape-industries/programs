//! A call at the task shown (call-view): what starts one or joins the one on, and the line that says who
//! talks there.
use call_view::ui::{self, Shown};
use call_view::{Address, Calls, Shows};
use view::prelude::*;

use crate::Tasks;
use crate::measures::OpenedLook;

impl Shows for Tasks {
    fn calls(&mut self) -> &mut Calls {
        &mut self.calls
    }

    fn reader(&self) -> Option<u64> {
        self.account
    }

    fn chain(&self) -> &str {
        self.chain.as_deref().unwrap_or_default()
    }
}

impl Tasks {
    fn called_at(&self) -> Option<Address> {
        let task = self.shown().filter(|_| !self.in_a_card)?;
        Some(Address::of(task_contract::resource(task)))
    }

    pub(crate) fn settle_calls(&mut self, cx: &mut Context<Self>) {
        let shown: Vec<Address> = self.called_at().into_iter().collect();
        call_view::settle(self, shown, cx);
    }

    pub(crate) fn call_button(&self, look: &OpenedLook, cx: &Context<Self>) -> Option<AnyElement> {
        ui::button(
            &self.calls,
            &self.called_at()?,
            &look.ladder,
            &look.theme,
            cx,
        )
    }

    pub(crate) fn call_line(&self, look: &OpenedLook, cx: &Context<Self>) -> Option<AnyElement> {
        let shown = Shown {
            accounts: &self.accounts,
            ladder: &look.ladder,
            theme: &look.theme,
        };
        ui::line(&self.calls, &self.called_at()?, shown, cx)
    }
}
