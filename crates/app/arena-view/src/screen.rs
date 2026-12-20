//! The court fills the available pane. Keep status, controls and the exit
//! outside the combat surface.

use super::*;
use design::{space, text};

impl Pulse {
    fn prompt(&self) -> (&'static str, Option<&'static str>) {
        let ui = &self.ui;
        if !ui.seat.connected {
            return ("Offline", None);
        }
        if ui.seat.account.is_none() {
            return ("Sign in to fly", None);
        }
        if ui.status.is_none() {
            return ("Court unavailable", Some("Check court"));
        }
        if ui.opening.is_some() {
            return ("Opening the court…", None);
        }
        match ui.court {
            None => ("Checking the court…", None),
            Some(Court::Closed) => ("Open a public court for this network", Some("Open court")),
            Some(Court::Opening) => ("Waiting for a host…", None),
            Some(Court::Recovering) => ("Replaying the court before play resumes…", None),
            Some(Court::Ready) => (
                "Dodge the spread. Five hits score a knockout.",
                Some("Join"),
            ),
        }
    }
}

impl Render for Pulse {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = *cx.global::<Theme>();
        let ladder = design::ladder(w.touch());
        self.animate(w, cx);
        let mut body = div()
            .id("arena")
            .focusable()
            .tab_index(0)
            .role(Role::Group)
            .aria_label("Pulse Arena. Enter to play. Escape to leave.")
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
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
        let mut bar = div().flex().items_center().gap(space::SM).child(
            div()
                .text_size(text::SECTION)
                .font_weight(t.strong)
                .child("Pulse Arena"),
        );
        let joined = !matches!(self.ui.stage, Stage::Lobby);
        if joined {
            let score = self
                .ui
                .stage
                .standing()
                .map(|(pilots, score)| format!("{pilots} pilots  /  {score} KOs"));
            let leave = cx.listener(|v: &mut Pulse, _: &ClickEvent, w, cx| {
                v.leave(cx);
                w.focus("arena");
            });
            bar = bar
                .child(
                    div()
                        .flex_1()
                        .text_color(t.success)
                        .child(score.unwrap_or_else(|| "Joining…".into())),
                )
                .child(design::button("leave", "Leave", &ladder, &t, leave));
        }
        body = body.child(bar);
        if let Some(message) = &self.ui.warning {
            body = body.child(div().text_color(t.warning).child(message.clone()));
        }
        let mut stage = div().relative().flex_1().min_h_0().overflow_hidden();
        if joined {
            stage = stage.child(self.surface(&t, cx));
        } else {
            let (title, action) = self.prompt();
            stage = stage
                .bg(t.surface)
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(space::LG)
                .child(paint::crest(&t))
                .child(title);
            let mut choices = div().flex().gap(space::SM);
            if let Some(label) = action {
                let go = cx.listener(|v: &mut Pulse, _: &ClickEvent, w, cx| v.participate(w, cx));
                choices = choices.child(design::button("play", label, &ladder, &t, go));
            }
            let alone = cx.listener(|v: &mut Pulse, _: &ClickEvent, w, cx| v.practice(w, cx));
            let practice = design::button("practice", "Practice vs computer", &ladder, &t, alone);
            stage = stage.child(choices.child(practice));
        }
        body = body.child(stage);
        if w.touch() {
            body = body.child(design::quiet("Hold to fire · Release to reload", &t));
            if joined {
                body = body.child(self.pad(cx));
            }
        } else {
            body = body.child(design::quiet(
                "WASD to move · Hold mouse or arrows to fire · Release to reload · Esc to leave",
                &t,
            ));
        }
        body
    }
}
