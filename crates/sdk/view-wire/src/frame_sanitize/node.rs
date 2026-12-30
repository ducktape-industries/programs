use super::*;

pub(crate) fn sanitize_node(
    node: &mut Node,
    depth: usize,
    walk: &mut Walk,
    row: Option<usize>,
) -> Result<(), Refused> {
    if depth >= MAX_DEPTH {
        let cut = std::mem::replace(node, Node::empty());
        walk.cut(|cuts| &mut cuts.depth, usize::from(cut != Node::empty()));
        return Ok(());
    }
    let name = identity::segment(node.identity().cloned(), row);
    let is_named = name.is_some();
    if let Some(name) = name {
        name.validate_host()?;
        walk.place.path.push(name);
    }
    let opens_sheet = matches!(node, Node::Sheet { .. });
    if opens_sheet {
        if walk.in_tooltip {
            return Err("a sheet inside a tooltip".into());
        }
        if walk.in_sheet {
            return Err("a sheet inside a sheet".into());
        }
        if walk.sheet.replace(walk.place.clone()).is_some() {
            return Err("a second sheet in one frame".into());
        }
        walk.in_sheet = true;
    }
    sanitize_own(node, depth, walk)?;
    for child in 0..node.children().len() {
        let row = identity::row(node, child);
        walk.place.at.push(child as u32);
        sanitize_node(&mut node.children_mut()[child], depth + 1, walk, row)?;
        walk.place.at.pop();
    }
    if opens_sheet {
        walk.in_sheet = false;
    }
    if is_named {
        walk.place.path.pop();
    }
    Ok(())
}

/// What `node` itself says, its children left as they are but for the ones it has no place for.
pub(crate) fn sanitize_own(node: &mut Node, depth: usize, walk: &mut Walk) -> Result<(), Refused> {
    if let Some(interactivity) = node.interactivity_mut() {
        sanitize_interactivity(interactivity, walk)?;
        let is_below_root = depth > 0;
        if interactivity.on_back.is_some() & is_below_root {
            return Err("on_back below the root".into());
        }
        if interactivity.aria.active_descendant {
            walk.claims.push(walk.place.clone());
        }
    }
    sanitize_fields(node, walk)
}

fn sanitize_fields(node: &mut Node, walk: &mut Walk) -> Result<(), Refused> {
    match node {
        Node::ResizeHandle { style, hold, .. } => {
            walk.style(*style)?;
            *hold = hold.filter(crate::ResizeHold::holds);
        }
        Node::Container(crate::ContainerNode { style, .. })
        | Node::Sensor { style, .. }
        | Node::Text(crate::TextNode { style, .. }) => walk.style(*style)?,
        Node::Space
        | Node::Unknown { .. }
        | Node::Deferred { .. }
        | Node::Sound { .. }
        | Node::SpotlightRow { .. } => {}
        Node::Voices { room, .. } => crate::methods::check_live_room(room)?,
        Node::UniformList {
            id,
            path,
            style,
            count,
            measure_index,
            indices,
            children,
            ..
        } => {
            walk.style(*style)?;
            uniform_list_path(id, path, &walk.place.path)?;
            *measure_index = (*measure_index).min(count.saturating_sub(1));
            let cut = cut_uniform_rows(*count, indices, children);
            walk.cut(|cuts| &mut cuts.nodes, cut);
        }
        Node::List {
            path,
            item_count,
            overdraw,
            style,
            commands,
            range_start,
            children,
            ..
        } => {
            if *path != walk.place.path {
                return Err("list authored path is invalid".into());
            }
            for id in path.iter() {
                id.validate_host()?;
            }
            *overdraw = bounded(*overdraw);
            walk.style(*style)?;
            list_commands(commands, *item_count);
            *range_start = (*range_start).min(*item_count);
            cut_children(children, *item_count - *range_start, walk);
        }
        Node::Overlay {
            style, children, ..
        } => {
            walk.style(*style)?;
            cut_children(children, 2, walk);
        }
        Node::Sheet {
            style,
            detents,
            docks_below,
            ..
        } => {
            walk.style(*style)?;
            ascending_sheet_detents(detents)?;
            if docks_below.is_some_and(|width| !width.is_finite()) {
                return Err("a sheet docks below a finite width".into());
            }
        }
        Node::Canvas { style, commands } => {
            walk.style(*style)?;
            canvas::sanitize(commands);
        }
        Node::Web { style, .. }
        | Node::Camera { style, .. }
        | Node::Microphone { style, .. }
        | Node::Remote { style, .. }
        | Node::Screen { style, .. }
        | Node::Video { style, .. }
        | Node::Artifact { style, .. }
        | Node::Embed { style, .. } => walk.style(*style)?,
        Node::Anchored {
            fit,
            position,
            offset,
            ..
        } => {
            for point in [position, offset].into_iter().flatten() {
                for value in point {
                    *value = finite(*value);
                }
            }
            if let AnchoredFitMode::SnapToWindowWithMargin(edges) = fit {
                for edge in edges {
                    *edge = bounded(*edge);
                }
            }
        }
        Node::RichText {
            style,
            text,
            runs,
            font_family_overrides,
            clickable_ranges,
            marks,
            drawn_ranges,
            children,
            aux_ranges,
            ..
        } => {
            walk.style(*style)?;
            rich_text::sanitize(text, runs, font_family_overrides, clickable_ranges);
            rich_text::sanitize_aux(text, aux_ranges);
            crate::validate_marks(text, marks)?;
            rich_text::validate_drawn(text, drawn_ranges, children.len())?;
        }
        Node::Image {
            data,
            style,
            loading,
            fallback,
            state_children,
            ..
        } => {
            ImageData::sanitize(data);
            walk.style(*style)?;
            let expected = usize::from(*loading) + usize::from(*fallback);
            state_children.truncate(expected);
            if state_children.len() < expected {
                *loading = false;
                *fallback = false;
                state_children.clear();
            }
        }
        Node::Svg {
            transformation,
            style,
            ..
        } => {
            for value in &mut transformation.scale {
                *value = finite(*value);
            }
            for value in &mut transformation.translate {
                *value = finite(*value);
            }
            transformation.rotate = finite(transformation.rotate);
            walk.style(*style)?;
        }
        Node::Field {
            value,
            cursor,
            tokens,
            claims,
            style,
            marks,
            edge_claims,
            conceal,
            drawn_tokens,
            children,
            ..
        } => {
            crate::validate_field(value, *cursor, tokens, claims)?;
            crate::validate_marks(value, marks)?;
            crate::validate_conceal(value, tokens, conceal)?;
            crate::validate_edge_claims(edge_claims)?;
            walk.style(*style)?;
            if drawn_tokens.len() != children.len() {
                return Err("a field draws one child for each token id it names".into());
            }
        }
    }
    for track in node.live_tracks() {
        track.check()?;
    }
    Ok(())
}

