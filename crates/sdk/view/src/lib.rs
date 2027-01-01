//! The view half of the view wire: gpui-shaped contexts and elements lowered
//! to `view_wire::Node`, and the host methods a wasm view asks through.
// Some of it only `testing` calls, which is not in a wasm build: the native one tells what is dead.
#![cfg_attr(target_arch = "wasm32", allow(dead_code, unused_imports))]

#[macro_use(say)]
extern crate design as _;

pub use gpui::prelude::FluentBuilder;
pub use gpui::{AccessibleAction, accesskit};
extern crate self as view;

pub use gpui::{
    Anchor, AnchoredPositionMode, Bounds, BoxShadow, ClickEvent, CursorStyle, Edges, ElementId,
    EventEmitter, FileDropEvent, FollowMode, FontStyle, FontWeight, Global, HighlightStyle,
    HoverListenerMode, Hsla, Image, ImageFormat, KeyDownEvent, KeyUpEvent, Keystroke, Length,
    ListAlignment, ListHorizontalSizingBehavior, ListOffset, ListScrollEvent, ListSizingBehavior,
    Modifiers, ModifiersChangedEvent, MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent,
    MousePressureEvent, MouseUpEvent, ObjectFit, PinchEvent, Pixels, Point, Rems, Resource, Role,
    ScrollEvent, ScrollEvent as ScrollWheelEvent, ScrollStrategy, SharedString, Size,
    StrikethroughStyle, StyleRefinement, Styled, Subscription, TextRun, TextStyle, Toggled,
    UnderlineStyle, hsla, px, relative, rems, rgb,
};
pub use view_derive::IntoElement;
pub use view_wire as wire;
pub use wire::manifest::{Spot, Tint};
pub mod renamed;
mod theme;
pub use theme::Theme;
mod behavior;
mod element;
mod followed;
mod guard;
mod interactivity;
mod kept_rows;
mod list;
pub mod motion;
mod primitives;
mod rich_text;
mod view_element;
pub use behavior::{
    ModalOverlay, ResizeHandle, Sensor, Sheet, WhileDrawn, modal_overlay, resize_handle, sensor,
    sheet, while_drawn,
};
mod embed;
mod media;
mod published;
mod revised;
pub use published::Published;
mod seats;
pub use seats::Seat;
mod spotlight;
mod web;
pub use element::{
    AnyElement, Div, Element, Input, IntoElement, Lowering, ParentElement, RenderOnce, Textarea,
    UniformList, UniformListScrollHandle, div, uniform_list,
};
pub use embed::{ASK_TO_OPEN, Embed, FrameAsked, FrameStopped, Given, embed, frame_is_open};
/// What a field tells a software keyboard, in gpui's words
/// (`Input::autocapitalize`, `Input::input_action`, `Input::virtual_keyboard`).
pub use gpui::{Autocapitalize, TextInputAction, VirtualKeyboard};
pub use gpui::{ScrollDelta, ScrollSource, TouchPhase};
pub use interactivity::{
    BackEvent, FocusHandle, InteractiveElement, Interactivity, Movable, ScrollHandle, Stateful,
    StatefulInteractiveElement,
};
pub use kept_rows::RowsMoved;
pub use list::{List, ListState, list};
mod each;
pub use each::Each;
mod keyed;
pub use keyed::keyed;
pub use media::{
    Camera, Level, MediaState, MediaStatus, MicHandle, Microphone, PlayHandle, Playback, Plays,
    RemoteAudio, RemoteVideo, RoomVoices, Screen, Sound, Taken, TrackState, Video, VideoFile,
    camera, microphone, remote_audio, remote_video, room_voices, screen, sound, video,
};
pub use primitives::{
    Anchored, Canvas, Deferred, ImageSource, ImageStyle, Img, StyledImage, Svg, Transformation,
    anchored, blob_img, canvas, deferred, img, svg,
};
pub use rich_text::{InteractiveText, StyledText};
pub use spotlight::{PlacedRow, spotlight_row};
pub use view_element::{AnyView, ViewElement};
mod measured;
mod memo;
mod once_read;
mod scopes;
mod until_read;
pub use measured::{Fitted, fitted};
pub use memo::{Memo, memo};
pub use until_read::UntilRead;
pub use web::{Artifact, PageSocket, SocketEvent, Web, WebHandle, WebState, artifact, web};

