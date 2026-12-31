//! A voice as both designs draw it: the card it plays on in a message and in a draft, the strip it
//! is said into, and the two pieces the app hears and plays it with.
use std::collections::BTreeMap;

use conversations_contract::message::Attachment;
use view::design::{CHANGE, Ladder, eases, fonts, rem};
use view::prelude::*;
use view::wire::{CanvasCommand, CanvasShape, Curve, Timing};
use view::{Canvas, Div, Level, Rems, Stateful};

use super::full;
use crate::composer::{Attaching, Click, Draft, Event, Target, attachments};
use crate::voice::{Bar, Carried, Heard, Refusal, Saying, Stage, Voice};
use crate::{Conversation, words};

const WIDEST: Rems = rem(320.);
const TIME: Rems = rem(46.);
const BESIDE_THE_BARS: Rems = rem(22.);
const DOT: Rems = rem(9.);
const BARS_LEAST: Rems = rem(18.);
const WHY_LEAST: Rems = rem(96.);
const GAP: f32 = 2.4;
const PITCH_LEAST: f32 = 4.5;
const SAID_PITCH: f32 = 5.;
const BAR_LEAST: f32 = 4.;
const ROUND: f32 = 1.5;
const LENS_BARS: f32 = 3.;
const LENS_GROWS: f32 = 1.25;
const SECOND_MS: u64 = 1000;

struct Shape {
    card: Rems,
    strip: Rems,
    disc: Rems,
    glyph: Rems,
    bars: usize,
    beside_the_chip: Rems,
}

const fn shape(touch: bool) -> Shape {
    match touch {
        true => Shape {
            card: rem(56.),
            strip: rem(52.),
            disc: rem(36.),
            glyph: rem(16.),
            bars: 38,
            beside_the_chip: rem(200.),
        },
        false => Shape {
            card: rem(46.),
            strip: rem(42.),
            disc: rem(28.),
            glyph: rem(13.),
            bars: 44,
            beside_the_chip: rem(220.),
        },
    }
}

struct Bars {
    tall: f32,
    room: f32,
    across: f32,
    many: usize,
}

impl Bars {
    fn pitch(&self) -> f32 {
        self.across / self.many as f32
    }

    fn drawn(&self, levels: &[u8], grown: f32, color: Hsla) -> Canvas {
        let pitch = self.pitch();
        let bar = |(at, level): (usize, &u8)| {
            let loud = f32::from(*level) / f32::from(u8::MAX);
            let tall = (self.room * loud).max(BAR_LEAST) * grown;
            CanvasCommand::Draw {
                shape: CanvasShape::Rectangle {
                    position: [pitch * at as f32, (self.tall - tall) / 2.],
                    size: [(pitch - GAP).max(ROUND), tall],
                    radius: [ROUND; 4],
                },
                fill: Some(color),
                even_odd: false,
                stroke: None,
            }
        };
        canvas()
            .draw(levels.iter().enumerate().map(bar))
            .absolute()
            .top_0()
            .w(px(self.across))
            .h(px(self.tall))
    }
}

fn reached(heard: Heard, ms: u64, many: usize) -> (usize, Timing) {
    let bars_by = |at: u64| (at.min(ms) * many as u64 / ms.max(1)) as usize;
    let Heard::Going(at) = heard else {
        return (bars_by(heard.at()), CHANGE);
    };
    let next = (at + SECOND_MS).min(ms);
    let (from, to) = (bars_by(at), bars_by(next));
    let timing = Timing {
        duration_ms: next.saturating_sub(at) as u32,
        delay_ms: 0,
        curve: Curve {
            steps: Some(to.saturating_sub(from).max(1) as u32),
            ..Curve::default()
        },
    };
    (to, timing)
}

