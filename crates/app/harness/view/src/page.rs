//! What a reader picked on a conversation's page: its tab, which of the record is read, and whose
//! where several agents are at one work.
use view::prelude::*;

use crate::steps::Leg;
use crate::walked::Turned;
use crate::{Agents, Look, Screen};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tab {
    /// How far the work has come.
    #[default]
    Progress,
    /// Every step of a conversation.
    Record,
}

/// The steps between two times, and the frames they lie in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stretch {
    pub leg: Leg,
    pub from: u64,
    pub to: u64,
}

impl Stretch {
    pub(crate) fn first(&self) -> u64 {
        self.leg.after + 1
    }

    pub(crate) fn last(&self) -> u64 {
        self.leg.to
    }
}

/// Which of a conversation's record is read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Pick {
    #[default]
    All,
    Messages,
    Failed,
    Stretch(Stretch),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct OnPage {
    pub tab: Tab,
    pub pick: Pick,
    whose: Option<u64>,
}

impl OnPage {
    pub(crate) fn of(look: Look) -> OnPage {
        OnPage {
            tab: match look {
                Look::Log => Tab::Record,
                Look::Activity | Look::Work => Tab::Progress,
            },
            ..OnPage::default()
        }
    }

    pub(crate) fn is_of_a_stretch(&self) -> bool {
        matches!((self.tab, self.pick), (Tab::Record, Pick::Stretch(_)))
    }
}

fn is_a_conversation(screen: Screen) -> bool {
    matches!(
        screen,
        Screen::Subject | Screen::Thread(_) | Screen::Usage(_)
    )
}

impl Agents {
    pub(crate) fn opens_the_page(&mut self, screen: Screen) {
        let is_over_it = |screen: Screen| matches!(screen, Screen::Usage(_));
        let stays = is_over_it(screen) || is_over_it(self.screen);
        let keeps = stays && is_a_conversation(screen) && is_a_conversation(self.screen);
        if !keeps {
            self.on_page = OnPage::of(self.look);
        }
        if !matches!(screen, Screen::Subject | Screen::Usage(_)) {
            self.subject = None;
            self.opened_from = None;
        }
    }

    pub(crate) fn reads_a_stretch(&self) -> bool {
        let is_the_page = !matches!(self.screen, Screen::Usage(_));
        is_the_page && self.on_page.is_of_a_stretch()
    }

    pub(crate) fn turns_back(&self) -> Turned {
        let led_there = match (self.screen, self.on_page.pick) {
            (Screen::Usage(_), _) => Some("conversation-usage".into()),
            (_, Pick::Stretch(stretch)) if self.reads_a_stretch() => self.led_to(stretch),
            _ => None,
        };
        led_there.map_or(Turned::Back, Turned::To)
    }

    fn led_to(&self, stretch: Stretch) -> Option<SharedString> {
        let record = self.record();
        let (before, _) = record.before_that();
        let moment = before.into_iter().find(|moment| {
            let led = record.led_by(moment);
            led == Some((stretch.from, stretch.leg)) && moment.time == stretch.to
        })?;
        Some(format!("moment-{}-steps", moment.key).into())
    }

    pub(crate) fn conversation_read(&self) -> Option<u64> {
        match self.screen {
            Screen::Thread(conversation) | Screen::Usage(conversation) => Some(conversation),
            Screen::Subject => {
                let record = self.record();
                let page = record.page_lead_first();
                let picked = self.on_page.whose;
                let picked = picked.filter(|picked| page.iter().any(|(id, _)| id == picked));
                picked.or_else(|| page.first().map(|(id, _)| *id))
            }
            _ => None,
        }
    }

    pub(crate) fn conversation_drawn(&self) -> Option<u64> {
        let is_drawn = match self.screen {
            Screen::Usage(_) => true,
            Screen::Thread(_) | Screen::Subject => {
                let has_its_sheet = self.sheet == Some(crate::Sheet::Thread);
                self.on_page.tab == Tab::Record || has_its_sheet
            }
            _ => false,
        };
        self.conversation_read().filter(|_| is_drawn)
    }

    pub(crate) fn show_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if self.on_page.tab != tab {
            self.on_page = OnPage {
                tab,
                pick: Pick::All,
                ..self.on_page
            };
            self.payload = None;
            self.read_screen(cx);
            cx.notify();
        }
    }

    pub(crate) fn pick(&mut self, pick: Pick, cx: &mut Context<Self>) {
        self.on_page.pick = pick;
        self.payload = None;
        self.read_screen(cx);
        cx.notify();
    }

    pub(crate) fn show_all(&mut self, cx: &mut Context<Self>) {
        self.keys.owe(Turned::To("record-picks".into()));
        self.pick(Pick::All, cx);
    }

    pub(crate) fn read_of_another(&mut self, conversation: u64, cx: &mut Context<Self>) {
        self.on_page.whose = Some(conversation);
        self.pick(Pick::All, cx);
    }

    pub(crate) fn see_steps(&mut self, stretch: Stretch, cx: &mut Context<Self>) {
        self.on_page = OnPage {
            tab: Tab::Record,
            pick: Pick::Stretch(stretch),
            whose: Some(stretch.leg.conversation),
        };
        self.keys.owe(Turned::Into);
        self.payload = None;
        self.read_screen(cx);
        cx.notify();
    }
}
