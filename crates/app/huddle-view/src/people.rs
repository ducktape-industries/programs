//! What both designs draw of the other people in a call (`call.rs` is its
//! model): their voices, each person's tile and chip, and the chip past the
//! stage. The desktop's tree (`ui`) and the phone's (`ui::phone`) both read
//! these, at their own ladder; neither draws them its own way.
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Stateful};

use huddle_contract::words::Fragment;

use crate::Huddle;
use crate::call::{LendStage, Piece};
use crate::look::{SPEAKING, black, glass, white};
use crate::words;

/// The people glyph, by the Lucide name `design::icon` draws.
pub(crate) const PEOPLE: &str = "users";

/// A voice for each other person in the call, whoever the stage shows, and
/// the sound of each screen shared with its sound: zero-size, first in the
/// room, so a layout change never moves one. Each plays on the speaker you
/// picked.
pub(crate) fn voices(view: &Huddle, cx: &mut Context<Huddle>) -> Option<Div> {
    let call = view.call.as_ref()?;
    let output = view.speaker.clone();
    let voices = call.people.keys().map(|who| {
        let who = *who;
        let track = LiveTrack {
            room: call.id.clone(),
            name: huddle_contract::microphone_track(who),
        };
        remote_audio(SharedString::from(format!("huddle-voice-{who}")), track)
            .when_some(output.clone(), |voice, output| voice.output(output))
            .on_state(
                cx.listener(move |view: &mut Huddle, state: &MediaState, _, cx| {
                    view.heard_person(who, Piece::Voice, state, cx)
                }),
            )
    });
    let sounds = call.sounds.iter().map(|who| {
        let track = LiveTrack {
            room: call.id.clone(),
            name: huddle_contract::sound_track(*who),
        };
        remote_audio(SharedString::from(format!("huddle-sound-{who}")), track)
            .when_some(output.clone(), |sound, output| sound.output(output))
    });
    let agents = call.voices.keys().map(|who| {
        let track = LiveTrack {
            room: call.id.clone(),
            name: huddle_contract::voice_track(*who),
        };
        remote_audio(
            SharedString::from(format!("huddle-agent-voice-{who}")),
            track,
        )
        .when_some(output.clone(), |voice, output| voice.output(output))
    });
    Some(
        div()
            .absolute()
            .size(px(0.))
            .children(voices)
            .children(sounds)
            .children(agents),
    )
}

/// The agent glyph, by the Lucide name `design::icon` draws.
const AGENT: &str = "bot";

/// The voices called into a call held at a place, a line each: who called
/// it and how long it has spoken, yours with Dismiss; with no voice in the
/// call, Call an agent. Nothing in a call held at no place.
pub(crate) fn agents(view: &Huddle, cx: &mut Context<Huddle>, theme: &Theme) -> Option<Div> {
    let call = view.call.as_ref()?;
    call.place.as_ref()?;
    let lines = call.voices.iter().map(|(who, since)| {
        let said = words::voice_of(&view.name(*who), &spoken(view, *since));
        let line = agent_line(format!("huddle-agent-{who}"), said, theme);
        let heard = call.words.get(who);
        let transcript = heard.map(|heard| transcript(view, *who, &heard.fragments, theme));
        div().flex().flex_col().child(line).children(transcript)
    });
    let mine = match &view.lend {
        Some(lend) => {
            let dismiss = agent_button("huddle-dismiss-agent", words::DISMISS_AGENT, theme)
                .on_click(
                    cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.dismiss_agent(cx)),
                );
            let line = match lend.stage {
                LendStage::Speaking { since } => agent_line(
                    "huddle-agent-mine".into(),
                    words::your_voice(&spoken(view, since)),
                    theme,
                ),
                LendStage::InSpeech => {
                    let show = agent_button("huddle-show-speech", words::SHOW_SPEECH, theme)
                        .on_click(cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| {
                            view.show_speech(cx)
                        }));
                    let said = words::VOICE_IN_SPEECH.to_owned();
                    agent_line("huddle-agent-mine".into(), said, theme).child(show)
                }
            };
            Some(line.child(dismiss))
        }
        None if call.voices.is_empty() & view.speech.runs() => Some(
            agent_button("huddle-call-agent", words::CALL_AGENT, theme).on_click(
                cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.call_agent(cx)),
            ),
        ),
        None => None,
    };
    Some(
        div()
            .flex()
            .flex_col()
            .gap(design::space::XS)
            .px(design::space::MD)
            .children(lines)
            .children(mine),
    )
}

fn transcript(view: &Huddle, voice: u64, fragments: &[Fragment], theme: &Theme) -> Stateful<Div> {
    let lines = huddle_contract::words::lines(fragments)
        .into_iter()
        .enumerate()
        .map(|(at, line)| {
            let names: Vec<String> = line.who.iter().map(|account| view.name(*account)).collect();
            let speaker = match names.is_empty() {
                true => words::SOMEONE.to_owned(),
                false => names.join(", "),
            };
            div()
                .id(SharedString::from(format!("huddle-words-{voice}-{at}")))
                .child(words::said_by(&speaker, &line.text))
        });
    div()
        .id(SharedString::from(format!("huddle-words-{voice}")))
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .pl(design::space::LG)
        .max_h(px(160.))
        .overflow_y_scroll()
        .text_size(design::text::CAPTION)
        .text_color(theme.foreground)
        .role(Role::Log)
        .aria_live(view::accesskit::Live::Polite)
        .children(lines)
}

