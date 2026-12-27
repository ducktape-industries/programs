//! What a pane that has nothing to show draws while its network is away: a small game, a duck runs
//! and a press jumps the reeds, over why nothing is here. It stands still before the first press and
//! after the last one, so nothing moves, and no clock is followed, for someone who does not play.
mod draw;
mod run;
#[cfg(test)]
mod tests;

use gpui::KeyboardButton;
use view::design::{Ladder, Said, Told};
use view::prelude::*;
use view::{FontWeight, MouseDownEvent, read_in};

use run::{Round, STEP_MS, Stands};

const KEYS: [&str; 2] = ["space", "up"];

const TALL: Pixels = px(176.);
const TALL_UNDER_A_FINGER: Pixels = px(200.);

/// Where what a press does is written, and where the count takes its place.
const HINT_AT: Pixels = px(16.);
const COUNT_AT: Pixels = px(12.);

pub struct Hurdles {
    chain: String,
    round: Round,
    clock: Option<Task<()>>,
    hidden: bool,
    told: Told,
    _sight: Task<()>,
}

impl Hurdles {
    /// The game over why `chain`'s network cannot be shown.
    pub fn new(chain: &str, cx: &mut Context<Self>) -> Self {
        let sight = cx.follow::<HostVisible>((), |game, visible, cx| {
            game.hidden = visible.is_ok_and(|visible| !visible);
            game.keep_time(cx);
        });
        let drawn = cx.host().ask::<HostRandom>(size_of::<u64>() as u32);
        cx.land(drawn, |game, drawn, _| {
            let seed = drawn.ok().and_then(|drawn| drawn.try_into().ok());
            let not_begun = game.round.stands() == Stands::Ready;
            if let Some(seed) = seed.filter(|_| not_begun) {
                game.round = Round::new(u64::from_le_bytes(seed));
            }
        })
        .detach();
        Self {
            chain: chain.to_owned(),
            round: Round::new(0),
            clock: None,
            hidden: false,
            told: Told::default(),
            _sight: sight,
        }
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
        let tongue = read_in(window);
        let ended = self.ended(tongue).map(Said::polite);
        div()
            .id("hurdles-card")
            .relative()
            .w_full()
            .child(self.told.tells("hurdles-ended", ended, cx))
            .child(self.panel(tongue, &ladder, &theme, cx))
            .child(self.why(tongue, &ladder, &theme))
    }
}

impl Hurdles {
    fn panel(
        &self,
        tongue: Tongue,
        ladder: &Ladder,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let tall = match ladder.touch {
            true => TALL_UNDER_A_FINGER,
            false => TALL,
        };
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
            .aria_label(self.label(tongue))
            .focusable()
            .consumes_keys(KEYS)
            .on_key_down(key)
            .on_mouse_down(MouseButton::Left, pressed)
            .on_click(entered)
            .relative()
            .w_full()
            .h(tall)
            .overflow_hidden()
            .bg(theme.surface)
            .child(draw::field(&self.round, tall, theme))
            .child(draw::runner(&self.round, tall))
            .child(self.says(tongue, ladder, theme))
    }

    fn why(&self, tongue: Tongue, ladder: &Ladder, theme: &Theme) -> impl IntoElement + use<> {
        let (title, note) = design::away(&self.chain, tongue);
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

    fn label(&self, tongue: Tongue) -> String {
        let (what, jump) = (what(tongue), hint(tongue));
        match self.ended(tongue) {
            Some(ended) => format!("{what} {ended} {jump}."),
            None => format!("{what} {jump}."),
        }
    }

    fn ended(&self, tongue: Tongue) -> Option<String> {
        let count = self.round.count();
        let said = says!(
            tongue;
            format!("The duck fell at {count}."),
            format!("오리가 넘어졌습니다. {count}점.")
        );
        (self.round.stands() == Stands::Over).then_some(said)
    }

    /// What a press does until the first one, in the middle, and the count from then on, at the right.
    fn says(&self, tongue: Tongue, ladder: &Ladder, theme: &Theme) -> impl IntoElement + use<> {
        let line = div()
            .absolute()
            .left_0()
            .right_0()
            .px(design::space::BLOCK)
            .flex()
            .text_color(theme.muted);
        match self.round.stands() {
            Stands::Ready => line
                .top(HINT_AT)
                .justify_center()
                .text_type(ladder.secondary)
                .child(hint(tongue)),
            _ => (line.top(COUNT_AT).justify_end())
                .child(design::mono(format!("{:05}", self.round.count()))),
        }
    }
}

fn what(tongue: Tongue) -> &'static str {
    says!(
        tongue;
        "A small game played by eye.",
        "화면을 보며 하는 미니 게임입니다."
    )
}

fn hint(tongue: Tongue) -> &'static str {
    says!(tongue; "Press to jump", "누르면 점프합니다")
}
