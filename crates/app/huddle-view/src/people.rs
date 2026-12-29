//! What both designs draw of the other people in a call (`call.rs` is its
//! model): their voices, each person's tile and chip, the chip past the
//! stage, and the names of everyone here it opens. The desktop's tree
//! (`ui`) and the phone's (`ui::phone`) both read these, at their own
//! ladder; neither draws them its own way.
use view::design::Ladder;
use view::motion::{Follows, Motion, Pose};
use view::prelude::*;
use view::{Div, Stateful, accesskit, relative};

use huddle_contract::words::Fragment;

use crate::Huddle;
use crate::call::{Lend, LendStage, Piece};
use crate::look::{self, SPEAKING, black, glass, white};
use crate::ui::{STRIP_ROOM, f, keys_stay_in_room};
use crate::words;

/// The people glyph, by the Lucide name `design::icon` draws.
pub(crate) const PEOPLE: &str = "users";

/// The chip past the stage, and what holds the keys again once its list is closed.
pub(crate) const MORE: &str = "huddle-more";

pub(crate) fn told(
    who: u64,
    piece: Piece,
    cx: &Context<Huddle>,
) -> impl Fn(&MediaState, &mut Window, &mut App) + 'static + use<> {
    cx.listener(move |view: &mut Huddle, state: &MediaState, _, cx| {
        view.heard_piece(who, piece, state, cx)
    })
}

pub(crate) fn is_lost(voice: &MediaState) -> bool {
    matches!(voice.status, MediaStatus::Gone | MediaStatus::Unsupported)
}

fn unheard(voice: &MediaState) -> Option<&'static str> {
    is_lost(voice).then_some(say!(cant_be_heard))
}

pub(crate) fn unseen(picture: &MediaState) -> Option<&'static str> {
    match picture.status {
        MediaStatus::Live => None,
        MediaStatus::Gone => Some(say!(picture_lost)),
        MediaStatus::Unsupported => Some(say!(this_app_cant_show_picture)),
        _ => Some(say!(no_picture_yet)),
    }
}

/// A voice for each other person in the call, whoever the stage shows, and
/// the sound of each screen shared with its sound: zero-size, first in the
/// room, so a layout change never moves one. Each plays on the speaker you
/// picked. Whoever comes in while this view has no turn (a locked phone) is
/// heard through `room_voices`.
pub(crate) fn voices(view: &Huddle, cx: &Context<Huddle>) -> Option<Div> {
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
            .on_state(told(who, Piece::Voice, cx))
    });
    let sounds = call.sounds.keys().map(|who| {
        let track = LiveTrack {
            room: call.id.clone(),
            name: huddle_contract::sound_track(*who),
        };
        remote_audio(SharedString::from(format!("huddle-sound-{who}")), track)
            .when_some(output.clone(), |sound, output| sound.output(output))
            .on_state(told(*who, Piece::Sound, cx))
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
        .on_state(told(*who, Piece::Agent, cx))
    });
    let own = view.session.account.map(huddle_contract::heard_tracks);
    let everyone = room_voices("huddle-everyone", call.id.clone())
        .hears(huddle_contract::HEARD)
        .except(own.into_iter().flatten());
    Some(
        div()
            .absolute()
            .size(px(0.))
            .child(everyone)
            .children(voices)
            .children(sounds)
            .children(agents),
    )
}

/// The agent glyph, by the Lucide name `design::icon` draws.
const AGENT: &str = "bot";

const SPEECH_MOST: view::Rems = design::rem(240.);

