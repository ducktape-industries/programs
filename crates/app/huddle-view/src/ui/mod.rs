//! Desktop device checks, live rooms, discovery and menus.
use std::ops::Range;

use view::prelude::*;
use view::{
    Anchor, AnchoredPositionMode, AnyElement, Bounds, Div, Edges, FontWeight, Point, Stateful,
    accesskit,
};

use crate::look::{
    self, ALERT, CHECK, CLOSE, HEADPHONES, LEAVE, MIC, MIC_OFF, NOTE, PLAY, SPEAKER, SPEAKING,
    STOP, VIDEO, VIDEO_OFF, black, glass, muted_mark, trouble_glyph, white,
};
use crate::people::{self, PEOPLE};
use crate::sharing;
use crate::shortcuts::{CAMERA, MICROPHONE, TALK};
use crate::talk;
use crate::words::{self, Device};
use crate::{Huddle, Kind, Menu, OnItsWay, RECORD_SECONDS, Row, Screen, Which};

mod call;
mod door;
mod entry;
/// The phone's tree, which the view's root picks under a finger. It reads
/// nothing of this one.
pub(crate) mod phone;

/// The check's settings column, and the menus' width.
const COLUMN: f32 = 272.;

/// Below this the room is one tile with its controls over it.
const COMPACT: (f32, f32) = (480., 320.);
const CHECK_STACKS: f32 = 560.;
/// The preview's own shape.
const SHAPE: f32 = 16. / 9.;
/// Room for what the speaker test says while it plays, so that it is as wide before.
pub(crate) const TEST_ROOM: view::Rems = design::rem(84.);
const RING_ROOM: Pixels = px(2.);
/// Your own face over the stage, and alone in the compact room.
const THUMBNAIL_FACE: f32 = 24.;
const COMPACT_FACE: f32 = 48.;

pub(crate) const STRIP_ROOM: view::Rems =
    view::Rems(design::size::CONTROL.0 + 2. * design::space::SM.0);

/// The room's bar, under the stage.
const BAR: view::Rems = design::rem(48.);
const CALLED_MOST: view::Rems = design::rem(200.);

/// A field's label over its control: one line of CAPTION.
const FIELD_LABEL: view::Rems = design::rem(15.);

/// The accesskit popup kind a picker and a caret announce.
const MENU_POPUP: accesskit::HasPopup = accesskit::HasPopup::Menu;

/// What takes the keys: the room on Join, Join on Leave, the open menu.
pub(crate) const ROOM: &str = "huddle-room";
const JOIN: &str = "huddle-join";
const MENU: &str = "huddle-menu";

/// The bar's count of people, which opens their names.
const COUNT: &str = "huddle-count";

/// A menu longer than this many lines scrolls.
const MENU_LINES: usize = 8;

/// What the desktop's tree keeps between frames.
#[derive(Default)]
pub(crate) struct Desk {
    /// Where layout put each control that opens a menu, in window pixels: a menu hangs under its
    /// picker, or by the room's control.
    anchors: Vec<(&'static str, Bounds<Pixels>)>,
    /// The open menu's list, scrolled to its active row.
    menu_scroll: UniformListScrollHandle,
    bar_fit: BarFit,
    grid: Option<(f32, f32)>,
}

impl Desk {
    /// The bounds of a menu's `opener`, as layout last put it.
    fn anchor(&self, opener: &str) -> Option<Bounds<Pixels>> {
        self.anchors
            .iter()
            .find(|(at, _)| *at == opener)
            .map(|(_, bounds)| *bounds)
    }

    pub(crate) fn joined_in(&mut self, size: Size<Pixels>) {
        self.grid.get_or_insert_with(|| grid_in(size));
    }

    fn set_anchor(&mut self, opener: &'static str, bounds: Bounds<Pixels>) {
        self.anchors.retain(|(at, _)| *at != opener);
        self.anchors.push((opener, bounds));
    }
}

/// The widths layout last gave the room's bar and its parts, and what its controls say.
#[derive(Default)]
struct BarFit {
    bar: Option<f32>,
    title: Option<f32>,
    controls: Option<f32>,
    people: Option<f32>,
    words: Words,
}

/// What the bar's worded controls show.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
enum Words {
    /// Each its icon and its word.
    #[default]
    Said,
    /// Icons alone, judged on this content, until the bar is as wide as its worded parts needed.
    Dropped { needed: f32, content: BarContent },
}

/// What the bar's worded width is made of, beside the bar's own width.
#[derive(Clone, Copy, PartialEq, Debug)]
struct BarContent {
    link: &'static str,
    mic_trouble: Option<&'static str>,
    share: bool,
    people: usize,
    called_chars: usize,
    clock_chars: usize,
    pin_and_back: (bool, bool),
}

fn bar_content(view: &Huddle) -> BarContent {
    let (_, _, link) = call::link_control(view);
    BarContent {
        link,
        mic_trouble: mic_trouble_said(view),
        share: view.screen_hosted,
        people: view.people_here(),
        called_chars: view.room_called().chars().count(),
        clock_chars: words::in_room(&view.clock(), view.people_here())
            .chars()
            .count(),
        pin_and_back: pin_and_back_shown(view),
    }
}

fn mic_trouble_said(view: &Huddle) -> Option<&'static str> {
    let state = view.trouble_said(Device::Microphone)?;
    Some(words::trouble(Device::Microphone, state).0)
}

/// A part of the room's bar whose width layout tells.
#[derive(Clone, Copy)]
enum BarPart {
    /// The bar itself.
    Bar,
    /// Its name and clock.
    Title,
    /// The microphone through Leave.
    Controls,
    /// Who is here, the pin and back.
    People,
}

impl BarPart {
    fn sensor(self) -> &'static str {
        match self {
            BarPart::Bar => "huddle-bar-at",
            BarPart::Title => "huddle-bar-title-at",
            BarPart::Controls => "huddle-bar-controls-at",
            BarPart::People => "huddle-bar-people-at",
        }
    }
}

impl BarFit {
    fn worded(&self, now: &BarContent) -> bool {
        match &self.words {
            Words::Said => true,
            Words::Dropped { content, .. } => content != now,
        }
    }

    fn heard(&mut self, part: BarPart, width: f32, now: BarContent) -> bool {
        let told = match part {
            BarPart::Bar => &mut self.bar,
            BarPart::Title => &mut self.title,
            BarPart::Controls => &mut self.controls,
            BarPart::People => &mut self.people,
        };
        *told = Some(width);
        let shown = self.worded(&now);
        self.words = match self.words {
            Words::Dropped { needed, content } if content == now => {
                match self.bar.is_some_and(|bar| bar >= needed) {
                    true => Words::Said,
                    false => self.words,
                }
            }
            _ => match self.worded_overflow() {
                Some(needed) => Words::Dropped {
                    needed,
                    content: now,
                },
                None => Words::Said,
            },
        };
        shown != self.worded(&now)
    }

    fn worded_overflow(&self) -> Option<f32> {
        let needed = self.title? + self.controls? + self.people.unwrap_or(0.);
        (needed > self.bar?).then_some(needed)
    }
}

fn cramped(cx: &App) -> bool {
    cx.measure(|size| size.width < px(COMPACT.0) || size.height < px(COMPACT.1))
}

fn compact(view: &Huddle, cx: &App) -> bool {
    let still_there = |way: &OnItsWay| {
        let from = way.from;
        cx.measure(move |size| size == from)
    };
    match view.on_its_way.filter(still_there) {
        Some(way) => way.floats,
        None => view.placement.floating && cramped(cx),
    }
}

/// Into the room, the keys in it.
fn join(view: &mut Huddle, window: &mut Window, cx: &mut Context<Huddle>) {
    view.join(cx);
    window.focus(ROOM);
}

fn leave(view: &mut Huddle, window: &mut Window, cx: &mut Context<Huddle>) {
    view.leave_pressed(cx);
    window.focus("huddle-check-private");
}

/// The menu of `which` opened by the control `opener`, the keys in it.
fn open(
    view: &mut Huddle,
    which: Which,
    opener: &'static str,
    window: &mut Window,
    cx: &mut Context<Huddle>,
) {
    view.open_menu(which, opener, cx);
    if let Some(menu) = view.menu {
        // centred, so the pick shows with its neighbours; the arrows keep
        // Nearest
        reveal(view, which, menu.cursor, ScrollStrategy::Center);
    }
    window.focus(MENU);
}

/// What closed a menu.
#[derive(Clone, Copy)]
enum By {
    Key,
    Hand,
}

fn closed(menu: Option<Menu>, by: By, screen: Screen, window: &mut Window) {
    if let Some(menu) = menu {
        window.focus(match (by, screen) {
            (By::Hand, Screen::Room) => ROOM,
            _ => menu.opener,
        });
    }
}

pub(crate) fn keys_stay_in_room(
    controls: Stateful<Div>,
    cx: &mut Context<Huddle>,
) -> Stateful<Div> {
    controls.capture_any_mouse_up(
        cx.listener(|_: &mut Huddle, _: &MouseUpEvent, window, _| window.focus(ROOM)),
    )
}

// the desktop's own glyphs, by the Lucide names `design::icon` draws (the
// ones the phone draws too are `look`'s)
const CARET: &str = "chevron-down";
const CARET_WIDTH: Pixels = px(18.);
const MIRROR: &str = "flip-horizontal-2";
const PIN: &str = "pin";
const PIN_OFF: &str = "pin-off";
const BACK: &str = "picture-in-picture-2";

pub(crate) fn f(length: view::Rems) -> f32 {
    length.to_pixels(px(design::ROOT as f32)).into()
}

