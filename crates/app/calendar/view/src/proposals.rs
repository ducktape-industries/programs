//! Another time for an event that somebody else asked the reader to. It is proposed in the talk of that time, by a
//! link that says where the time would go: its card moves it at a press of whoever asked, and opened it is the
//! sheet that asks where to, set to there.
use abi::AccountNumber;
use calendar_contract::{Address, Goes, ask};
use messaging_trait::{Post, Said, act};
use recurring::{Clock, Zone};
use view::design::{self, Ladder};
use view::methods::BulkStep;
use view::prelude::*;

use crate::days::At;
use crate::held::Of;
use crate::moves::{Moving, What};
use crate::offers::Over;
use crate::sends::Then;
use crate::{Calendar, Route, words};

impl Calendar {
    /// A route without what it proposes, which is kept until the event is here.
    pub(crate) fn takes_what_is_proposed(&mut self, route: Route) -> Route {
        match route {
            Route::To(event, time, goes) => {
                self.proposed = Some(goes);
                Route::at(event, time)
            }
            route => {
                self.proposed = None;
                route
            }
        }
    }

    /// The route with what is still proposed on it.
    pub(crate) fn proposal_route(&self) -> Route {
        match (&self.route, &self.proposed) {
            (Route::Event(event, Some((rule, n))), Some(goes)) => {
                let time = calendar_contract::Time { rule: *rule, n: *n };
                Route::To(*event, time, goes.clone())
            }
            (route, _) => route.clone(),
        }
    }

    /// When that is on the clock of whoever reads it.
    fn on_my_clock(&self, goes: &Goes) -> Option<At> {
        let Some(zone) = &goes.zone else {
            return At::read(&goes.starts);
        };
        let Clock::At(at) = Clock::read(&goes.starts).ok()? else {
            return None;
        };
        let mine = Zone::named(self.zone()?).ok()?;
        let at = mine.clock(Zone::named(zone).ok()?.moment(at));
        At::read(&Clock::At(at).to_string())
    }

    /// The move that is proposed. What has a clock goes to a clock, and whole days to a day.
    fn proposal(&self) -> Option<Moving> {
        let starts = self.on_my_clock(self.proposed.as_ref()?)?;
        let mut moving = self.begins_to_move(&self.open.of()?)?;
        let is_alike = starts.minute.is_some() == moving.was.0.minute.is_some();
        moving.goes_to(starts);
        Some(moving).filter(|_| is_alike)
    }

    /// Opens the sheet on what is proposed, once the event is here. A card says it instead.
    pub(crate) fn opens_the_proposal(&mut self, cx: &mut Context<Self>) {
        let is_here = self.card.is_a_page() & self.open.whole.ready().is_some();
        if !is_here | self.proposed.is_none() {
            return;
        }
        let moving = self.proposal();
        self.proposed = None;
        let may = |of: &Of| {
            let item = self.held.find(of).cloned().or(self.the_open())?;
            Some(self.drawn(&item)?.moves)
        };
        let moving = moving.filter(|moving| moving.has_moved() & may(&moving.of).unwrap_or(false));
        if let Some(moving) = moving {
            self.over = Some(Over::Move(Box::new(moving)));
            self.asks_of_the_move(cx);
        }
        self.stands_here(cx);
        cx.notify();
    }

    /// Whether somebody could be asked for another time, in the talk of the one that is open.
    pub(crate) fn takes_proposals(&self) -> bool {
        self.talks.program().is_some()
    }

    /// Asks which time to propose to whoever asked the reader to come.
    pub(crate) fn asks_which_time(&mut self, host: AccountNumber, cx: &mut Context<Self>) {
        let of = self.open.of();
        let Some(mut moving) = of.and_then(|of| self.begins_to_move(&of)) else {
            return;
        };
        moving.proposed_to = Some(host);
        self.over = Some(Over::Move(Box::new(moving)));
        cx.notify();
    }

