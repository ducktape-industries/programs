//! What sets the views built on this crate apart: the page each opens on and the first tab of an
//! agent. What they read and every other page is one.
use crate::page::OnPage;
use crate::usage::Tab;
use crate::{Agents, Screen};

/// Which of the views this is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    /// The agents by their conversations and the frames each one holds.
    #[default]
    Log,
    /// The agents by what each was asked and answered.
    Activity,
    /// The agents by what they work on, everyone's work on the front page.
    Work,
}

impl Look {
    /// The tab the view opens on, and a return to its first page where none is kept as left.
    pub(crate) fn root(self) -> Screen {
        match self {
            Look::Log | Look::Activity => Screen::List,
            Look::Work => Screen::Work,
        }
    }

    pub(crate) fn home(self) -> Screen {
        match self {
            Look::Log | Look::Activity => Screen::Stats,
            Look::Work => Screen::Work,
        }
    }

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
        self.screen = match self.screen {
            Screen::List | Screen::Work => look.root(),
            screen => screen,
        };
        if self.screen.is_a_tab() {
            self.home = self.screen;
        }
    }
}