fn ascending_sheet_detents(detents: &[f32]) -> Result<(), &'static str> {
    const MOST: usize = 8;
    if detents.len() > MOST {
        return Err("a sheet has at most eight detents");
    }
    if detents
        .iter()
        .any(|d| !d.is_finite() || !(0. ..=1.).contains(d) || *d == 0.)
    {
        return Err("a sheet detent is a fraction of the body");
    }
    if detents.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err("sheet detents ascend");
    }
    Ok(())
}

fn cut_children(children: &mut Vec<Node>, keep: usize, walk: &mut Walk) {
    let dropped: usize = children.iter().skip(keep).map(Node::count).sum();
    walk.cut(|cuts| &mut cuts.nodes, dropped);
    children.truncate(keep);
}

fn uniform_list_path(
    id: &ElementIdWire,
    path: &[ElementIdWire],
    authored_path: &[ElementIdWire],
) -> Result<(), &'static str> {
    if path.is_empty() || path.last() != Some(id) || path != authored_path {
        return Err("uniform-list authored path is invalid");
    }
    for ancestor in path {
        ancestor.validate_host()?;
    }
    Ok(())
}

fn cut_uniform_rows(count: usize, indices: &mut Vec<u32>, children: &mut Vec<Node>) -> usize {
    let is_paired = indices.len() == children.len();
    let is_within = |index: &u32| (*index as usize) < count;
    if is_paired & indices.iter().all(is_within) {
        return 0;
    }
    let (rows, unpaired) = (children.len(), indices.len());
    let mut cut: usize = children
        .drain(rows.min(unpaired)..)
        .map(|row| row.count())
        .sum();
    indices.truncate(children.len());
    let paired = indices.drain(..).zip(children.drain(..));
    let (kept, past): (Vec<_>, Vec<_>) = paired.partition(|(index, _)| is_within(index));
    cut += past.iter().map(|(_, row)| row.count()).sum::<usize>();
    (*indices, *children) = kept.into_iter().unzip();
    cut
}

fn list_commands(commands: &mut [ListCommand], item_count: usize) {
    for command in commands {
        match command {
            ListCommand::Reset { .. } => {}
            ListCommand::Splice { start, end, .. } => *end = (*end).max(*start),
            ListCommand::Remeasure { start, end } => {
                *start = (*start).min(item_count);
                *end = (*end).clamp(*start, item_count);
            }
            ListCommand::ScrollTo(offset) => {
                offset.item_ix = offset.item_ix.min(item_count);
                offset.offset_in_item = bounded(offset.offset_in_item);
            }
            ListCommand::ScrollToRevealItem(index) => {
                *index = (*index).min(item_count.saturating_sub(1));
            }
            ListCommand::ScrollToEnd
            | ListCommand::SetFollowMode { .. }
            | ListCommand::PauseFollowingTail => {}
        }
    }
}