/// Every SDK name a view file writes, in one import:
/// `use view::prelude::*;`. gpui's names (elements, styles,
/// `Render`, `Context`, `Window`), the view's own ([`View`], [`Loadable`],
/// [`Task`], [`Host`], [`Error`](crate::host::Error), `export_view!`), the
/// [`design`](crate::design) program, and the [`methods`](crate::methods)
/// program whole: the method markers (`HostSession`, `Changes`, `Submit`)
/// and the request and reply types beside them. A program's types come
/// from its contract crate; an explicit import of a name wins over this
/// glob (`use forge_contract::Query;`).
pub mod prelude {
    pub use crate::design::TextType;
    pub use crate::host::Error;
    pub use crate::methods::*;
    pub use crate::{
        AnyElement, AnyView, App, Autocapitalize, BackEvent, Bounds, ClickEvent, Context, Element,
        ElementId, Entity, EventEmitter, FileDropEvent, FluentBuilder, FocusHandle, FollowMode,
        Global, Host, HoverListenerMode, Hsla, Image, ImageFormat, Input, InteractiveElement,
        InteractiveText, IntoElement, KeyDownEvent, KeyUpEvent, List, ListAlignment,
        ListHorizontalSizingBehavior, ListOffset, ListScrollEvent, ListSizingBehavior, ListState,
        Loadable, MediaState, MediaStatus, Memo, MicHandle, ModifiersChangedEvent, MouseButton,
        MouseDownEvent, MouseExitEvent, MouseMoveEvent, MousePressureEvent, MouseUpEvent,
        ObjectFit, PageSocket, ParentElement, PinchEvent, Pixels, Playback, Reading, Render,
        RenderOnce, Reread, Role, ScrollEvent, ScrollHandle, ScrollStrategy, ScrollWheelEvent,
        SharedString, Size, SocketEvent, Standing, StatefulInteractiveElement, Styled, StyledImage,
        StyledText, Subscription, Task, TextField, TextInputAction, Textarea, Theme, Tint,
        TrackState, UniformListScrollHandle, VideoFile, View, VirtualKeyboard, WebHandle, WebState,
        Window, Words, anchored, artifact, blob_img, camera, canvas, deferred, design, div, embed,
        export_answers, export_notifier, export_view, fitted, hsla, img, keyed, list, memo,
        microphone, modal_overlay, px, remote_audio, remote_video, rems, resize_handle, rgb,
        room_voices, screen, sensor, sheet, spotlight_row, svg, uniform_list, video, web,
    };
}
mod text;
pub use text::TextField;
pub mod sentence;
mod speech;
#[doc(hidden)]
pub use ::design::sentences as carried_sentences;
pub use ::design::{as_is, say};
pub use sentence::Words;
pub mod accounts;
pub mod acts;
pub mod block_clock;
pub mod borsh_bytes;
pub mod bulk;
pub mod closer;
pub mod create;
pub mod described;
pub mod design;
pub mod faces;
pub mod file_preview;
pub mod find;
pub mod host;
pub mod labels;
pub mod live;
pub mod nobody;
pub use wire::locale;
mod line;
mod menus;
pub use menus::{HelpSection, Menu, MenuRow};
pub mod picture;
pub mod pictures;
pub mod preview;
pub mod ranges;
mod says;
pub mod schema;
mod screens;
pub mod scroll;
mod shortcuts;
pub use shortcuts::Shortcut;
pub mod stamped;
pub mod store;
pub mod talk;
#[cfg(not(target_arch = "wasm32"))]
pub mod testing;
pub mod undrawn;
mod window;

