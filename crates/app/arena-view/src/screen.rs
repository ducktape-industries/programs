//! The court fills the available pane. Keep status, controls and the exit
//! outside the combat surface.

use super::*;
use abi::session::{Failure, unled};
use arena_contract::game::{GOAL, SALVOS, VALUE};
use arena_contract::relays::Power;
use design::{Ladder, WidthClass, space, text};
use view::{Div, Stateful};

impl Pulse {
    fn prompt(&self) -> Prompt {
        let ui = &self.ui;
        let Some(seat) = &ui.seat else {
            return Prompt::Waits(say!(checking_court), None);
        };
        if !seat.connected {
            return Prompt::Says(say!(offline), None);
        }
        if seat.account.is_none() {
            let nobody = Nobody::of(&seat.chain_id, None, ui.key.as_ref());
            return nobody.map_or(Prompt::Waits(say!(checking_court), None), Prompt::Nobody);
        }
        if self.lobby_refused().is_some() {
            return Prompt::Says(say!(court_unavailable), Some(say!(check_court)));
        }
        let Some(lobby) = ui.lobby.ready() else {
            return Prompt::Waits(say!(checking_court), None);
        };
        let is_opening = ui.opening.is_some() && lobby.court != Court::Ready;
        if is_opening {
            return Prompt::Waits(say!(opening_court), None);
        }
        if let Some(failure) = &lobby.failure {
            return Prompt::Fails(cause(failure));
        }
        match lobby.court {
            Court::Closed => Prompt::Says(say!(open_public_court_for_this), Some(say!(open_court))),
            Court::Opening => Prompt::Waits(
                say!(waiting_for_computer_to_host),
                Some(say!(it_opens_here_by_itself)),
            ),
            Court::Recovering => Prompt::Waits(say!(replaying_court_before_play_resumes), None),
            Court::Ready => Prompt::Says(say!(public_court_open), Some(say!(join_public))),
        }
    }
}

fn cause(failure: &Failure) -> String {
    match failure.reason.as_str() {
        unled::CODE_MISSING => say!(this_network_no_longer_holds).into(),
        unled::CODE_REFUSED => say!(games_code_cannot_run).into(),
        unled::COMMIT_REFUSED => say!(network_refused_to_save_game).into(),
        unled::TOO_LARGE => say!(game_grew_too_large_to).into(),
        _ => failure.detail.clone(),
    }
}

fn outcome(win: Victory, me: u64, names: &Names) -> String {
    let name = pilot_name(win.winner(), me, names);
    let by = match win {
        Victory::Core(_) => "core",
        Victory::Knockout(_) => "KO",
    };
    say!(name_won_by_by, name, by)
}

/// The score as it is drawn, and as it is read.
struct Race {
    shown: String,
    read: String,
}

fn race(round: &Round, me: u64, names: &Names) -> Option<Race> {
    let rush = &round.rush;
    let pilots = &round.game.pilots;
    let score = rush.points(me, pilots.get(&me)?);
    let rival = pilots
        .iter()
        .filter(|(id, _)| **id != me)
        .map(|(&id, ship)| (rush.points(id, ship), id))
        .max();
    let rival = rival.map(|(other, id)| format!("{} {other}", pilot_name(id, me, names)));
    let of = |goal: String, between: &str| match &rival {
        Some(rival) => say!(you_goal_between_rival, goal, between, rival),
        None => say!(you_goal, goal),
    };
    Some(Race {
        shown: of(format!("{score}/{GOAL}"), "   "),
        read: of(say!(score_of_goal, score, goal = GOAL), ", "),
    })
}

pub(super) fn power_name(power: Power) -> &'static str {
    match power {
        Power::Rail => say!(rail),
        Power::Twin => say!(twin),
        Power::Warp => say!(warp),
    }
}

fn equipment(round: &Round, me: u64) -> String {
    let held: Vec<_> = round
        .relays
        .stations()
        .filter(|(_, _, owner)| *owner == Some(me))
        .map(|(_, power, _)| power_name(power))
        .collect();
    if held.is_empty() {
        return say!(step_on_ring_alone_to).into();
    }
    say!(yours_held, held = held.join(" + "))
}

impl Stage {
    pub(super) fn cue(&self) -> Option<String> {
        if matches!(self, Stage::Practice(solo) if !solo.practice.started) {
            return Some(say!(move_or_fire_to_start).into());
        }
        let (round, me) = self.court()?;
        let ship = round.game.pilots.get(&me)?;
        let target = if round.rush.armor == 0 {
            say!(grab_core)
        } else {
            say!(shoot_core)
        };
        let charge = if round.landing(me).is_some() {
            say!(release_to_dash).into()
        } else if ship.remaining > 0 {
            say!(charging, remaining = SALVOS - ship.remaining, all = SALVOS)
        } else if ship.control.pressed {
            say!(release_to_reload).into()
        } else {
            say!(hold_for_shots, shots = SALVOS)
        };
        Some(format!("{target}   /   {charge}"))
    }
}