pub(crate) fn render(view: &Huddle, cx: &mut Context<Huddle>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let title = match (view.no_support(), &view.door) {
        (false, None) => view.way_in_drawn(),
        _ => say!(huddle).to_owned(),
    };
    let screen = match (view.no_support(), view.screen, &view.door) {
        (_, Screen::Entry, _) => entry::screen(view, cx, &design::POINTER, &theme),
        (true, ..) => unsupported(&theme).into_any_element(),
        (false, Screen::Check, Some(door)) => {
            door::screen(view, door, cx, &theme).into_any_element()
        }
        (false, Screen::Check, None) => check(view, cx, &theme).into_any_element(),
        (false, Screen::Room, _) => room(view, cx, &theme).into_any_element(),
    };
    let base = div()
        .id("huddle")
        .relative()
        .size_full()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(design::text::BODY)
        // the boards' leading: a label sits 15 px tall over its control
        .line_height(gpui::relative(1.3))
        .flex()
        .flex_col()
        .when(view.screen == Screen::Check, |root| {
            root.child(entry::header(title, cx, &theme))
        })
        .child(div().flex_1().min_h(px(0.)).child(screen))
        .children(crate::heard::told(view, false, cx));
    let open = view.menu.filter(|_| !view.no_support());
    let (label, floating) = match open {
        Some(open) => (words::menu(open.which), Some(menu(view, open, cx, &theme))),
        None => ("", None),
    };
    let mut root = modal_overlay("huddle-menu-overlay", label, base, floating);
    if open.is_some() {
        root = root.on_dismiss(cx.listener(|view, _: &(), window, cx| {
            closed(view.close_menu(cx), By::Hand, view.screen, window)
        }));
    }
    root.into_any_element()
}

// ---------- the device check ----------

fn check(view: &Huddle, cx: &mut Context<Huddle>, theme: &Theme) -> Stateful<Div> {
    let stacks = cx.measure(|size| size.width < px(CHECK_STACKS));
    let picture = fitted(preview(view, cx, theme), move |size, style| {
        let widest = match stacks {
            true => stacked_width(size.width.into()),
            false => picture_width(size.width.into(), size.height.into()),
        };
        style.w(px(widest)).max_w_full().aspect_ratio(SHAPE)
    });
    let check = div()
        .id("huddle-check")
        .size_full()
        .flex()
        .p(design::space::BLOCK)
        .gap(design::space::BLOCK);
    let settings = settings(view, cx, theme);
    match stacks {
        true => check
            .flex_col()
            .overflow_y_scroll()
            .child(div().flex_none().child(picture))
            .child(settings.w_full()),
        false => check
            .items_start()
            .child(div().flex_1().min_w(px(0.)).child(picture))
            .child(
                settings
                    .w(px(COLUMN) + RING_ROOM * 2.)
                    .px(RING_ROOM)
                    .mx(-RING_ROOM)
                    .pb(RING_ROOM)
                    .mb(-RING_ROOM)
                    .self_stretch()
                    .overflow_y_scroll(),
            ),
    }
}

fn stacked_width(width: f32) -> f32 {
    (width - 2. * f(design::space::BLOCK)).max(0.)
}

/// How wide the picture is: as the column leaves, or in a short wide window as its height does.
fn picture_width(width: f32, height: f32) -> f32 {
    let block = f(design::space::BLOCK);
    let left = (width - 3. * block - COLUMN).max(0.);
    let room = (height - 2. * block).max(0.);
    left.min(room * SHAPE)
}

/// Your picture, the mirror, mic and camera toggles over it, the chip that
/// says it is you, and a card when the camera is off or in trouble.
fn preview(view: &Huddle, cx: &mut Context<Huddle>, theme: &Theme) -> Stateful<Div> {
    let off = view.camera_off;
    let troubled = view.trouble_said(Device::Camera);
    let mut preview = div()
        .id("huddle-preview")
        .relative()
        .flex_none()
        .overflow_hidden()
        .bg(look::picture_ground(view, theme));
    if view.camera_placed() {
        preview = preview.child(camera_piece(view, ObjectFit::Contain, cx).size_full());
    }
    if off {
        preview = preview.child(
            look::middle(look::face(px(72.), theme))
                .child(design::quiet(say!(your_camera_is_off), theme)),
        );
    }
    let mirrored = !view.unmirrored;
    preview
        // nothing to mirror with the camera off or in trouble
        .child(mirror_toggle(mirrored, !off && troubled.is_none(), cx))
        .child(
            div()
                .absolute()
                .bottom(design::space::SM)
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .gap(design::space::SM)
                .child(mic_toggle(view, theme.danger, cx))
                .child(camera_toggle(view, theme.danger, cx)),
        )
        .children(troubled.map(|state| state_card(view, (Device::Camera, state), cx, theme)))
        .child(chip(view, off, theme))
}

fn camera_piece(view: &Huddle, fit: ObjectFit, cx: &mut Context<Huddle>) -> view::Camera {
    let piece = camera(view.camera_key())
        .mirror(!view.unmirrored)
        .object_fit(fit)
        .on_state(cx.listener(|view: &mut Huddle, state: &MediaState, _, cx| {
            view.heard_camera(state, cx);
            cx.notify();
        }));
    let piece = match view.own_track(Device::Camera) {
        Some(track) => piece.publish(track),
        None => piece,
    };
    match &view.camera {
        Some(id) => piece.device(id.clone()),
        None => piece,
    }
}

fn mic_piece(view: &Huddle, cx: &mut Context<Huddle>) -> view::Microphone {
    let piece = microphone(view.mic_key())
        .monitor(view.monitor && view.screen == Screen::Check)
        .track(&view.recorder)
        .on_state(cx.listener(|view: &mut Huddle, state: &MediaState, _, cx| {
            view.heard_mic(state, cx);
            cx.notify();
        }));
    let piece = match view.own_track(Device::Microphone) {
        Some(track) => piece.publish(track).muted(!view.sends_voice()),
        None => piece,
    };
    let piece = match &view.microphone {
        Some(id) => piece.device(id.clone()),
        None => piece,
    };
    match &view.speaker {
        Some(id) => piece.output(id.clone()),
        None => piece,
    }
}

/// A 32 px glass toggle over the picture: danger-filled while off or in
/// trouble.
fn glass_toggle(
    id: &'static str,
    glyph: &'static str,
    name: &'static str,
    off: bool,
    danger: Hsla,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(32.))
        .flex()
        .items_center()
        .justify_center()
        .text_color(white())
        .bg(glass())
        .when(off, |button| button.bg(danger))
        .role(Role::Button)
        .aria_label(name)
        .aria_toggled((!off).into())
        .focusable()
        .on_click(click)
        .motion(design::eases(design::CHANGE))
        .child(design::struck_icon(glyph, off, design::rem(16.)))
}

fn mic_toggle(view: &Huddle, danger: Hsla, cx: &mut Context<Huddle>) -> Stateful<Div> {
    glass_toggle(
        "huddle-mic",
        MIC,
        say!(microphone),
        view.is_off(Device::Microphone),
        danger,
        cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.toggle_mute(cx)),
    )
}

fn camera_toggle(view: &Huddle, danger: Hsla, cx: &mut Context<Huddle>) -> Stateful<Div> {
    glass_toggle(
        "huddle-camera",
        VIDEO,
        say!(camera),
        view.is_off(Device::Camera),
        danger,
        cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.toggle_camera(cx)),
    )
}

/// The mirror toggle, top right: white while mirroring, glass when not,
/// faded with the camera off.
fn mirror_toggle(mirrored: bool, enabled: bool, cx: &mut Context<Huddle>) -> Stateful<Div> {
    let toggle = div()
        .id("huddle-mirror")
        .absolute()
        .top(design::space::SM)
        .right(design::space::SM)
        .size(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .map(|toggle| match mirrored && enabled {
            true => toggle.bg(white()).text_color(rgb(0x111111)),
            false => toggle.bg(glass()).text_color(white()),
        })
        .role(Role::Button)
        .aria_label(say!(mirror_my_picture))
        .aria_toggled(mirrored.into())
        .child(design::icon(MIRROR, design::rem(14.)));
    match enabled {
        true => {
            toggle
                .focusable()
                .on_click(cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| {
                    view.unmirrored = !view.unmirrored;
                    cx.notify();
                }))
        }
        false => toggle.opacity(0.5).aria_disabled(true),
    }
}

/// "You" in the picture's corner, marked as in the room while the microphone's control is drawn off,
/// "· mirrored" while the picture is; the camera's opening said here while it opens.
fn chip(view: &Huddle, off: bool, theme: &Theme) -> Div {
    let troubled = view.trouble_said(Device::Camera).is_some();
    let opening = view.camera_opening() && !troubled;
    let mirrored = !view.unmirrored && !off && !troubled;
    let is_muted = view.is_off(Device::Microphone);
    div()
        .absolute()
        .left(design::space::SM)
        .bottom(design::space::SM)
        .h(px(22.))
        .px(design::space::XS)
        .flex()
        .items_center()
        .gap(design::space::XS)
        .text_type(design::text::SECONDARY)
        .map(|chip| match off {
            // on the raised ground of a camera that is off: the window's
            true => chip
                .bg(theme.background)
                .text_color(theme.foreground)
                .border_1()
                .border_color(theme.border),
            false => chip.bg(glass()).text_color(white()),
        })
        .children((is_muted && !opening).then(|| {
            says_muted(match off {
                true => theme.danger,
                false => muted_mark(),
            })
        }))
        .child(match opening {
            true => say!(waiting_for_camera),
            false => say!(you),
        })
        .when(opening, |chip| {
            let lit = match off {
                true => theme.foreground,
                false => white(),
            };
            chip.child(design::spinner_toned(
                "opening",
                say!(waiting_for_camera),
                lit,
            ))
        })
        .when(mirrored && !opening, |chip| {
            chip.child(
                div()
                    .font_family(design::fonts::FAMILY_MONO)
                    .opacity(0.7)
                    .child(words::MIRRORED.said()),
            )
        })
}

