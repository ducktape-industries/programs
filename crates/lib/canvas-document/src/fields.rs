//! A node of Grida's model field by field: whether two are the same, and what one is that two
//! writers changed. Every record is written out here with all its fields, so one that Grida adds to
//! stops compiling here before a merge could drop what it holds.
use grida::cg::types::{AttributedString, CGPoint, StyledTextRun, TextStyleRec};
use grida::math2::transform::AffineTransform;
use grida::node::schema::{
    AttributedTextNodeRec, BooleanPathOperationNodeRec, ContainerNodeRec, EllipseNodeRec,
    ErrorNodeRec, GroupNodeRec, HTMLEmbedNodeRec, ImageNodeRec, InitialContainerNodeRec,
    LayerEffects, LayoutChildStyle, LayoutContainerStyle, LayoutDimensionStyle,
    LayoutPositioningBasis, LineNodeRec, MarkdownEmbedNodeRec, Node as Record, PathNodeRec,
    PolygonNodeRec, RectangleNodeRec, RegularPolygonNodeRec, RegularStarPolygonNodeRec, Size,
    StrokeStyle, TextSpanNodeRec, TrayNodeRec, VectorNodeRec,
};
use grida::vectornetwork::{VectorNetwork, VectorNetworkLoop, VectorNetworkRegion};

/// What a change from one value to another makes of a value that may be a third by now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    /// It is made whatever stands there.
    Made,
    /// It is made only where what it goes from still stands.
    TakenBack,
}

impl Change {
    pub fn over<T: Clone>(self, now: &T, from: &T, to: &T, same: impl Fn(&T, &T) -> bool) -> T {
        let is_free = self == Change::Made || same(now, from);
        match is_free && !same(from, to) {
            true => to.clone(),
            false => now.clone(),
        }
    }

    pub fn value<T: Clone + PartialEq>(self, now: &T, from: &T, to: &T) -> T {
        self.over(now, from, to, T::eq)
    }
}

/// Something of fields that change each by itself.
pub trait Fields: Clone {
    fn is(&self, other: &Self) -> bool;

    fn changed(change: Change, now: &Self, from: &Self, to: &Self) -> Self;
}

/// The fields of a record: those that are one value each, then those that are fields again.
macro_rules! fields {
    ($($record:ident { $($value:ident)* $(; $($part:ident)*)? })*) => {$(
        impl Fields for $record {
            fn is(&self, other: &Self) -> bool {
                true $(&& self.$value == other.$value)* $($(&& self.$part.is(&other.$part))*)?
            }

            fn changed(change: Change, now: &Self, from: &Self, to: &Self) -> Self {
                $record {
                    $($value: change.value(&now.$value, &from.$value, &to.$value),)*
                    $($($part: Fields::changed(change, &now.$part, &from.$part, &to.$part),)*)?
                }
            }
        }
    )*};
}

/// What changes only as one: its writers changed the whole of it.
macro_rules! whole {
    ($record:ident, $same:expr) => {
        impl Fields for $record {
            fn is(&self, other: &Self) -> bool {
                $same(self, other)
            }

            fn changed(change: Change, now: &Self, from: &Self, to: &Self) -> Self {
                change.over(now, from, to, Self::is)
            }
        }
    };
}