mod root;
mod snapshot;
pub use root::{Loadable, Render, Reread, View};
mod paged;
pub use paged::Paged;
mod asks;
pub use asks::Reading;
mod feed;
pub use feed::AskAgain;
mod standing;
pub use standing::{Standing, Whence};
mod cards;
pub mod unsent;
pub use cards::{Cards, ProgressAsk};
mod card_opens;
pub use card_opens::{CardOpens, Linked};
mod visits;
pub use visits::{Stands, VisitNumber, Visits};
mod whose;
pub use whose::Whose;
pub use wire::methods;
mod said;

mod drawing;

mod context;
pub use context::{
    App, AppContext, AsyncApp, Callback, Context, Entity, EntityMut, Released, WeakEntity,
};
mod executor;
pub use executor::Task;
pub use host::{Ended, Host};
pub use window::{AnimationFrame, AnimationFrameRequest, Window};
mod slots;

mod driver;
pub(crate) use driver::Driver;
mod answers;
#[doc(hidden)]
pub use answers::Answering;
pub use answers::{Answers, Asked};
mod notifier;
pub use notifier::Notifier;
pub(crate) use notifier::NotifierDriver;

use crate::methods::Capability;

const MANIFEST_HEADER: &str = "ducktape.view.manifest\n";

/// What a manifest says, field by field: a view's from its [`View`] impl, a
/// notifier's from its [`Notifier`] impl (no description, no icon, no
/// tint, a min width of 1 and no window width: it draws nothing). One
/// writer for both, so both read the same.
#[doc(hidden)]
pub struct Manifested {
    pub name: &'static str,
    pub description: &'static str,
    pub capabilities: &'static [crate::methods::Capability],
    /// Whether the kit asks the network for its lines, which takes `store` and `program` beside what the view declares.
    pub asks_its_network: bool,
    pub min_width: Rems,
    pub icon: &'static str,
    pub tint: Tint,
    pub width: Option<Rems>,
    pub group: &'static str,
    pub opens: &'static [&'static str],
    pub height: Option<Rems>,
    pub order: Option<u32>,
    pub creates: &'static [&'static str],
    pub takes: &'static [&'static str],
    pub doorless: bool,
    pub places: &'static [Place],
    pub shortcuts: &'static [Shortcut],
    pub starts: &'static str,
    pub notices: &'static str,
    pub shared_lanes: &'static [&'static str],
    pub menus: &'static [MenuRow],
    pub menu_cards: &'static [&'static str],
    pub help: &'static [HelpSection],
    pub over_all: &'static str,
    pub spots: &'static [(Spot, &'static str)],
    /// The view's pack, whose `manifest` says each text above that a reader is shown. A notifier has none here: its name
    /// stands on what everyone reads alike.
    pub pack: Option<&'static sentence::Pack>,
}

/// A place inside a view the app offers by itself: the route the shell hands as `host.route` when it
/// is picked, an icon as [`View::ICON`] names one, and its label, which the app's search finds it by. A
/// phone's dock offers each of the sidebar's as a cell. A row in one of the app's menus is a [`MenuRow`]
/// instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub route: &'static str,
    pub icon: &'static str,
    pub name: &'static str,
}

const fn names(capabilities: &[Capability], named: Capability) -> bool {
    let mut i = 0;
    while i < capabilities.len() {
        if capabilities[i] as u8 == named as u8 {
            return true;
        }
        i += 1;
    }
    false
}

impl Manifested {
    pub const fn of_view<V: View>() -> Self {
        Self {
            name: V::NAME,
            description: V::DESCRIPTION,
            capabilities: V::CAPABILITIES,
            asks_its_network: V::PACK.is_some() && !names(V::CAPABILITIES, Capability::Spotlight),
            min_width: V::MIN_WINDOW_WIDTH,
            icon: V::ICON,
            tint: V::TINT,
            width: V::WINDOW_WIDTH,
            group: V::GROUP,
            opens: V::OPENS,
            height: V::WINDOW_HEIGHT,
            order: V::ORDER,
            creates: V::CREATES,
            takes: V::TAKES,
            doorless: V::DOORLESS,
            places: V::PLACES,
            shortcuts: V::SHORTCUTS,
            starts: V::STARTS,
            notices: V::NOTICES,
            shared_lanes: V::SHARED_LANES,
            menus: V::MENUS,
            menu_cards: V::MENU_CARDS,
            help: V::HELP,
            over_all: V::OVER_ALL,
            spots: V::SPOTS,
            pack: V::PACK,
        }
    }