fn spoken(view: &Huddle, since: u64) -> String {
    let seconds = view.ticks.saturating_sub(since);
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn agent_line(id: String, said: String, theme: &Theme) -> Stateful<Div> {
    div()
        .id(SharedString::from(id))
        .h(px(32.))
        .flex()
        .items_center()
        .gap(design::space::XS)
        .text_color(theme.foreground)
        .child(design::icon(AGENT, design::rem(14.)))
        .child(div().flex_1().min_w(px(0.)).truncate().child(said))
}

fn agent_button(id: &'static str, label: &'static str, theme: &Theme) -> Stateful<Div> {
    let theme = *theme;
    div()
        .id(id)
        .flex_none()
        .h(px(32.))
        .px(design::space::MD)
        .flex()
        .items_center()
        .gap(design::space::XS)
        .border_1()
        .border_color(theme.border_strong)
        .text_color(theme.foreground)
        .cursor_pointer()
        .hover(move |style| style.bg(theme.surface))
        .role(Role::Button)
        .focusable()
        .child(design::icon(AGENT, design::rem(14.)))
        .child(label)
}

/// How large a face stands in a tile `width` across.
pub(crate) fn face_in(width: f32) -> f32 {
    match width {
        w if w >= 300. => 72.,
        w if w >= 180. => 48.,
        _ => 32.,
    }
}

/// `who`'s tile: their picture covering it while their camera is up, else
/// their `face`; a ring while they speak; their chip.
pub(crate) fn tile(
    view: &Huddle,
    who: u64,
    face: f32,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let person = view.call.as_ref().and_then(|call| call.people.get(&who));
    let camera = view
        .call
        .as_ref()
        .is_some_and(|call| call.cameras.contains(&who));
    let speaking = person.is_some_and(|person| person.voice.speaking);
    let name = view.name(who);
    let wearer = view.accounts.faces().of(who, cx);
    let picture = view.call.as_ref().filter(|_| camera).map(|call| LiveTrack {
        room: call.id.clone(),
        name: huddle_contract::camera_track(who),
    });
    div()
        .id(SharedString::from(format!("huddle-tile-{who}")))
        .relative()
        .overflow_hidden()
        .role(Role::Group)
        .aria_label(name.clone())
        .bg(match camera {
            true => black(),
            false => theme.surface_raised,
        })
        .map(|tile| match picture {
            Some(track) => tile.child(
                remote_video(SharedString::from(format!("huddle-picture-{who}")), track)
                    .object_fit(ObjectFit::Cover)
                    .size_full()
                    .on_state(
                        cx.listener(move |view: &mut Huddle, state: &MediaState, _, cx| {
                            view.heard_person(who, Piece::Picture, state, cx)
                        }),
                    ),
            ),
            None => tile.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(design::face(wearer, px(face), theme)),
            ),
        })
        .when(speaking, |tile| tile.child(ring(theme)))
        .child(
            div()
                .absolute()
                .left(design::space::SM)
                .bottom(design::space::SM)
                .child(chip(&name, speaking, ladder)),
        )
}

/// The ring round the tile of whoever speaks.
pub(crate) fn ring(theme: &Theme) -> Div {
    div()
        .absolute()
        .inset_0()
        .border_2()
        .border_color(theme.success)
}

/// A person's chip on the glass: the speaking mark, their name.
fn chip(name: &str, speaking: bool, ladder: &Ladder) -> Div {
    div()
        .flex_none()
        .h(px(22.))
        .px(design::space::XS)
        .flex()
        .items_center()
        .gap(design::space::XS)
        .bg(glass())
        .text_color(white())
        .text_type(ladder.caption)
        .when(speaking, |chip| {
            chip.child(
                div()
                    .id("huddle-mark-speaking")
                    .flex()
                    .role(Role::Image)
                    .aria_label(words::SPEAKING)
                    .child(design::icon(SPEAKING, design::rem(12.))),
            )
        })
        .child(div().min_w(px(0.)).truncate().child(name.to_owned()))
}

/// The chip for the `more` people the stage does not show.
pub(crate) fn more(more: usize, ladder: &Ladder) -> Stateful<Div> {
    div()
        .id("huddle-more")
        .h(px(22.))
        .px(design::space::XS)
        .flex()
        .flex_none()
        .items_center()
        .gap(design::space::XXS)
        .bg(glass())
        .text_color(white())
        .text_type(ladder.caption)
        .role(Role::Group)
        .aria_label(words::more_in_the_huddle(more))
        .child(design::icon(PEOPLE, design::rem(12.)))
        .child(
            div()
                .font_family(design::fonts::FAMILY_MONO)
                .child(words::more(more)),
        )
}
