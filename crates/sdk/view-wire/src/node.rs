//! The widget tree itself: the [`Node`] enum every frame carries, and the
//! walks over it a host and the differ share.

use crate::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResizeHold {
    pub side: HoldSide,
    pub axis: HoldAxis,
    pub size: f32,
    pub min: f32,
    pub max: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HoldSide {
    Before,
    After,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HoldAxis {
    Width,
    Height,
}

impl ResizeHold {
    pub fn holds(&self) -> bool {
        [self.size, self.min, self.max]
            .iter()
            .all(|n| n.is_finite())
            && 0. <= self.min
            && self.min <= self.max
    }

    pub fn moved(&self, delta: f32) -> f32 {
        let grown = match self.side {
            HoldSide::Before => delta,
            HoldSide::After => -delta,
        };
        (self.size + grown).clamp(self.min, self.max)
    }
}

/// The reference point used by the native GPUI anchored element.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Anchor {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    TopCenter,
    BottomCenter,
    LeftCenter,
    RightCenter,
}

/// How an anchored child is kept inside the host viewport.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum AnchoredFitMode {
    SnapToWindow,
    SnapToWindowWithMargin([f32; 4]),
    SwitchAnchor,
}

/// Coordinate space for an anchored position.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnchoredPositionMode {
    Window,
    Local,
}

/// How a picture fills its box, an image's ([`ImageStyle`]) or a
/// camera's ([`Node::Camera`]): gpui's `ObjectFit`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImageObjectFit {
    Fill,
    Contain,
    Cover,
    ScaleDown,
    None,
}