/// The settings column: the three devices, the meter, the tests, Join. The microphone comes last, over
/// what is done with it: what is said of one in trouble pushes nothing down that works without it.
fn settings(view: &Huddle, cx: &mut Context<Huddle>, theme: &Theme) -> Stateful<Div> {
    let theme = *theme;
    div()
        .id("huddle-settings")
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(14.))
        .children(call::rings(view, cx, &theme))
        .child(field(
            words::kind(Kind::Camera),
            picker(view, Kind::Camera, VIDEO, cx, &theme),
            &theme,
        ))
        .child(
            field(
                words::kind(Kind::Speaker),
                div()
                    .flex()
                    // Test as tall as the picker beside it
                    .items_stretch()
                    .gap(design::space::XS)
                    .child(picker(view, Kind::Speaker, SPEAKER, cx, &theme).flex_1())
                    .child(speaker_test(view, cx, &theme)),
                &theme,
            )
            .children(view.speaker_line().map(|why| {
                div()
                    .id("huddle-speaker-fault")
                    .text_type(design::text::SECONDARY)
                    .text_color(theme.muted)
                    .child(why)
            })),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(design::space::XS)
                .child(field(
                    words::kind(Kind::Microphone),
                    picker(view, Kind::Microphone, MIC, cx, &theme),
                    &theme,
                ))
                .child(meter(view, cx, &theme)),
        )
        .child(div().h(px(1.)).flex_none().bg(theme.border))
        .child(record(view, cx, &theme))
        .child(monitor(view, cx, &theme))
        .child(div().flex_1())
        .children(who_will_know(view, &design::POINTER, &theme))
        .child(match view.before_joining() {
            Some(first) => entry::said(first, &design::POINTER, &theme).into_any_element(),
            None => join_button(view, cx, &theme).into_any_element(),
        })
}

fn who_will_know(view: &Huddle, ladder: &design::Ladder, theme: &Theme) -> Option<Div> {
    (view.who_will_know()).map(|known| entry::said(known, ladder, theme))
}

fn field(label: &'static str, control: impl IntoElement, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .child(
            div()
                .text_type(design::text::SECONDARY)
                .text_color(theme.muted)
                .child(label),
        )
        .child(control)
}

/// One device's picker: its glyph, the device, a caret; it opens the
/// device's menu under itself (press, Enter, Space or ↓). A long name is
/// cut before what stands beside the picker loses its place.
fn picker(
    view: &Huddle,
    kind: Kind,
    icon: &'static str,
    cx: &mut Context<Huddle>,
    theme: &Theme,
) -> view::Sensor {
    let theme = *theme;
    let which = Which::Kind(kind);
    let id = match kind {
        Kind::Camera => "huddle-pick-camera",
        Kind::Microphone => "huddle-pick-microphone",
        Kind::Speaker => "huddle-pick-speaker",
        Kind::Person => "huddle-pick-person",
    };
    let expanded = view.menu.is_some_and(|menu| menu.which == which);
    let name = view.shown_device(kind);
    let said = match &name {
        Some(name) => format!("{}: {name}", words::kind(kind)),
        None => words::kind(kind).to_owned(),
    };
    let button = div()
        .id(id)
        .h(design::size::CONTROL)
        .w_full()
        .px(design::space::SM)
        .flex()
        .items_center()
        .gap(design::space::SM)
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.background)
        .text_type(design::text::SECONDARY)
        .hover(move |style| style.bg(theme.surface))
        .role(Role::Button)
        .aria_has_popup(MENU_POPUP)
        .aria_expanded(expanded)
        .aria_label(said)
        .focusable()
        .on_click(
            cx.listener(move |view: &mut Huddle, _: &ClickEvent, window, cx| {
                open(view, which, id, window, cx)
            }),
        )
        .on_key_down(
            cx.listener(move |view: &mut Huddle, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "down" && !event.keystroke.modifiers.modified() {
                    open(view, which, id, window, cx);
                }
            }),
        )
        .child(design::icon(icon, design::rem(14.)))
        .child(div().flex_1().min_w(px(0.)).truncate().children(name))
        .child(design::icon(CARET, design::rem(12.)).text_color(theme.muted));
    anchor(id, button, cx).w_full().min_w(px(0.))
}

/// `control` in a sensor named after the menu's `opener`: where layout
/// puts it is where the menu hangs (a picker, or the room's split around
/// its caret).
fn anchor(
    opener: &'static str,
    control: impl IntoElement,
    cx: &mut Context<Huddle>,
) -> view::Sensor {
    sensor(format!("{opener}-at"), control).on_bounds(cx.listener(
        move |view: &mut Huddle, bounds: &Bounds<Pixels>, _, cx| {
            view.desk.set_anchor(opener, *bounds);
            if people::is_open(view, opener) {
                cx.notify();
            }
        },
    ))
}

/// The microphone's level, drawn by the host in the bar's colour; with
/// the microphone muted or in trouble, its line instead.
fn meter(view: &Huddle, cx: &mut Context<Huddle>, theme: &Theme) -> AnyElement {
    if let Some(state) = view.trouble_said(Device::Microphone) {
        return mic_trouble(view, state, cx, theme).into_any_element();
    }
    div()
        .id("huddle-meter")
        .h(px(6.))
        .w_full()
        .bg(theme.surface_raised)
        .role(Role::Meter)
        .aria_label(say!(microphone_level))
        .aria_value(words::level(view.speaking()))
        .when(view.mic_placed(), |meter| {
            meter.child(
                mic_piece(view, cx)
                    .size_full()
                    .bg(theme.surface_raised)
                    .text_color(theme.foreground),
            )
        })
        .into_any_element()
}

/// A microphone that is refused, missing, busy or gone: one line and
/// what fixes it, where the meter was. The line carries the fix a refusal
/// needs, and why the microphone went away when the host says. The piece of a microphone tried again
/// stands in it unseen, to answer.
fn mic_trouble(
    view: &Huddle,
    state: &MediaState,
    cx: &mut Context<Huddle>,
    theme: &Theme,
) -> Stateful<Div> {
    let is_tried = view.is_tried_again(Device::Microphone);
    let piece = is_tried.then(|| mic_piece(view, cx).absolute().size(px(0.)));
    let (title, text) = words::trouble(Device::Microphone, state);
    let line = match state.status {
        MediaStatus::Denied | MediaStatus::Failed => format!("{title}. {text}"),
        MediaStatus::Gone if !state.detail.is_empty() => format!("{title}. {text}"),
        _ => title.to_owned(),
    };
    div()
        .id("huddle-mic-trouble")
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(
            div()
                .flex()
                .items_start()
                .gap(design::space::XS)
                .text_type(design::text::SECONDARY)
                .text_color(theme.muted)
                .child(design::icon(ALERT, design::rem(12.)).mt(px(1.)))
                .child(
                    look::why(view, Device::Microphone, line)
                        .flex_1()
                        .min_w(px(0.)),
                ),
        )
        .child(actions(view, Device::Microphone, cx, theme))
        .children(piece)
}

/// Test: the host's chime on the picked speaker; muted or with the
/// microphone in trouble too (an output, apart from the microphone), not
/// over a recording's playback.
fn speaker_test(view: &Huddle, cx: &mut Context<Huddle>, theme: &Theme) -> impl IntoElement {
    let label = match view.chiming {
        true => say!(playing),
        false => say!(test),
    };
    let chime = cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.chime(cx));
    let test = design::button("huddle-speaker-test", label, &design::POINTER, theme, chime)
        .kind(design::Kind::Outline)
        .enabled(view.can_test())
        .turns([say!(test), say!(playing)])
        .busy(view.chiming);
    div()
        .flex()
        .flex_col()
        .flex_none()
        .min_w(TEST_ROOM)
        .child(test)
}

/// Record five seconds and hear them back, and the line under it.
fn record(view: &Huddle, cx: &mut Context<Huddle>, theme: &Theme) -> Div {
    let playback = view.mic_state.playback.clone();
    let under_way = playback != Playback::Idle;
    let icon = match under_way {
        true => STOP,
        false => PLAY,
    };
    let button = record_button(
        icon,
        words::record(&playback),
        view.can_record(),
        theme,
        cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| {
            match under_way {
                true => view.recorder.stop(),
                false => view.recorder.record(RECORD_SECONDS),
            }
            cx.notify();
        }),
    )
    .w_full()
    .justify_start();
    let line: AnyElement = match (&playback, under_way) {
        _ if view.muted => caption(words::record_line(true, &playback), theme),
        (Playback::Recording, true) => div()
            .id("huddle-record-line")
            .flex()
            .text_type(design::text::SECONDARY)
            .text_color(theme.muted)
            .child(words::record_line(false, &playback))
            .child(
                div()
                    .font_family(design::fonts::FAMILY_MONO)
                    .child(view.countdown()),
            )
            .into_any_element(),
        (Playback::Playing, true) => design::dots_after(
            div()
                .id("huddle-playback-line")
                .child(caption(say!(playing_it_back), theme)),
            theme,
        )
        .into_any_element(),
        _ => caption(words::record_line(false, &playback), theme),
    };
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(button)
        .child(line)
}

fn caption(text: impl Into<SharedString>, theme: &Theme) -> AnyElement {
    div()
        .id("huddle-record-line")
        .text_type(design::text::SECONDARY)
        .text_color(theme.muted)
        .child(text.into())
        .into_any_element()
}

/// Hear myself live: its switch, and the headphones warning always beside
/// it.
fn monitor(view: &Huddle, cx: &mut Context<Huddle>, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_type(design::text::SECONDARY)
                        .font_weight(FontWeight::MEDIUM)
                        .child(say!(hear_myself_live)),
                )
                .child(design::switch(
                    "huddle-monitor",
                    say!(hear_myself_live),
                    view.monitor,
                    view.mic_live(),
                    // the desktop's sizes: a phone gets a tree of its own
                    &design::POINTER,
                    theme,
                    cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| {
                        view.monitor = !view.monitor;
                        cx.notify();
                    }),
                )),
        )
        .child(
            div()
                .flex()
                .items_start()
                .gap(design::space::XS)
                .text_type(design::text::SECONDARY)
                .text_color(theme.warning)
                .child(design::icon(HEADPHONES, design::rem(13.)).mt(px(1.)))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .child(say!(wear_headphones_through_speakers_your)),
                ),
        )
}

