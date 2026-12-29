use super::*;
use crate::methods::Capability;

impl Node {
    /// The node an empty view renders as.
    pub fn empty() -> Self {
        Self::Space
    }

    pub fn key(&self) -> Option<&str> {
        self.identity().and_then(ElementIdWire::name)
    }

    /// The node's typed identity, when the variant carries one.
    pub fn identity(&self) -> Option<&ElementIdWire> {
        match self {
            Self::Container(crate::ContainerNode { id, .. })
            | Self::Text(crate::TextNode { id, .. })
            | Self::Image { id, .. }
            | Self::Svg { id, .. }
            | Self::RichText { id, .. } => id.as_ref(),
            Self::Field { id, .. }
            | Self::UniformList { id, .. }
            | Self::List { id, .. }
            | Self::ResizeHandle { id, .. }
            | Self::Sensor { id, .. }
            | Self::Overlay { id, .. }
            | Self::Sheet { id, .. }
            | Self::Web { id, .. }
            | Self::Camera { id, .. }
            | Self::Screen { id, .. }
            | Self::Microphone { id, .. }
            | Self::Remote { id, .. }
            | Self::Video { id, .. }
            | Self::Artifact { id, .. }
            | Self::Sound { id, .. }
            | Self::SpotlightRow { id, .. }
            | Self::Voices { id, .. }
            | Self::Embed { id, .. } => Some(id),
            Self::Space
            | Self::Unknown { .. }
            | Self::Anchored { .. }
            | Self::Deferred { .. }
            | Self::Canvas { .. } => None,
        }
    }

    /// The listener routes, focus and aria of the six variants that carry
    /// them.
    pub fn interactivity(&self) -> Option<&crate::Interactivity> {
        match self {
            Self::Container(crate::ContainerNode { interactivity, .. })
            | Self::UniformList { interactivity, .. }
            | Self::List { interactivity, .. }
            | Self::ResizeHandle { interactivity, .. }
            | Self::Image { interactivity, .. }
            | Self::Svg { interactivity, .. } => interactivity.as_deref(),
            _ => None,
        }
    }

    pub fn interactivity_mut(&mut self) -> Option<&mut crate::Interactivity> {
        match self {
            Self::Container(crate::ContainerNode { interactivity, .. })
            | Self::UniformList { interactivity, .. }
            | Self::List { interactivity, .. }
            | Self::ResizeHandle { interactivity, .. }
            | Self::Image { interactivity, .. }
            | Self::Svg { interactivity, .. } => interactivity.as_deref_mut(),
            _ => None,
        }
    }

    /// The style the node was authored with, by its id in the tree's
    /// table; `Anchored`, `Deferred` and `Space` carry none.
    pub fn style(&self) -> Option<StyleId> {
        match self {
            Self::Container(crate::ContainerNode { style, .. })
            | Self::Text(crate::TextNode { style, .. })
            | Self::RichText { style, .. }
            | Self::UniformList { style, .. }
            | Self::List { style, .. }
            | Self::ResizeHandle { style, .. }
            | Self::Sensor { style, .. }
            | Self::Image { style, .. }
            | Self::Svg { style, .. }
            | Self::Field { style, .. }
            | Self::Overlay { style, .. }
            | Self::Sheet { style, .. }
            | Self::Canvas { style, .. }
            | Self::Web { style, .. }
            | Self::Camera { style, .. }
            | Self::Microphone { style, .. }
            | Self::Remote { style, .. }
            | Self::Screen { style, .. }
            | Self::Video { style, .. }
            | Self::Artifact { style, .. }
            | Self::Embed { style, .. } => Some(*style),
            Self::Anchored { .. }
            | Self::Deferred { .. }
            | Self::Sound { .. }
            | Self::SpotlightRow { .. }
            | Self::Voices { .. }
            | Self::Space
            | Self::Unknown { .. } => None,
        }
    }

