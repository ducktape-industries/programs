//! The call screen: the rooms to call from, and in a room the call's stage, Talk, Mute and Hang up,
//! the microphone's trouble, and the call's words so far.
use view::Div;
use view::design::{Ladder, Nav};
use view::prelude::*;

use crate::talk::Speaker;
use crate::{Stage, Voice, agent_of};

const SHOWN_TURNS: usize = 8;

fn stage_words(stage: &Stage) -> String {
    match stage {
        Stage::Idle => "Ready to talk.".to_owned(),
        Stage::Offering => "Calling…".to_owned(),
        Stage::Connecting => "Connecting…".to_owned(),
        Stage::Live => "On the call.".to_owned(),
        Stage::Ended(reason) => format!("Call ended: {reason}."),
    }
}

impl Voice {
    fn rooms_list(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let mut list = div().flex().flex_col().gap(design::space::SM);
        let me = self.account.unwrap_or_default();
        if self.rooms.is_empty() {
            return list.child(design::quiet(
                "No direct rooms yet: write to someone first, then call them here.",
                theme,
            ));
        }
        for room in &self.rooms {
            let Some(other) = agent_of(room, me) else {
                continue;
            };
            let chosen = room.clone();
            let pick = cx.listener(move |view: &mut Voice, _: &ClickEvent, _, cx| {
                view.choose(chosen.clone(), cx)
            });
            let id = SharedString::from(format!("room-{room}"));
            list = list.child(design::button(
                id,
                format!("Talk with account {other}"),
                ladder,
                theme,
                pick,
            ));
        }
        list
    }

    fn call_panel(&self, ladder: &Ladder, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let mut panel = div()
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .child(design::quiet(stage_words(&self.stage), theme));
        let idle = matches!(self.stage, Stage::Idle | Stage::Ended(_));
        let mut buttons = div().flex().flex_row().gap(design::space::SM);
        if idle {
            let talk = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| view.start(cx));
            buttons = buttons.child(design::button("talk", "Talk", ladder, theme, talk));
        } else {
            let mute = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| view.mute(cx));
            let muted = match self.muted {
                true => "Unmute",
                false => "Mute",
            };
            let hang_up = cx.listener(|view: &mut Voice, _: &ClickEvent, _, cx| view.hang_up(cx));
            buttons = buttons
                .child(design::button("mute", muted, ladder, theme, mute))
                .child(design::button("hang-up", "Hang up", ladder, theme, hang_up));
        }
        panel = panel.child(buttons);
        if let Some(problem) = &self.microphone {
            panel = panel.child(design::quiet(problem.clone(), theme));
        }
        let turns = self.talk.turns();
        let shown = &turns[turns.len().saturating_sub(SHOWN_TURNS)..];
        for (at, (speaker, said)) in shown.iter().enumerate() {
            let who = match speaker {
                Speaker::Person => "You",
                Speaker::Model => "Voice",
            };
            let line = div()
                .id(SharedString::from(format!("turn-{at}")))
                .child(format!("{who}: {said}"));
            panel = panel.child(line);
        }
        panel
    }
}

impl Render for Voice {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = &design::ladder(window.touch());
        let page = design::page("voice-page", "Voice", Nav::Child, ladder, &theme);
        let body = match &self.room {
            None => self.rooms_list(ladder, &theme, cx),
            Some(_) => self.call_panel(ladder, &theme, cx),
        };
        let page = match (&self.room, self.agent()) {
            (Some(_), Some(agent)) => page.caption(format!("With account {agent}")),
            _ => page,
        };
        div()
            .id("voice")
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(page.child(div().p(design::space::BLOCK).child(body)))
    }
}