// SDK gap: design::button takes no height, width or centred label (Join is
// 32 tall across the column), swap when feat/phone-kit lands
fn join_button(view: &Huddle, cx: &mut Context<Huddle>, theme: &Theme) -> Stateful<Div> {
    design::focus_shown_on_ink(
        div()
            .id(JOIN)
            .h(px(32.))
            .w_full()
            .px(design::space::MD)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.primary)
            .text_color(theme.primary_foreground)
            .text_type(design::text::BODY)
            .font_weight(FontWeight::MEDIUM)
            .role(Role::Button)
            .aria_label(view.way_in())
            .focusable()
            .on_click(
                cx.listener(|view: &mut Huddle, _: &ClickEvent, window, cx| join(view, window, cx)),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .child(view.way_in_on_the_button()),
            ),
        theme,
    )
}

/// Record: a 28 px control in a hairline box, its glyph before its label;
/// one that cannot act is faint and says so.
// SDK gap: design::button draws no glyph before its label, swap when
// feat/phone-kit lands
fn record_button(
    icon: &'static str,
    label: impl Into<SharedString>,
    enabled: bool,
    theme: &Theme,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let theme = *theme;
    let button = div()
        .id("huddle-record")
        .h(design::size::CONTROL)
        .px(design::space::MD)
        .flex()
        .items_center()
        .justify_center()
        .gap(design::space::XS)
        .border_1()
        .bg(theme.background)
        .text_type(design::text::SECONDARY)
        .whitespace_nowrap()
        .role(Role::Button)
        .child(design::icon(icon, design::rem(14.)))
        .child(label.into());
    match enabled {
        true => button
            .border_color(theme.border_strong)
            .hover(move |style| style.bg(theme.surface))
            .focusable()
            .on_click(click),
        false => button
            .border_color(theme.border)
            .text_color(theme.faint)
            .aria_disabled(true),
    }
}

// ---------- states ----------

/// The card in the middle of the picture: glyph, title, text, what fixes
/// it. No ground of its own: the picture's box is raised behind it.
fn state_card(
    view: &Huddle,
    (device, state): (Device, &MediaState),
    cx: &mut Context<Huddle>,
    theme: &Theme,
) -> Stateful<Div> {
    let (title, text) = words::trouble(device, state);
    div()
        .id("huddle-camera-trouble")
        .absolute()
        .inset_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(design::space::SM)
        .p(design::space::BLOCK)
        .text_center()
        .child(
            design::icon(trouble_glyph(device, &state.status), design::rem(20.))
                .text_color(theme.muted),
        )
        .child(
            look::why(view, device, title)
                .text_type(design::text::BODY)
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.foreground),
        )
        .when(!text.is_empty(), |card| {
            let text = div()
                .max_w(px(240.))
                .text_type(design::text::SECONDARY)
                .text_color(theme.muted)
                .child(text);
            card.child(match view.is_tried_again(device) {
                true => text.invisible(),
                false => text,
            })
        })
        .child(actions(view, device, cx, theme))
}

/// What fixes a device's trouble: Open Settings where the host can open
/// them, Try again, and on the check, for a missing device, joining
/// without it; in the room, keeping it off.
fn actions(view: &Huddle, device: Device, cx: &mut Context<Huddle>, theme: &Theme) -> Div {
    let prefix = look::fixes_id(device);
    let open_settings =
        cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| view.open_settings(device, cx));
    let try_again =
        cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| view.retry(device, cx));
    let without = cx.listener(move |view: &mut Huddle, _: &ClickEvent, window, cx| {
        view.do_without(device);
        join(view, window, cx)
    });
    let id = |what: &str| format!("{prefix}-{what}");
    let retry = look::retry_id(device);
    let pointer = &design::POINTER;
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_center()
        .gap(design::space::SM)
        .when(view.settings_page(device).is_some(), |row| {
            let open = design::button(
                id("settings"),
                say!(open_settings),
                pointer,
                theme,
                open_settings,
            );
            let open = open.named(words::open_settings(device));
            row.child(open.kind(design::Kind::Outline))
        })
        .child(
            design::button(retry, say!(try_again), pointer, theme, try_again)
                .named(words::try_again(device))
                .busy(view.is_tried_again(device))
                .result(say!(try_again), view.answers.of(retry, cx))
                .kind(design::Kind::Outline),
        )
        .when(view.can_do_without(device), |row| {
            let join = design::button(
                id("without"),
                words::join_without(device),
                pointer,
                theme,
                without,
            );
            row.child(join.kind(design::Kind::Quiet))
        })
        .when(view.screen == Screen::Room, |row| {
            row.child(kept_off(device, cx, theme))
        })
}

/// Keep it off, quiet: `device`'s trouble in the room let be.
fn kept_off(device: Device, cx: &mut Context<Huddle>, theme: &Theme) -> impl IntoElement {
    let id = format!("{}-off", look::fixes_id(device));
    let keep_off = keeps_off(device, cx);
    design::button(id, say!(keep_it_off), &design::POINTER, theme, keep_off)
        .named(words::keep_off(device))
        .kind(design::Kind::Quiet)
}

/// A press that keeps a device in trouble off, the keys back in the room.
fn keeps_off(
    device: Device,
    cx: &mut Context<Huddle>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static + use<> {
    cx.listener(move |view: &mut Huddle, _: &ClickEvent, window, cx| {
        view.keep_off(device, cx);
        window.focus(ROOM);
    })
}

// ---------- the room ----------

fn room(view: &Huddle, cx: &mut Context<Huddle>, theme: &Theme) -> Stateful<Div> {
    let compact = compact(view, cx);
    let room = div()
        .id(ROOM)
        .size_full()
        .flex()
        .flex_col()
        .role(Role::Group)
        .aria_label(say!(huddle))
        .aria_description(words::room_keys(
            MICROPHONE.said(cx),
            TALK.said(cx),
            CAMERA.said(cx),
        ))
        .focusable()
        .focus_visible(|style| style)
        .on_shortcut(
            MICROPHONE,
            cx.listener(|view: &mut Huddle, _: &KeyDownEvent, _, cx| view.toggle_mute(cx)),
        )
        .on_shortcut(
            CAMERA,
            cx.listener(|view: &mut Huddle, _: &KeyDownEvent, _, cx| view.toggle_camera(cx)),
        );
    talk::heard_in_room(room, cx)
        .children(people::voices(view, cx))
        .children(people::agents(view, compact, cx, theme))
        .child(stage(view, compact, cx, theme))
        .when(!compact, |room| room.child(bar(view, cx, theme)))
}

fn stage(view: &Huddle, compact: bool, cx: &mut Context<Huddle>, theme: &Theme) -> Stateful<Div> {
    let others = view
        .call
        .as_ref()
        .map(|call| call.order())
        .unwrap_or_default();
    let stage = div()
        .id("huddle-stage")
        .relative()
        .flex_1()
        .min_h(px(0.))
        .flex()
        .map(|stage| match compact {
            true => stage.min_h(STRIP_ROOM).bg(black()),
            false => stage.p(design::space::LG).bg(theme.surface),
        })
        .children(sharing::own_screen(view, cx));
    if compact {
        // the strip first: Try again and the lines' close come after its
        // controls in the keys' order
        let main = others.first().copied();
        let main_face = cx.measure(|size| people::face_in(size.width.into()));
        let stage = match (sharing::shown(view, false, cx), main) {
            (Some(shared), _) => stage.child(shared).child(call::thumbnail(
                view,
                tile(view, Shown::Thumbnail, THUMBNAIL_FACE, cx, theme),
                1. / 3.,
                theme,
            )),
            (None, _) if sharing::yours_shown(view) => stage
                .child(sharing::yours(view, false, cx))
                .child(call::thumbnail(
                    view,
                    tile(view, Shown::Thumbnail, THUMBNAIL_FACE, cx, theme),
                    1. / 3.,
                    theme,
                )),
            (None, None) => stage.child(tile(view, Shown::Alone, COMPACT_FACE, cx, theme)),
            (None, Some(main)) => stage
                .child(people::tile(view, main, main_face, cx, &design::POINTER, theme).size_full())
                .child(call::thumbnail(
                    view,
                    tile(view, Shown::Thumbnail, THUMBNAIL_FACE, cx, theme),
                    1. / 3.,
                    theme,
                ))
                .children((others.len() > 1).then(|| {
                    more(view, others.len() - 1, cx)
                        .absolute()
                        .left(design::space::SM)
                        .top(design::space::SM)
                })),
        };
        return stage
            .child(float_strip(view, main, cx, theme))
            .children(call::over_the_top([call::knocks(view, cx, theme)]))
            .children(said_over_the_strip(view, cx));
    }
    let network = view.network().map(|line| call::network(view, line, cx));
    let knocks = call::knocks(view, cx, theme);
    let said = call::over_the_top([knocks, network, call::ringing(view)]);
    if let Some(shared) = sharing::shown(view, false, cx) {
        return stage
            .child(shared)
            .child(call::thumbnail(
                view,
                tile(view, Shown::Thumbnail, THUMBNAIL_FACE, cx, theme),
                1. / 5.,
                theme,
            ))
            .children(said);
    }
    if sharing::yours_shown(view) {
        return stage
            .child(sharing::yours(view, false, cx))
            .child(call::thumbnail(
                view,
                tile(view, Shown::Thumbnail, THUMBNAIL_FACE, cx, theme),
                1. / 5.,
                theme,
            ))
            .children(said);
    }
    let Laid { cols, rows, face } = laid(view, cx);
    if others.is_empty() {
        let alone = tile(view, Shown::Alone, face, cx, theme);
        return stage.child(grid_at(cx)).child(alone).children(said);
    }
    let shown = call::shown(others.len());
    let mut tiles: Vec<Stateful<Div>> = others[..shown]
        .iter()
        .map(|who| {
            people::tile(view, *who, face, cx, &design::POINTER, theme).child(people::chip(
                view,
                *who,
                &design::POINTER,
            ))
        })
        .collect();
    tiles.push(tile(view, Shown::Grid, face, cx, theme));
    let mut tiles = tiles.into_iter();
    let grid = div()
        .size_full()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .children((0..rows).map(|_| {
            let row_tiles: Vec<Stateful<Div>> = tiles
                .by_ref()
                .take(cols)
                .map(|tile| tile.flex_1().min_w(px(0.)))
                .collect();
            let empty_cells = cols - row_tiles.len();
            div()
                .flex_1()
                .min_h(px(0.))
                .flex()
                .gap(design::space::SM)
                .children(row_tiles)
                .children((0..empty_cells).map(|_| div().flex_1()))
        }));
    stage
        .child(grid_at(cx))
        .child(grid)
        .children((others.len() > shown).then(|| {
            more(view, others.len() - shown, cx)
                .absolute()
                .right(design::space::LG + design::space::SM)
                .bottom(design::space::LG + design::space::SM)
        }))
        .children(said)
}

fn more(view: &Huddle, more: usize, cx: &mut Context<Huddle>) -> view::Sensor {
    let press = cx.listener(|view: &mut Huddle, _: &ClickEvent, window, cx| {
        open(view, Which::Here, people::MORE, window, cx)
    });
    let chip = people::more(view, more, &design::POINTER, press);
    anchor(people::MORE, chip, cx)
}

/// What the grid's tiles take from the size it is laid out at.
#[derive(Clone, Copy, PartialEq)]
struct Laid {
    cols: usize,
    rows: usize,
    face: f32,
}

/// The grid's size in a pane of `size`, until layout tells it: above the bar, inside its margins.
fn grid_in(size: Size<Pixels>) -> (f32, f32) {
    let around = 2. * f(design::space::LG);
    let (width, height) = (f32::from(size.width), f32::from(size.height));
    (width - around, height - around - f(BAR))
}

fn laid(view: &Huddle, cx: &App) -> Laid {
    let others = (view.call.as_ref()).map_or(0, |call| call.order().len());
    let (width, height) = (view.desk.grid).unwrap_or_else(|| cx.measure(grid_in));
    let (cols, rows) = call::grid(call::shown(others) + 1, width, height);
    let face = people::face_in(call::cell(width, cols));
    Laid { cols, rows, face }
}

fn grid_at(cx: &mut Context<Huddle>) -> view::Sensor {
    sensor("huddle-grid-at", div().size_full())
        .absolute()
        .top(design::space::LG)
        .left(design::space::LG)
        .right(design::space::LG)
        .bottom(design::space::LG)
        .on_bounds(
            cx.listener(|view: &mut Huddle, bounds: &Bounds<Pixels>, _, cx| {
                let laid_out = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                let was = laid(view, cx);
                view.desk.grid = Some(laid_out);
                if laid(view, cx) != was {
                    cx.notify();
                }
            }),
        )
}

/// Where your tile is drawn: alone on the stage, one of a grid, or a
/// thumbnail over the one speaking.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shown {
    Alone,
    Grid,
    Thumbnail,
}