impl From<gpui::ObjectFit> for ImageObjectFit {
    fn from(fit: gpui::ObjectFit) -> Self {
        match fit {
            gpui::ObjectFit::Fill => Self::Fill,
            gpui::ObjectFit::Contain => Self::Contain,
            gpui::ObjectFit::Cover => Self::Cover,
            gpui::ObjectFit::ScaleDown => Self::ScaleDown,
            gpui::ObjectFit::None => Self::None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ImageStyle {
    pub grayscale: bool,
    pub object_fit: ImageObjectFit,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SvgSource {
    None,
    Data {
        hash: u64,
        #[serde(with = "crate::codec::bin")]
        bytes: Option<Vec<u8>>,
    },
    /// A file of the set the host bundles (`icons/hammer.svg`); a host
    /// draws it only if it is a [`safe_asset_path`].
    Asset(String),
    External(String),
}

/// Whether `path` names a file inside the set a host bundles
/// (`icons/hammer.svg`) and nothing outside it: not empty, no leading `/`,
/// no `\`, no `:`, and no empty, `.` or `..` segment. The one rule for an
/// [`SvgSource::Asset`] and a manifest's `icon`.
pub const fn safe_asset_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i <= bytes.len() {
        if i == bytes.len() || bytes[i] == b'/' {
            let outside = match i - start {
                0 => true,
                1 => bytes[start] == b'.',
                2 => bytes[start] == b'.' && bytes[start + 1] == b'.',
                _ => false,
            };
            if outside {
                return false;
            }
            start = i + 1;
        } else if matches!(bytes[i], b'\\' | b':') {
            return false;
        }
        i += 1;
    }
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SvgTransformation {
    pub scale: [f32; 2],
    pub translate: [f32; 2],
    pub rotate: f32,
}

/// One widget. Retained elements carry their native typed identity across
/// frames for host state, focus, and accessibility ancestry.
///
/// The shape is derived; `Serialize` and `Deserialize` are the codec's
/// (`codec.rs`), which decodes every node inside the frame's budget. A
/// node's variant name, for a report, is `<&str>::from(&node)`.
#[derive(Clone, Debug, PartialEq, Deserialize, strum::IntoStaticStr, strum::EnumDiscriminants)]
#[serde(remote = "Self")]
#[strum_discriminants(
    name(NodeKind),
    vis(pub),
    derive(strum::IntoStaticStr, strum::VariantArray),
    doc = "A [`Node`]'s variant, as [`Hosted::draws`](crate::methods::Hosted::draws) asks of one."
)]
pub enum Node {
    /// One native GPUI paragraph with optional interactive byte ranges. The child at the place of a
    /// range in `drawn_ranges` is drawn there, in place of the words the range covers.
    RichText {
        id: Option<ElementIdWire>,
        style: StyleId,
        text: String,
        runs: RichTextRuns,
        font_family_overrides: Vec<(std::ops::Range<usize>, gpui::SharedString)>,
        clickable_ranges: Vec<std::ops::Range<usize>>,
        on_click: Option<u32>,
        on_hover: Option<u32>,
        /// The route the host asks for the tooltip over a character
        /// ([`crate::Event::TooltipRequest`] with its index).
        tooltip: Option<u32>,
        #[serde(default)]
        marks: Box<[TextMark]>,
        #[serde(default)]
        language: Option<String>,
        #[serde(default)]
        code_line: Option<crate::CodeLine>,
        #[serde(default)]
        drawn_ranges: Box<[std::ops::Range<usize>]>,
        #[serde(default)]
        children: Vec<Node>,
        /// The words that hear a press of the second button or a held finger, each range with the
        /// route of its [`crate::Event::AuxClick`], ahead of what the nodes around the text hear.
        #[serde(default)]
        aux_ranges: Box<[(std::ops::Range<usize>, u32)]>,
    },
    /// A native GPUI anchored element. The host owns fitting and clipping.
    Anchored {
        anchor: Anchor,
        fit: AnchoredFitMode,
        position: Option<[f32; 2]>,
        position_mode: AnchoredPositionMode,
        offset: Option<[f32; 2]>,
        children: Vec<Node>,
    },
    /// A GPUI uniform-height list. The host owns the native viewport; the
    /// view carries the rows of the window it lowered: a viewport-sized
    /// window around the rows the host shows, and the measurement row.
    UniformList {
        id: ElementIdWire,
        path: Vec<ElementIdWire>,
        route: u32,
        style: StyleId,
        #[serde(with = "crate::style::optional")]
        interactivity: Option<Box<Interactivity>>,
        count: usize,
        measure_index: usize,
        sizing: crate::list::UniformListSizing,
        horizontal_sizing: crate::list::UniformListHorizontalSizing,
        y_flipped: bool,
        /// A scroll the view asked for, once: the host applies it when
        /// `revision` moves, never again for the frames that carry it on.
        scroll_request: Option<crate::list::UniformListScrollRequest>,
        revision: u64,
        indices: Vec<u32>,
        children: Vec<Node>,
    },
    List {
        /// The id its author gave it: the list is a scope of its own, and
        /// the host keeps its state and draws its rows under it.
        id: ElementIdWire,
        /// The path the list is filed under, ending in `id`.
        path: Vec<ElementIdWire>,
        item_count: usize,
        alignment: ListAlignment,
        overdraw: f32,
        sizing: ListSizingBehavior,
        following_tail: bool,
        revision: u64,
        commands: Vec<ListCommand>,
        request_handler: u32,
        scroll_handler: Option<u32>,
        range_start: usize,
        style: StyleId,
        #[serde(with = "crate::style::optional")]
        interactivity: Option<Box<Interactivity>>,
        children: Vec<Node>,
    },
    Container(ContainerNode),
    /// A grabbed divider: local movement deltas and native cursor; one child. Its `on_mouse_down` hears where a
    /// pointer or a finger takes hold of it, before the first of them.
    ResizeHandle {
        id: ElementIdWire,
        style: StyleId,
        #[serde(with = "crate::style::optional")]
        interactivity: Option<Box<Interactivity>>,
        on_press: Option<u32>,
        on_release: Option<u32>,
        on_drag: Option<u32>,
        cursor: Option<mouse::Cursor>,
        content: Box<Node>,
        #[serde(default)]
        hold: Option<ResizeHold>,
    },
    /// A deferred draw, painted after everything in the frame that is not.
    Deferred {
        priority: usize,
        content: Box<Node>,
    },
    /// Watches where layout put its child. `on_bounds` hears the child's
    /// bounds when it comes into view and whenever they differ from the
    /// last it heard, as [`Event::Bounds`].
    Sensor {
        id: ElementIdWire,
        style: StyleId,
        on_bounds: Option<u32>,
        child: Box<Node>,
    },
    Text(TextNode),
    /// A raster picture sent once per typed content hash.
    Image {
        id: Option<ElementIdWire>,
        hash: u64,
        data: Option<ImageData>,
        label: Option<String>,
        image_style: ImageStyle,
        loading: bool,
        fallback: bool,
        state_children: Vec<Node>,
        style: StyleId,
        #[serde(with = "crate::style::optional")]
        interactivity: Option<Box<Interactivity>>,
        #[serde(default)]
        plays: Option<Box<crate::Plays>>,
    },
    /// A vector picture. Its bytes cross ONCE: the frame that first shows a
    /// picture carries them under `hash`, and every frame after — a changed
    /// tree re-sends every node — names the hash alone. The host keeps what
    /// it decoded by hash for as long as the view runs; a hash it has not
    /// seen draws as empty space of the node's size.
    Svg {
        id: Option<ElementIdWire>,
        source: SvgSource,
        transformation: SvgTransformation,
        label: Option<String>,
        style: StyleId,
        #[serde(with = "crate::style::optional")]
        interactivity: Option<Box<Interactivity>>,
    },
    /// A text field, one line or many, whose text the host's editing engine
    /// owns. `value`, `cursor` and `tokens` are the view's copy: the host
    /// adopts them on a fresh mount and whenever `generation` moves (a reset
    /// the view means), and otherwise reports its own text through
    /// `on_change` as [`Event::Text`]. `revision` is the host's, as of the
    /// last change the view applied, so the host can let go of the edits
    /// before it. A key in `claims` reaches the view as [`Event::KeyDown`]
    /// on `on_key` instead of editing; the engine's own keys cannot be
    /// claimed ([`KeyClaim::engine_owned`]). Enter in a one-line field is
    /// `on_submit`, as [`Event::Message`]. `conceal` is markup the host hides
    /// outside the caret's span ([`TextConceal`]), carried over its own edits.
    /// `drawn_tokens` names token ids by [`TextToken::id`], and the child at the same place is
    /// drawn wherever a token of that id stands in the text, in place of its words.
    Field {
        id: ElementIdWire,
        multiline: bool,
        value: String,
        cursor: TextRange,
        generation: u64,
        revision: u64,
        tokens: Box<[TextToken]>,
        claims: Box<[KeyClaim]>,
        options: Box<InputOptions>,
        placeholder: String,
        secure: bool,
        on_change: Option<u32>,
        on_key: Option<u32>,
        on_submit: Option<u32>,
        style: StyleId,
        #[serde(default)]
        marks: Box<[TextMark]>,
        #[serde(default)]
        edge_claims: Box<[EdgeClaim]>,
        #[serde(default)]
        conceal: Box<[TextConceal]>,
        #[serde(default)]
        language: Option<String>,
        #[serde(default)]
        drawn_tokens: Box<[String]>,
        #[serde(default)]
        children: Vec<Node>,
    },
    /// Nothing: what an empty view renders as, and what stands in for a
    /// subtree the host cut.
    Space,
    /// A base plus an optional modal layer. Closing removes the second child.
    /// The modal covers the view's layer: its pane, or its embedder's when
    /// the frame it runs in shares its embedder's layer. An
    /// [`Node::Anchored`] in the modal placed `Local` is placed from the
    /// base's box. `on_dismiss` is sent on a press on that layer outside the
    /// modal and on Escape. A modal that is an [`Node::Anchored`] (a menu, a
    /// popover) is also sent it on a press anywhere else in the window
    /// outside what it draws; any other modal is modal to its layer alone.
    Overlay {
        id: ElementIdWire,
        /// The accessible name of the dialog; the variant is its role.
        label: Option<String>,
        style: StyleId,
        on_dismiss: Option<u32>,
        children: Vec<Node>,
    },
    /// A panel over a scrim, holding one child the view owns. In a body
    /// narrower than `docks_below`, in the view's own pixels, the host docks it to
    /// the bottom edge, opened at the first of `detents` (fractions of the
    /// body's height, ascending, each in `0..=1`), dragged between them and
    /// down to dismiss; with no `detents` the panel is as tall as its child
    /// (the host lays it out), at most the body, and rests there. At a
    /// wider body it is a modal, as [`Node::Overlay`]'s second child, which
    /// opens in the middle and keeps its top there as its child grows or
    /// shrinks, for as long as the body holds it so. The host owns the drag,
    /// the scrim, the accessible "Close" control (a docked sheet's handle,
    /// which a tap presses, or one over a wider body's scrim), the snap and
    /// the keyboard lift; the view owns what is inside. `label` is the
    /// dialog's name. A sheet inside a sheet is refused. In a frame that
    /// shares its embedder's layer, the body is the embedder's, and the sheet
    /// covers it.
    Sheet {
        id: ElementIdWire,
        label: Option<String>,
        style: StyleId,
        detents: Vec<f32>,
        on_dismiss: Option<u32>,
        child: Box<Node>,
        #[serde(default)]
        docks_below: Option<f32>,
    },
    /// Bounded geometry painted by the host, in widget-local coordinates.
    Canvas {
        style: StyleId,
        commands: Vec<CanvasCommand>,
    },
    /// A web page, drawn by the host's browser engine in the node's box.
    /// Every press, key and scroll on it is the page's, so it carries no
    /// listeners, and no label or role: the page is its own content
    /// (deliberate; an accessible name can come later with the page's own
    /// accessibility tree). Only a view whose manifest declares the `web`
    /// capability may send one; a host refuses the frame of any other
    /// ([`Frame::undeclared`]).
    ///
    /// The page opens on `url` when the host first sees the node (under its
    /// path) and is closed when a frame no longer has it. The view moves it
    /// with `commands`, applied in order, once, when `revision` moves (a
    /// [`Node::List`]'s pattern); in the frame that first carries the node
    /// they apply after the page is asked to open `url` (a `Load` there
    /// opens its address instead). `on_state` hears where the page is as
    /// [`Event::Web`].
    ///
    /// A host loads only an `https://` page, or an `http://` one on this
    /// machine, with no user name or password in the address: every
    /// `url`, every `Load`, and every top-level navigation the page makes
    /// itself (a link, a script, a redirect). Frames inside the page are
    /// the page's own and are not held to the rule.
    Web {
        id: ElementIdWire,
        url: String,
        style: StyleId,
        revision: u64,
        commands: Vec<crate::web::WebCommand>,
        on_state: Option<u32>,
        #[serde(default)]
        serves: Vec<String>,
        #[serde(default)]
        on_socket: Option<u32>,
        #[doc(hidden)]
        #[serde(default)]
        retired_on_open: Option<u32>,
    },
    /// A camera's picture, drawn by the host in the node's box as an
    /// image's is by `object_fit` (`Contain`: the whole picture, centred,
    /// the box's background on the sides it does not fill; `Cover`: the box
    /// covered, the picture cut centred), turned upright for the display's
    /// orientation, and flipped left to right when `mirror` (a person
    /// checking themselves expects a mirror). No picture crosses to the
    /// view. Only a view whose manifest declares the `camera` capability
    /// may send one; a host refuses the frame of any other
    /// ([`Frame::undeclared`]).
    ///
    /// The camera opens when the host first sees the node (under its
    /// path), the system's permission asked first where it asks; it opens
    /// again when `device` changes (`None`: the system's default camera,
    /// else an id `camera.devices` listed: the host opens only an id it
    /// listed, and a piece naming another reports
    /// [`crate::MediaStatus::NoDevice`]), and is released (its light off)
    /// when a frame no longer has the node or its window closes. A view
    /// turns its camera off by not placing the piece. `on_state` hears
    /// where the camera is as [`Event::Media`].
    ///
    /// With `publish`, the host also encodes what it captures and
    /// publishes it into that track of the view's room (stream mode,
    /// priority 128: the kind decides, not the view) for as long as the
    /// piece is placed, and [`crate::MediaState::track`] says where the
    /// track stands. The track goes up whatever the camera's status. The
    /// published picture is never mirrored: `mirror` and `object_fit` are
    /// the preview's. A view that publishes also declares the `live`
    /// capability.
    Camera {
        id: ElementIdWire,
        style: StyleId,
        device: Option<String>,
        mirror: bool,
        object_fit: ImageObjectFit,
        on_state: Option<u32>,
        publish: Option<crate::methods::LiveTrack>,
    },
    /// A microphone's level, drawn by the host as a meter in the node's
    /// box: a bar from the left in the style's text colour over its
    /// background. The level moves faster than a view should draw, so it
    /// crosses only during a take, ten times a second at most, to
    /// `on_level` ([`crate::Event::Level`]). Only a view whose manifest
    /// declares the `microphone` capability may send one, and `recording`
    /// beside it for a piece that takes or hears a level; a host refuses
    /// the frame of any other ([`Frame::undeclared`]).
    ///
    /// The microphone opens as a [`Node::Camera`]'s camera does, by
    /// `device` (an input `microphone.devices` listed), and is released
    /// when a frame no longer has the node; a view mutes by not placing
    /// it. `output` is the speaker (an output `microphone.devices` listed;
    /// `None`: the default) a recording plays on and the monitor loops to.
    /// With `publish`, both pick the app's one microphone and speaker as
    /// [`RemoteMedia::Audio`]'s `output` does.
    /// `monitor` plays what the microphone hears straight back while set:
    /// through a speaker ([`crate::methods::AudioKind::Speaker`]) it howls,
    /// so a view sets it only on the person's explicit choice, with
    /// headphones on, and the host stops it when the sound falls to one
    /// ([`crate::MediaState::monitor_stopped`]). `commands`
    /// apply in order, once, when `revision` moves (a [`Node::List`]'s
    /// pattern): [`crate::MicCommand::Record`] records, then plays back,
    /// and [`crate::MicCommand::Take`] records for the view to keep.
    /// `on_state` hears the microphone and the recording as
    /// [`Event::Media`].
    ///
    /// With `publish`, the host also encodes what it hears and publishes
    /// it into that track of the view's room (datagram mode, priority 64,
    /// one 20 ms frame per object) for as long as the piece is placed; the
    /// track goes up whatever the microphone's status, so a person with no
    /// working microphone is still in the room. `muted` (with `publish`)
    /// releases the device (the system's mark off), keeps the track up
    /// and sends nothing on it: a muted person stays in the room. Without
    /// `publish`, `muted` is ignored: a view mutes a plain piece by not
    /// placing it. A view that publishes also declares the `live`
    /// capability.
    Microphone {
        id: ElementIdWire,
        style: StyleId,
        device: Option<String>,
        output: Option<String>,
        monitor: bool,
        revision: u64,
        commands: Vec<crate::media::MicCommand>,
        on_state: Option<u32>,
        publish: Option<crate::methods::LiveTrack>,
        muted: bool,
        #[serde(default)]
        on_level: Option<u32>,
    },
    /// A person's track from the view's room, played by the host: a
    /// picture drawn in the node's box ([`RemoteMedia::Video`]), or a
    /// voice on a speaker ([`RemoteMedia::Audio`]). Nothing of it crosses
    /// to the view. Only a view whose manifest declares the `live`
    /// capability may send one; a host refuses the frame of any other
    /// ([`Frame::undeclared`]).
    ///
    /// The host subscribes to `track` when it first sees the node (under
    /// its path): a picture from the group the node holds (its keyframe),
    /// a voice from now on. It lets go when a frame no longer has the
    /// node. `on_state` hears it as [`Event::Media`]: `status` is
    /// `Starting` until the first object, `Live` while they flow, `Gone`
    /// when the track ended, `Unsupported` where this build decodes no
    /// video (a voice still plays); [`crate::MediaState::track`] says why,
    /// and a voice's `speaking` says the person speaks. What is wrong with
    /// the speaker is its [`crate::MediaState::speaker_problem`], never its
    /// `status`. The host plays every remote piece a view places.
    Remote {
        id: ElementIdWire,
        style: StyleId,
        track: crate::methods::LiveTrack,
        media: RemoteMedia,
        on_state: Option<u32>,
    },
    /// A page at a `duck://` link: a card whose press opens the link, or with `open` the page in place.
    /// A page whose height or least height is a share of its room has that room and scrolls by itself;
    /// any other is as tall as what it holds.
    Artifact {
        id: ElementIdWire,
        link: String,
        style: StyleId,
        #[serde(default)]
        open: bool,
    },
    /// A screen drawn like a camera and shared into `publish`, opened on a fresh press and a choice in the system picker or the app's confirmation.
    /// With `audio`, the sound the device plays, none of the host's own, goes into that track as a microphone's would, where the system lets a host capture it.
    Screen {
        id: ElementIdWire,
        style: StyleId,
        object_fit: ImageObjectFit,
        on_state: Option<u32>,
        publish: Option<crate::methods::LiveTrack>,
        #[serde(default)]
        audio: Option<crate::methods::LiveTrack>,
    },
    /// A video file the host fetches and plays in the node's box, with its sound, while placed; held still while `paused`. `commands` take it elsewhere ([`crate::PlayCommand`]), and once it is over a `GoTo` plays it on from there. `on_state` hears it as [`Event::Media`], with how far it is and how long ([`crate::MediaState`]).
    Video {
        id: ElementIdWire,
        style: StyleId,
        file: crate::VideoFile,
        object_fit: ImageObjectFit,
        paused: bool,
        on_state: Option<u32>,
        #[serde(default)]
        revision: u64,
        #[serde(default)]
        commands: Vec<crate::PlayCommand>,
    },
    /// The view that opens `link`, run in a seat of its own in the node's box, handed `given`, heard through `on_ask`, told it stopped through `on_stopped`, flowing in its embedder's page at its content's height when `flows`, and standing at its content's height up to its box when `fits` alone ([`crate::methods::FrameLayout`]). With `shares_layer` what floats in the frame (its deferred draws, an overlay's modal, a sheet, a tooltip) draws in its embedder's layer, over the embedder's pane, not inside its box: an embedder says so of a frame that is part of its own screen, never of content it places in a document. With `body` the frame is its embedder's own screen, not a preview of a link placed in content: a host opens it where its limit on nested previews would refuse a preview, unless its program already composes that screen. Where the frame and every frame around it has `body`, a host draws that its view is on its way: rows down a frame that takes its box, one line in a frame at its content's height. In content the frame takes no height until its view draws or stops. A host says in every frame why its view stopped, and lets the reader ask again. `body` says nothing of the layer, which `shares_layer` alone decides.
    Embed {
        id: ElementIdWire,
        link: String,
        style: StyleId,
        #[serde(default, with = "crate::codec::bin")]
        given: Vec<u8>,
        #[serde(default)]
        on_ask: Option<u32>,
        #[serde(default)]
        on_stopped: Option<u32>,
        #[serde(default)]
        flows: bool,
        /// Field 7, `lend` before task 1171: views built before it write it, no host reads it, the sdk writes false.
        #[serde(default)]
        retired_lend: bool,
        #[serde(default)]
        fits: bool,
        #[serde(default)]
        shares_layer: bool,
        #[serde(default)]
        body: bool,
    },
    /// A sound file the host fetches and plays on the app's speaker while placed, held still where it is while `paused`. It draws nothing and takes no room. Another `file` is another sound, from its start. `on_state` hears it as [`Event::Media`]: `Starting` until it sounds or stands held, `Live` while it plays or is held, `Gone` once it has played to its end, `Failed` with why; [`crate::MediaState::at_ms`] says where it is.
    Sound {
        id: ElementIdWire,
        file: crate::VideoFile,
        paused: bool,
        on_state: Option<u32>,
    },
    /// Where one row of [`crate::methods::SpotlightFound`], or one agent of [`crate::methods::SpotlightAsk`], stands: a full-width line the host draws itself, with the words, the picked look and the press of the row that `row` names, above whatever the view draws there. A row the item in hand does not hold draws nothing.
    SpotlightRow {
        id: ElementIdWire,
        row: u64,
    },
    /// Every voice of the live room `room`, heard as it comes up. The host follows the room's tracks itself and plays each one whose name starts with one of `hears` (`mic/`) and is not in `except`, on the speaker the app's calls are on, until its track goes down or a frame no longer has the node. It waits for no turn of the view, which has none while a phone is locked. A [`Node::Remote`] voice of the same track is that voice and not a second one: it says how the voice plays, and the `output` it names moves it. It draws nothing and takes no room.
    Voices {
        id: ElementIdWire,
        room: String,
        hears: Vec<String>,
        except: Vec<String>,
    },
    // A node this build cannot read, in a frame a later build wrote: its
    // kind, or a value in it, is a variant this build does not know
    // (`codec.rs`, "Appends"). A host draws nothing for it and logs `what`;
    // a patch into it does nothing. It never crosses: a view never builds
    // one, and the writer refuses it.
    #[serde(skip)]
    Unknown {
        what: String,
    },
}

/// What a [`Node::Remote`] plays of its track.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RemoteMedia {
    /// A picture, fitting the node's box as an image's does by
    /// `object_fit`.
    Video { object_fit: ImageObjectFit },
    /// A voice, mixed with the room's others. It draws nothing. `output`
    /// (an output `microphone.devices` listed) picks the app's one speaker,
    /// for every call it plays: a voice placed with `None` keeps the one a
    /// call already up is on (else the system's own), and one whose `output`
    /// turns to `None` moves them all to the system's own.
    Audio { output: Option<String> },
}

impl NodeKind {
    pub const ALL: &[NodeKind] = <NodeKind as strum::VariantArray>::VARIANTS;

    pub fn listed(self) -> String {
        format!("node/{}", <&str>::from(self))
    }

    pub(crate) fn since(self) -> u32 {
        match self {
            Self::Screen => 16,
            Self::Video => 32,
            Self::Embed => 46,
            Self::Sound => crate::SOUND_LEVEL,
            Self::SpotlightRow => crate::SPOTLIGHT_LEVEL,
            Self::Voices => crate::VOICES_LEVEL,
            _ => 0,
        }
    }
}

mod impls;
