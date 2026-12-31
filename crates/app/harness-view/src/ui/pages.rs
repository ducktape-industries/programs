//! Which page stands, and whether what it opens with is read: the page before it, its tab before it
//! or its range before it stays until then (`Context::until_read`). A slot is set aside as what it is
//! asked for changes (`Reread::set_aside`), so its `failed` is each refusal of what the page asks for.
use view::prelude::*;

use crate::page::Tab as Shown;
use crate::told::subject;
use crate::usage::Tab;
use crate::work::About;
use crate::{Agents, Screen, stats};

fn is_settled<T>(slot: &Loadable<T>) -> bool {
    slot.ready().is_some() || slot.failed().is_some()
}

impl Agents {
    pub(super) fn page_that_stands(&self) -> String {
        match self.active_screen() {
            Screen::List | Screen::Stats | Screen::Work => "everyone".to_owned(),
            Screen::Agent(agent) => format!("agent-{agent}"),
            Screen::Part(agent, part) => format!("agent-{agent}-{part:?}"),
            Screen::Thread(conversation) => format!("conversation-{conversation}"),
            Screen::Subject => format!("work-{}", self.subject.as_deref().unwrap_or_default()),
            Screen::Usage(conversation) => format!("usage-{conversation}"),
            Screen::Create => "create".to_owned(),
            Screen::Team => "team".to_owned(),
        }
    }

    pub(super) fn is_page_read(&self) -> bool {
        match self.active_screen() {
            Screen::List | Screen::Stats | Screen::Work => self.is_tab_read(),
            Screen::Agent(agent) => {
                self.is_agent_read() && (!self.has_record(agent) || self.is_agents_tab_read(agent))
            }
            Screen::Part(..) => self.is_agent_read(),
            Screen::Thread(_) | Screen::Subject => self.is_conversations_tab_read(),
            Screen::Usage(_) => self.is_usage_read(),
            Screen::Create | Screen::Team => self.are_offers_read(),
        }
    }

    pub(super) fn is_tab_read(&self) -> bool {
        match self.active_screen() {
            Screen::Work => self.is_work_read(),
            _ => self.is_stats_read(),
        }
    }

    fn is_stats_read(&self) -> bool {
        let stats = self.stats_page();
        stats.is_none_or(|stats| stats.tells(stats::State::is_counted))
    }

    fn is_work_read(&self) -> bool {
        let (work, record) = (subject(self.work_shown()), subject(&self.record));
        work.tells_with(record, |work, record| {
            let named = work.called_by_their_asks();
            let is_any_to_be_named = named.iter().any(|id| record.is_to_be_named(*id));
            let finished = work.finished();
            let is_any_answer_to_come = finished.iter().any(|id| record.is_answer_to_come(*id));
            let is_any_to_come =
                is_any_to_be_named || is_any_answer_to_come || work.is_any_to_be_titled();
            is_settled(&work.opened) && !is_any_to_come
        })
    }

    fn is_agent_read(&self) -> bool {
        is_settled(&self.detail().data) && is_settled(&self.roll().roster)
    }

    pub(in crate::ui) fn agents_tab_that_stands(&self) -> &'static str {
        match (self.usage().tab, self.setup_draft.agent) {
            (Tab::Setup, Some(_)) => say!(setup_to_change),
            (tab, _) => tab.label(),
        }
    }

    pub(in crate::ui) fn is_agents_tab_read(&self, agent: u64) -> bool {
        match self.usage().tab {
            Tab::Metrics => self.are_figures_read(agent),
            Tab::Calls => self.are_calls_read(agent),
            Tab::Record => self.is_agents_work_read(),
            Tab::Setup => self.are_offers_read(),
            Tab::Conversations => true,
        }
    }

    fn are_offers_read(&self) -> bool {
        let Some(picked) = self.picks() else {
            return true;
        };
        let offers = self.offers();
        let models = &offers.models;
        let is_of_it = |provider: &String| {
            let offered = models.ready().map(|offered| &offered.provider);
            models.failed().is_some() || offered == Some(provider)
        };
        is_settled(&offers.providers) && picked.as_ref().is_none_or(is_of_it)
    }

    pub(crate) fn are_figures_read(&self, agent: u64) -> bool {
        let usage = self.usage();
        usage.data.failed().is_some() || usage.dashboard(agent).is_some()
    }

    pub(crate) fn are_calls_read(&self, agent: u64) -> bool {
        let usage = self.usage();
        usage.calls.failed().is_some() || usage.listed(agent).is_some()
    }

    fn is_agents_work_read(&self) -> bool {
        self.is_work_read() && self.are_its_rows_read()
    }

    fn are_its_rows_read(&self) -> bool {
        let record = self.record();
        let rows = record.rows();
        match self.has_shelves() || rows.is_empty() {
            true => true,
            false => record.draws_its_rows() || record.refusal(rows).is_some(),
        }
    }

    /// Whether what an agent did stands as rows, so what is drawn under them stays where it is.
    pub(in crate::ui) fn does_its_work_stand(&self) -> bool {
        is_settled(&self.work().opened) && self.are_its_rows_read()
    }

    pub(in crate::ui) fn is_conversations_tab_read(&self) -> bool {
        match self.on_page.tab {
            Shown::Progress => self.is_progress_read(),
            Shown::Record if self.conversation_read().is_none() => self.is_progress_read(),
            Shown::Record => self.is_record_read(),
        }
    }

    fn is_progress_read(&self) -> bool {
        let record = self.record();
        let wanted = record.page_ids();
        match wanted.is_empty() {
            true => {
                let work = self.work();
                is_settled(&work.opened) && work.recorded(self.look).is_empty()
            }
            false => record.refusal(wanted).is_some() || !record.is_unread(),
        }
    }

    pub(in crate::ui) fn is_record_read(&self) -> bool {
        let Some(talk) = self.talk() else {
            return false;
        };
        let is_picked = talk.beside.pick == Some(self.on_page.pick);
        let are_moments_read = talk.moments.as_ref().is_none_or(|moments| {
            let is_refused = moments.failed().or(moments.refused()).is_some();
            let is_on_its_way = moments.is_loading() || moments.goes_on();
            !moments.rows().is_empty() || is_refused || !is_on_its_way
        });
        let is_told = is_settled(&talk.transcript);
        match talk.shown() {
            Some(_) => is_told && is_picked && are_moments_read,
            None => is_told,
        }
    }

    fn is_usage_read(&self) -> bool {
        let talk = self.talk();
        talk.is_some_and(|talk| is_settled(&talk.transcript)) && self.is_context_told()
    }

    pub(in crate::ui) fn is_context_told(&self) -> bool {
        let talk = self.talk();
        talk.is_some_and(|talk| is_settled(&talk.context.report))
    }

    pub(super) fn is_to_be_named(&self, about: &About) -> bool {
        let work = self.work();
        let is_unknown = match about {
            About::Conversation(conversation) => self.record().is_to_be_named(*conversation),
            About::Resource(_) => work.is_to_be_titled(about),
        };
        work.tells_the_name_of(about) && is_unknown
    }
}