pub(crate) fn agents(
    view: &Huddle,
    compact: bool,
    cx: &mut Context<Huddle>,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let call = view.call.as_ref();
    let is_at_a_place = match (call, &view.starting) {
        (Some(call), _) => call.place.is_some(),
        (None, Some(starting)) => starting.place.is_some(),
        (None, None) => false,
    };
    if !is_at_a_place {
        return None;
    }
    let voices = call.into_iter().flat_map(|call| {
        let words = &call.words;
        call.voices
            .iter()
            .map(move |(who, voice)| (who, voice, words.get(who)))
    });
    let has_no_voice = call.is_none_or(|call| call.voices.is_empty());
    let lines = voices.map(|(who, voice, heard)| {
        let said = words::voice_of(&view.name(*who), &spoken(view, voice.since));
        let said = match unheard(&voice.heard) {
            Some(why) => format!("{said} {why}"),
            None => said,
        };
        let line = agent_line(format!("huddle-agent-{who}"), said, theme);
        let line = view.once_named(line, *who);
        let transcript = heard
            .filter(|_| !compact)
            .map(|heard| transcript(view, *who, &heard.fragments, theme));
        div().flex().flex_col().child(line).children(transcript)
    });
    let mine = match &view.lend {
        Some(lend) => Some(your_agent(lend, compact, cx, theme).into_any_element()),
        None if has_no_voice & view.speech.runs() & view.agent_hosted => {
            Some(call_agent(call.is_some(), cx, theme).into_any_element())
        }
        None => None,
    };
    Some(
        div()
            .id("huddle-agents")
            .flex_initial()
            .min_h(px(0.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(design::space::XS)
            .px(design::space::MD)
            .children(lines)
            .children(mine),
    )
}

/// Before the call has `started` it stands in its place and takes no press yet.
fn call_agent(started: bool, cx: &mut Context<Huddle>, theme: &Theme) -> Stateful<Div> {
    let (id, label) = ("huddle-call-agent", say!(call_agent));
    match started {
        true => agent_button(id, label, theme)
            .on_click(cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.call_agent(cx))),
        false => agent_plate(id, label, theme)
            .opacity(0.5)
            .aria_disabled(true),
    }
}

fn your_agent(lend: &Lend, compact: bool, cx: &mut Context<Huddle>, theme: &Theme) -> Div {
    let let_go = match lend.stage {
        LendStage::Picking => say!(cancel),
        LendStage::Called => say!(dismiss),
    };
    let told =
        cx.listener(|view: &mut Huddle, told: &view::FrameAsked, _, cx| view.voice_told(told, cx));
    let stopped = cx.listener(|view: &mut Huddle, stopped: &view::FrameStopped, _, cx| {
        view.voice_left(&stopped.fault, cx)
    });
    let most = match (lend.stage, compact) {
        (LendStage::Called, true) => design::size::ROW,
        (LendStage::Called, false) | (LendStage::Picking, _) => SPEECH_MOST,
    };
    let speech = view::embed("huddle-speech", lend.speech.clone())
        .body()
        .fits()
        .shares_layer()
        .on_ask(told)
        .on_stopped(stopped)
        .flex_1()
        .min_w(px(0.));
    let speech = view::fitted(speech, move |size, style| {
        style.max_h(px(f(most)).min(size.height - px(f(STRIP_ROOM))))
    });
    let glyph = div()
        .flex_none()
        .h(px(32.))
        .flex()
        .items_center()
        .child(design::icon(AGENT, design::rem(14.)));
    let dismiss = keys_stay_in_room(agent_button("huddle-dismiss-agent", let_go, theme), cx)
        .on_click(cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.dismiss_agent(cx)));
    div()
        .flex()
        .items_start()
        .gap(design::space::XS)
        .child(glyph)
        .child(speech)
        .child(dismiss)
}