    /// Says it in the talk, where whoever is asked is called by their name.
    pub(crate) fn proposes(&mut self, cx: &mut Context<Self>) {
        let Some(zone) = self.zone() else {
            return;
        };
        let Some(moving) = self.moving() else {
            return;
        };
        let (What::Event { event, time, .. }, Some(host)) = (&moving.what, moving.proposed_to)
        else {
            return;
        };
        let (event, time, starts) = (*event, *time, moving.to.0);
        let goes = Goes {
            starts: starts.written(),
            zone: starts.minute.map(|_| zone.to_owned()),
        };
        let path = Address::To { event, time, goes }.path();
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        let address = ducklink::path(&self.runs_as, &path);
        let Some(link) = address.and_then(|address| self.link_of(&address)) else {
            return;
        };
        let text = format!("<@{host}> {}\n\n{link}", say!(how_about_this_time));
        let words = say!(
            proposed_to,
            who = self.named(host),
            when = words::at(starts, self.today)
        );
        let (at, app) = (self.talk_of(event, time), cx.host());
        let posts = async move {
            let message_id = app.fresh_id("message").await?;
            let post = act::Post(Post {
                at,
                message_id,
                said: Said::typed(&text),
                author: None,
            });
            app.step(post).await
        };
        let act = self.sends.begins();
        self.waits_for_the_move(act);
        self.answers.asks = Some(cx.land(posts, move |view, step, cx| match step {
            Ok(step) => {
                let back = Vec::new();
                view.sends_as(act, vec![step], Then::Says { words, back }, cx);
            }
            Err(refused) => view.does_not_move(act, design::sentence(&refused), cx),
        }));
        cx.notify();
    }

    /// Asks what the reader may do from the card of such a link.
    pub(crate) fn asks_who_takes_it(&mut self, cx: &mut Context<Self>) {
        let is_said_in_a_card = self.proposed.is_some() & !self.card.is_a_page();
        let Some(reader) = self.account.filter(|_| is_said_in_a_card) else {
            return;
        };
        let path = self.proposal_route().tail();
        cx.stand(
            self,
            |view| &mut view.answers.takes_it,
            ask::LinkActions { path, reader },
            |actions| {
                let sends = actions.into_iter().flat_map(|action| action.sends);
                let steps = sends.map(|send| BulkStep {
                    target: send.program,
                    body: send.op,
                    fills: Vec::new(),
                });
                steps.collect()
            },
            |_, cx| cx.notify(),
        );
    }

    /// What the card of such a link says: where it would go and where it is, with the press that takes it.
    pub(crate) fn proposal_card(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> Option<Vec<AnyElement>> {
        let moving = self.proposal()?;
        let when = |(starts, ends): (At, At)| words::when(starts, ends, self.today);
        let to = div().font_weight(theme.strong).child(when(moving.to));
        let shown = self.shown_open()?;
        let now = match (shown.stands, moving.has_moved()) {
            (calendar_contract::Stands::On, true) => say!(it_is_now_at, when = when(moving.was)),
            (calendar_contract::Stands::On, false) => say!(it_was_moved_there).to_owned(),
            _ => say!(called_off).to_owned(),
        };
        let mut lines = vec![
            to.into_any_element(),
            design::quiet(now, theme).into_any_element(),
        ];
        let steps = self
            .answers
            .takes_it
            .ready()
            .filter(|steps| !steps.is_empty());
        lines.extend(steps.filter(|_| moving.has_moved()).map(|steps| {
            let steps = steps.clone();
            let moves = cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| {
                view.sends(steps.clone(), Then::Nothing, cx);
            });
            let button = design::button("calendar-take-it", say!(move_it), ladder, theme, moves)
                .small()
                .busy(self.sends.is_out());
            div().flex().child(button).into_any_element()
        }));
        let refused = self.said.as_ref().filter(|said| said.is_refusal);
        lines.extend(refused.map(|said| {
            let why = div().id("calendar-take-it-refused").role(Role::Alert);
            why.text_color(theme.danger)
                .child(said.words.clone())
                .into_any_element()
        }));
        Some(lines)
    }
}