/// Your tile: the picture covering it (mirrored as you set), a ring while
/// you speak; alone, the chip with your marks and the line that says no one
/// else is here; in a grid, the chip; as a thumbnail, the muted badge.
fn tile(
    view: &Huddle,
    shown: Shown,
    face: f32,
    cx: &mut Context<Huddle>,
    theme: &Theme,
) -> Stateful<Div> {
    let off = view.camera_off;
    let troubled = view.trouble_said(Device::Camera);
    let speaking = view.speaking();
    let mut tile = div()
        .id("huddle-tile-you")
        .relative()
        .overflow_hidden()
        .role(Role::Group)
        .aria_label(say!(you))
        .bg(look::picture_ground(view, theme))
        .when(shown == Shown::Alone, |tile| tile.size_full());
    if view.camera_placed() {
        tile = tile.child(camera_piece(view, ObjectFit::Cover, cx).size_full());
    }
    // the microphone has nothing to draw in the room: it is there to be
    // heard, and to say who is speaking
    if view.mic_placed() {
        tile = tile.child(mic_piece(view, cx).absolute().size(px(0.)));
    }
    let speaks = view.speaks();
    let tile = match off {
        true => {
            let yours = look::face(px(face), theme);
            tile.child(look::middle(people::voiced(yours, speaks, theme)))
        }
        false => tile.children(speaks.map(|speaks| people::ring(speaks, theme))),
    };
    match shown {
        Shown::Thumbnail => {
            return tile.when(view.is_off(Device::Microphone), |tile| {
                tile.child(look::thumbnail_muted(design::rem(10.), theme))
            });
        }
        Shown::Grid => {
            return tile
                .children(
                    troubled.map(|state| state_card(view, (Device::Camera, state), cx, theme)),
                )
                .child(
                    div()
                        .absolute()
                        .left(design::space::SM)
                        .bottom(design::space::SM)
                        .child(room_chip(view, speaking)),
                );
        }
        Shown::Alone if compact(view, cx) => return tile,
        Shown::Alone => {}
    }
    // the chip and the line share the tile's foot: the line centred
    // between two equal sides, the chip's never narrower than the chip,
    // so in a float sized up to the room the line moves off it, wrapping
    // if it must
    tile.children(troubled.map(|state| state_card(view, (Device::Camera, state), cx, theme)))
        .child(
            div()
                .absolute()
                .left(design::space::SM)
                .right(design::space::SM)
                .bottom(design::space::SM)
                .flex()
                .items_end()
                .gap(design::space::SM)
                .child(div().flex_1().flex().child(room_chip(view, speaking)))
                .children((view.said_alone().filter(|_| !view.away())).map(|alone| {
                    div()
                        .id("huddle-solo")
                        .min_w(px(0.))
                        .px(design::space::SM)
                        .py(design::space::XXS)
                        .bg(glass())
                        .text_color(white())
                        .text_type(design::text::SECONDARY)
                        .child(alone)
                }))
                .child(div().flex_1()),
        )
}

/// The muted or the speaking mark your chip carries, named for a reader: muted whenever the
/// microphone's control is drawn off.
fn mark(view: &Huddle, speaking: bool) -> Option<Stateful<Div>> {
    match (view.is_off(Device::Microphone), speaking) {
        (true, _) => Some(says_muted(muted_mark())),
        (false, true) => Some(speaking_mark(white())),
        (false, false) => None,
    }
}

/// The muted mark, named for a reader.
fn says_muted(color: Hsla) -> Stateful<Div> {
    div()
        .id("huddle-mark-muted")
        .flex()
        .role(Role::Image)
        .aria_label(say!(muted))
        .child(design::icon(MIC_OFF, design::rem(12.)).text_color(color))
}

/// The speaking mark, named for a reader.
fn speaking_mark(color: Hsla) -> Stateful<Div> {
    div()
        .id("huddle-mark-speaking")
        .flex()
        .role(Role::Image)
        .aria_label(say!(speaking))
        .child(design::icon(SPEAKING, design::rem(12.)).text_color(color))
}

/// The tile's chip: the muted or speaking mark, the name, "· mirrored".
fn room_chip(view: &Huddle, speaking: bool) -> Div {
    div()
        .flex_none()
        .h(px(22.))
        .px(design::space::XS)
        .flex()
        .items_center()
        .gap(design::space::XS)
        .bg(glass())
        .text_color(white())
        .text_type(design::text::SECONDARY)
        .children(mark(view, speaking))
        .child(say!(you))
        .when(view.camera_placed() && !view.unmirrored, |chip| {
            chip.child(
                div()
                    .font_family(design::fonts::FAMILY_MONO)
                    .opacity(0.7)
                    .child(words::MIRRORED.said()),
            )
        })
}

/// What the room goes by. Of a huddle held on something it opens that.
fn called(view: &Huddle, theme: &Theme) -> AnyElement {
    let Some((thing, link)) = view.held_on() else {
        return div()
            .text_type(design::text::BODY)
            .font_weight(FontWeight::MEDIUM)
            .max_w(CALLED_MOST)
            .truncate()
            .child(view.room_called())
            .into_any_element();
    };
    let opens = say!(open_thing, thing = &thing);
    design::link("huddle-held-on", thing, link, &design::POINTER, theme)
        .text_type(design::text::BODY)
        .text_color(theme.foreground)
        .font_weight(FontWeight::MEDIUM)
        .max_w(CALLED_MOST)
        .truncate()
        .aria_label(opens)
        .into_any_element()
}