fields! {
    InitialContainerNodeRec {
        active layout_mode layout_direction layout_wrap layout_main_axis_alignment
        layout_cross_axis_alignment padding layout_gap
    }
    ContainerNodeRec {
        active opacity blend_mode mask rotation position layout_child corner_radius
        corner_smoothing fills strokes stroke_width clip;
        layout_container layout_dimensions stroke_style effects
    }
    TrayNodeRec {
        active opacity blend_mode mask rotation position corner_radius corner_smoothing fills
        strokes stroke_width;
        layout_dimensions stroke_style
    }
    GroupNodeRec { active opacity blend_mode mask transform }
    ErrorNodeRec { active transform error opacity; size }
    RectangleNodeRec {
        active opacity blend_mode mask transform corner_radius corner_smoothing fills strokes
        stroke_width layout_child;
        size stroke_style effects
    }
    EllipseNodeRec {
        active opacity blend_mode mask transform fills strokes stroke_width inner_radius
        start_angle angle corner_radius layout_child;
        size stroke_style effects
    }
    PolygonNodeRec {
        active opacity blend_mode mask transform points corner_radius fills strokes stroke_width
        layout_child;
        stroke_style effects
    }
    RegularPolygonNodeRec {
        active opacity blend_mode mask transform point_count corner_radius fills strokes
        stroke_width layout_child;
        size stroke_style effects
    }
    RegularStarPolygonNodeRec {
        active opacity blend_mode mask transform point_count inner_radius corner_radius fills
        strokes stroke_width layout_child;
        size stroke_style effects
    }
    LineNodeRec {
        active opacity blend_mode mask transform strokes stroke_width stroke_cap
        stroke_miter_limit stroke_dash_array _data_stroke_align marker_start_shape
        marker_end_shape layout_child;
        size effects
    }
    TextSpanNodeRec {
        active transform width layout_child height text text_align text_align_vertical max_lines
        ellipsis fills strokes stroke_width stroke_align opacity blend_mode mask;
        text_style effects
    }
    AttributedTextNodeRec {
        active transform width layout_child height text_align text_align_vertical max_lines
        ellipsis fills strokes stroke_width stroke_align opacity blend_mode mask;
        attributed_string default_style effects
    }
    PathNodeRec {
        active opacity blend_mode mask transform fills data strokes stroke_width layout_child;
        stroke_style effects
    }
    VectorNodeRec {
        active opacity blend_mode mask transform corner_radius fills strokes stroke_width
        stroke_width_profile stroke_align stroke_cap stroke_join stroke_miter_limit
        stroke_dash_array marker_start_shape marker_end_shape layout_child;
        network effects
    }
    BooleanPathOperationNodeRec {
        active opacity blend_mode mask transform op corner_radius fills strokes stroke_width;
        stroke_style effects
    }
    ImageNodeRec {
        active opacity blend_mode mask transform corner_radius corner_smoothing fill strokes
        stroke_width image layout_child;
        size stroke_style effects
    }
    MarkdownEmbedNodeRec {
        active opacity blend_mode mask transform width height corner_radius markdown fills
        layout_child;
        effects
    }
    HTMLEmbedNodeRec {
        active opacity blend_mode mask transform corner_radius html fills layout_child;
        size effects
    }
    Size { width height }
    StrokeStyle { stroke_align stroke_cap stroke_join stroke_miter_limit stroke_dash_array }
    LayoutContainerStyle {
        layout_mode layout_direction layout_wrap layout_main_axis_alignment
        layout_cross_axis_alignment layout_padding layout_gap
    }
    LayoutDimensionStyle {
        layout_target_width layout_target_height layout_min_width layout_max_width
        layout_min_height layout_max_height layout_target_aspect_ratio
    }
    LayerEffects { blur backdrop_blur shadows glass noises }
    TextStyleRec {
        text_decoration font_family font_size font_weight font_width font_style_italic
        font_kerning font_optical_sizing font_features font_variations letter_spacing
        word_spacing line_height text_transform
    }
    StyledTextRun { start end fills strokes stroke_width stroke_align; style }
}

whole!(
    AttributedString,
    |one: &AttributedString, other: &AttributedString| {
        let AttributedString { text, runs } = one;
        *text == other.text
            && runs.len() == other.runs.len()
            && runs
                .iter()
                .zip(&other.runs)
                .all(|(one, other)| one.is(other))
    }
);

whole!(
    VectorNetwork,
    |one: &VectorNetwork, other: &VectorNetwork| {
        let VectorNetwork {
            vertices,
            segments,
            regions,
        } = one;
        *vertices == other.vertices
            && *segments == other.segments
            && regions.len() == other.regions.len()
            && (regions.iter().zip(&other.regions)).all(|(one, other)| is_one_region(one, other))
    }
);

fn is_one_region(one: &VectorNetworkRegion, other: &VectorNetworkRegion) -> bool {
    let VectorNetworkRegion {
        loops,
        fill_rule,
        fills,
    } = one;
    let loops = loops.iter().map(|VectorNetworkLoop(segments)| segments);
    loops.eq(other
        .loops
        .iter()
        .map(|VectorNetworkLoop(segments)| segments))
        && *fill_rule == other.fill_rule
        && *fills == other.fills
}