fn wave(
    voice: Option<&Voice>,
    listened: Option<(bool, Heard)>,
    bars: &Bars,
    theme: &Theme,
) -> Stateful<Div> {
    let wave = div()
        .id("wave")
        .relative()
        .w(px(bars.across))
        .h_full()
        .flex_none()
        .overflow_hidden();
    let Some(voice) = voice else {
        return wave;
    };
    let levels = voice.bars(bars.many);
    let resting = bars.drawn(&levels, 1., theme.border_strong).left_0();
    let Some((paused, heard)) = listened else {
        return wave.child(resting);
    };
    let (reached, timing) = reached(heard, voice.ms, bars.many);
    let (at, wide) = (bars.pitch() * reached as f32, bars.pitch() * LENS_BARS);
    let clip = |id: &'static str| div().id(id).absolute().top_0().h_full().overflow_hidden();
    let played = clip("played")
        .left_0()
        .w(px(at))
        .motion(eases(timing.clone()))
        .child(bars.drawn(&levels, 1., theme.accent).left_0());
    let grown = div()
        .id("grown")
        .absolute()
        .top_0()
        .left(px(wide - at))
        .motion(eases(timing.clone()))
        .child(bars.drawn(&levels, LENS_GROWS, theme.accent).left_0());
    let glass = clip("glass")
        .left(px(at - wide))
        .w(px(wide))
        .motion(eases(timing))
        .child(grown);
    let opacity = match paused {
        true => 0.,
        false => 1.,
    };
    let lens = div()
        .id("lens")
        .absolute()
        .inset_0()
        .opacity(opacity)
        .motion(eases(CHANGE))
        .child(glass);
    wave.child(resting).child(played).child(lens)
}

fn time(said: String, theme: &Theme, ladder: &Ladder) -> Div {
    div()
        .flex_none()
        .text_type(ladder.secondary)
        .font_family(fonts::FAMILY_MONO)
        .text_color(theme.muted)
        .child(said)
}

