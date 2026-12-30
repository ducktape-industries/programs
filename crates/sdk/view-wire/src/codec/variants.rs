//! `Node`'s `Serialize`: the shape `Deserialize` derives, each variant
//! written by a function of its own.

use serde::Serialize;
use serde::ser::{SerializeStructVariant, Serializer};

use crate::Interactivity;
use crate::node::{Node, NodeKind};

macro_rules! wrapped {
    ($field:ident) => {
        $field
    };
    ($field:ident: $wrap:ident) => {
        &$wrap($field)
    };
}

macro_rules! by_variant {
    (
        unit: [$($unit:ident),* $(,)?],
        newtype: [$($newtype:ident),* $(,)?],
        fields: [$($variant:ident { $($field:ident $(: $wrap:ident)?),* $(,)? }),* $(,)?] $(,)?
    ) => {
        pub(super) fn serialize<S: Serializer>(
            node: &Node,
            serializer: S,
        ) -> Result<S::Ok, S::Error> {
            let index = NodeKind::from(node) as u32;
            match node {
                $(Node::$unit => serializer.serialize_unit_variant("Node", index, stringify!($unit)),)*
                $(Node::$newtype(inner) => {
                    serializer.serialize_newtype_variant("Node", index, stringify!($newtype), inner)
                })*
                $(Node::$variant { .. } => $variant(node, serializer, index),)*
                Node::Unknown { .. } => Err(serde::ser::Error::custom(
                    "a node this build could not read never crosses",
                )),
            }
        }

        $(
            #[allow(non_snake_case)]
            fn $variant<S: Serializer>(
                node: &Node,
                serializer: S,
                index: u32,
            ) -> Result<S::Ok, S::Error> {
                let Node::$variant { $($field),* } = node else {
                    unreachable!("`serialize` hands a variant to its own function")
                };
                let len = [$(stringify!($field)),*].len();
                let mut out =
                    serializer.serialize_struct_variant("Node", index, stringify!($variant), len)?;
                $(out.serialize_field(stringify!($field), wrapped!($field $(: $wrap)?))?;)*
                out.end()
            }
        )*
    };
}

struct Optional<'a>(&'a Option<Box<Interactivity>>);

impl Serialize for Optional<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        crate::style::optional::serialize(self.0, serializer)
    }
}

struct Bytes<'a>(&'a Vec<u8>);

impl Serialize for Bytes<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        crate::codec::bin::serialize(self.0, serializer)
    }
}

by_variant! {
    unit: [Space],
    newtype: [Container, Text],
    fields: [
        RichText {
            id, style, text, runs, font_family_overrides, clickable_ranges, on_click, on_hover,
            tooltip, marks, language, code_line, drawn_ranges, children, aux_ranges,
        },
        Anchored { anchor, fit, position, position_mode, offset, children },
        UniformList {
            id, path, route, style, interactivity: Optional, count, measure_index, sizing,
            horizontal_sizing, y_flipped, scroll_request, revision, indices, children,
        },
        List {
            id, path, item_count, alignment, overdraw, sizing, following_tail, revision, commands,
            request_handler, scroll_handler, range_start, style, interactivity: Optional,
            children,
        },
        ResizeHandle {
            id, style, interactivity: Optional, on_press, on_release, on_drag, cursor, content,
            hold,
        },
        Deferred { priority, content },
        Sensor { id, style, on_bounds, child },
        Image {
            id, hash, data, label, image_style, loading, fallback, state_children, style,
            interactivity: Optional, plays,
        },
        Svg { id, source, transformation, label, style, interactivity: Optional },
        Field {
            id, multiline, value, cursor, generation, revision, tokens, claims, options,
            placeholder, secure, on_change, on_key, on_submit, style, marks, edge_claims,
            conceal, language, drawn_tokens, children,
        },
        Overlay { id, label, style, on_dismiss, children },
        Sheet { id, label, style, detents, on_dismiss, child, docks_below },
        Canvas { style, commands },
        Web { id, url, style, revision, commands, on_state, serves, on_socket, retired_on_open },
        Camera { id, style, device, mirror, object_fit, on_state, publish },
        Microphone {
            id, style, device, output, monitor, revision, commands, on_state, publish, muted,
            on_level,
        },
        Remote { id, style, track, media, on_state },
        Artifact { id, link, style, open },
        Screen { id, style, object_fit, on_state, publish, audio },
        Video { id, style, file, object_fit, paused, on_state, revision, commands },
        Embed { id, link, style, given: Bytes, on_ask, on_stopped, flows, retired_lend, fits, shares_layer, body },
        Sound { id, file, paused, on_state },
        SpotlightRow { id, row },
        Voices { id, room, hears, except },
    ],
}