const STAGE: view::Rems = design::rem(200.);

fn noted() -> Stateful<Div> {
    div()
        .id("prompt")
        .flex()
        .flex_col()
        .items_center()
        .gap(space::XS)
}

enum Prompt {
    Says(&'static str, Option<&'static str>),
    Waits(&'static str, Option<&'static str>),
    Fails(String),
    Nobody(Nobody),
}

impl Render for Pulse {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = *cx.global::<Theme>();
        let ladder = w.ladder();
        let arena = self.arena(&ladder, &t, w, cx);
        if !ladder.touch {
            return arena.into_any_element();
        }
        let page = design::page(
            "arena-page",
            say!(pulse_arena),
            design::Nav::Child,
            &ladder,
            &t,
        );
        page.when(self.joined(), |page| {
            page.trailing(self.leave_button(&ladder, &t, cx))
        })
        .child(arena)
        .into_any_element()
    }
}

impl Pulse {
    fn told(&self, cx: &App) -> [Stateful<Div>; 2] {
        let standing = self.ui.stage.standing();
        let names = self.ui.accounts.names();
        let won = standing.and_then(|(round, me)| {
            let win = round.rush.champion?;
            Some(Said::polite(format!("{}.", outcome(win, me, names))))
        });
        let score = standing.and_then(|(round, me)| race(round, me, names));
        let score = score.map(|score| Said::polite(score.read));
        [
            self.ui.outcomes.tells("arena-won", won, cx),
            self.ui.scores.tells("arena-score", score, cx),
        ]
    }

    fn joined(&self) -> bool {
        !matches!(self.ui.stage, Stage::Lobby)
    }

    fn leave_button(
        &self,
        ladder: &Ladder,
        t: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let leave = cx.listener(|v: &mut Pulse, _: &ClickEvent, w, cx| {
            v.leave(cx);
            w.focus("arena");
        });
        design::button("leave", say!(leave), ladder, t, leave)
    }