    pub const fn of_notifier<N: Notifier>() -> Self {
        Self {
            name: N::NAME,
            description: "",
            capabilities: N::CAPABILITIES,
            asks_its_network: N::PACK.is_some(),
            min_width: crate::design::rem(1.),
            icon: "",
            tint: Tint::None,
            width: None,
            group: "",
            opens: &[],
            height: None,
            order: None,
            creates: &[],
            takes: &[],
            doorless: false,
            places: &[],
            shortcuts: &[],
            starts: "",
            notices: "",
            shared_lanes: &[],
            menus: &[],
            menu_cards: &[],
            help: &[],
            over_all: "",
            spots: &[],
            pack: None,
        }
    }

    /// What the kit asks by for itself, where the view does not declare it.
    const fn beside(&self, i: usize) -> Option<Capability> {
        let asked_by = [Capability::Store, Capability::Program][i];
        match self.asks_its_network && !names(self.capabilities, asked_by) {
            true => Some(asked_by),
            false => None,
        }
    }

    pub(crate) fn declares(self) -> impl Iterator<Item = Capability> {
        let beside = [self.beside(0), self.beside(1)];
        self.capabilities
            .iter()
            .copied()
            .chain(beside.into_iter().flatten())
    }

    const fn names_a_capability_twice(&self) -> bool {
        let mut i = 0;
        while i < self.capabilities.len() {
            let mut later = i + 1;
            while later < self.capabilities.len() {
                if self.capabilities[i] as u8 == self.capabilities[later] as u8 {
                    return true;
                }
                later += 1;
            }
            i += 1;
        }
        false
    }

    /// The length of [`Manifested::bytes`].
    pub const fn encoded_len(&self) -> usize {
        let mut len = MANIFEST_HEADER.len()
            + self.name.len()
            + 1
            + self.description.len()
            + 1
            + 1
            + digits(px_at_root(self.min_width))
            + 1
            + digits(wire::WIRE_LEVEL);
        let mut i = 0;
        while i < self.capabilities.len() {
            len += self.capabilities[i].as_str().len() + 1;
            i += 1;
        }
        let mut i = 0;
        while i < 2 {
            if let Some(capability) = self.beside(i) {
                len += capability.as_str().len() + 1;
            }
            i += 1;
        }
        len += 1;
        len += 1 + self.icon.len() + 1 + self.tint.as_str().len() + 1;
        if let Some(width) = self.width {
            len += digits(px_at_root(width));
        }
        len += 2;
        len += digits(crate::design::ROOT as u32) + 1 + self.group.len() + 1;
        let mut i = 0;
        while i < self.opens.len() {
            len += self.opens[i].len() + 1;
            i += 1;
        }
        len += 1;
        if let Some(height) = self.height {
            len += digits(px_at_root(height));
        }
        len += 1;
        if let Some(order) = self.order {
            len += digits(order);
        }
        len += 2;
        let mut i = 0;
        while i < self.creates.len() {
            len += self.creates[i].len() + 1;
            i += 1;
        }
        len += 1;
        let mut i = 0;
        while i < self.takes.len() {
            len += self.takes[i].len() + 1;
            i += 1;
        }
        len += 1;
        len += 1 + self.doorless as usize + 1;
        let mut i = 0;
        while i < self.places.len() {
            let place = &self.places[i];
            len += place.route.len() + 1 + place.icon.len() + 1 + place.name.len() + 1;
            i += 1;
        }
        len += 1;
        let line = line::Line { out: None, at: len };
        len = line.shortcuts(self.shortcuts) + 1 + self.starts.len() + 1 + self.notices.len() + 1;
        let mut i = 0;
        while i < self.shared_lanes.len() {
            len += self.shared_lanes[i].len() + 1;
            i += 1;
        }
        len += 1;
        let line = line::Line { out: None, at: len };
        len = line.says(self) + 1;
        let line = line::Line { out: None, at: len };
        len = line.menus(self.menus, self.menu_cards) + 1;
        let line = line::Line { out: None, at: len };
        len = line.help(self.help) + 1 + self.over_all.len() + 1;
        let mut i = 0;
        while i < self.spots.len() {
            let (at, route) = self.spots[i];
            len += at.word().len() + 1 + route.len() + 1;
            i += 1;
        }
        len + 1
    }