    /// Hands `visit` every style id the node itself names, its own and its
    /// conditional ones, to read or to renumber
    /// ([`Interner::retain`](crate::Interner::retain)).
    pub fn styles_mut(&mut self, visit: &mut dyn FnMut(&mut StyleId)) {
        match self {
            Self::Container(crate::ContainerNode { style, .. })
            | Self::Text(crate::TextNode { style, .. })
            | Self::RichText { style, .. }
            | Self::UniformList { style, .. }
            | Self::List { style, .. }
            | Self::ResizeHandle { style, .. }
            | Self::Sensor { style, .. }
            | Self::Image { style, .. }
            | Self::Svg { style, .. }
            | Self::Field { style, .. }
            | Self::Overlay { style, .. }
            | Self::Sheet { style, .. }
            | Self::Canvas { style, .. }
            | Self::Web { style, .. }
            | Self::Camera { style, .. }
            | Self::Microphone { style, .. }
            | Self::Remote { style, .. }
            | Self::Screen { style, .. }
            | Self::Video { style, .. }
            | Self::Artifact { style, .. }
            | Self::Embed { style, .. } => visit(style),
            Self::Anchored { .. }
            | Self::Deferred { .. }
            | Self::Sound { .. }
            | Self::SpotlightRow { .. }
            | Self::Voices { .. }
            | Self::Space
            | Self::Unknown { .. } => {}
        }
        if let Self::Container(crate::ContainerNode {
            interactivity: Some(interactivity),
            ..
        })
        | Self::UniformList {
            interactivity: Some(interactivity),
            ..
        }
        | Self::List {
            interactivity: Some(interactivity),
            ..
        }
        | Self::ResizeHandle {
            interactivity: Some(interactivity),
            ..
        }
        | Self::Image {
            interactivity: Some(interactivity),
            ..
        }
        | Self::Svg {
            interactivity: Some(interactivity),
            ..
        } = self
        {
            interactivity.style_slots().for_each(visit);
        }
    }

