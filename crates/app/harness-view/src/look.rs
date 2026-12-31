//! What each view shows on an agent's page. The roster and Stats are common to all three.
use crate::Agents;
use crate::page::OnPage;
use crate::usage::Tab;

/// Which of the views this is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    /// The agents by their conversations and the frames each one holds.
    #[default]
    Log,
    /// The agents by what each was asked and answered.
    Activity,
    /// Each agent's work grouped by subject.
    Work,
}

impl Look {
    pub(crate) fn tabs(self) -> &'static [Tab] {
        match self {
            Look::Log => &[Tab::Metrics, Tab::Conversations, Tab::Calls, Tab::Setup],
            Look::Activity | Look::Work => &[Tab::Record, Tab::Metrics, Tab::Calls, Tab::Setup],
        }
    }

    pub(crate) fn first_tab(self) -> Tab {
        self.tabs()[0]
    }

    /// The tab a page of an agent stands under: every conversation, where no tab opens them, stands
    /// under the one whose page leads there.
    pub(crate) fn stands_under(self, tab: Tab) -> Tab {
        match self.tabs().contains(&tab) {
            true => tab,
            false => self.first_tab(),
        }
    }

    pub(crate) fn tab(self, tab: Tab) -> Tab {
        match (self, tab) {
            (Look::Log, Tab::Record) => Tab::Conversations,
            (_, tab) => tab,
        }
    }

    pub(crate) fn record(self) -> &'static str {
        match self {
            Look::Log | Look::Work => say!(work),
            Look::Activity => say!(activity),
        }
    }
}

impl Agents {
    pub fn wear(&mut self, look: Look) {
        self.look = look;
        self.on_page = OnPage::of(look);
        if self.screen.is_a_tab() {
            self.home = self.screen;
        }
    }
}
