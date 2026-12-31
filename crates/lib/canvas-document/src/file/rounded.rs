//! Grida's reader and its schema have a vector's corner radius. Its writer leaves the field
//! out, so put it on a new VectorNode with the very same layer, network and paints. Offsets
//! in a FlatBuffer go forwards only: these tables and the list that names them have to stand
//! before those that the writer made.
use flatbuffers::{FlatBufferBuilder, Table, VOffsetT, WIPOffset};
use grida::node::schema::Node as Record;

use super::{Document, fbs, field, sure};

/// `ids` are the nodes that `canvas` has.
pub(super) fn written<'i>(
    document: &Document,
    canvas: Vec<u8>,
    mut ids: impl Iterator<Item = &'i String>,
) -> Vec<u8> {
    let radius = |id: &str| match document.nodes.get(id)?.record() {
        Record::Vector(vector) if vector.corner_radius != 0. => Some(vector.corner_radius),
        _ => None,
    };
    if !ids.any(|id| radius(id).is_some()) {
        return canvas;
    }
    // SAFETY: Grida's writer made these bytes just now.
    let Some(file) = (unsafe { sure(&canvas) }) else {
        return canvas;
    };
    let mut new = FlatBufferBuilder::with_capacity(canvas.len());
    // The original bytes follow the vector's length. Builder offsets count from the end.
    let data = new.create_vector(&canvas).value() - size_of::<u32>() as u32;
    let mut slots = Vec::new();
    for slot in file.nodes().into_iter().flatten() {
        let rounded = slot
            .node_as_vector_node()
            .and_then(|v| Some((v, radius(v.node().id().id())?)));
        let Some((vector, radius)) = rounded else {
            slots.push(WIPOffset::new(data - slot._tab.loc() as u32));
            continue;
        };
        let corner = fbs::CGRadius::new(radius, radius);
        let corner = fbs::CornerRadiusTrait::create(
            &mut new,
            &fbs::CornerRadiusTraitArgs {
                corner_radius: Some(&corner),
                corner_smoothing: 0.,
            },
        );
        let table = vector._tab;
        let args = fbs::VectorNodeArgs {
            node: kept(data, table, fbs::VectorNode::VT_NODE),
            layer: kept(data, table, fbs::VectorNode::VT_LAYER),
            stroke_geometry: kept(data, table, fbs::VectorNode::VT_STROKE_GEOMETRY),
            stroke_paints: kept(data, table, fbs::VectorNode::VT_STROKE_PAINTS),
            marker_start_shape: vector.marker_start_shape(),
            marker_end_shape: vector.marker_end_shape(),
            corner_radius: Some(corner),
            fill_paints: kept(data, table, fbs::VectorNode::VT_FILL_PAINTS),
            vector_network_data: kept(data, table, fbs::VectorNode::VT_VECTOR_NETWORK_DATA),
        };
        let vector = fbs::VectorNode::create(&mut new, &args);
        let slot = fbs::NodeSlotArgs {
            node_type: fbs::Node::VectorNode,
            node: Some(vector.as_union_value()),
        };
        slots.push(fbs::NodeSlot::create(&mut new, &slot));
    }
    let nodes = new.create_vector(&slots);
    let args = fbs::CanvasDocumentArgs {
        schema_version: kept(data, file._tab, fbs::CanvasDocument::VT_SCHEMA_VERSION),
        nodes: Some(nodes),
        scenes: kept(data, file._tab, fbs::CanvasDocument::VT_SCENES),
    };
    let document = fbs::CanvasDocument::create(&mut new, &args);
    let file = fbs::GridaFile::create(
        &mut new,
        &fbs::GridaFileArgs {
            document: Some(document),
        },
    );
    fbs::finish_grida_file_buffer(&mut new, file);
    new.finished_data().to_vec()
}

/// The same pointer, relative to the end instead of to the field in the checked table.
fn kept<T>(data: u32, table: Table<'_>, key: VOffsetT) -> Option<WIPOffset<T>> {
    if table.vtable().get(key) == 0 {
        return None;
    }
    let at = field(&table, key);
    let offset = table.buf()[at..at + size_of::<u32>()].try_into().ok()?;
    Some(WIPOffset::new(
        data - at as u32 - u32::from_le_bytes(offset),
    ))
}