    pub const fn bytes<const N: usize>(&self) -> [u8; N] {
        let min_width = px_at_root(self.min_width);
        assert!(
            min_width >= 1,
            "MIN_WINDOW_WIDTH is at least 1 px at the root"
        );
        assert!(
            !matches!(self.width, Some(width) if px_at_root(width) < min_width),
            "WINDOW_WIDTH is at least MIN_WINDOW_WIDTH"
        );
        assert!(
            !matches!(self.height, Some(height) if px_at_root(height) < 1),
            "WINDOW_HEIGHT is at least 1 px at the root"
        );
        assert!(
            wire::manifest::is_icon(self.icon),
            "ICON is empty or the path of an asset the app bundles (icons/hammer.svg)"
        );
        assert!(
            !self.names_a_capability_twice(),
            "CAPABILITIES names each capability once"
        );
        assert!(
            !names(self.capabilities, Capability::Spotlight)
                || (self.capabilities.len() == 1 && self.doorless),
            "a view with Capability::Spotlight declares nothing beside it and is DOORLESS: what it sees there goes nowhere else"
        );
        let mut out = [0u8; N];
        let mut at = put(&mut out, 0, MANIFEST_HEADER.as_bytes());
        at = put(&mut out, at, self.name.as_bytes());
        at = put(&mut out, at, b"\n");
        at = put(&mut out, at, self.description.as_bytes());
        at = put(&mut out, at, b"\n");
        let mut i = 0;
        while i < self.capabilities.len() {
            at = put(&mut out, at, self.capabilities[i].as_str().as_bytes());
            at = put(&mut out, at, b",");
            i += 1;
        }
        let mut i = 0;
        while i < 2 {
            if let Some(capability) = self.beside(i) {
                at = put(&mut out, at, capability.as_str().as_bytes());
                at = put(&mut out, at, b",");
            }
            i += 1;
        }
        at = put(&mut out, at, b"\n");
        at = put_number(&mut out, at, min_width);
        at = put(&mut out, at, b"\n");
        at = put_number(&mut out, at, wire::WIRE_LEVEL);
        at = put(&mut out, at, b"\n");
        at = put(&mut out, at, b"\n");
        at = put(&mut out, at, self.icon.as_bytes());
        at = put(&mut out, at, b"\n");
        at = put(&mut out, at, self.tint.as_str().as_bytes());
        at = put(&mut out, at, b"\n");
        if let Some(width) = self.width {
            at = put_number(&mut out, at, px_at_root(width));
        }
        at = put(&mut out, at, b"\n\n");
        at = put_number(&mut out, at, crate::design::ROOT as u32);
        assert!(
            wire::manifest::is_group(self.group),
            "GROUP is one line of text (Monitor), or empty for none"
        );
        at = put(&mut out, at, b"\n");
        at = put(&mut out, at, self.group.as_bytes());
        at = put(&mut out, at, b"\n");
        let mut i = 0;
        while i < self.opens.len() {
            assert!(
                wire::manifest::is_extension(self.opens[i]),
                "OPENS lists file extensions in lowercase letters and digits (grida)"
            );
            at = put(&mut out, at, self.opens[i].as_bytes());
            at = put(&mut out, at, b",");
            i += 1;
        }
        at = put(&mut out, at, b"\n");
        if let Some(height) = self.height {
            at = put_number(&mut out, at, px_at_root(height));
        }
        at = put(&mut out, at, b"\n");
        if let Some(order) = self.order {
            assert!(order >= 1, "ORDER is at least 1");
            at = put_number(&mut out, at, order);
        }
        at = put(&mut out, at, b"\n\n");
        let mut i = 0;
        while i < self.creates.len() {
            assert!(
                wire::manifest::is_creates_label(self.creates[i]),
                "CREATES lists labels of one line with no comma (Chat)"
            );
            at = put(&mut out, at, self.creates[i].as_bytes());
            at = put(&mut out, at, b",");
            i += 1;
        }
        at = put(&mut out, at, b"\n");
        let mut i = 0;
        while i < self.takes.len() {
            assert!(
                wire::manifest::is_taken_type(self.takes[i]),
                "TAKES lists resource types as program/kind, with no comma or space (chat/room)"
            );
            at = put(&mut out, at, self.takes[i].as_bytes());
            at = put(&mut out, at, b",");
            i += 1;
        }
        at = put(&mut out, at, b"\n");
        at = put(&mut out, at, b"\n");
        if self.doorless {
            at = put(&mut out, at, b"1");
        }
        at = put(&mut out, at, b"\n");
        let mut i = 0;
        while i < self.places.len() {
            let place = &self.places[i];
            assert!(
                wire::manifest::is_place(place.route, place.icon, place.name),
                "PLACES names each a route and an icon with no space or comma, and a label of one line with no comma (desk, icons/house.svg, Desk)"
            );
            at = put(&mut out, at, place.route.as_bytes());
            at = put(&mut out, at, b" ");
            at = put(&mut out, at, place.icon.as_bytes());
            at = put(&mut out, at, b" ");
            at = put(&mut out, at, place.name.as_bytes());
            at = put(&mut out, at, b",");
            i += 1;
        }
        at = put(&mut out, at, b"\n");
        let line = line::Line {
            out: Some(&mut out),
            at,
        };
        at = line.shortcuts(self.shortcuts);
        at = put(&mut out, at, b"\n");
        assert!(
            self.starts.is_empty() || wire::manifest::is_start(self.starts),
            "STARTS is a link path of one line with no space or comma (@owner/name)"
        );
        at = put(&mut out, at, self.starts.as_bytes());
        at = put(&mut out, at, b"\n");
        assert!(
            self.notices.is_empty() || wire::manifest::is_start(self.notices),
            "NOTICES is a link path of one line with no space or comma (@owner/name)"
        );
        at = put(&mut out, at, self.notices.as_bytes());
        at = put(&mut out, at, b"\n");
        let mut i = 0;
        while i < self.shared_lanes.len() {
            assert!(
                wire::manifest::is_shared_lane(self.shared_lanes[i]),
                "SHARED_LANES lists names of halo lanes, of one line with no comma and no slash (feed)"
            );
            at = put(&mut out, at, self.shared_lanes[i].as_bytes());
            at = put(&mut out, at, b",");
            i += 1;
        }
        at = put(&mut out, at, b"\n");
        let line = line::Line {
            out: Some(&mut out),
            at,
        };
        at = line.says(self);
        at = put(&mut out, at, b"\n");
        let line = line::Line {
            out: Some(&mut out),
            at,
        };
        at = line.menus(self.menus, self.menu_cards);
        at = put(&mut out, at, b"\n");
        let line = line::Line {
            out: Some(&mut out),
            at,
        };
        at = line.help(self.help);
        at = put(&mut out, at, b"\n");
        assert!(
            self.over_all.is_empty() || wire::manifest::is_start(self.over_all),
            "OVER_ALL is a link path of one line with no space or comma (@owner/name)"
        );
        at = put(&mut out, at, self.over_all.as_bytes());
        at = put(&mut out, at, b"\n");
        let mut i = 0;
        while i < self.spots.len() {
            let (spot, route) = self.spots[i];
            assert!(
                wire::manifest::is_route(route),
                "SPOTS names each a route of this view's own with no space or comma (new-tab)"
            );
            at = put(&mut out, at, spot.word().as_bytes());
            at = put(&mut out, at, b" ");
            at = put(&mut out, at, route.as_bytes());
            at = put(&mut out, at, b",");
            i += 1;
        }
        at = put(&mut out, at, b"\n");
        assert!(at == N);
        out
    }
}