    /// The text the node itself draws: a text's content, a rich text's
    /// text. A field's text is the host engine's.
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(crate::TextNode { content, .. }) => Some(content),
            Self::RichText { text, .. } => Some(text),
            _ => None,
        }
    }

    /// Every live track the piece publishes into (a camera's or a
    /// microphone's `publish`, a screen's `publish` and `audio`) or plays
    /// ([`Node::Remote`]); none for every other node.
    pub fn live_tracks(&self) -> Vec<&crate::methods::LiveTrack> {
        match self {
            Self::Camera { publish, .. } | Self::Microphone { publish, .. } => {
                publish.iter().collect()
            }
            Self::Screen { publish, audio, .. } => publish.iter().chain(audio).collect(),
            Self::Remote { track, .. } => vec![track],
            _ => Vec::new(),
        }
    }

    /// The capabilities a view's manifest declares to place this node: a
    /// web page's, a camera's or a microphone's device, and `live` for a
    /// piece that publishes or plays a live track; none for every other
    /// node. A host refuses the frame of a view that places one it did not
    /// declare ([`crate::Frame::undeclared`]). One arm per variant, so a
    /// new one says whether a capability gates it.
    pub fn capabilities(&self) -> &'static [Capability] {
        match self {
            Self::Web { .. } => &[Capability::Web],
            Self::Camera { publish: None, .. } => &[Capability::Camera],
            Self::Camera {
                publish: Some(_), ..
            } => &[Capability::Camera, Capability::Live],
            Self::Microphone {
                publish,
                commands,
                on_level,
                ..
            } => {
                let takes = commands.contains(&crate::MicCommand::Take);
                let recording = takes || on_level.is_some();
                match (publish.is_some(), recording) {
                    (false, false) => &[Capability::Microphone],
                    (true, false) => &[Capability::Microphone, Capability::Live],
                    (false, true) => &[Capability::Microphone, Capability::Recording],
                    (true, true) => &[
                        Capability::Microphone,
                        Capability::Live,
                        Capability::Recording,
                    ],
                }
            }
            Self::Remote { .. } | Self::Voices { .. } => &[Capability::Live],
            Self::Artifact { .. } => &[Capability::Artifact],
            Self::Embed { .. } => &[],
            Self::Screen {
                publish: None,
                audio: None,
                ..
            } => &[Capability::Screen],
            Self::Screen { .. } => &[Capability::Screen, Capability::Live],
            Self::Video { .. } | Self::Sound { .. } => &[Capability::Sound],
            Self::SpotlightRow { .. } => &[Capability::Spotlight],
            Self::RichText { .. }
            | Self::Anchored { .. }
            | Self::UniformList { .. }
            | Self::List { .. }
            | Self::Container(_)
            | Self::ResizeHandle { .. }
            | Self::Deferred { .. }
            | Self::Sensor { .. }
            | Self::Text(_)
            | Self::Image { .. }
            | Self::Svg { .. }
            | Self::Field { .. }
            | Self::Space
            | Self::Unknown { .. }
            | Self::Overlay { .. }
            | Self::Sheet { .. }
            | Self::Canvas { .. } => &[],
        }
    }

    /// The node's children in order. One arm per variant, here and in
    /// [`Node::children_mut`] and [`Node::child_list_mut`]: everything that
    /// walks, diffs or patches a tree goes through these three, so a new
    /// variant is a new arm in each, one in [`Node::capabilities`], and
    /// nothing else.
    pub fn children(&self) -> &[Node] {
        match self {
            Self::Container(crate::ContainerNode { children, .. })
            | Self::Overlay { children, .. }
            | Self::List { children, .. }
            | Self::UniformList { children, .. }
            | Self::Anchored { children, .. }
            | Self::Field { children, .. }
            | Self::RichText { children, .. }
            | Self::Image {
                state_children: children,
                ..
            } => children,
            Self::Deferred { content, .. }
            | Self::Sensor { child: content, .. }
            | Self::Sheet { child: content, .. }
            | Self::ResizeHandle { content, .. } => std::slice::from_ref(content),
            Self::Text(crate::TextNode { .. })
            | Self::Svg { .. }
            | Self::Sound { .. }
            | Self::SpotlightRow { .. }
            | Self::Voices { .. }
            | Self::Space
            | Self::Unknown { .. }
            | Self::Canvas { .. }
            | Self::Web { .. }
            | Self::Camera { .. }
            | Self::Microphone { .. }
            | Self::Remote { .. }
            | Self::Screen { .. }
            | Self::Video { .. }
            | Self::Artifact { .. }
            | Self::Embed { .. } => &[],
        }
    }

    /// Runs `visit` on every node in the tree, depth first, this one first.
    pub fn for_each_mut(&mut self, visit: &mut impl FnMut(&mut Node)) {
        visit(self);
        for child in self.children_mut() {
            child.for_each_mut(visit);
        }
    }

    pub fn children_mut(&mut self) -> &mut [Node] {
        match self {
            Self::Container(crate::ContainerNode { children, .. })
            | Self::Overlay { children, .. }
            | Self::List { children, .. }
            | Self::UniformList { children, .. }
            | Self::Anchored { children, .. }
            | Self::Field { children, .. }
            | Self::RichText { children, .. }
            | Self::Image {
                state_children: children,
                ..
            } => children,
            Self::Deferred { content, .. }
            | Self::Sensor { child: content, .. }
            | Self::Sheet { child: content, .. }
            | Self::ResizeHandle { content, .. } => std::slice::from_mut(content),
            Self::Text(crate::TextNode { .. })
            | Self::Sound { .. }
            | Self::SpotlightRow { .. }
            | Self::Voices { .. }
            | Self::Space
            | Self::Unknown { .. }
            | Self::Svg { .. }
            | Self::Canvas { .. }
            | Self::Web { .. }
            | Self::Camera { .. }
            | Self::Microphone { .. }
            | Self::Remote { .. }
            | Self::Screen { .. }
            | Self::Video { .. }
            | Self::Artifact { .. }
            | Self::Embed { .. } => &mut [],
        }
    }

    /// The children as a list that can grow and shrink, for the variants
    /// that hold one; a fixed-arity node (a container's one content) has
    /// none, and no patch may insert into, remove from or move within it.
    pub fn child_list_mut(&mut self) -> Option<&mut Vec<Node>> {
        match self {
            Self::Container(crate::ContainerNode { children, .. })
            | Self::List { children, .. }
            | Self::UniformList { children, .. }
            | Self::Anchored { children, .. }
            | Self::Field { children, .. }
            | Self::RichText { children, .. }
            | Self::Image {
                state_children: children,
                ..
            }
            | Self::Overlay { children, .. } => Some(children),
            Self::Deferred { .. }
            | Self::Sensor { .. }
            | Self::Sheet { .. }
            | Self::ResizeHandle { .. }
            | Self::Text(crate::TextNode { .. })
            | Self::Sound { .. }
            | Self::SpotlightRow { .. }
            | Self::Voices { .. }
            | Self::Space
            | Self::Unknown { .. }
            | Self::Svg { .. }
            | Self::Canvas { .. }
            | Self::Web { .. }
            | Self::Camera { .. }
            | Self::Microphone { .. }
            | Self::Remote { .. }
            | Self::Screen { .. }
            | Self::Video { .. }
            | Self::Artifact { .. }
            | Self::Embed { .. } => None,
        }
    }

    /// Every node in the tree, depth first, this one included.
    pub fn count(&self) -> usize {
        1 + self.children().iter().map(Node::count).sum::<usize>()
    }
}