    fn arena(
        &self,
        ladder: &Ladder,
        t: &Theme,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let rem = cx.rem_size();
        let is_compact =
            cx.measure(move |size| design::width_class(size.width, rem) == WidthClass::Compact);
        let is_small = match ladder.touch {
            true => ladder.narrow,
            false => is_compact,
        };
        let solo = controls::PRACTICE.said(cx);
        let named = match solo {
            Some(key) => say!(arena_heard_with_solo_key, key),
            None => say!(arena_heard).to_owned(),
        };
        let mut body = div()
            .id("arena")
            .focusable()
            .tab_index(0)
            .role(Role::Group)
            .aria_label(named)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .map(|body| match is_small {
                true => body.overflow_y_scroll(),
                false => body.overflow_hidden(),
            })
            .p(space::MD)
            .gap(space::SM)
            .bg(t.background)
            .text_color(t.foreground)
            .text_type(text::BODY)
            .map(|body| self.hears_keys(body, cx));
        let named = (!ladder.touch).then(|| {
            div()
                .id("arena-name")
                .role(Role::Heading)
                .aria_level(1)
                .text_type(text::BODY)
                .font_weight(t.strong)
                .child(say!(pulse_arena))
        });
        let mut bar = div().flex().items_center().gap(space::SM).children(named);
        let joined = self.joined();
        let names = self.ui.accounts.names();
        if joined {
            let score = self
                .ui
                .stage
                .standing()
                .and_then(|(round, me)| race(round, me, names));
            let leave = (!ladder.touch).then(|| self.leave_button(ladder, t, cx));
            let standing = div()
                .id("arena-standing")
                .flex_1()
                .min_w_0()
                .text_color(t.success);
            let standing = match score {
                Some(score) => design::read_as(standing, score.read).child(score.shown),
                None => design::spinner_after(standing.child(say!(joining)), t),
            };
            bar = bar.child(standing).children(leave);
        }
        let says_nothing = ladder.touch && !joined;
        if !says_nothing {
            body = body.child(bar);
        }
        let unread = (!joined).then(|| self.lobby_refused()).flatten();
        let warning = (self.ui.warning.clone()).or_else(|| unread.map(Error::to_string));
        if let Some(message) = warning {
            let line = div().id("arena-warning").text_color(t.warning);
            body = body.child(design::alerted(line.child(message)));
        }
        let least = match is_small {
            true => STAGE,
            false => design::rem(0.),
        };
        let mut stage = div().relative().flex_1().min_h(least).overflow_hidden();
        let solo = cx.listener(|v: &mut Pulse, _: &ClickEvent, w, cx| v.practice(w, cx));
        let finished = self.ui.stage.result();
        let names = self.ui.accounts.names();
        if let Some(win) = finished {
            let me = practice::PLAYER;
            stage = stage
                .bg(t.surface)
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(space::LG)
                .child(div().font_weight(t.strong).child(outcome(win, me, names)));
            if let Some((round, _)) = self.ui.stage.standing() {
                let kos = round.game.pilots[&me].score;
                let cores = round.rush.captures.get(&me).copied().unwrap_or_default();
                stage = stage.child(say!(your_cores_and_kos, cores, points = VALUE, kos));
            }
            stage = stage.child(design::button("rematch", say!(play_again), ladder, t, solo));
        } else if joined {
            if let Some(cue) = self.ui.stage.cue() {
                body = body.child(div().text_color(t.warning).child(cue));
            }
            if let Some((round, me)) = self.ui.stage.standing() {
                body = body.child(div().id("equipment").child(equipment(round, me)));
            }
            let last = self
                .ui
                .stage
                .standing()
                .and_then(|(round, me)| round.rush.champion.map(|win| outcome(win, me, names)));
            if let Some(last) = last {
                body = body.child(design::quiet(say!(last_round_last, last), t));
            }
            stage = stage.child(self.surface(t, cx));
        } else {
            let prompt = self.prompt();
            let to_account = match &prompt {
                Prompt::Nobody(nobody) => nobody.to_account("arena", ladder, t, cx),
                _ => None,
            };
            let (title, action) = match prompt {
                Prompt::Says(title, action) => (div().id("prompt").child(title), action),
                Prompt::Waits(title, None) => (
                    design::spinner_after(div().id("prompt").child(title), t),
                    None,
                ),
                Prompt::Waits(title, Some(note)) => (
                    noted()
                        .child(design::spinner_after(div().id("waits").child(title), t))
                        .child(design::quiet(note, t)),
                    None,
                ),
                Prompt::Fails(cause) => (
                    noted()
                        .child(say!(court_could_not_open))
                        .child(design::quiet(cause, t)),
                    Some(say!(try_again)),
                ),
                Prompt::Nobody(nobody) => {
                    let before = nobody.before(say!(join_public_court));
                    (div().id("prompt").child(before), None)
                }
            };
            let lobby = div()
                .flex()
                .flex_col()
                .items_center()
                .flex_shrink_0()
                .gap(space::LG)
                .child(paint::crest(t))
                .child(
                    div()
                        .font_weight(t.strong)
                        .child(say!(first_to_points, points = GOAL)),
                )
                .child(say!(break_and_grab_core, points = VALUE))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(space::XS)
                        .child(say!(stand_alone_in_ring_to))
                        .child(design::quiet(say!(rail_fast_shots_through_walls), t))
                        .child(design::quiet(say!(twin_two_parallel_shots), t))
                        .child(design::quiet(say!(warp_double_dash_clear_nearby), t))
                        .child(say!(lose_powers_on_death_or)),
                );
            let mut court = div()
                .flex()
                .flex_col()
                .items_center()
                .gap(space::SM)
                .min_h(text::BODY.line_h() + space::SM + ladder.control)
                .child(design::announced(title))
                .children(to_account);
            if let Some(label) = action {
                let go = cx.listener(|v: &mut Pulse, _: &ClickEvent, w, cx| v.participate(w, cx));
                court = court.child(design::button("play", label, ladder, t, go).wraps());
            }
            let scroll = div()
                .id("lobby")
                .w_full()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .overflow_y_scroll()
                .child(div().flex_1())
                .child(lobby.child(court))
                .child(div().flex_1());
            let practice = design::button("practice", say!(play_solo), ladder, t, solo);
            stage = stage.bg(t.surface).child(
                div()
                    .id("lobby-panel")
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(space::LG)
                    .pb(space::LG)
                    .child(scroll)
                    .child(practice.wraps()),
            );
        }
        body = body.child(stage).children(self.told(cx));
        if finished.is_some() {
            return body;
        }
        if w.touch() {
            body = body.child(design::quiet(say!(drag_to_aim_and_lift, shots = SALVOS), t));
            if joined {
                body = body.child(self.pad(cx));
            }
        } else {
            let help = controls::help(joined, cx);
            body = body.child(design::quiet(help, t));
        }
        body
    }
}
