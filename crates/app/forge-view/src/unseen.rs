//! What is told of the Forge view as it happens, to one who does not see it: what an op came to and
//! why something was refused, where the open change stands and how its checks ended, and what others
//! write on it. What the reader wrote is theirs already, and is never told.
use view::design::{self, Said, Told};
use view::prelude::*;
use view::{Div, Stateful};

use crate::Forge;
use crate::select::{ChangeEvent, standing_checks};
use crate::state::verdict_verb;
use crate::words;
use forge_contract::{ChangeState, CheckState, Principal, Reply};

/// What each place of the view has told, and the newest an op of the reader's came to.
#[derive(Default)]
pub(crate) struct Telling {
    acts: Told,
    change: Told,
    checks: Told,
    talk: Told,
    pub(crate) code: Told,
    act: Option<Said>,
    acted: u64,
}

impl Telling {
    pub(crate) fn act(&mut self, said: Said) {
        self.acted += 1;
        self.act = Some(said.numbered(self.acted));
    }
}

impl Forge {
    pub(crate) fn told(&self, cx: &App) -> Stateful<Div> {
        let telling = &self.telling;
        let told = div()
            .id("forge-told")
            .absolute()
            .top_0()
            .left_0()
            .child(telling.acts.tells("forge-acts-told", self.act(), cx));
        let Some(key) = self.open_change_key() else {
            return told;
        };
        let place = |of: &str, is_read: bool| format!("forge-{of}-told-{key}-{is_read}");
        let (is_read, stands) = self.how_the_change_stands();
        let change = telling.change.tells(place("change", is_read), stands, cx);
        let (is_read, ended) = self.how_checks_ended();
        let checks = telling.checks.tells(place("checks", is_read), ended, cx);
        let is_read = self.talk_lines().is_some_and(|lines| !lines.is_loading());
        let talk = telling
            .talk
            .tells(place("talk", is_read), self.newest_said(), cx);
        told.child(change).child(checks).child(talk)
    }

    fn act(&self) -> Option<Said> {
        let mut wrong = [&self.notice, &self.on_page.lost_link].into_iter();
        if let Some(wrong) = wrong.find(|wrong| !wrong.is_empty()) {
            return Some(Said::alert(wrong.clone()));
        }
        if let Some(problem) = self.problem() {
            return Some(Said::alert(problem));
        }
        let asks_to_close = self.closing.is_some() & !self.closes();
        if asks_to_close {
            return Some(Said::polite(say!(closing_is_final_closed_change)));
        }
        let unread = self.session_unread.as_deref();
        let unread = unread.map(|why| Said::alert(words::unreadable_session(why)));
        self.telling.act.clone().or(unread)
    }

    fn problem(&self) -> Option<String> {
        if self.touch {
            return None;
        }
        let review = self.review().and_then(|review| review.refused);
        let review = review.map(|refused| words::review_refusal(refused).to_owned());
        let change = self.change_form().map(|form| form.error.clone());
        let said = [review, change].into_iter().flatten();
        said.into_iter().find(|said| !said.is_empty())
    }

    fn how_the_change_stands(&self) -> (bool, Option<Said>) {
        let Some((change, ..)) = self.change() else {
            return (false, None);
        };
        let into = words::ref_label(&change.into);
        let turn = self.turn().map(|turn| words::turn(turn, &into));
        let ended = (change.state != ChangeState::Open)
            .then(|| design::capital(words::change_state(change.state)));
        let is_read = self.is_line_read() & (ended.is_some() | self.merge_standing().is_some());
        let said = turn.or(ended).or_else(|| self.merge_said());
        (is_read, said.map(Said::polite))
    }

    fn how_checks_ended(&self) -> (bool, Option<Said>) {
        let query = self.own_head().and_then(|head| self.statuses_query(head));
        let read = query.and_then(|query| self.ready(&query));
        let Some(Reply::Statuses { page, .. }) = read else {
            return (false, None);
        };
        let checks = standing_checks(&page.items);
        let runs = checks
            .iter()
            .any(|check| check.state == CheckState::Pending);
        let has_ended = !checks.is_empty() & !runs;
        let said = has_ended.then(|| Said::polite(words::so_far(&checks).0));
        (true, said)
    }

    fn newest_said(&self) -> Option<Said> {
        let me = self.me_principal();
        let is_mine = |who: &Principal| Some(who) == me.as_ref();
        let lines = self.talk_lines()?.rows().iter();
        lines
            .filter(|line| !is_mine(&line.author))
            .find_map(|line| {
                let event = self.change_event(line)?;
                let (who, did, wrote) = match event {
                    ChangeEvent::Reply => {
                        let wrote = conversations_contract::plain_text(&line.blocks);
                        (&line.author, say!(replied), wrote)
                    }
                    ChangeEvent::Review(review) if !is_mine(&review.author) => {
                        let did = verdict_verb(review.draft.verdict);
                        (&review.author, did, review.draft.body.clone())
                    }
                    _ => return None,
                };
                let who = format!("{} {did}", self.who_did_event(who, event, line));
                Some(Said::polite(design::heard([who, wrote])).numbered(line.seq))
            })
    }
}