/// The length of [`manifest_bytes`] for the same view.
pub const fn manifest_len<V: View>() -> usize {
    Manifested::of_view::<V>().encoded_len()
}

const _: () = assert!(wire::manifest::LINES.len() == 31);

pub const fn manifest_bytes<V: View, const N: usize>() -> [u8; N] {
    Manifested::of_view::<V>().bytes()
}

const fn put(out: &mut [u8], at: usize, bytes: &[u8]) -> usize {
    let mut i = 0;
    while i < bytes.len() {
        out[at + i] = bytes[i];
        i += 1;
    }
    at + bytes.len()
}

const fn px_at_root(size: Rems) -> u32 {
    let px = size.0 * crate::design::ROOT as f32;
    let whole = (px + 0.5) as u32;
    let off_whole_px = (px - whole as f32).abs();
    assert!(
        off_whole_px < 0.01,
        "a window size is a whole number of px at the root (design::rem(300.), not Rems(18.7))"
    );
    whole
}

const fn digits(number: u32) -> usize {
    match number.checked_ilog10() {
        Some(log) => log as usize + 1,
        None => 1,
    }
}

const fn put_number(out: &mut [u8], at: usize, mut number: u32) -> usize {
    let end = at + digits(number);
    let mut i = end;
    while i > at {
        i -= 1;
        out[i] = b'0' + (number % 10) as u8;
        number /= 10;
    }
    end
}

