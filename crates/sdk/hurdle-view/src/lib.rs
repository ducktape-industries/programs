//! What a pane that has nothing to show draws while its network is away: a small game, a duck runs
//! and a press jumps the cattails, over why nothing is here. It stands still before the first press
//! and after the last one, so nothing moves, and no clock is followed, for someone who does not play.

#[macro_use(as_is, say)]
extern crate view as _;

mod draw;
mod run;
mod shapes;
#[cfg(test)]
mod tests;

use gpui::KeyboardButton;
use view::design::{Ladder, Said, Told};
use view::methods::{HostNetworkAway, Method as _, NetworkAway};
use view::prelude::*;
use view::{FontWeight, MouseDownEvent};

use run::{Round, STEP_MS, Stands};

const KEYS: [&str; 2] = ["space", "up"];

/// Where what a press does is written, and where the count takes its place.
const HINT_AT: Pixels = px(24.);
const COUNT_AT: Pixels = px(12.);

pub struct Hurdles {
    chain: String,
    round: Round,
    clock: Option<Task<()>>,
    hidden: bool,
    told: Told,
    /// What the app last said of the network: its rows, not a node that answers, end the game over it.
    away: Option<NetworkAway>,
    _sight: Task<()>,
    _hosted: Task<()>,
    _network: Option<Task<()>>,
}

impl Hurdles {
    /// The game over why `chain`'s network cannot be shown.
    pub fn new(chain: &str, cx: &mut Context<Self>) -> Self {
        let sight = cx.follow::<HostVisible>((), |game, visible, cx| {
            game.hidden = visible.is_ok_and(|visible| !visible);
            game.keep_time(cx);
        });
        let hosted = cx.hear(cx.host().hosted(), |game, hosted, cx| {
            let says_it_is_away = hosted.is_some_and(|hosted| hosted.has(HostNetworkAway::KIND));
            game._network = says_it_is_away.then(|| Self::follow_the_network(cx));
        });
        let drawn = cx.host().ask::<HostRandom>(size_of::<u64>() as u32);
        cx.land(drawn, |game, drawn, cx| {
            let seed = drawn.ok().and_then(|drawn| drawn.try_into().ok());
            if let Some(seed) = seed {
                game.round.lay_the_course(u64::from_le_bytes(seed));
                cx.notify();
            }
        })
        .detach();
        Self {
            chain: chain.to_owned(),
            round: Round::new(),
            clock: None,
            hidden: false,
            told: Told::default(),
            away: None,
            _sight: sight,
            _hosted: hosted,
            _network: None,
        }
    }

    fn follow_the_network(cx: &mut Context<Self>) -> Task<()> {
        cx.follow::<HostNetworkAway>((), |game, away, cx| {
            if let Ok(Some(away)) = away {
                game.away = Some(away);
                cx.notify();
            }
        })
    }

    fn press(&mut self, cx: &mut Context<Self>) {
        self.round.press();
        self.keep_time(cx);
        cx.notify();
    }

    fn keep_time(&mut self, cx: &mut Context<Self>) {
        let runs = self.round.moves() && !self.hidden;
        if runs == self.clock.is_some() {
            return;
        }
        self.clock = runs.then(|| {
            cx.follow::<ClockTicks>(STEP_MS, |game, tick, cx| {
                if tick.is_ok() {
                    game.round.step();
                    game.keep_time(cx);
                    cx.notify();
                }
            })
        });
    }
}

impl Render for Hurdles {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        let ended = self.ended().map(Said::polite);
        let duck_at = cx.measure(|pane| draw::duck_at(pane.width));
        div()
            .id("hurdles-card")
            .relative()
            .w_full()
            .child(self.told.tells("hurdles-ended", ended, cx))
            .child(self.panel(&ladder, duck_at, cx))
            .child(self.why(&ladder, &theme))
    }
}

impl Hurdles {
    fn panel(
        &self,
        ladder: &Ladder,
        duck_at: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let pressed = cx.listener(|game, _: &MouseDownEvent, _, cx| game.press(cx));
        let key = cx.listener(|game, event: &KeyDownEvent, _, cx| {
            if KEYS.contains(&event.keystroke.key.as_str()) && !event.is_held {
                game.press(cx);
            }
        });
        let entered = cx.listener(|game, event: &ClickEvent, _, cx| {
            let ClickEvent::Keyboard(press) = event else {
                return;
            };
            if matches!(press.button, KeyboardButton::Enter) {
                game.press(cx);
            }
        });
        div()
            .id("hurdles")
            .role(Role::Button)
            .aria_label(self.label())
            .focusable()
            .consumes_keys(KEYS)
            .on_key_down(key)
            .on_mouse_down(MouseButton::Left, pressed)
            .on_click(entered)
            .relative()
            .w_full()
            .h(draw::TALL)
            .overflow_hidden()
            .bg(rgb(draw::GROUND))
            .child(draw::scene(&self.round, duck_at))
            .child(self.says(ladder))
    }

    fn why(&self, ladder: &Ladder, theme: &Theme) -> impl IntoElement + use<> {
        let [title, note] = match &self.away {
            Some(away) => [away.title.clone(), away.note.clone()],
            None => {
                let (title, note) = design::away(&self.chain);
                [title, note.into()]
            }
        };
        div()
            .id("hurdles-why")
            .role(Role::Status)
            .aria_live(view::accesskit::Live::Polite)
            .pt(design::space::BLOCK)
            .px(design::space::BLOCK)
            .flex()
            .flex_col()
            .items_center()
            .gap(design::space::XS)
            .text_center()
            .child(
                div()
                    .text_type(ladder.body)
                    .font_weight(FontWeight::MEDIUM)
                    .child(title),
            )
            .child(
                div()
                    .text_type(ladder.secondary)
                    .text_color(theme.muted)
                    .child(note),
            )
    }

    fn label(&self) -> String {
        match self.ended() {
            Some(ended) => say!(small_game_ended, ended),
            None => say!(small_game).to_owned(),
        }
    }

    fn ended(&self) -> Option<String> {
        let count = self.round.count();
        (self.round.stands() == Stands::Over).then(|| say!(duck_fell_at_count, count))
    }

    /// What a press does until the first one, in the middle, and the count from then on, at the right.
    fn says(&self, ladder: &Ladder) -> impl IntoElement + use<> {
        let line = div()
            .absolute()
            .left_0()
            .right_0()
            .px(design::space::BLOCK)
            .flex()
            .font_family(design::fonts::FAMILY_MONO)
            .text_type(ladder.body)
            .text_color(rgb(draw::INK));
        match self.round.stands() {
            Stands::Ready => (line.top(HINT_AT).justify_center()).child(say!(press_to_jump)),
            _ => (line.top(COUNT_AT).justify_end()).child(format!("{:05}", self.round.count())),
        }
    }
}

view::sentences!();