fn plate(
    chat: &Conversation,
    id: &str,
    file: &Attachment,
    voice: Option<&Voice>,
    wide: f32,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> Stateful<Div> {
    let shape = shape(ladder.touch);
    let pixels = |size: Rems| chat.layout.pixels(size);
    let beside = pixels(design::space::SM + design::space::LG + shape.disc + TIME);
    let has_bars = !chat.layout.narrow() | (wide - beside >= pixels(BARS_LEAST));
    let across = (wide - beside).max(PITCH_LEAST);
    let tall = pixels(shape.card);
    let bars = Bars {
        tall,
        room: tall - pixels(BESIDE_THE_BARS),
        across,
        many: ((across / PITCH_LEAST) as usize).clamp(1, shape.bars),
    };
    let listened = chat.files().listened(file);
    let goes = matches!(listened, Some((false, _)));
    let glyph = design::swapped_icon(
        design::icon("play", shape.glyph),
        design::icon("pause", shape.glyph),
        goes,
        shape.glyph,
    );
    let name = match goes {
        true => words::PAUSE,
        false => words::PLAY,
    };
    let press = chat.can_listen(file).then(|| {
        let file = file.clone();
        cx.listener(move |chat, _: &ClickEvent, _, cx| {
            chat.files_held()
                .update(cx, |files, cx| files.listen(&file, cx))
        })
    });
    let disc = design::disc_button(
        ElementId::Name(format!("{id}/listen").into()),
        glyph,
        name,
        shape.disc,
        press,
        ladder,
        theme,
    );
    let left = voice.map(|voice| {
        let heard = listened.map_or(0, |(_, heard)| heard.at());
        time(words::lasts(voice.ms.saturating_sub(heard)), theme, ladder)
    });
    let heard = match voice {
        Some(voice) => words::with_state(&words::VOICE, Some(&words::lasts(voice.ms))),
        None => words::VOICE.to_owned(),
    };
    div()
        .id(ElementId::Name(id.to_owned().into()))
        .role(Role::Group)
        .aria_label(heard)
        .w(px(wide))
        .max_w_full()
        .h(px(tall))
        .flex_none()
        .flex()
        .items_center()
        .overflow_hidden()
        .px(match has_bars {
            true => design::space::SM,
            false => design::space::XS,
        })
        .border_1()
        .border_color(theme.border)
        .bg(full::in_a_line(chat, theme))
        .child(disc)
        .when(has_bars, |plate| {
            plate
                .child(div().w(design::space::LG).flex_none())
                .child(wave(voice, listened, &bars, theme))
        })
        .child(div().flex_1())
        .children(left)
}

pub(crate) fn card(
    chat: &Conversation,
    id: String,
    file: &Attachment,
    carried: Carried,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let voice = match &carried {
        Carried::Known(voice) => Some(voice),
        Carried::Reading => None,
    };
    let margins = match (chat.layout.narrow(), chat.full_width) {
        (true, _) => (design::space::SM + design::space::LG) * 2.,
        (false, true) => design::space::BLOCK * 2.,
        (false, false) => design::space::BLOCK * 2. + ladder.avatar.side + design::space::MD,
    };
    let wide = up_to_the_widest(chat, margins, cx);
    let plate = plate(chat, &id, file, voice, wide, cx, (theme, ladder));
    let files = chat.files();
    let Some(why) = files.sound_refused(file) else {
        return plate.into_any_element();
    };
    let why = div()
        .id(ElementId::Name(format!("{id}/refused").into()))
        .text_type(ladder.secondary)
        .text_color(theme.danger)
        .child(why.to_owned());
    div()
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .child(plate)
        .child(why)
        .into_any_element()
}

fn up_to_the_widest(chat: &Conversation, margins: Rems, cx: &mut Context<Conversation>) -> f32 {
    let (margins, widest) = (chat.layout.pixels(margins), chat.layout.pixels(WIDEST));
    cx.measure(move |size| (f32::from(size.width) - margins).clamp(0., widest))
}

pub(crate) fn chips(
    chat: &Conversation,
    target: &Target,
    draft: &Draft,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> BTreeMap<u64, AnyElement> {
    (draft.attachments.iter())
        .filter(|file| !file.sent)
        .filter_map(|file| {
            let voice = chat.voice_in(file)?;
            Some((
                file.id,
                chip(chat, target, file, &voice, cx, (theme, ladder)),
            ))
        })
        .collect()
}

fn chip(
    chat: &Conversation,
    target: &Target,
    file: &Attaching,
    voice: &Voice,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> AnyElement {
    let key = target.key();
    let id = format!("{key}/file/{}", file.id);
    let attachment = attachments::stands_as(&key, file);
    let narrow = chat.layout.narrow();
    let beside = match narrow {
        true => design::space::SM * 5.,
        false => shape(ladder.touch).beside_the_chip,
    };
    let wide = up_to_the_widest(chat, beside, cx);
    let plate = plate(
        chat,
        &format!("{id}/voice"),
        &attachment,
        Some(voice),
        wide,
        cx,
        (theme, ladder),
    )
    .when(ladder.touch, Stateful::block_mouse_except_scroll);
    let number = file.id;
    let removed = target.clone();
    let remove =
        cx.listener(move |chat, _: &ClickEvent, _, cx| chat.remove_file(&removed, number, cx));
    let remove = design::icon_button(
        ElementId::Name(format!("{id}/remove").into()),
        design::icon("x", ladder.icon),
        words::DISCARD_VOICE,
        ladder,
        theme,
        remove,
    );
    let refused = file.failed().map(|why| {
        let again = file.can_go_again().then(|| {
            let target = target.clone();
            let again =
                cx.listener(move |chat, _: &ClickEvent, _, cx| chat.put_again(&target, number, cx));
            let id = ElementId::Name(format!("{id}/again").into());
            design::button(id, design::TRY_AGAIN, ladder, theme, again).small()
        });
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(design::space::SM)
            .text_type(ladder.secondary)
            .text_color(theme.danger)
            .child(
                div()
                    .flex_1()
                    .flex_basis(WHY_LEAST)
                    .min_w_0()
                    .child(why.to_owned()),
            )
            .children(again)
    });
    let row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .child(plate)
        .child(remove);
    div()
        .id(ElementId::Name(id.into()))
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .child(row)
        .children(refused)
        .into_any_element()
}

pub(crate) fn tool(
    chat: &Conversation,
    target: &Target,
    draft: &Draft,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> Option<AnyElement> {
    if !chat.offers_voices(target) {
        return None;
    }
    let (glyph, name, press) = match draft.awaits_the_microphone() {
        true => {
            let turning = awaited(design::text::BODY.size, theme).into_any_element();
            (
                turning,
                words::AWAITING_MICROPHONE,
                Some(takes_back(target, cx)),
            )
        }
        false => {
            let glyph = design::icon("mic", design::text::BODY.size).into_any_element();
            (glyph, words::SAY_A_VOICE, begins(chat, target, cx))
        }
    };
    let tool = crate::composer::tool_control(&target.key(), "voice", glyph, name, press, theme);
    Some(tool.into_any_element())
}

pub(crate) fn awaited(side: Rems, theme: &Theme) -> Stateful<Div> {
    design::spinner_sized("opening", words::AWAITING_MICROPHONE, side, theme.muted)
}

pub(crate) fn takes_back(target: &Target, cx: &mut Context<Conversation>) -> Click {
    let key = target.key();
    Box::new(cx.listener(move |chat, _: &ClickEvent, _, _| chat.unsay(&key)))
}

pub(crate) fn begins(
    chat: &Conversation,
    target: &Target,
    cx: &mut Context<Conversation>,
) -> Option<Click> {
    let may = chat.session.connected && chat.takes_voices(target) && !chat.microphone_is_held();
    if !may {
        return None;
    }
    let target = target.clone();
    Some(Box::new(cx.listener(
        move |chat, _: &ClickEvent, window, cx| {
            let key = target.key();
            let written = chat
                .drafts
                .get(&key)
                .is_some_and(|draft| draft.is_written());
            let sends = window.touch() && written;
            if sends || !window.touch() {
                crate::composer::focus(window, &key);
            }
            if sends {
                let send = Event::Action("send".into());
                return chat.composer(target.clone(), send, window, cx);
            }
            chat.say_a_voice(target.clone(), cx);
        },
    )))
}

pub(crate) fn strip(
    chat: &Conversation,
    target: &Target,
    draft: &Draft,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    if !chat.offers_voices(target) {
        return None;
    }
    let key = target.key();
    let tall = chat.layout.pixels(shape(ladder.touch).strip);
    let narrow = chat.layout.narrow();
    let saying = (draft.saying.as_ref()).filter(|_| !draft.awaits_the_microphone());
    let said = saying.map(|saying| said(&key, saying, (tall, narrow), cx, (theme, ladder)));
    let is_as_tall_as_its_words = saying.is_some_and(|saying| narrow | saying.is_refused());
    let a_chip_takes_its_place =
        said.is_none() && draft.attachments.iter().any(|file| file.voice.is_some());
    let stands = match said.is_some() {
        true => tall + chat.layout.pixels(design::space::SM),
        false => 0.,
    };
    let strip = div()
        .id(ElementId::Name(format!("{key}/saying").into()))
        .w_full()
        .map(|strip| match is_as_tall_as_its_words {
            true => strip.pb(design::space::SM),
            false => strip.h(px(stands)),
        })
        .flex_none()
        .overflow_hidden()
        .when(!a_chip_takes_its_place, |strip| strip.motion(eases(CHANGE)))
        .children(said);
    Some(strip.into_any_element())
}

struct Ground {
    ground: Stateful<Div>,
    discard: AnyElement,
    narrow: bool,
}

impl Ground {
    fn holds(self, told: Vec<AnyElement>, ends: Option<AnyElement>) -> Stateful<Div> {
        if !self.narrow {
            return self
                .ground
                .child(self.discard)
                .children(told)
                .children(ends);
        }
        let told = div()
            .flex()
            .items_center()
            .gap(design::space::XS)
            .px(design::space::XS)
            .children(told);
        let acts = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .child(self.discard)
            .children(ends);
        self.ground.child(told).child(acts)
    }
}

fn said(
    key: &str,
    saying: &Saying,
    (tall, narrow): (f32, bool),
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> Stateful<Div> {
    let discarded = key.to_owned();
    let discard = cx.listener(move |chat, _: &ClickEvent, _, _| chat.unsay(&discarded));
    let discard = design::icon_button(
        ElementId::Name(format!("{key}/unsay").into()),
        design::icon("x", ladder.icon),
        words::DISCARD_VOICE,
        ladder,
        theme,
        discard,
    );
    let ground = div()
        .id("said")
        .role(Role::Group)
        .aria_label(words::RECORDING)
        .w_full()
        .flex()
        .map(|ground| match narrow {
            true => ground.flex_col().py(design::space::XS),
            false => (ground.items_center())
                .gap(design::space::XS)
                .px(design::space::XXS)
                .map(|ground| match saying.is_refused() {
                    true => ground.min_h(px(tall)).py(design::space::XS),
                    false => ground.h(px(tall)),
                }),
        })
        .border_1()
        .border_color(theme.border)
        .bg(theme.surface);
    let strip = Ground {
        ground,
        discard: discard.into_any_element(),
        narrow,
    };
    let levels: &[Bar] = match &saying.stage {
        Stage::Refused(refusal) => return refused(strip, key, refusal, cx, (theme, ladder)),
        Stage::Recording(levels) | Stage::Ending(levels) => levels,
        Stage::Opening => &[],
    };
    let goes = matches!(saying.stage, Stage::Recording(_));
    let dot = div()
        .id("dot")
        .size(DOT)
        .flex_none()
        .rounded_full()
        .bg(theme.danger)
        .when(goes, |dot| dot.motion(design::pulses()));
    let kept = key.to_owned();
    let keep = cx.listener(move |chat, _: &ClickEvent, _, cx| chat.stop_saying(&kept, cx));
    let keep = design::icon_button(
        ElementId::Name(format!("{key}/keep").into()),
        design::icon("square", ladder.icon),
        words::KEEP_VOICE,
        ladder,
        theme,
        keep,
    )
    .enabled(goes);
    let since = levels.last().map_or(0, |bar| bar.until_ms);
    let since = time(design::lasted(since), theme, ladder).text_color(theme.foreground);
    let newest = newest(levels, tall, cx, theme);
    let newest = match narrow {
        true => div().flex_1().min_w_0().h(px(tall)).flex().child(newest),
        false => newest,
    };
    let told = vec![
        dot.into_any_element(),
        since.into_any_element(),
        newest.into_any_element(),
    ];
    strip.holds(told, Some(keep.into_any_element()))
}

fn newest(levels: &[Bar], tall: f32, cx: &mut Context<Conversation>, theme: &Theme) -> Div {
    let most = cx.measure(|size| (f32::from(size.width) / SAID_PITCH).ceil() as usize);
    let newest = &levels[levels.len().saturating_sub(most)..];
    let newest: Vec<u8> = newest.iter().map(|bar| bar.level).collect();
    let many = newest.len().max(1);
    let bars = Bars {
        tall,
        room: tall / 2.,
        across: many as f32 * SAID_PITCH,
        many,
    };
    div()
        .relative()
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_hidden()
        .child(bars.drawn(&newest, 1., theme.accent).right_0())
}

fn refused(
    strip: Ground,
    key: &str,
    refusal: &Refusal,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> Stateful<Div> {
    let why = div()
        .flex_1()
        .min_w_0()
        .text_type(ladder.secondary)
        .text_color(theme.danger)
        .child(refusal.why.clone());
    let narrow = strip.narrow;
    let settings = refusal.opens_settings.then(|| {
        let open = cx.listener(|_, _: &ClickEvent, _, cx| {
            cx.host().notify::<HostShow>(Place::MicrophoneSettings);
        });
        let id = ElementId::Name(format!("{key}/microphone-settings").into());
        let open = design::button(id, words::OPEN_SETTINGS, ladder, theme, open).small();
        div()
            .when(ladder.touch && !narrow, |line| {
                line.w_full().flex().justify_end()
            })
            .child(open)
    });
    let strip = Ground {
        ground: (strip.ground).when(ladder.touch && !strip.narrow, |ground| ground.flex_wrap()),
        ..strip
    };
    let settings = settings.map(IntoElement::into_any_element);
    strip.holds(vec![why.into_any_element()], settings)
}

pub(crate) fn pieces(chat: &Conversation, cx: &mut Context<Conversation>) -> Vec<AnyElement> {
    let said = chat.voices.said;
    let microphone = chat.microphone_is_held().then(|| {
        let level = cx.listener(move |chat, level: &Level, _, _| chat.voice_level(said, *level));
        let told = cx
            .listener(move |chat, state: &MediaState, _, cx| chat.microphone_told(said, state, cx));
        microphone(ElementId::Name(format!("chat-voice-{said}").into()))
            .track(&chat.voices.mic)
            .on_level(level)
            .on_state(told)
            .absolute()
            .size_0()
            .into_any_element()
    });
    let files = chat.files();
    let sound = files.listening.as_ref().map(|listening| {
        let key = listening.key.clone();
        let told = cx.listener(move |chat, state: &MediaState, _, cx| {
            chat.files_held()
                .update(cx, |files, cx| files.voice_told(&key, state, cx))
        });
        view::sound("chat-voice-heard", listening.file.clone())
            .paused(listening.paused)
            .on_state(told)
            .into_any_element()
    });
    microphone.into_iter().chain(sound).collect()
}