/// The room's bar: its name and clock, the microphone and camera with
/// their menus, Invite, Leave, and who is here. A microphone in trouble is
/// tried again or kept off beside its control; a bar short of words leaves
/// out Try again, which a press of the control is too.
fn bar(view: &Huddle, cx: &mut Context<Huddle>, theme: &Theme) -> view::Sensor {
    let worded = view.desk.bar_fit.worded(&bar_content(view));
    let title = div()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(called(view, theme))
        .child(
            div()
                .id("huddle-clock")
                .font_family(design::fonts::FAMILY_MONO)
                .text_type(design::text::SECONDARY)
                .text_color(theme.muted)
                .truncate()
                .child(words::in_room(&view.clock(), view.people_here())),
        );
    let title = bar_part(BarPart::Title, title, cx).px(design::space::LG);
    let title = match worded {
        true => title.flex_none(),
        false => title.min_w(px(0.)),
    };
    let wraps = cramped(cx);
    let controls = div()
        .flex()
        .when(wraps, |controls| controls.flex_wrap().justify_center())
        .items_center()
        .gap(match worded {
            true => design::space::LG,
            false => design::space::MD,
        })
        .child(split(view, Device::Microphone, cx, theme))
        .when_some(mic_trouble_said(view), |controls, said| {
            let said = look::why(view, Device::Microphone, said)
                .id("huddle-mic-trouble")
                .flex_none()
                .text_type(design::text::SECONDARY)
                .text_color(theme.muted);
            controls
                .children(worded.then_some(said))
                .children(worded.then(|| retry(view, Device::Microphone, cx, theme)))
                .child(kept_off(Device::Microphone, cx, theme))
        })
        .child(split(view, Device::Camera, cx, theme))
        .children(view.screen_hosted.then(|| share_toggle(view, cx, theme)))
        .child(call::invite(view, worded, cx, theme))
        .child(call::link_or_start(view, worded, cx, theme))
        .child(leave_button(worded, cx, theme));
    let people = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(count(view, cx, theme))
        .children(pin_back(view, false, cx, theme));
    let row = keys_stay_in_room(div().id("huddle-bar"), cx)
        .map(|bar| match wraps {
            true => bar
                .min_h(BAR)
                .py(design::space::SM)
                .gap_y(design::space::SM)
                .flex_wrap(),
            false => bar.h(BAR).overflow_hidden(),
        })
        .flex()
        .items_center()
        .border_t_1()
        .border_color(theme.border)
        .bg(theme.background)
        .child(title)
        .child(
            bar_part(BarPart::Controls, controls, cx)
                .flex_none()
                .when(wraps, |controls| controls.max_w_full())
                .ml_auto(),
        )
        .child(
            bar_part(BarPart::People, people, cx)
                .flex_none()
                .ml_auto()
                .px(design::space::LG),
        );
    bar_part(BarPart::Bar, row, cx).flex_none()
}

/// How many are in the room; a press opens their names over it.
fn count(view: &Huddle, cx: &mut Context<Huddle>, theme: &Theme) -> view::Sensor {
    let theme = *theme;
    let people = view.people_here();
    let button = div()
        .id(COUNT)
        .flex_none()
        .h(px(32.))
        .px(design::space::SM)
        .flex()
        .items_center()
        .gap(design::space::XXS)
        .border_1()
        .border_color(theme.border_strong)
        .text_color(theme.foreground)
        .hover(move |style| style.bg(theme.surface))
        .role(Role::Button)
        .aria_label(words::in_the_huddle(people))
        .aria_has_popup(accesskit::HasPopup::Dialog)
        .aria_expanded(people::is_open(view, COUNT))
        .focusable()
        .on_click(
            cx.listener(|view: &mut Huddle, _: &ClickEvent, window, cx| {
                open(view, Which::Here, COUNT, window, cx)
            }),
        )
        .child(design::icon(PEOPLE, design::rem(14.)))
        .child(
            div()
                .font_family(design::fonts::FAMILY_MONO)
                .text_type(design::text::SECONDARY)
                .child(people.to_string()),
        );
    anchor(COUNT, button, cx)
}

fn bar_part(part: BarPart, child: impl IntoElement, cx: &mut Context<Huddle>) -> view::Sensor {
    sensor(part.sensor(), child).on_bounds(cx.listener(
        move |view: &mut Huddle, bounds: &Bounds<Pixels>, _, cx| {
            let now = bar_content(view);
            if view
                .desk
                .bar_fit
                .heard(part, f32::from(bounds.size.width), now)
            {
                cx.notify();
            }
        },
    ))
}

fn leave_button(worded: bool, cx: &mut Context<Huddle>, theme: &Theme) -> Stateful<Div> {
    div()
        .id("huddle-leave")
        .flex_none()
        .h(px(32.))
        .px(design::space::LG)
        .flex()
        .items_center()
        .gap(design::space::XS)
        .bg(theme.danger)
        .text_color(theme.ink_on(theme.danger))
        .font_weight(FontWeight::MEDIUM)
        .role(Role::Button)
        .focusable()
        .on_click(
            cx.listener(|view: &mut Huddle, _: &ClickEvent, window, cx| leave(view, window, cx)),
        )
        .child(design::icon(LEAVE, design::rem(14.)))
        .when(worded, |button| button.child(say!(leave)))
        .when(!worded, |button| button.aria_label(say!(leave)))
}

fn share_toggle(view: &Huddle, cx: &mut Context<Huddle>, theme: &Theme) -> impl IntoElement {
    let glyph = sharing::mark(view, design::rem(16.));
    let toggle = cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.toggle_sharing(cx));
    design::icon_button(
        "huddle-share",
        glyph,
        say!(share_screen),
        &design::POINTER,
        theme,
        toggle,
    )
    .toggled(sharing::is_on(view))
}

/// The pin and back after the bar's count, or at the float strip's end:
/// floating, the pin keeps the window on top or not (none where the host
/// keeps nothing on top) and back returns it to the full window; on the
/// desk the pin floats it again. Neither where the host cannot float.
fn pin_back(
    view: &Huddle,
    glassy: bool,
    cx: &mut Context<Huddle>,
    theme: &Theme,
) -> Vec<Stateful<Div>> {
    let stands = view.stands();
    let (floating, on_top) = (stands.floating, stands.floating && stands.on_top);
    let (pin_shown, back_shown) = pin_and_back_shown(view);
    let pin = pin_shown.then(|| {
        small(
            ("huddle-pin", design::struck_icon(PIN, !on_top, SMALL_GLYPH)),
            if floating {
                say!(keep_on_top)
            } else {
                say!(float_this_window)
            },
            glassy,
            false,
            theme,
            view.can_float_call()
                .then(|| cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.pin(cx))),
        )
        .aria_toggled(on_top.into())
    });
    let back = back_shown.then(|| {
        small(
            ("huddle-back", design::icon(BACK, SMALL_GLYPH)),
            say!(back_to_full_window),
            glassy,
            false,
            theme,
            Some(cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.back(cx))),
        )
    });
    pin.into_iter().chain(back).collect()
}

fn pin_and_back_shown(view: &Huddle) -> (bool, bool) {
    let floating = view.stands().floating;
    let pin = !view.no_float && view.has_call_or_start() && (!floating || !view.no_keep_on_top);
    (pin, floating)
}

const SMALL_GLYPH: view::Rems = design::rem(14.);

/// A 28 px control: glass over the picture (`glassy`), else the bar's
/// hairline box; danger-filled while `off`.
fn small(
    (id, glyph): (&'static str, impl IntoElement),
    name: &'static str,
    glassy: bool,
    off: bool,
    theme: &Theme,
    click: Option<impl Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
) -> Stateful<Div> {
    let theme = *theme;
    div()
        .id(id)
        .size(design::size::CONTROL)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .map(|button| match (off, glassy) {
            (true, _) => button
                .bg(theme.danger)
                .text_color(theme.ink_on(theme.danger)),
            (false, true) => button.bg(glass()).text_color(white()),
            (false, false) => button
                .border_1()
                .border_color(theme.border_strong)
                .text_color(theme.foreground)
                .when(click.is_some(), |button| {
                    button.hover(move |style| style.bg(theme.surface))
                }),
        })
        .role(Role::Button)
        .aria_label(name)
        .map(|button| match click {
            Some(click) => button.focusable().on_click(click),
            None => button.opacity(0.5).aria_disabled(true),
        })
        .motion(design::eases(design::CHANGE))
        .child(glyph)
}

// ---------- the compact room ----------

/// The compact room's one row over the stage's foot: the chip of whoever
/// fills it (`main`, else you), the microphone, the camera and Leave, then
/// the pin and back. The chip and the pin have an equal side each, so the
/// controls between them stay where they are whatever the chip says.
/// Always shown: a small window whose controls hide is a guessing game, and
/// a keyboard or a screen reader never hovers.
fn float_strip(
    view: &Huddle,
    main: Option<u64>,
    cx: &mut Context<Huddle>,
    theme: &Theme,
) -> Stateful<Div> {
    let theme_ = *theme;
    let (name, mark, missing) = match main {
        None => (say!(you).to_owned(), mark(view, view.speaking()), None),
        Some(who) => {
            let call = view.call.as_ref();
            let voice = call.and_then(|call| Some(&call.people.get(&who)?.voice));
            let speaking = voice.is_some_and(|voice| voice.speaking);
            (
                view.name(who),
                speaking.then(|| speaking_mark(white())),
                people::missing(view, who),
            )
        }
    };
    let named = div().min_w(px(0.)).truncate().child(name);
    let chip = div()
        .h(design::size::CONTROL)
        .min_w(px(0.))
        .flex_shrink(1.)
        .px(design::space::XS)
        .flex()
        .items_center()
        .gap(design::space::XS)
        .bg(glass())
        .text_color(white())
        .text_type(design::text::SECONDARY)
        .children(mark)
        .child(
            main.into_iter()
                .fold(named, |named, who| view.once_named(named, who)),
        )
        .children(missing.map(|missing| div().min_w(px(0.)).truncate().child(missing)));
    let mic_off = view.is_off(Device::Microphone);
    let camera_off = view.is_off(Device::Camera);
    let controls = div()
        .flex()
        .flex_none()
        .gap(design::space::XS)
        .child(
            small(
                ("huddle-mic", design::struck_icon(MIC, mic_off, SMALL_GLYPH)),
                say!(microphone),
                true,
                mic_off,
                &theme_,
                Some(cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.toggle_mute(cx))),
            )
            .when_some(MICROPHONE.said(cx), |mic, key| mic.aria_keyshortcuts(key))
            .tooltip(tip(view, Device::Microphone, &theme_, cx))
            .aria_toggled((!mic_off).into()),
        )
        .child(
            small(
                (
                    "huddle-camera",
                    design::struck_icon(VIDEO, camera_off, SMALL_GLYPH),
                ),
                say!(camera),
                true,
                camera_off,
                &theme_,
                Some(
                    cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.toggle_camera(cx)),
                ),
            )
            .when_some(CAMERA.said(cx), |camera, key| camera.aria_keyshortcuts(key))
            .tooltip(tip(view, Device::Camera, &theme_, cx))
            .aria_toggled((!camera_off).into()),
        )
        .children(view.screen_hosted.then(|| {
            small(
                ("huddle-share", sharing::mark(view, SMALL_GLYPH)),
                say!(share_screen),
                true,
                sharing::is_on(view),
                &theme_,
                Some(
                    cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.toggle_sharing(cx)),
                ),
            )
            .aria_toggled(sharing::is_on(view).into())
        }))
        .child(small(
            ("huddle-leave", design::icon(LEAVE, SMALL_GLYPH)),
            say!(leave),
            true,
            true,
            &theme_,
            Some(
                cx.listener(|view: &mut Huddle, _: &ClickEvent, window, cx| {
                    leave(view, window, cx)
                }),
            ),
        ));
    keys_stay_in_room(div().id("huddle-float-strip"), cx)
        .absolute()
        .left(design::space::SM)
        .right(design::space::SM)
        .bottom(design::space::SM)
        .h(design::size::CONTROL)
        .occlude()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(div().flex_1().min_w(px(0.)).flex().child(chip))
        .child(controls)
        .child(
            div()
                .flex_1()
                .flex()
                .justify_end()
                .gap(design::space::XS)
                .children(pin_back(view, true, cx, theme)),
        )
}

