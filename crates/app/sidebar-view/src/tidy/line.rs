//! Tidy's line under Desk's head: how an ask stands and, once it is over, how it ended until the
//! person has heard it. They have once it stood on their screen and they went on, or put it away.
//! What was heard is every device's; Undo stands apart from it, in the window Tidy opens.
use files_sealed::settings;
use view::Div;
use view::design::space;
use view::prelude::*;
use working_view::Doing;

use crate::Sidebar;
use crate::phone::Place;
use crate::tidy::{End, HEARD, Tidying};

/// How an ask that is over ended, not heard yet.
#[derive(Clone, Debug, PartialEq, Eq)]
enum News {
    /// The end this ask came to, told on every device.
    Ended(String),
    /// Nobody was asked, told on the device that pressed alone.
    NotAsked,
}

/// The news on screen and whether the person opened something since.
#[derive(Debug)]
pub(crate) struct InSight {
    news: News,
    opened_since: bool,
}

/// The conversation of an ask, which the ask itself opens: it comes a moment after the line does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Chat {
    Coming,
    At(question_view::Opened),
}

/// What the line says: who was asked and how that stands, how many rows it took off, the words it was
/// asked in, its conversation, whether Undo puts the rows back and whether it is over, so it can be put away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Says {
    pub(crate) agent: u64,
    stands: String,
    removed: Option<String>,
    said: Option<String>,
    pub(crate) talk: Option<Chat>,
    pub(crate) undoes: bool,
    pub(crate) is_over: bool,
}

impl Says {
    fn only(agent: u64, stands: String) -> Self {
        Self {
            agent,
            stands,
            removed: None,
            said: None,
            talk: None,
            undoes: false,
            is_over: false,
        }
    }

    pub(crate) fn told(&self) -> String {
        match &self.removed {
            Some(removed) => format!("{}, {removed}", self.stands),
            None => self.stands.clone(),
        }
    }

    pub(crate) fn drawn(self, wraps: bool, worded: impl Fn(String) -> Div) -> Div {
        let stands_alone = self.said.is_none() & self.removed.is_none();
        if stands_alone | wraps {
            let parts = [Some(self.stands), self.removed, self.said];
            let parts: Vec<String> = parts.into_iter().flatten().collect();
            return worded(parts.join(" · "));
        }
        let after = |words: String| worded(format!("· {words}")).whitespace_nowrap();
        div()
            .flex()
            .items_center()
            .gap(space::XXS)
            .child(worded(self.stands).whitespace_nowrap().flex_none())
            .children((self.removed).map(|removed| after(removed).flex_none()))
            .children((self.said).map(|said| after(said).flex_auto().w_0().truncate()))
    }
}

impl Sidebar {
    fn tidy_news(&self) -> Option<News> {
        if self.tidying().is_some() {
            return None;
        }
        let Some(tidied) = self.tidied() else {
            return self.tidy.refused.as_ref().map(|_| News::NotAsked);
        };
        let heard = self.shared.value::<String>(HEARD);
        tidied
            .ask
            .filter(|ask| heard.as_ref() != Some(ask))
            .map(News::Ended)
    }

    pub(crate) fn tidy_has_news(&self) -> bool {
        self.tidy_news().is_some()
    }

    pub(crate) fn tidy_says(&self) -> Option<Says> {
        let is_taken = self.tidy.questions.program().is_some();
        let (says, talk) = match self.tidying() {
            Some(_) if !is_taken => return None,
            Some(tidying) => self.tidy_asked_says(tidying),
            None => self.tidy_ended(self.tidy_news()?)?,
        };
        let talk = talk.filter(|_| is_taken);
        Some(Says { talk, ..says })
    }

    fn tidy_asked_says(&self, tidying: Tidying) -> (Says, Option<Chat>) {
        let agent = self.agent_name(tidying.agent);
        let in_doubt = self.tidy.in_doubt & tidying.talk.is_none();
        let stands = match in_doubt {
            true => say!(agent_not_yet_known_whether, agent),
            false => self.tidier_stands(agent),
        };
        let says = Says {
            said: tidying.said.filter(|_| !in_doubt),
            ..Says::only(tidying.agent, stands)
        };
        let chat = tidying.talk.map_or(Chat::Coming, Chat::At);
        (says, (!in_doubt).then_some(chat))
    }