macro_rules! kinds {
    ($($kind:ident)*) => {
        impl Fields for Record {
            fn is(&self, other: &Self) -> bool {
                match (self, other) {
                    $((Record::$kind(one), Record::$kind(other)) => one.is(other),)*
                    _ => false,
                }
            }

            fn changed(change: Change, now: &Self, from: &Self, to: &Self) -> Self {
                match (now, from, to) {
                    $((Record::$kind(now), Record::$kind(from), Record::$kind(to)) => {
                        Record::$kind(Fields::changed(change, now, from, to))
                    })*
                    _ => change.over(now, from, to, Self::is),
                }
            }
        }
    };
}

kinds!(
    InitialContainer Container Error Group Tray Rectangle Ellipse Polygon RegularPolygon
    RegularStarPolygon Line TextSpan AttributedText Path Vector BooleanOperation Image
    MarkdownEmbed HTMLEmbed
);

/// Where a node stands in what holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    stands: Stands,
    child: Option<LayoutChildStyle>,
}

#[derive(Clone, Debug, PartialEq)]
enum Stands {
    Nowhere,
    Turned(AffineTransform),
    Laid(LayoutPositioningBasis),
}

macro_rules! places {
    (turned: $($turned:ident)*; held: $($held:ident)*; bare: $($bare:ident)*) => {
        pub fn place(record: &Record) -> Place {
            let (stands, child) = match record {
                $(Record::$turned(node) => {
                    (Stands::Turned(node.transform), node.layout_child.clone())
                })*
                $(Record::$held(node) => {
                    (node.transform.map_or(Stands::Nowhere, Stands::Turned), None)
                })*
                $(Record::$bare(node) => (Stands::Turned(node.transform), None),)*
                Record::Container(node) => {
                    (Stands::Laid(node.position.clone()), node.layout_child.clone())
                }
                Record::Tray(node) => (Stands::Laid(node.position.clone()), None),
                Record::InitialContainer(_) => (Stands::Nowhere, None),
            };
            Place { stands, child }
        }

        /// `record` put where another of its kind stands.
        pub fn put(record: &mut Record, place: Place) {
            let Place { stands, child } = place;
            match (record, stands) {
                $((Record::$turned(node), Stands::Turned(transform)) => {
                    node.transform = transform;
                    node.layout_child = child;
                })*
                $((Record::$held(node), Stands::Turned(transform)) => {
                    node.transform = Some(transform);
                }
                (Record::$held(node), Stands::Nowhere) => node.transform = None,)*
                $((Record::$bare(node), Stands::Turned(transform)) => node.transform = transform,)*
                (Record::Container(node), Stands::Laid(position)) => {
                    node.position = position;
                    node.layout_child = child;
                }
                (Record::Tray(node), Stands::Laid(position)) => node.position = position,
                _ => {}
            }
        }
    };
}

places! {
    turned: Rectangle Ellipse Polygon RegularPolygon RegularStarPolygon Line TextSpan
        AttributedText Path Vector Image MarkdownEmbed HTMLEmbed;
    held: Group BooleanOperation;
    bare: Error
}

/// Where the corner of a node lies in what holds it, before that is turned.
pub fn corner(record: &Record) -> [f32; 2] {
    match place(record).stands {
        Stands::Nowhere => [0., 0.],
        Stands::Turned(transform) => [transform.x(), transform.y()],
        Stands::Laid(position) => [position.x(), position.y()].map(Option::unwrap_or_default),
    }
}

/// Puts the corner of a node elsewhere in what holds it.
pub fn put_corner(record: &mut Record, [x, y]: [f32; 2]) {
    let mut place = place(record);
    place.stands = match place.stands {
        Stands::Laid(_) => Stands::Laid(LayoutPositioningBasis::Cartesian(CGPoint { x, y })),
        stands => {
            let mut transform = match stands {
                Stands::Turned(transform) => transform,
                _ => AffineTransform::default(),
            };
            transform.set_translation(x, y);
            Stands::Turned(transform)
        }
    };
    put(record, place);
}