fn said_over_the_strip(view: &Huddle, cx: &mut Context<Huddle>) -> Option<Div> {
    let network = view.network();
    let no_call = network.is_none() && !view.on_a_call();
    let mut lines: Vec<Stateful<Div>> = Vec::new();
    lines.extend(network.map(|line| call::network(view, line, cx)));
    let troubled = [Device::Camera, Device::Microphone]
        .into_iter()
        .filter_map(|device| Some((device, view.trouble_said(device)?)));
    lines.extend(troubled.map(|said| trouble_line(view, said, cx)));
    lines.extend(no_call.then(|| {
        let line = glass_line("huddle-no-call");
        line.child(design::icon(NOTE, LINE_GLYPH))
            .child(say!(no_call_is_on))
    }));
    lines.extend(view.no_keep_on_top_line.then(|| no_keep_on_top_line(cx)));
    (!lines.is_empty()).then(|| {
        div()
            .absolute()
            .left(design::space::SM)
            .right(design::space::SM)
            .bottom(design::space::SM + design::size::CONTROL + design::space::XS)
            .flex()
            .flex_col()
            .gap(design::space::HAIR)
            .children(lines)
    })
}

const LINE_GLYPH: view::Rems = design::rem(12.);

fn glass_line(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .min_h(px(22.))
        .occlude()
        .px(design::space::XS)
        .flex()
        .items_center()
        .gap(design::space::XS)
        .bg(glass())
        .text_color(white())
        .text_type(design::text::SECONDARY)
}

fn trouble_line(
    view: &Huddle,
    (device, state): (Device, &MediaState),
    cx: &mut Context<Huddle>,
) -> Stateful<Div> {
    let is_tried = view.is_tried_again(device);
    let press = cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| view.retry(device, cx));
    let (title, _) = words::trouble(device, state);
    let (line, again, off) = match device {
        Device::Camera => (
            "huddle-camera-trouble",
            "huddle-camera-retry",
            "huddle-camera-off",
        ),
        Device::Microphone => (
            "huddle-microphone-trouble",
            "huddle-microphone-retry",
            "huddle-microphone-off",
        ),
    };
    keys_stay_in_room(glass_line(line), cx)
        .child(design::icon(
            trouble_glyph(device, &state.status),
            LINE_GLYPH,
        ))
        .child(look::why(view, device, title).flex_1().min_w(px(0.)))
        .child(
            div()
                .id(again)
                .flex_none()
                .h(px(22.))
                .px(design::space::XS)
                .flex()
                .items_center()
                .font_weight(FontWeight::MEDIUM)
                .role(Role::Button)
                .aria_label(words::try_again(device))
                .aria_busy(is_tried)
                .aria_disabled(is_tried)
                .when(!is_tried, |again| again.focusable().on_click(press))
                .child(say!(try_again)),
        )
        .child(line_close(off, words::keep_off(device)).on_click(keeps_off(device, cx)))
}

/// The close at the end of a line over the strip.
fn line_close(id: &'static str, name: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(22.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .role(Role::Button)
        .aria_label(name)
        .focusable()
        .child(design::icon(CLOSE, LINE_GLYPH))
}

/// Try again, quiet: `device` opened again, the lists read again.
fn retry(
    view: &Huddle,
    device: Device,
    cx: &mut Context<Huddle>,
    theme: &Theme,
) -> impl IntoElement {
    let id = look::retry_id(device);
    let try_again =
        cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| view.retry(device, cx));
    design::button(id, say!(try_again), &design::POINTER, theme, try_again)
        .named(words::try_again(device))
        .busy(view.is_tried_again(device))
        .result(say!(try_again), view.answers.of(id, cx))
        .kind(design::Kind::Quiet)
}

/// What the float says once where the host keeps no window on top
/// (Wayland), over the strip, until closed or the next press.
fn no_keep_on_top_line(cx: &mut Context<Huddle>) -> Stateful<Div> {
    keys_stay_in_room(glass_line("huddle-no-keep-on-top-line"), cx)
        .child(design::icon(PIN_OFF, LINE_GLYPH))
        .child(
            div()
                .id("huddle-no-keep-on-top")
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .child(say!(wayland_no_keep_on_top)),
        )
        .child(
            line_close("huddle-no-keep-on-top-close", say!(close)).on_click(cx.listener(
                |view: &mut Huddle, _: &ClickEvent, _, cx| {
                    view.no_keep_on_top_line = false;
                    cx.notify();
                },
            )),
        )
}