fn transcript(view: &Huddle, voice: u64, fragments: &[Fragment], theme: &Theme) -> Stateful<Div> {
    let lines = huddle_contract::words::lines(fragments)
        .into_iter()
        .enumerate()
        .map(|(at, line)| {
            let names: Vec<String> = line.who.iter().map(|account| view.name(*account)).collect();
            let speaker = match names.is_empty() {
                true => say!(someone).to_owned(),
                false => names.join(", "),
            };
            let words = div()
                .id(SharedString::from(format!("huddle-words-{voice}-{at}")))
                .child(words::said_by(&speaker, &line.text));
            (line.who.iter()).fold(words, |words, account| view.once_named(words, *account))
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
        .role(Role::Group)
        .aria_label(say!(transcript))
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
    agent_plate(id, label, &theme)
        .hover(move |style| style.bg(theme.surface))
        .focusable()
}

fn agent_plate(id: &'static str, label: &'static str, theme: &Theme) -> Stateful<Div> {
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
        .role(Role::Button)
        .child(design::icon(AGENT, design::rem(14.)))
        .child(label)
}

const FAR: (f32, f32) = (1.1875, 2.);
const NEAR: (f32, f32) = (1.125, 1.5625);
const FACE_SWELLS: f32 = 1.06;

const BAR: f32 = 10.;
const BAR_RESTS: f32 = 2.;

/// How large a face stands in a tile `width` across.
pub(crate) fn face_in(width: f32) -> f32 {
    match width {
        w if w >= 300. => 72.,
        w if w >= 180. => 48.,
        _ => 32.,
    }
}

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
    let shown = camera && person.is_some_and(|person| unseen(&person.picture).is_none());
    let name = view.name(who);
    let wearer = view.accounts.faces().of(who);
    let track = |name: String| {
        let room = view.call.as_ref().map(|call| call.id.clone())?;
        Some(LiveTrack { room, name })
    };
    let picture = track(huddle_contract::camera_track(who)).filter(|_| camera);
    let speaks = speaking.then(|| Speaks {
        voice: track(huddle_contract::microphone_track(who)),
    });
    div()
        .id(SharedString::from(format!("huddle-tile-{who}")))
        .relative()
        .overflow_hidden()
        .role(Role::Group)
        .aria_label(name.clone())
        .bg(match shown {
            true => black(),
            false => theme.surface_raised,
        })
        .when_some(picture, |tile, track| {
            tile.child(
                remote_video(SharedString::from(format!("huddle-picture-{who}")), track)
                    .object_fit(ObjectFit::Cover)
                    .size_full()
                    .on_state(told(who, Piece::Picture, cx)),
            )
        })
        .when(!shown, |tile| {
            let worn = design::face(wearer, px(face), theme);
            let worn = voiced(worn, speaks.clone(), theme);
            let line = view.is_not_connected(who).then(|| under(ladder, theme));
            tile.child(look::middle(worn.children(line)).bg(theme.surface_raised))
        })
        .children(speaks.filter(|_| shown).map(|speaks| ring(speaks, theme)))
}

const PAST_THE_FACE: Pixels = px(-80.);

fn under(ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .absolute()
        .top(relative(1.))
        .left(PAST_THE_FACE)
        .right(PAST_THE_FACE)
        .pt(design::space::XS)
        .text_center()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(say!(not_connected))
}

pub(crate) fn missing(view: &Huddle, who: u64) -> Option<&'static str> {
    let call = view.call.as_ref()?;
    let person = call.people.get(&who)?;
    let picture = (call.cameras.contains(&who)).then(|| unseen(&person.picture));
    unheard(&person.voice).or(picture.flatten())
}

pub(crate) fn chip(view: &Huddle, who: u64, ladder: &Ladder) -> Div {
    let person = (view.call.as_ref()).and_then(|call| call.people.get(&who));
    let speaking = person.is_some_and(|person| person.voice.speaking);
    let chip = named(&view.name(who), speaking, missing(view, who), ladder);
    div()
        .absolute()
        .left(design::space::SM)
        .bottom(design::space::SM)
        .right(design::space::SM)
        .flex()
        .child(view.once_named(chip, who))
}

/// Whoever speaks, with the track that carries their voice where one does.
#[derive(Clone)]
pub(crate) struct Speaks {
    pub(crate) voice: Option<LiveTrack>,
}

impl Speaks {
    fn moves(&self, pose: Pose) -> Motion {
        let follows = self.voice.clone().map(|track| Follows {
            pose,
            voice: Some(track),
            ..Default::default()
        });
        Motion {
            follows,
            ..Default::default()
        }
    }
}

pub(crate) fn voiced(face: Div, speaks: Option<Speaks>, theme: &Theme) -> Div {
    let moves = |swells: f32| {
        let pose = Pose {
            scale: Some(swells),
            ..Default::default()
        };
        speaks.as_ref().map(|speaks| speaks.moves(pose))
    };
    let disc = |id: &'static str, (rests, swells): (f32, f32), shade: f32| {
        let out = relative((1. - rests) / 2.);
        div()
            .id(id)
            .absolute()
            .left(out)
            .top(out)
            .size(relative(rests))
            .rounded_full()
            .bg(theme.success.opacity(shade))
            .when_some(moves(swells / rests), |disc, motion| disc.motion(motion))
    };
    let discs = div()
        .id("huddle-voice")
        .absolute()
        .inset_0()
        .opacity(if speaks.is_some() { 1. } else { 0. })
        .motion(design::eases(design::CHANGE))
        .child(disc("huddle-voice-far", FAR, 0.16))
        .child(disc("huddle-voice-near", NEAR, 0.3));
    let face = div()
        .id("huddle-voice-face")
        .when_some(moves(FACE_SWELLS), |face, motion| face.motion(motion))
        .child(face);
    div().relative().flex_none().child(discs).child(face)
}