/// The manifest section and the wasm32 exports ([`wire::abi`]) for a view,
/// from what its [`View`] impl says: `export_view!(Chat);`.
#[macro_export]
macro_rules! export_view {
    ($app:ty) => {
        $crate::export_view!($app, |_| {});
    };
    ($app:ty, $dress:expr) => {
        #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
        const DRESS: fn(&mut $app) = $dress;

        const _: () = assert!(
            option_env!("SENTENCES").is_none() || <$app as $crate::View>::PACK.is_some(),
            "a view whose crate has a pack says PACK = Some(&crate::sentences::PACK)"
        );

        const MANIFEST_LEN: usize = $crate::manifest_len::<$app>();

        #[cfg_attr(
            target_arch = "wasm32",
            unsafe(link_section = "ducktape.view.manifest")
        )]
        #[used]
        static MANIFEST_SECTION: [u8; MANIFEST_LEN] =
            $crate::manifest_bytes::<$app, MANIFEST_LEN>();

        #[cfg(target_arch = "wasm32")]
        mod wasm_exports {
            use super::*;

            #[unsafe(export_name = "alloc")]
            extern "C" fn alloc(len: u32) -> u32 {
                $crate::exports::alloc(len)
            }

            #[unsafe(export_name = "init")]
            extern "C" fn init() {
                $crate::exports::init::<$app>(DRESS)
            }

            #[unsafe(export_name = "tick")]
            extern "C" fn tick(ptr: u32, len: u32) -> u64 {
                $crate::exports::tick::<$app>(ptr, len)
            }

            #[unsafe(export_name = "snapshot")]
            extern "C" fn snapshot() -> u64 {
                $crate::exports::snapshot::<$app>()
            }

            #[unsafe(export_name = "restore")]
            extern "C" fn restore(ptr: u32, len: u32) -> u64 {
                $crate::exports::restore::<$app>(ptr, len, DRESS)
            }
        }
    };
}

/// The view's half of [`wire::abi`]: what `export_view!` builds the five
/// exports from. A program runs one app, so its driver lives here.
#[cfg(target_arch = "wasm32")]
#[doc(hidden)]
pub mod exports {
    use std::any::Any;
    use std::cell::RefCell;

    use crate::{Driver, Notifier, NotifierDriver, View, wire};

