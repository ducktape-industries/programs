//! The style refinements and listener routes an element lowers to native GPUI.
use crate::StyleId;
use gpui::SharedString;
use serde::{Deserialize, Serialize};

/// Declarative interactivity lowered into native GPUI's `Interactivity`.
/// Sparse on the wire: a node sets a few of these and leaves the rest out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, remote = "Self")]
pub struct Interactivity {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<gpui::Role>,
    #[serde(skip_serializing_if = "crate::is_default")]
    pub aria: crate::Aria,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub focusable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tab_stop: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tab_index: Option<i32>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub tab_group: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focus: Option<StyleId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub in_focus: Option<StyleId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focus_visible: Option<StyleId>,
    /// View-local opaque focus allocation. It is never an authored element ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focus_handle: Option<u64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub occlude: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub block_mouse_except_scroll: bool,
    #[serde(skip_serializing_if = "crate::is_default")]
    pub hover_listener_mode: crate::HoverListenerMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<SharedString>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hover: Option<StyleId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<StyleId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_hover: Option<GroupRefinement>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_active: Option<GroupRefinement>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_click: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_aux_click: Option<u32>,
    /// The click consumes its press: the host stops the pointer's click at
    /// this node, so nothing under it hears the same press. It needs
    /// `on_click`, where the host stops it; without one the frame is refused.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub consumes_click: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_mouse_down: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capture_mouse_down: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_mouse_down_out: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_mouse_up: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capture_mouse_up: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_mouse_up_out: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_mouse_pressure: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capture_mouse_pressure: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_mouse_move: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_mouse_exit: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_scroll_wheel: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_pinch: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capture_pinch: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_key_down: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capture_key_down: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_key_up: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capture_key_up: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_modifiers_changed: Option<u32>,
    /// Keystrokes in gpui's words (`"escape"`, `"shift-tab"`) this node
    /// takes, with its key-down listeners or its keyboard click: the host
    /// stops each one here once they have heard it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub consumes_keys: Vec<SharedString>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_hover: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_file_drop_exit: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<crate::Tooltip>,
    /// The handler Back goes to while the view has somewhere to go back to
    /// (a page under the root of its stack, an open sheet), as
    /// [`Event::Back`](crate::Event::Back); absent when it has not, and the
    /// host leaves the program instead. On the ROOT node only: below the
    /// root the frame is refused. A host with no Back gesture (the desktop)
    /// never sends it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_back: Option<u32>,
    /// The node is the page on top of the view's stack, this many pages
    /// over its root (`0`: the root). Its id is the page's: a frame whose
    /// first such node has another id or depth shows another page, and the
    /// depths say which way it went (deeper: a push; shallower: a pop;
    /// equal: a page put in place of another, a tab). Moving between them
    /// is the host's to draw; the view draws only the page on top.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_file_drop: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_drag_over: Option<StyleId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pans: Option<Pans>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub consumes_own_keys: Vec<SharedString>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focus_within: Option<StyleId>,
    #[doc(hidden)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retired_scroll_overlay: Option<ScrollOverlay>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_press_cancel: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motion: Option<Box<crate::Motion>>,
    /// The node is the title row of the page it is in, under a finger: its
    /// right padding is a host's before
    /// [`TITLE_ROW_LEVEL`](crate::TITLE_ROW_LEVEL), which floats its controls
    /// there. A later host pads the row as it is on the left, and a phone puts
    /// its own controls in the first such row of a screen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_row: Option<TitleRow>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub detent: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub full_bleed: Option<FullBleed>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stays: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_focus_within: Option<u32>,
    /// The `duck://` address of what the node stands for, as a row stands for a file or a card for
    /// a page. A host that shows more than one thing at once lets the person carry it from here and
    /// open it where they let it go, and opens it beside what they read at a press on a node that
    /// hears the click, with the secondary key held (⌘ on a Mac, Ctrl elsewhere). The view hears
    /// nothing of either; every other press is its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resource: Option<SharedString>,
    /// The scroller that a wheel, a trackpad or a finger over this container moves as one over that
    /// scroller does, by its id: the nearest of that name. A scroller inside the container comes
    /// before it, and one around the container after it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scrolls: Option<crate::ElementIdWire>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub consumes_keys_at_rest: Vec<SharedString>,
    /// The scroller inside this container, by its id, that this container leads: a wheel or a
    /// trackpad that goes up over that scroller first moves what is around it until the start of this
    /// container is in sight.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leads: Option<crate::ElementIdWire>,
}

/// An [`Overlay`](crate::Node::Overlay)'s modal that is the whole screen; `dark` where its top is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, remote = "Self")]
pub struct FullBleed {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub dark: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, remote = "Self")]
pub struct TitleRow {
    /// The row leads with the view's own Back, so a phone adds none.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub back: bool,
    /// The row leads the page's scroller, and goes into the bar a phone keeps
    /// over the view as that scrolls.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rises: bool,
}

#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScrollOverlay {
    BeforeEnd,
    Always,
}

crate::codec::sparse!(Interactivity);
crate::codec::sparse!(TitleRow);
crate::codec::sparse!(FullBleed);

pub(crate) mod optional {
    use super::Interactivity;
    use serde::ser::SerializeStruct;
    use serde::{Deserializer, Serialize, Serializer};

    struct NoField;
    impl Serialize for NoField {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            serializer.serialize_struct("Interactivity", 0)?.end()
        }
    }

    pub fn serialize<S: Serializer>(
        value: &Option<Box<Interactivity>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match value {
            Some(interactivity) => interactivity.serialize(serializer),
            None => serializer.serialize_newtype_struct(crate::codec::SPARSE, &NoField),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Box<Interactivity>>, D::Error> {
        let read = <Interactivity as serde::Deserialize>::deserialize(deserializer)?;
        Ok((read != Interactivity::default()).then(|| Box::new(read)))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GroupRefinement {
    pub group: SharedString,
    pub style: StyleId,
}

/// The one way a node's pan (`on_scroll_wheel`) drags it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pans {
    /// Toward the left: a rightward swipe begun over the node is the host's.
    Left,
    /// Toward the right: a leftward swipe begun over the node is the host's.
    Right,
    /// Down, and back up once it is pulled: by a finger alone, where what scrolls inside the node
    /// stands at its start. A sideways swipe begun over the node is the host's.
    Down,
}

impl Interactivity {
    /// What a node that declares no interactivity says: nothing, in every
    /// field. For a reader that takes a node's interactivity whether it
    /// holds one or not.
    pub fn none() -> &'static Self {
        static NONE: std::sync::LazyLock<Interactivity> =
            std::sync::LazyLock::new(Default::default);
        &NONE
    }

    pub(crate) fn style_slots(&mut self) -> impl Iterator<Item = &mut StyleId> {
        [
            &mut self.focus,
            &mut self.in_focus,
            &mut self.focus_visible,
            &mut self.hover,
            &mut self.active,
            &mut self.file_drag_over,
            &mut self.focus_within,
        ]
        .into_iter()
        .flatten()
        .chain(
            [&mut self.group_hover, &mut self.group_active]
                .into_iter()
                .flatten()
                .map(|group| &mut group.style),
        )
        .chain(
            self.motion
                .iter_mut()
                .flat_map(|motion| motion.style_slots()),
        )
    }

    pub(crate) fn styles(&mut self) -> impl Iterator<Item = StyleId> {
        self.style_slots().map(|style| *style)
    }
}