pub(crate) fn ring(speaks: Speaks, theme: &Theme) -> Div {
    let past = px(BAR_RESTS - BAR);
    let bar = |id: &'static str, comes: [f32; 2]| {
        let pose = Pose {
            translate: Some(comes.map(|side| side * (BAR - BAR_RESTS))),
            ..Default::default()
        };
        div()
            .id(id)
            .absolute()
            .bg(theme.success)
            .motion(speaks.moves(pose))
    };
    let flat = |bar: Stateful<Div>| bar.left_0().right_0().h(px(BAR));
    let upright = |bar: Stateful<Div>| bar.top_0().bottom_0().w(px(BAR));
    div()
        .absolute()
        .inset_0()
        .child(flat(bar("huddle-ring-top", [0., 1.])).top(past))
        .child(flat(bar("huddle-ring-bottom", [0., -1.])).bottom(past))
        .child(upright(bar("huddle-ring-left", [1., 0.])).left(past))
        .child(upright(bar("huddle-ring-right", [-1., 0.])).right(past))
}

fn named(name: &str, speaking: bool, missing: Option<&'static str>, ladder: &Ladder) -> Div {
    div()
        .min_w(px(0.))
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
                    .aria_label(say!(speaking))
                    .child(design::icon(SPEAKING, design::rem(12.))),
            )
        })
        .child(div().min_w(px(0.)).truncate().child(name.to_owned()))
        .children(missing.map(|missing| div().min_w(px(0.)).truncate().child(missing)))
}

/// The chip for the `more` people the stage does not show; a press opens the names of everyone
/// here.
pub(crate) fn more(
    view: &Huddle,
    more: usize,
    ladder: &Ladder,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let height = design::rem(22.);
    div()
        .relative()
        .h(height)
        .px(design::space::XS)
        .flex()
        .flex_none()
        .items_center()
        .gap(design::space::XXS)
        .bg(glass())
        .text_color(white())
        .text_type(ladder.caption)
        .child(design::icon(PEOPLE, design::rem(12.)))
        .child(
            div()
                .font_family(design::fonts::FAMILY_MONO)
                .child(words::more(more)),
        )
        .child(
            design::hit(MORE, design::rem(36.), height, px(0.), ladder)
                .role(Role::Button)
                .aria_label(words::more_in_the_huddle(more))
                .aria_has_popup(accesskit::HasPopup::Dialog)
                .aria_expanded(is_open(view, MORE))
                .focusable()
                .on_click(press),
        )
}

pub(crate) fn is_open(view: &Huddle, opener: &str) -> bool {
    view.menu.is_some_and(|menu| menu.opener == opener)
}

/// Everyone in the room by face and name, you last; the others by number, so the list stands still
/// while the stage follows who speaks.
pub(crate) fn here(view: &Huddle, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let mut others = view
        .call
        .as_ref()
        .map(|call| call.order())
        .unwrap_or_default();
    others.sort_unstable();
    let line = |key: String, face: Div, name: String, is_missing: bool| {
        let read = match is_missing {
            true => say!(name_not_connected, name),
            false => name.clone(),
        };
        let missing = is_missing.then(|| {
            div()
                .flex_none()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(say!(not_connected))
        });
        div()
            .id(SharedString::from(format!("huddle-here-{key}")))
            .role(Role::ListItem)
            .aria_label(read)
            .map(|line| design::tall(line, ladder.row, ladder))
            .flex_none()
            .px(design::space::MD)
            .flex()
            .items_center()
            .gap(design::space::SM)
            .text_type(ladder.body)
            .child(face)
            .child(div().min_w_0().truncate().child(name))
            .children(missing)
    };
    let faces = view.accounts.faces();
    let seen: Vec<_> = (others.into_iter())
        .map(|who| {
            let is_missing = view.is_not_connected(who);
            let face = design::face(faces.of(who), ladder.avatar, theme);
            let line = line(who.to_string(), face, view.name(who), is_missing);
            view.once_named(line, who)
        })
        .collect();
    let yours = match view.session.account {
        Some(me) => design::face(faces.of(me), ladder.avatar, theme),
        None => design::initialed(say!(you), ladder.avatar, theme),
    };
    div()
        .id("huddle-here")
        .role(Role::List)
        .aria_label(words::everyone(view.people_here()))
        .flex()
        .flex_col()
        .children(seen)
        .child(line("you".to_owned(), yours, say!(you).to_owned(), false))
}
