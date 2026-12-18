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
//! asks for an edit with [`WidgetCommand::Replace`]. A rich text's
//! clickable ranges answer with [`Event::Select`] and the index of the
//! range clicked.
//!
//! The types here are the one definition of the format: the view serializes
//! them and the host deserializes the same code, so a field neither side can
//! drop silently. No name crosses: a struct is its fields in order, a
//! variant its index, and a struct that mostly says nothing the fields it
//! sets (`codec/write.rs`). A host that reads a frame from an untrusted
//! module runs [`sanitize`] first.

/// The wire this build speaks, computed by `build.rs` from the committed
/// golden files: the bytes of what the fixtures sample (`frame.bin`,
/// `methods.bin`) and the shape of every type that crosses (`schema.txt`:
/// each field and variant the tree reaches, each method's kind, target,
/// request and reply). No one bumps it by hand: a shape change fails the
/// golden until it is regenerated, and regenerating moves it. A value's
/// grammar (a colour in a text run, a length in a style entry) and a
/// method's encode function count only as far as the fixtures' bytes sample
/// them. A view's manifest carries the
/// id it was built with, and a host refuses any other.
pub const WIRE_ID: &str = include!(concat!(env!("OUT_DIR"), "/wire_id.rs"));

// The wire level this build speaks: 1 since J-085, when every reader
// learned to step over what a later build appends (`codec.rs`, "Appends"),
// and one more with each append or new method kind after it. A view's manifest carries it
// (line 6); a host reads every level, and sends a view only the events its
// level reads ([`Event::level`]). A view built before J-085 carries a
// [`WIRE_ID`] there, and is level 0. `tests/golden/levels/<level>.bin`
// keeps each level's frame, and every one must still read. Level 2:
// `op.put` takes a blob of any size. Level 3: `file.read`. Level 4:
// `Node::Artifact` and the `artifact` capability; `socket.open`,
// `socket.send`, `host.random` and the manifest's `hosts` line. Level 10:
// `Event::WebSocket` and `WebCommand::SocketAccept`, `SocketSend` and
// `SocketClose`: a view serves a socket the page in its web pane opens.
// Level 13: `Node::Artifact`'s `open`. Level 14: `Frame::animation_frame`,
// `Event::AnimationFrame`, and the `at_micros` of it, `KeyDown`, `KeyUp` and
// `ModifiersChanged`:
// when the host took each, on one monotonic clock. Level 15: `Notification`'s
// `attention` and `answers`, and `notify.answered`. Level 16: the `vault`
// capability and `vault.call`; the `screen` capability and `Node::Screen`.
// Level 17: `clipboard.image`; `Node::Web`'s `on_open`, `Event::WebOpen`
// and the `browse` capability. Level 18: the `recipient` capability, `recipient.list`,
// `recipient.call` and `link.pane`. Level 19: `Place::AddDevice`. Level 20:
// `Node::Screen`'s `audio`, and the manifest's `group` line. Level 23: `link.read`.
// Level 24: the manifest's `opens` line. Level 25: `Event::Theme`'s
// `colours` and `strong`, the reader's look. Level 26: `Event::WebSocket`'s
// `at_micros`, on the same clock. Level 28: `chain.catalog` and `op.catalog_put`.
// Level 29: `Node::Field`'s `conceal`. Level 31: `link.press`. Level 32: `Node::Video`.
// Level 33: the manifest's `height` line. Level 34: the manifest's `order` line.
// Level 35: `op.model_accounts`. Level 36: the one way a node's pan drags.
// Level 37: `op.model_seal` in `op.model_accounts`' place. Level 38: `voice.seal`
// and `voice.accept`, a call's offer and answer sealed. Level 40: `op.allow` and
// `voice.farewell`. Level 41: `VoiceItem::Reconnecting`. Level 42: `voice.output`.
// Level 43: `voice.lend`, `voice.join` and `VoiceItem::Room`. Level 44: `Node::Field`'s
// `language`, `Node::RichText`'s `marks`, `language` and `code_line`, and `code.open` and
// `code.close`. Level 45: `VoiceItem::Room`'s `at_ms` and `VoiceLend`'s `tracks`.
// Level 46: `Node::Embed`, another view drawn in a node's box. Level 47: `ModelTo`'s `node`,
// the node a model account is sealed for. Level 50: `Node::Embed`'s `given` and `on_ask`,
// `Event::FrameAsked`, `host.framed`, `host.frame_ask` and `host.frame_answer`. Level 51:
// `blob.section`, one custom section of a blob, read on the host. Level 52: `store.turn`,
// `notify.sealed`, `notify.opening` and `notify.opened`. Level 53: the manifest's `stills`
// line and `link.shows`. Level 54: `slot.showing`. Level 55: `Node::ResizeHandle`'s `hold`,
// the pane the host sizes while the handle is dragged. Level 56: `slot.endings`, `notify.endings`
// and `notify.ended`, the asked items a notifier tells have ended. Level 57: the manifest's
// `creates` line, `slot.creatables`, `slot.create`, `host.create_asks` and `host.created`.
// Level 58: `host.notice_counts`. Level 59: the manifest's `takes` line.
// Level 60: `Interactivity.focus_within`, a node's look while focus is inside it.
// Level 61: `text.measure`, `Node::Embed`'s `on_stopped` and `Event::FrameStopped`.
// Level 62: `Mark::Found`, a find's matches drawn over a field.
// Level 63: `Node::Embed`'s and `Framed`'s `flows`, a frame that flows in its embedder's page.
// Level 64: `op.submit` of `Approve { n }` to the program the `approvals` role binds asks the person's
// yes as for the op request `n` sends, so a view offers a link's actions only from this level.
// Level 65: `slot.unread`, the items the notification centre holds unread notices about.
// Level 66: `op.held`, the writes the host holds until a block carries them.
// Level 68: `host.quickchat_agents` and `host.choose_quickchat_agent`, the app's quickchat agent.
// Level 69: `host.shows` and a `resource` on `SlotShowing` (with `was`), `SlotPane`,
// `SlotUnreadItem`, `SlotItem` and `NoticeOfChange`, which no host carried.
// Level 70: level 69's additions withdrawn.
// Level 71: a taken conversation's route handed as `manifest::Taken::marked_route`, its kind first.
// Level 72: level 68's quickchat agents withdrawn: quickchat-view reads harness `Askable`.
// Level 73: `Node::Image` draws an SVG's bytes or blobs as a picture, in its own colours.
// Level 74: `Node::Embed`'s `fits` and `host.framing`, whose `Framing` says how the embed lays
// its frame out (`FrameLayout`), beside `host.framed`.
// Level 82: `ModelTo`'s `program`, the program on the node a model account is sealed for.
// Level 83: `Node::Embed`'s `body`, a frame that is its embedder's own screen, not a link preview.
// Level 84: `host.navigate` and `host.return`, a view's part in its window's history.
// Level 85: `store.personal` and `store.scan`, a view's preferences in its account's personal folder;
// `slot.trails`, what each item a pane shows sits within, drawn before its title.
// Level 86: level 85's `store.personal` and `store.scan` withdrawn: no host answered them, and a view
// seals what it shares into its program's personal Files folder itself (files-sealed `settings`).
pub const WIRE_LEVEL: u32 = 86;
pub const PRESS_CANCEL_LEVEL: u32 = 78;
pub const SCROLL_OVERLAY_LEVEL: u32 = 77;
pub const NODE_VIDEO_LEVEL: u32 = 32;
pub const NODE_EMBED_LEVEL: u32 = 46;
pub const MODEL_NODE_LEVEL: u32 = 47;
pub const FRAME_ASK_LEVEL: u32 = 50;
pub const FRAME_STOPPED_LEVEL: u32 = 61;
pub const FOUND_MARK_LEVEL: u32 = 62;
pub const MARKED_TAKEN_LEVEL: u32 = 71;
pub const SVG_PICTURE_LEVEL: u32 = 73;