    /// The line says that the agent tidies only while it does, by what harness and model say of its turn:
    /// one that nothing answers goes on as an account comes or as somebody presses Retry in its chat.
    fn tidier_stands(&self, agent: String) -> String {
        match self.tidier_does() {
            None | Some(Doing::Held) => say!(asked_agent, agent),
            Some(Doing::Unanswered) => say!(agent_is_waiting_for_an, agent),
            Some(Doing::Reaching { computer: None }) => {
                say!(agent_is_reaching_its_computer, agent)
            }
            Some(Doing::Reaching {
                computer: Some(computer),
            }) => say!(agent_is_waiting_for_its_computer, agent, computer),
            Some(Doing::Stopped) => say!(agent_stopped_on_an_error, agent),
            Some(
                Doing::Thinking
                | Doing::Tool { .. }
                | Doing::Writing
                | Doing::Waiting
                | Doing::Retrying,
            ) => say!(agent_is_tidying, agent),
        }
    }

    fn tidy_ended(&self, news: News) -> Option<(Says, Option<Chat>)> {
        let over = |agent: u64, stands: String| Says {
            is_over: true,
            ..Says::only(agent, stands)
        };
        if news == News::NotAsked {
            let (asked, why) = self.tidy.refused.as_ref()?;
            let agent = self.agent_name(*asked);
            let not_asked = say!(agent_was_not_asked_why, agent, why);
            return Some((over(*asked, not_asked), None));
        }
        let tidied = self.tidied()?;
        let agent = self.agent_name(tidied.agent);
        let over = |stands: String| over(tidied.agent, stands);
        let says = match tidied.end {
            End::Applied(undo) => Says {
                said: tidied.said,
                removed: undo.took_off(),
                undoes: self.undoable().is_some(),
                ..over(say!(tidied_by_agent, agent))
            },
            End::Unread(why) => over(say!(agent_s_tidy_did_not, agent, why)),
            End::Said(words) => over(say!(agent_did_not_tidy_words, agent, words)),
            End::Stopped => over(say!(agent_s_tidy_was_stopped, agent)),
        };
        let on_its_way = (self.tidy.asking.is_some()).then_some(Chat::Coming);
        Some((says, tidied.talk.map(Chat::At).or(on_its_way)))
    }

    pub(crate) fn told_on_screen(&mut self, on_screen: bool, cx: &mut Context<Self>) {
        self.attended.on_screen = on_screen;
        if !on_screen {
            self.find_is_covered(cx);
        }
        if self.tidy_has_news() | self.apps_wait_to_move() {
            cx.notify();
        }
    }

    pub(crate) fn pointed_at(&mut self, pointed_at: bool, cx: &mut Context<Self>) {
        self.attended.pointed_at = pointed_at;
        if !pointed_at {
            self.close_preview(cx);
        }
        let waits =
            self.has_a_note_to_show() | self.now.wants_other_room() | self.apps_wait_to_move();
        let waits = waits | self.waits.wait_to_move();
        if !pointed_at | self.tidy.in_sight.is_some() | waits {
            cx.notify();
        }
    }

    pub(crate) fn opened_past_the_tidy(&mut self, link: &Option<String>, cx: &mut Context<Self>) {
        if let (Some(in_sight), Some(_)) = (&mut self.tidy.in_sight, link) {
            in_sight.opened_since = true;
            cx.notify();
        }
    }

    fn shows_the_tidy(&self) -> bool {
        match self.phone.held {
            true => self.attended.on_screen & (self.phone.place == Place::Desk),
            false => !self.desk_folded,
        }
    }

    fn went_on_from(&self, seen: &InSight) -> bool {
        let pointer_left = !self.phone.held & !self.attended.pointed_at;
        !self.shows_the_tidy() | (seen.opened_since & pointer_left)
    }

    pub(crate) fn settle_tidys_line(&mut self, cx: &mut Context<Self>) {
        if !self.desk_is_the_readers() {
            return;
        }
        let news = self.tidy_news();
        let seen = (self.tidy.in_sight.take()).filter(|seen| news.as_ref() == Some(&seen.news));
        self.tidy.in_sight = match seen {
            Some(seen) if self.went_on_from(&seen) => return self.hear_the_tidy(cx),
            Some(seen) => Some(seen),
            None => news.filter(|_| self.shows_the_tidy()).map(|news| InSight {
                news,
                opened_since: false,
            }),
        };
    }

    pub(crate) fn hear_the_tidy(&mut self, cx: &mut Context<Self>) {
        match self.tidy_news() {
            Some(News::Ended(ask)) => {
                let heard = Some(settings::encode(&ask));
                self.edit_tidy(vec![(HEARD.to_owned(), heard)], cx);
            }
            Some(News::NotAsked) => self.tidy.refused = None,
            None => {}
        }
        self.tidy.in_sight = None;
        cx.notify();
    }
}
