//! What a pane that has nothing to show draws while its network is away: a small game, a duck runs
//! and a press jumps the reeds, over why nothing is here. It stands still before the first press and
//! after the last one, so nothing moves, and no clock is followed, for someone who does not play.
mod draw;
mod run;
#[cfg(test)]
mod tests;

use view::design::Ladder;
use view::prelude::*;
use view::{FontWeight, MouseDownEvent};

use run::{Round, STEP_MS, Stands};

/// The keys that press, as a finger or a pointer does anywhere on the panel.
const KEYS: [&str; 3] = ["space", "up", "enter"];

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
    _sight: Task<()>,
}

impl Hurdles {
    /// The game over why `chain`'s network cannot be shown.
    pub fn new(chain: &str, cx: &mut Context<Self>) -> Self {
        let sight = cx.follow::<HostVisible>((), |game, visible, cx| {
            game.hidden = visible.is_ok_and(|visible| !visible);
            game.keep_time(cx);
        });
        let id = cx.host().ask::<HostId>("hurdles".into());
        cx.land(id, |game, id, _| {
            if let Ok(id) = id
                && game.round.stands() == Stands::Ready
            {
                game.round = Round::new(seed(&id));
            }
        })
        .detach();
        Self {
            chain: chain.to_owned(),
            round: Round::new(0),
            clock: None,
            hidden: false,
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

fn seed(id: &str) -> u64 {
    id.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

impl Render for Hurdles {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = design::ladder(window.touch());
        let korean = window.language("en", &["ko"]) == "ko";
        div()
            .id("hurdles-card")
            .w_full()
            .child(self.panel(korean, &ladder, &theme, cx))
            .child(self.why(korean, &ladder, &theme))
    }
}

impl Hurdles {
    fn panel(
        &self,
        korean: bool,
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
        div()
            .id("hurdles")
            .role(Role::Button)
            .aria_label(self.label(korean))
            .focusable()
            .consumes_keys(KEYS)
            .on_key_down(key)
            .on_mouse_down(MouseButton::Left, pressed)
            .relative()
            .w_full()
            .h(tall)
            .overflow_hidden()
            .bg(theme.surface)
            .child(draw::field(&self.round, tall, theme))
            .child(draw::runner(&self.round, tall))
            .child(self.says(korean, ladder, theme))
    }

    fn why(&self, korean: bool, ladder: &Ladder, theme: &Theme) -> impl IntoElement + use<> {
        let (title, note) = design::away(&self.chain, korean);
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

    fn label(&self, korean: bool) -> String {
        let jump = hint(korean);
        match self.round.stands() {
            Stands::Ready => jump.to_owned(),
            _ => format!("{jump}, {}", self.round.count()),
        }
    }

    /// What a press does until the first one, in the middle, and the count from then on, at the right.
    fn says(&self, korean: bool, ladder: &Ladder, theme: &Theme) -> impl IntoElement + use<> {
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
                .child(hint(korean)),
            _ => (line.top(COUNT_AT).justify_end())
                .child(design::mono(format!("{:05}", self.round.count()))),
        }
    }
}

fn hint(korean: bool) -> &'static str {
    match korean {
        true => "누르면 뜁니다",
        false => "Press to jump",
    }
}
