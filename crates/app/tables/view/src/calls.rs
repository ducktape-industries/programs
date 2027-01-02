//! A call at the table that is open (call-view): what starts one or joins the one on, and the line that says
//! who talks there.
use call_view::ui::{self, Shown};
use call_view::{Address, Calls, Shows};
use view::design::Ladder;
use view::prelude::*;

use crate::Tables;

impl Shows for Tables {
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

impl Tables {
    fn called_at(&self) -> Option<Address> {
        let table = self.route.table().filter(|_| self.card.is_a_page())?;
        Some(self.talked_about_at(table, None))
    }

    pub(crate) fn settles_calls(&mut self, cx: &mut Context<Self>) {
        let shown: Vec<Address> = self.called_at().into_iter().collect();
        call_view::settle(self, shown, cx);
    }

    pub(crate) fn call_button(
        &self,
        (ladder, theme): (&Ladder, &Theme),
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        ui::button(&self.calls, &self.called_at()?, ladder, theme, cx)
    }

    pub(crate) fn call_line(
        &self,
        (ladder, theme): (&Ladder, &Theme),
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let shown = Shown {
            accounts: &self.accounts,
            ladder,
            theme,
        };
        ui::line(&self.calls, &self.called_at()?, shown, cx)
    }
}