    #[link(wasm_import_module = "ducktape_view")]
    unsafe extern "C" {
        fn panicked(ptr: u32, len: u32);
    }

    thread_local! {
        static ANSWER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        static DRIVER: RefCell<Option<Box<dyn Any>>> = const { RefCell::new(None) };
        static NOTIFIER: RefCell<Option<Box<dyn Any>>> = const { RefCell::new(None) };
    }

    pub fn notifier_init<N: Notifier>() {
        install_panic_hook();
        NOTIFIER.set(Some(Box::new(NotifierDriver::<N>::new())));
    }

    pub fn notifier_tick<N: Notifier>(ptr: u32, len: u32) -> u64 {
        let answers: Vec<wire::notifier::Answer> =
            wire::decode(&take(ptr, len)).expect("invalid host answers");
        let turn = NOTIFIER.with_borrow_mut(|driver| {
            driver
                .as_mut()
                .and_then(|driver| driver.downcast_mut::<NotifierDriver<N>>())
                .expect("init first")
                .tick(answers)
        });
        answer(wire::encode(&turn))
    }

    fn driver<A: View, R>(run: impl FnOnce(&mut Driver<A>) -> R) -> R {
        DRIVER.with_borrow_mut(|driver| {
            run(driver
                .as_mut()
                .and_then(|driver| driver.downcast_mut())
                .expect("init or restore first"))
        })
    }

    pub fn init<A: View>(dress: fn(&mut A)) {
        install_panic_hook();
        let driver = Driver::<A>::dressed_in(crate::App::for_driver(), None, dress);
        DRIVER.set(Some(Box::new(driver)));
    }

    pub fn tick<A: View>(ptr: u32, len: u32) -> u64 {
        let events: Vec<wire::Event> =
            wire::decode(&take(ptr, len)).expect("invalid host event frame");
        answer(driver::<A, _>(|driver| {
            driver.tick_with(events, wire::encode)
        }))
    }

    pub fn snapshot<A: View>() -> u64 {
        answer(wire::abi::encode_result(driver::<A, _>(|driver| {
            driver.snapshot()
        })))
    }

    /// A refused state leaves the driver that was there in place.
    pub fn restore<A: View>(ptr: u32, len: u32, dress: fn(&mut A)) -> u64 {
        install_panic_hook();
        let state = take(ptr, len);
        let restored = Driver::<A>::from_snapshot_dressed(crate::App::for_driver(), &state, dress)
            .map(|driver| {
                DRIVER.set(Some(Box::new(driver)));
                Vec::new()
            });
        answer(wire::abi::encode_result(restored))
    }

    /// A buffer the host fills and the next export [`take`]s. `0` for none.
    pub fn alloc(len: u32) -> u32 {
        if len == 0 {
            return 0;
        }
        Box::into_raw(vec![0u8; len as usize].into_boxed_slice()) as *mut u8 as u32
    }

    fn take(ptr: u32, len: u32) -> Vec<u8> {
        if len == 0 {
            return Vec::new();
        }
        let bytes = std::ptr::slice_from_raw_parts_mut(ptr as *mut u8, len as usize);
        unsafe { Box::from_raw(bytes) }.into_vec()
    }

    fn answer(bytes: Vec<u8>) -> u64 {
        ANSWER.with_borrow_mut(|answer| {
            *answer = bytes;
            wire::abi::pack(answer.as_ptr() as u32, answer.len() as u32)
        })
    }

    fn install_panic_hook() {
        std::panic::set_hook(Box::new(|info| {
            let payload = info.payload();
            let message = payload
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| payload.downcast_ref::<String>().map(|text| text.as_str()))
                .unwrap_or("panicked");
            let at = info
                .location()
                .map(|location| format!("{}:{}", location.file(), location.line()))
                .unwrap_or_else(|| "unknown".into());
            let line = format!("{message} at {at}");
            unsafe { panicked(line.as_ptr() as u32, line.len() as u32) };
        }));
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod stale_routes_tests;

#[cfg(test)]
mod row_identity_tests;

#[cfg(test)]
mod appends_tests;

sentences!();
