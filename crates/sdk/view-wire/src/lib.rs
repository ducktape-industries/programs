//! The wire between a host and a view running in wasm.
//!
//! The view ships a WIDGET TREE, not a picture: every tick it returns the
//! [`Node`] its view built, with every value in it (text, colours, sizes),
//! and the host's own toolkit does layout, render, fonts, IME, clipboard and
//! scroll. The view never learns where anything landed, which is the point:
//! there is nothing in it to draw with.
//!
//! A style crosses once. A node names its style by [`StyleId`], an entry of
//! the table its tree crosses with ([`Frame::styles`]): the view's
//! [`Interner`] numbers each distinct style, and the host's [`Styles`] is
//! the table of the tree it holds, which it reads at render.
//!
//! Interaction goes back as MEANING, not input. An element's
//! [`Interactivity`] carries, per listener (`on_click`, `on_mouse_down`,
//! `on_key_down`, ...), the index of the handler the view registered this
//! frame; the host sends [`Event::Click`], [`Event::MouseDown`],
//! [`Event::KeyDown`] and the rest with that index and the view runs its
//! own handler. A text field ([`Node::Field`]) is the host engine's: it
//! sends [`Event::Text`] with the whole text it now holds, and the view
//! asks for an edit with [`WidgetCommand::Replace`], or puts in what somebody
//! else wrote with [`WidgetCommand::TakeIn`]. A rich text's
//! clickable ranges answer with [`Event::Select`] and the index of the
//! range clicked.
//!
//! The types here are the one definition of the format: the view serializes
//! them and the host deserializes the same code, so a field neither side can
//! drop silently. No name crosses: a struct is its fields in order, a
//! variant its index, and a struct that mostly says nothing the fields it
//! sets (`codec/write.rs`). A host that reads a frame from an untrusted
//! module runs [`sanitize`] first.

pub const WIRE_LEVEL: u32 = 143;
pub const SVG_LETTERS_LEVEL: u32 = 143;
pub const SPOTS_LEVEL: u32 = 142;
pub const SHARE_TEXT_LEVEL: u32 = 141;
pub const CARD_LEVEL: u32 = 140;
pub const DONE_LEVEL: u32 = 139;
pub const READ_SELECT_LEVEL: u32 = 138;
pub const AUX_RANGE_LEVEL: u32 = 137;
pub const GUARD_LEVEL: u32 = 136;
pub const PLAYS_LEVEL: u32 = 135;
pub const DEVICE_LEVEL: u32 = 134;
pub const KEEP_DEVICE_LEVEL: u32 = 133;
pub const NETWORK_AWAY_LEVEL: u32 = 132;
pub const MAIL_LEVEL: u32 = 131;
pub const UNSEAL_NOTICE_LEVEL: u32 = 130;
pub const VOICES_LEVEL: u32 = 129;
pub const OVER_ALL_LEVEL: u32 = 128;
pub const ACCOUNT_STEP_LEVEL: u32 = 127;
pub const MENUS_LEVEL: u32 = 126;
pub const NOTICE_TIME_LEVEL: u32 = 125;
pub const UNSEAL_LEVEL: u32 = 124;
pub const MANIFEST_SAYS_LEVEL: u32 = 123;
pub const NETWORK_WORDS_LEVEL: u32 = 122;
pub const FOLLOW_LANE_LEVEL: u32 = 121;
pub const SPOTLIGHT_ASK_LEVEL: u32 = 120;
pub const HELD_LEVEL: u32 = 119;
pub const FILED_LEVEL: u32 = 118;
pub const PULL_DOWN_LEVEL: u32 = 117;
pub const TELLS_LEVEL: u32 = 116;
pub const SLOT_FOUND_LEVEL: u32 = 115;
pub const SAVE_BYTES_LEVEL: u32 = 114;
pub const SHORTCUTS_LEVEL: u32 = 112;
pub const TAB_CLAIM_LEVEL: u32 = 111;
pub const DRAWN_RANGE_LEVEL: u32 = 110;
pub const SPOTLIGHT_LEVEL: u32 = 108;
pub const CODE_BLOCK_LEVEL: u32 = 105;
pub const FOCUS_WITHIN_LEVEL: u32 = 104;
pub const TAKE_IN_LEVEL: u32 = 103;
pub const PICTURE_LEVEL: u32 = 102;
pub const DRAWN_LEVEL: u32 = 100;
pub const SOUND_LEVEL: u32 = 96;
pub const DRAWN_TOKEN_LEVEL: u32 = 96;
pub const BODIES_LEVEL: u32 = 95;
pub const TITLE_ROW_LEVEL: u32 = 94;
pub const VOICE_SPEAKER_LEVEL: u32 = 93;
pub const RECOVERY_SEAL_LEVEL: u32 = 92;
pub const MOTION_LEVEL: u32 = 88;
pub const LOCALE_LEVEL: u32 = 87;
pub const PRESS_CANCEL_LEVEL: u32 = 78;
pub const SCROLL_OVERLAY_LEVEL: u32 = 77;
pub const FRAME_ASK_LEVEL: u32 = 50;
pub const FRAME_STOPPED_LEVEL: u32 = 61;
pub const FOUND_MARK_LEVEL: u32 = 62;
pub const MARKED_TAKEN_LEVEL: u32 = 71;
pub const SVG_PICTURE_LEVEL: u32 = 73;

