//! The court fills the available pane. Keep status, controls and the exit
//! outside the combat surface.

use super::*;
use abi::session::{Failure, unled};
use arena_contract::game::{GOAL, SALVOS, VALUE};
use arena_contract::relays::Power;
use design::{Ladder, WidthClass, space, text};
use view::{Div, Stateful};

const CHECKING: &str = "Checking the court";

impl Pulse {
    fn prompt(&self) -> Prompt {
        let ui = &self.ui;
        let Some(seat) = &ui.seat else {
            return Prompt::Waits(CHECKING, None);
        };
        if !seat.connected {
            return Prompt::Says("Offline", None);
        }
        if seat.account.is_none() {
            return Prompt::Says("Sign in to fly", None);
        }
        if self.lobby_refused().is_some() {
            return Prompt::Says("Court unavailable", Some("Check court"));
        }
        let Some(lobby) = ui.lobby.ready() else {
            return Prompt::Waits(CHECKING, None);
        };
        let is_opening = ui.opening.is_some() && lobby.court != Court::Ready;
        if is_opening {
            return Prompt::Waits("Opening the court", None);
        }
        if let Some(failure) = &lobby.failure {
            return Prompt::Fails(cause(failure));
        }
        match lobby.court {
            Court::Closed => {
                Prompt::Says("Open a public court for this network", Some("Open court"))
            }
            Court::Opening => Prompt::Waits(
                "Waiting for a computer to host the court",
                Some("It opens here by itself. Play solo meanwhile."),
            ),
            Court::Recovering => Prompt::Waits("Replaying the court before play resumes", None),
            Court::Ready => Prompt::Says("Public court open", Some("Join public")),
        }
    }
}

fn cause(failure: &Failure) -> String {
    match failure.reason.as_str() {
        unled::CODE_MISSING => "This network no longer holds the game's code".into(),
        unled::CODE_REFUSED => "The game's code cannot run".into(),
        unled::COMMIT_REFUSED => "The network refused to save the game".into(),
        unled::TOO_LARGE => "The game grew too large to save".into(),
        _ => failure.detail.clone(),
    }
}

fn outcome(win: Victory, me: u64, names: &Names) -> String {
    let name = pilot_name(win.winner(), me, names);
    let by = match win {
        Victory::Core(_) => "core",
        Victory::Knockout(_) => "KO",
    };
    format!("{name} won by {by}")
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
        Some(rival) => format!("You {goal}{between}{rival}"),
        None => format!("You {goal}"),
    };
    Some(Race {
        shown: of(format!("{score}/{GOAL}"), "   "),
        read: of(format!("{score} of {GOAL}"), ", "),
    })
}

pub(super) fn power_name(power: Power) -> &'static str {
    match power {
        Power::Rail => "Rail",
        Power::Twin => "Twin",
        Power::Warp => "Warp",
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
        return "Step on a ring alone to steal its power".into();
    }
    format!("Yours: {}", held.join(" + "))
}

impl Stage {
    pub(super) fn cue(&self) -> Option<String> {
        if matches!(self, Stage::Practice(solo) if !solo.practice.started) {
            return Some("Move or fire to start".into());
        }
        let (round, me) = self.court()?;
        let ship = round.game.pilots.get(&me)?;
        let target = if round.rush.armor == 0 {
            "Grab the core"
        } else {
            "Shoot the core"
        };
        let charge = if round.landing(me).is_some() {
            "Release to dash".into()
        } else if ship.remaining > 0 {
            format!("Charging {}/{SALVOS}", SALVOS - ship.remaining)
        } else if ship.control.pressed {
            "Release to reload".into()
        } else {
            format!("Hold for {SALVOS} shots")
        };
        Some(format!("{target}   /   {charge}"))
    }
}

const NAMED: &str = "Pulse Arena, a shooter played by eye. The score and who won are said as they \
                     come. P for solo. Enter for public play or a solo rematch. Escape to leave.";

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
}

impl Render for Pulse {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = *cx.global::<Theme>();
        let ladder = w.ladder();
        let arena = self.arena(&ladder, &t, w, cx);
        if !ladder.touch {
            return arena.into_any_element();
        }
        let page = design::page("arena-page", Self::NAME, design::Nav::Child, &ladder, &t);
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
        design::button("leave", "Leave", ladder, t, leave)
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
        let mut body = div()
            .id("arena")
            .focusable()
            .tab_index(0)
            .role(Role::Group)
            .aria_label(NAMED)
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
            .text_size(text::BODY)
            .on_key_down(cx.listener(|v, e: &KeyDownEvent, w, cx| {
                v.key(e.keystroke.key.as_str(), true, w, cx);
            }))
            .on_key_up(cx.listener(|v, e: &KeyUpEvent, w, cx| {
                v.key(e.keystroke.key.as_str(), false, w, cx);
            }));
        let named = (!ladder.touch).then(|| {
            div()
                .id("arena-name")
                .role(Role::Heading)
                .aria_level(1)
                .text_size(text::SECTION)
                .font_weight(t.strong)
                .child(Self::NAME)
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
                None => design::spinner_after(standing.child("Joining"), t),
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
                stage = stage.child(format!("You: {cores} cores × {VALUE} + {kos} KOs"));
            }
            stage = stage.child(design::button("rematch", "Play again", ladder, t, solo));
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
                body = body.child(design::quiet(format!("Last round: {last}"), t));
            }
            stage = stage.child(self.surface(t, cx));
        } else {
            let (title, action) = match self.prompt() {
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
                        .child("The court could not open")
                        .child(design::quiet(cause, t)),
                    Some("Try again"),
                ),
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
                        .child(format!("First to {GOAL}")),
                )
                .child(format!("Break and grab the core +{VALUE}   /   KO +1"))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(space::XS)
                        .child("Stand alone in a ring to steal it")
                        .child(design::quiet("Rail   Fast shots through walls", t))
                        .child(design::quiet("Twin   Two parallel shots", t))
                        .child(design::quiet("Warp   Double dash, clear nearby shots", t))
                        .child("Lose powers on death or a core pickup"),
                )
                .child(design::announced(title));
            let mut choices = div().flex().flex_wrap().justify_center().gap(space::SM);
            if let Some(label) = action {
                let go = cx.listener(|v: &mut Pulse, _: &ClickEvent, w, cx| v.participate(w, cx));
                choices = choices.child(design::button("play", label, ladder, t, go));
            }
            let practice = design::button("practice", "Play solo", ladder, t, solo);
            stage = stage.bg(t.surface).child(
                div()
                    .id("lobby")
                    .size_full()
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .child(div().flex_1())
                    .child(lobby.child(choices.child(practice)))
                    .child(div().flex_1()),
            );
        }
        body = body.child(stage).children(self.told(cx));
        if finished.is_some() {
            return body;
        }
        if w.touch() {
            body = body.child(design::quiet(
                format!("Drag to aim · Lift after {SALVOS} shots to dash"),
                t,
            ));
            if joined {
                body = body.child(self.pad(cx));
            }
        } else {
            let help = if joined {
                format!(
                    "WASD move · Hold mouse or arrows · Release after {SALVOS} shots to dash · Core +2 · KO +1 · Esc leave"
                )
            } else {
                format!(
                    "P solo · Enter public · Hold to fire · Release after {SALVOS} shots to dash"
                )
            };
            body = body.child(design::quiet(help, t));
        }
        body
    }
}