fn tip(
    view: &Huddle,
    device: Device,
    theme: &Theme,
    cx: &App,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static + use<> {
    let named = match device {
        Device::Microphone => MICROPHONE.tip(say!(microphone), cx),
        Device::Camera => CAMERA.tip(say!(camera), cx),
    };
    let is_silent = device == Device::Microphone && view.is_drawn_muted();
    let talks = TALK.said(cx).filter(|_| is_silent);
    let said = match talks {
        Some(key) => format!("{named} \u{b7} {}", say!(hold_key_to_talk, key)),
        None => named,
    };
    design::tip(said, *theme)
}

/// A device's split control in the room's bar: its toggle, and the caret
/// that opens its menu upward (the microphone's lists the speakers too).
/// The toggle is danger-filled while off or in trouble, the trouble told to
/// assistive technology.
fn split(view: &Huddle, device: Device, cx: &mut Context<Huddle>, theme: &Theme) -> view::Sensor {
    let theme = *theme;
    let off = view.is_off(device);
    let (id, name, shortcut, which, caret_id, caret_name) = match device {
        Device::Microphone => (
            "huddle-mic",
            say!(microphone),
            MICROPHONE,
            Which::Sound,
            "huddle-mic-menu",
            say!(choose_microphone_and_speaker),
        ),
        Device::Camera => (
            "huddle-camera",
            say!(camera),
            CAMERA,
            Which::Kind(Kind::Camera),
            "huddle-camera-menu",
            say!(choose_camera),
        ),
    };
    let glyph = match device {
        Device::Microphone => MIC,
        Device::Camera => VIDEO,
    };
    let trouble = view.trouble_said(device);
    let trouble = trouble.map(|state| match view.is_tried_again(device) {
        true => say!(trying_again),
        false => words::trouble(device, state).0,
    });
    let expanded = view.menu.is_some_and(|menu| menu.which == which);
    let drawn = div()
        .w(CARET_WIDTH)
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .border_l_1()
        .border_color(theme.border_strong)
        .text_color(theme.muted)
        .group_hover(caret_id, move |style| style.bg(theme.surface))
        .child(design::icon(CARET, design::rem(12.)));
    let caret = div()
        .id(caret_id)
        .group(caret_id)
        .absolute()
        .top_0()
        .bottom_0()
        .right_0()
        .w(design::POINTER.hit)
        .flex()
        .justify_end()
        .role(Role::Button)
        .aria_label(caret_name)
        .aria_has_popup(MENU_POPUP)
        .aria_expanded(expanded)
        .focusable()
        .on_click(
            cx.listener(move |view: &mut Huddle, _: &ClickEvent, window, cx| {
                open(view, which, caret_id, window, cx)
            }),
        )
        .child(drawn);
    let split = div()
        .relative()
        .pr(CARET_WIDTH)
        .flex()
        .flex_none()
        .h(px(32.))
        .border_1()
        .border_color(theme.border_strong)
        .child(
            div()
                .id(id)
                .w(px(36.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .map(|main| match off {
                    true => main.bg(theme.danger).text_color(theme.ink_on(theme.danger)),
                    false => main
                        .text_color(theme.foreground)
                        .hover(move |style| style.bg(theme.surface)),
                })
                .role(Role::Button)
                .aria_label(name)
                .when_some(trouble, |main, trouble| main.aria_description(trouble))
                .when_some(shortcut.said(cx), |main, key| main.aria_keyshortcuts(key))
                .tooltip(tip(view, device, &theme, cx))
                .aria_toggled((!off).into())
                .focusable()
                .on_click(cx.listener(
                    move |view: &mut Huddle, _: &ClickEvent, _, cx| match device {
                        Device::Microphone => view.toggle_mute(cx),
                        Device::Camera => view.toggle_camera(cx),
                    },
                ))
                .motion(design::eases(design::CHANGE))
                .child(design::struck_icon(glyph, off, design::rem(16.))),
        )
        .child(caret);
    anchor(caret_id, split, cx)
}

// ---------- the device menu ----------

/// A line of an open menu: a group's heading (the room's sound menu has
/// two), or row `index` of its devices. Every line is a row tall, so the
/// menu is one uniform list.
#[derive(Clone, Copy)]
enum Line {
    Head(Kind),
    Row(usize),
}

/// The lines of the menu of `which` over its `rows`: the sound menu heads
/// each kind's rows.
fn lines(which: Which, rows: &[Row]) -> Vec<Line> {
    let mut lines = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        if which == Which::Sound && (index == 0 || rows[index - 1].kind != row.kind) {
            lines.push(Line::Head(row.kind));
        }
        lines.push(Line::Row(index));
    }
    lines
}

/// Row `index` of the menu of `which` scrolled into its list.
fn reveal(view: &Huddle, which: Which, index: usize, strategy: ScrollStrategy) {
    let lines = lines(which, &view.rows(which));
    let line = lines
        .iter()
        .position(|line| matches!(line, Line::Row(at) if *at == index));
    if let Some(line) = line {
        view.desk.menu_scroll.scroll_to_item(line, strategy);
    }
}

/// The arrows on row `index` of the open menu: it is active, and scrolled
/// to before the frame that claims it.
fn step(view: &mut Huddle, index: usize, cx: &mut Context<Huddle>) {
    let Some(menu) = &mut view.menu else {
        return;
    };
    menu.cursor = index;
    let which = menu.which;
    reveal(view, which, index, ScrollStrategy::Nearest);
    cx.notify();
}

/// A group's heading in the sound menu.
fn heading(kind: Kind, theme: &Theme) -> Div {
    div()
        .h(design::size::ROW)
        .flex_none()
        .px(design::space::SM)
        .flex()
        .items_center()
        .text_type(design::text::SECONDARY)
        .text_color(theme.muted)
        .child(words::kind(kind))
}

/// The open device menu: one Tab stop whose ↑ ↓ walk the rows, Enter or
/// Space picks, Escape closes; under its picker on the check, over its
/// caret in the room.
fn menu(view: &Huddle, open: Menu, cx: &mut Context<Huddle>, theme: &Theme) -> AnyElement {
    if open.which == Which::Here {
        let names = names(view, cx, theme);
        return hung(view, open.opener, names, cx);
    }
    let theme = *theme;
    let rows = view.rows(open.which);
    let count = rows.len();
    let active = open.cursor.min(count.saturating_sub(1));
    let lines = lines(open.which, &rows);
    let total = lines.len();
    let pick = cx.processor(|view: &mut Huddle, (index, by): (usize, By), window, cx| {
        closed(view.pick(index, cx), by, view.screen, window)
    });
    let composite = design::composite(MENU, Role::Menu, words::menu(open.which))
        .active(active, count)
        .on_move(cx.processor(|view: &mut Huddle, index: usize, _, cx| step(view, index, cx)))
        .on_hand(cx.processor(|view: &mut Huddle, index: usize, _, cx| {
            if let Some(menu) = &mut view.menu {
                menu.cursor = index;
                cx.notify();
            }
        }))
        .on_press(move |press, window, app| {
            let by = match press.click.is_keyboard() {
                true => By::Key,
                false => By::Hand,
            };
            pick((press.index, by), window, app)
        });
    let items = composite.items();
    let paint = move |range: Range<usize>, _: &mut Window, _: &mut App| {
        range
            .map(|at| match lines[at] {
                // the second group ruled off the first
                Line::Head(kind) => heading(kind, &theme)
                    .when(at > 0, |head| head.border_t_1().border_color(theme.border))
                    .into_any_element(),
                Line::Row(index) => {
                    let click = items.click(index);
                    let row = menu_row(index, &rows[index], index == active, click, &theme);
                    items
                        .placed(index, row, Role::MenuItemRadio)
                        .into_any_element()
                }
            })
            .collect()
    };
    let list = uniform_list("huddle-menu-rows", total, paint)
        .track_scroll(&view.desk.menu_scroll)
        .w_full()
        .h(design::size::ROW * total.min(MENU_LINES) as f32);
    let frame = framed(composite.build(), cx, &theme).child(list);
    hung(view, open.opener, frame, cx)
}

/// The names of everyone here, which take the keys as a menu does, for Escape.
fn names(view: &Huddle, cx: &mut Context<Huddle>, theme: &Theme) -> Stateful<Div> {
    let title = words::everyone(view.people_here());
    let card = div()
        .id(MENU)
        .role(Role::Group)
        .aria_label(title.clone())
        .focusable();
    let names = people::here(view, &design::POINTER, theme)
        .min_h_0()
        .max_h(design::size::ROW * MENU_LINES as f32)
        .overflow_y_scroll();
    let tallest = cx.measure(|size| size.height - px(2. * f(design::space::SM)));
    let head = div()
        .flex_none()
        .px(design::space::MD)
        .py(design::space::XS)
        .text_type(design::text::SECONDARY)
        .text_color(theme.muted)
        .child(title);
    framed(card, cx, theme)
        .max_h(tallest)
        .child(head)
        .child(names)
}

/// What a menu is drawn in. Escape is the menu's: the overlay around it does not close it again.
fn framed(menu: Stateful<Div>, cx: &mut Context<Huddle>, theme: &Theme) -> Stateful<Div> {
    let escape = cx.listener(|view: &mut Huddle, event: &KeyDownEvent, window, cx| {
        if event.keystroke.key == "escape" && !event.keystroke.modifiers.modified() {
            closed(view.close_menu(cx), By::Key, view.screen, window);
        }
    });
    let frame = menu
        .on_key_down(escape)
        .consumes_keys(["escape"])
        .w(px(COLUMN))
        .py(design::space::XXS)
        .flex()
        .flex_col()
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.background)
        .shadow_lg()
        .occlude();
    // the ring would replace the shadow: the frame draws both
    design::focus_shown(frame, theme, |style| style.shadow_lg())
}

fn hung(view: &Huddle, opener: &str, frame: Stateful<Div>, cx: &App) -> AnyElement {
    let (at, side) = place(view, opener, cx);
    anchored()
        .position_mode(AnchoredPositionMode::Window)
        .position(at)
        .anchor(side)
        .snap_to_window_with_margin(Edges::all(design::space::SM))
        .child(frame)
        .into_any_element()
}

/// Where a menu hangs: under its picker's left edge on the check; in the
/// room over its opener's left edge, a little above, or under an opener in
/// the upper half, where there is more room. Before layout told the
/// opener's bounds, the layout's own geometry: under the column's first
/// picker, or over the middle of the bar.
fn place(view: &Huddle, opener: &str, cx: &App) -> (Point<Pixels>, Anchor) {
    let is_high = |bounds: &Bounds<Pixels>| {
        let middle = cx.measure(|size| size.height / 2.);
        (view.screen == Screen::Room) & (bounds.origin.y < middle)
    };
    match (view.screen, view.desk.anchor(opener)) {
        (Screen::Entry | Screen::Check, Some(bounds)) => (bounds.bottom_left(), Anchor::TopLeft),
        (Screen::Room, Some(bounds)) if is_high(&bounds) => (
            Point {
                x: bounds.origin.x,
                y: bounds.bottom_left().y + px(f(design::space::XS)),
            },
            Anchor::TopLeft,
        ),
        (Screen::Room, Some(bounds)) => (
            Point {
                x: bounds.origin.x,
                y: bounds.origin.y - px(f(design::space::XS)),
            },
            Anchor::BottomLeft,
        ),
        (Screen::Entry | Screen::Check, None) => (
            Point {
                x: cx.measure(|size| size.width - px(COLUMN + f(design::space::BLOCK))),
                y: px(f(design::space::BLOCK
                    + FIELD_LABEL
                    + design::space::XXS
                    + design::size::CONTROL)),
            },
            Anchor::TopLeft,
        ),
        (Screen::Room, None) => (
            cx.measure(|size| Point {
                x: size.width / 2.,
                y: size.height - px(f(BAR)),
            }),
            Anchor::BottomLeft,
        ),
    }
}

fn menu_row(
    index: usize,
    row: &Row,
    active: bool,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    theme: &Theme,
) -> Stateful<Div> {
    let theme = *theme;
    let empty = row.is_no_choice();
    div()
        .id(SharedString::from(format!("huddle-menu-{index}")))
        .h(design::size::ROW)
        .flex_none()
        .px(design::space::SM)
        .flex()
        .items_center()
        .gap(design::space::SM)
        .text_type(design::text::SECONDARY)
        .text_color(match row.picked || active {
            true => theme.foreground,
            false => theme.muted,
        })
        .when(active && !empty, |row| row.bg(theme.surface_raised))
        .aria_toggled(row.picked.into())
        .map(|line| match empty {
            true => line.aria_disabled(true),
            false => line.on_click(click),
        })
        .child(match row.picked {
            true => design::icon(CHECK, design::rem(14.))
                .text_color(theme.foreground)
                .into_any_element(),
            false => div().size(px(14.)).flex_none().into_any_element(),
        })
        .map(|line| match row.listing {
            true => {
                let name = row.name.clone();
                let listing = design::reading("listing", name.clone(), &theme);
                line.aria_label(name).child(listing)
            }
            false => line.child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .child(row.name.clone()),
            ),
        })
        .children(row.twin.clone().map(|id| {
            div()
                .flex_none()
                .font_family(design::fonts::FAMILY_MONO)
                .text_type(design::text::SECONDARY)
                .text_color(theme.muted)
                .child(id)
        }))
}

// ---------- a build without camera and microphone ----------

fn unsupported(theme: &Theme) -> Stateful<Div> {
    div()
        .id("huddle-unsupported-screen")
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(design::space::SM)
        .text_center()
        .child(design::icon(VIDEO_OFF, design::rem(20.)).text_color(theme.foreground))
        .child(
            design::empty_state(
                "huddle-unsupported",
                VIDEO_OFF,
                say!(no_camera_or_microphone_in),
                say!(this_copy_of_ducktape_was),
                &design::POINTER,
                theme,
            )
            .items_center()
            .pt_0(),
        )
}