pub(crate) fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

pub use view_abi as abi;
pub mod manifest;
pub mod menus;
pub mod methods;
pub mod notifier;
#[cfg(feature = "scenario")]
pub mod scenario;

mod sanitization;
pub use sanitization::SanitizeReport;

pub mod text;
pub use text::{
    CHIP, ChangedBy, Edge, EdgeClaim, Edit, KeyClaim, Mark, TakenEdit, TextChange, TextConceal,
    TextHidden, TextMark, TextRange, TextToken, carry_conceal, carry_marks, changed_span, put_in,
    rebase, rebase_taken, validate_conceal, validate_edge_claims, validate_field, validate_marks,
};

mod image;
pub use image::ImageData;

mod aria;
pub mod click;
pub use aria::Aria;
/// The gpui types the wire carries (view-gpui): a host turns them into its own gpui's.
pub use gpui;
/// gpui's own accessibility vocabulary, the one `Aria` and [`Event::A11yAction`] speak.
pub use gpui::accesskit::{Action, ActionData, AriaCurrent, HasPopup, Invalid, Live};
mod element_id;
pub use element_id::{ElementIdAtom, ElementIdWire, MAX_ELEMENT_ID_DEPTH};
mod style;
mod style_sanitize;
pub use style::{FullBleed, GroupRefinement, Interactivity, Pans, ScrollOverlay, TitleRow};
mod styles;
pub use styles::{Interner, Style, StyleId, Styles, entry_fields};
mod motion;
pub use motion::{
    Curve, Enter, Exit, Follows, Light, Motion, Moves, Pose, Press, Repeat, Ripple, Scroll, Timing,
};

mod qr;
pub use qr::{Qr, QrCorrection, QrSize, QrVersion};
mod rich_text;
pub use rich_text::{
    CodeLine, HighlightStyle as RichTextHighlightStyle, Runs as RichTextRuns,
    TextRun as RichTextRun,
};
mod canvas;
pub mod list;
pub use canvas::{
    CanvasCommand, CanvasLineCap, CanvasLineJoin, CanvasSegment, CanvasShape, CanvasStroke,
};
pub use list::{
    ListAlignment, ListCommand, ListKey, ListOffset, ListRequest, ListScroll, ListSizingBehavior,
};
pub use program::abi::locale;
mod widget;
pub use widget::{WidgetCommand, WidgetTarget};
pub mod web;
pub use web::{Found, SocketEvent, WebCommand, WebCommandKind, WebState};
pub mod media;
pub mod track;
pub use media::{
    MediaState, MediaStatus, MicCommand, PlayCommand, Playback, Plays, TAKES, Taken, TrackState,
    VideoFile,
};

pub mod shortcuts;
mod styled_nodes;
pub use styled_nodes::{ContainerNode, TextNode, TextTransform};
mod node;
pub use node::{
    Anchor, AnchoredFitMode, AnchoredPositionMode, HoldAxis, HoldSide, ImageObjectFit, ImageStyle,
    Node, NodeKind, RemoteMedia, ResizeHold, SvgSource, SvgTransformation, safe_asset_path,
};
mod accessibility;
pub use accessibility::{Fault, FaultKind, audit};
mod patch;
pub use patch::{Kept, Patch, RowAt, Rows, diff, diff_keeping, diff_taking};

pub mod interactivity;
pub mod keyboard;
pub mod mouse;
pub use interactivity::{DispatchPhase, HoverListenerMode, Tooltip, TooltipResponse};

mod protocol;
pub use protocol::{
    Autocapitalize, Error, Event, Frame, InputOptions, Request, RichTextHover, TextInput,
    TextInputAction, VirtualKeyboard, code,
};

mod filed;
mod frame_sanitize;
pub mod identity;
pub use filed::Place;
mod held;
pub(crate) use frame_sanitize::finite;
pub use frame_sanitize::{MAX_DEPTH, Refused, sanitize, sanitize_tree};
pub use held::{Held, Moved};

mod codec;
pub(crate) use codec::bounded_vec;
pub(crate) use codec::fell;
pub use codec::{decode, decode_asked, decode_filling, decode_item, encode, try_encode};

#[cfg(test)]
mod tests;

design::sentences!();