pub(crate) fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

pub mod abi;
pub mod manifest;
pub mod methods;
pub mod notifier;
#[cfg(feature = "scenario")]
pub mod scenario;
#[cfg(feature = "scenario")]
pub mod trees;

mod sanitization;
pub use sanitization::SanitizeReport;

pub mod text;
pub use text::{
    CHIP, Edge, EdgeClaim, Edit, KeyClaim, Mark, TextChange, TextConceal, TextHidden, TextMark,
    TextRange, TextToken, carry_conceal, carry_marks, changed_span, rebase, validate_conceal,
    validate_edge_claims, validate_field, validate_marks,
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
pub use style::{GroupRefinement, Interactivity, Pans, ScrollOverlay};
mod styles;
pub use styles::{Interner, Style, StyleId, Styles, entry_fields};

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
mod widget;
pub use widget::{WidgetCommand, WidgetTarget};
pub mod web;
pub use web::{Found, SocketEvent, WebCommand, WebState};
pub mod media;
pub use media::{MediaState, MediaStatus, MicCommand, Playback, TrackState, VideoFile};

mod styled_nodes;
pub use styled_nodes::{ContainerNode, TextNode, TextTransform};
mod node;
pub use node::{
    Anchor, AnchoredFitMode, AnchoredPositionMode, HoldAxis, HoldSide, ImageObjectFit, ImageStyle,
    Node, RemoteMedia, ResizeHold, SvgSource, SvgTransformation, safe_asset_path,
};
mod accessibility;
pub use accessibility::{Fault, FaultKind, audit};
mod patch;
pub use patch::{Kept, Patch, apply, diff, diff_keeping, diff_taking};

pub mod interactivity;
pub mod keyboard;
pub mod mouse;
pub use interactivity::{DispatchPhase, HoverListenerMode, Tooltip, TooltipResponse};

mod protocol;
pub use protocol::{
    Autocapitalize, Error, Event, Frame, InputOptions, Request, RichTextHover, TextInput,
    TextInputAction, VirtualKeyboard, code,
};

mod frame_sanitize;
pub mod identity;
pub(crate) use frame_sanitize::finite;
pub use frame_sanitize::{MAX_DEPTH, Refused, sanitize, sanitize_tree};

mod codec;
pub(crate) use codec::bounded_vec;
pub(crate) use codec::fell;
pub use codec::{decode, encode, try_encode};

#[cfg(test)]
mod tests;
