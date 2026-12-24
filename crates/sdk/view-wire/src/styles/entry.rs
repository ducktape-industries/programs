//! One table entry's bytes: a bitmap of the fields a `StyleRefinement` sets and those fields in
//! declaration order, a nested refinement with a bitmap of its own; then what came later, numbered
//! and with its length, so a build that does not know a field or a value passes over it alone.

use std::sync::Arc;

use gpui::{
    AbsoluteLength, AlignContent, AlignItems, Background, BorderStyle, BoxShadow, ColorSpace,
    CornersRefinement, CursorStyle, DefiniteLength, Display, EdgesRefinement, Fill, FlexDirection,
    FlexWrap, FontFallbacks, FontFeatures, FontStyle, FontWeight, GridLocation, GridPlacement,
    GridTemplate, GridTemplateMinSize, Hsla, Length, LinearColorStop, Overflow, Pixels,
    PointRefinement, Position, Rgba, SharedString, SizeRefinement, StrikethroughStyle,
    StyleRefinement, TextAlign, TextOverflow, TextStyleRefinement, UnderlineStyle, Visibility,
    WhiteSpace, px,
};

const CUT: &str = "a style entry ends before its fields do";

pub(super) struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], &'static str> {
        let (head, rest) = self.0.split_at_checked(len).ok_or(CUT)?;
        self.0 = rest;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], &'static str> {
        Ok(self.take(N)?.try_into().expect("N bytes were taken"))
    }
}

/// The bytes an entry is written into, and whether the last value put is one
/// the entry's first readers do not know.
struct Writer<'a> {
    bytes: &'a mut Vec<u8>,
    later: bool,
}

impl<'a> Writer<'a> {
    fn new(bytes: &'a mut Vec<u8>) -> Self {
        Self {
            bytes,
            later: false,
        }
    }

    fn push(&mut self, byte: u8) {
        self.bytes.push(byte);
    }

    fn extend_from_slice(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    fn tag(&mut self, tag: u8, first: u8) {
        self.later |= tag >= first;
        self.push(tag);
    }

    fn put_if(&mut self, wanted: impl Fn(bool) -> bool, put: impl FnOnce(&mut Self)) -> bool {
        let start = self.bytes.len();
        put(self);
        let kept = wanted(std::mem::take(&mut self.later));
        if !kept {
            self.bytes.truncate(start);
        }
        kept
    }
}

trait Value: Sized {
    fn put(&self, out: &mut Writer);
    fn get(input: &mut Reader) -> Result<Self, &'static str>;
}

trait Field: Sized {
    fn says(&self) -> bool;
    fn put_in_place(&self, out: &mut Writer) -> Placed;
    fn get_in_place(input: &mut Reader) -> Result<Self, &'static str>;
    fn put_later(&self, whole: bool, out: &mut Writer);
    fn get_later(&mut self, bytes: &[u8]) -> Result<(), &'static str>;
}

/// How much of a field the entry says in place.
#[derive(Clone, Copy, PartialEq)]
enum Placed {
    /// All of it.
    Whole,
    /// A nested refinement, less what it says later.
    Part,
    /// None of it: the value is one the first readers do not know.
    None,
}

impl<T: Value> Field for Option<T> {
    fn says(&self) -> bool {
        self.is_some()
    }
    fn put_in_place(&self, out: &mut Writer) -> Placed {
        let Some(value) = self else {
            return Placed::None;
        };
        match out.put_if(|later| !later, |out| value.put(out)) {
            true => Placed::Whole,
            false => Placed::None,
        }
    }
    fn get_in_place(input: &mut Reader) -> Result<Self, &'static str> {
        T::get(input).map(Some)
    }
    fn put_later(&self, whole: bool, out: &mut Writer) {
        if let Some(value) = self {
            out.put_if(|later| whole | later, |out| value.put(out));
        }
    }
    fn get_later(&mut self, bytes: &[u8]) -> Result<(), &'static str> {
        let mut input = Reader(bytes);
        let value = T::get(&mut input).ok().filter(|_| input.0.is_empty());
        if let Some(value) = value {
            *self = Some(value);
        }
        Ok(())
    }
}

trait Refinement: Default {
    const FIELDS: &'static [&'static str];
    const FIRST: usize;
    fn says_any(&self) -> bool;
    fn write_in_place(&self, out: &mut Writer) -> Placed;
    fn read_in_place(input: &mut Reader) -> Result<Self, &'static str>;
    fn write_later(&self, whole: bool, out: &mut Writer);
    fn read_later(&mut self, input: &mut Reader) -> Result<(), &'static str>;
}

fn put_numbered(out: &mut Writer, number: usize, put: impl FnOnce(&mut Writer)) {
    let mut bytes = Vec::new();
    put(&mut Writer::new(&mut bytes));
    if !bytes.is_empty() {
        put_seven_bit_count(out, number as u64);
        put_seven_bit_count(out, bytes.len() as u64);
        out.extend_from_slice(&bytes);
    }
}

fn get_numbered<'a>(input: &mut Reader<'a>) -> Result<(u64, &'a [u8]), &'static str> {
    let number = get_count(input)?;
    let len = usize::try_from(get_count(input)?).map_err(|_| CUT)?;
    Ok((number, input.take(len)?))
}

macro_rules! refinement {
    (($($bound:ident)?) $type:ty, $first:literal { $($field:ident),+ $(,)? } $($unsent:tt)*) => {
        impl<$($bound: Value + Clone + Default + std::fmt::Debug + PartialEq)?> Refinement for $type {
            const FIELDS: &'static [&'static str] = &[$(stringify!($field)),+];
            const FIRST: usize = $first;

            fn says_any(&self) -> bool {
                let Self { $($field,)+ $($unsent)* } = self;
                false $(| Field::says($field))+
            }

            fn write_in_place(&self, out: &mut Writer) -> Placed {
                let Self { $($field,)+ $($unsent)* } = self;
                let start = out.bytes.len();
                out.extend_from_slice(&[0; 8][..Self::FIRST.div_ceil(8)]);
                let (mut present, mut all, mut bit) = (0u64, true, 0);
                $(
                    if Field::says($field) {
                        let placed = match bit < Self::FIRST {
                            true => Field::put_in_place($field, out),
                            false => Placed::None,
                        };
                        present |= u64::from(placed != Placed::None) << bit;
                        all &= placed == Placed::Whole;
                    }
                    bit += 1;
                )+
                let _ = bit;
                let width = Self::FIRST.div_ceil(8);
                out.bytes[start..start + width].copy_from_slice(&present.to_le_bytes()[..width]);
                match all {
                    true => Placed::Whole,
                    false => Placed::Part,
                }
            }

            fn read_in_place(input: &mut Reader) -> Result<Self, &'static str> {
                let width = Self::FIRST.div_ceil(8);
                let mut bytes = [0; 8];
                bytes[..width].copy_from_slice(input.take(width)?);
                let present = u64::from_le_bytes(bytes);
                if present >> Self::FIRST != 0 {
                    return Err("a style entry sets a field its bitmap does not have");
                }
                let mut value = Self::default();
                let mut bit = 0;
                $(
                    if present >> bit & 1 == 1 {
                        value.$field = Field::get_in_place(input)?;
                    }
                    bit += 1;
                )+
                let _ = bit;
                Ok(value)
            }

            fn write_later(&self, whole: bool, out: &mut Writer) {
                let Self { $($field,)+ $($unsent)* } = self;
                let mut number = 0;
                $(
                    put_numbered(out, number, |out| {
                        Field::put_later($field, whole | (number >= Self::FIRST), out)
                    });
                    number += 1;
                )+
                let _ = number;
            }

            fn read_later(&mut self, input: &mut Reader) -> Result<(), &'static str> {
                let mut next = 0;
                while !input.0.is_empty() {
                    let (number, bytes) = get_numbered(input)?;
                    if number < next {
                        return Err("a style entry names a field twice or out of order");
                    }
                    next = number + 1;
                    let mut known = 0;
                    $(
                        if known == number {
                            Field::get_later(&mut self.$field, bytes)?;
                        }
                        known += 1;
                    )+
                    let _ = known;
                }
                Ok(())
            }
        }

        impl<$($bound: Value + Clone + Default + std::fmt::Debug + PartialEq)?> Field for $type {
            fn says(&self) -> bool {
                self.says_any()
            }
            fn put_in_place(&self, out: &mut Writer) -> Placed {
                self.write_in_place(out)
            }
            fn get_in_place(input: &mut Reader) -> Result<Self, &'static str> {
                Self::read_in_place(input)
            }
            fn put_later(&self, whole: bool, out: &mut Writer) {
                self.write_later(whole, out);
            }
            fn get_later(&mut self, bytes: &[u8]) -> Result<(), &'static str> {
                self.read_later(&mut Reader(bytes))
            }
        }
    };
}

refinement!(() StyleRefinement, 36 {
    display,
    visibility,
    overflow,
    scrollbar_width,
    allow_concurrent_scroll,
    restrict_scroll_to_axis,
    position,
    inset,
    size,
    min_size,
    max_size,
    aspect_ratio,
    margin,
    padding,
    border_widths,
    align_items,
    align_self,
    align_content,
    justify_content,
    gap,
    flex_direction,
    flex_wrap,
    flex_basis,
    flex_grow,
    flex_shrink,
    background,
    border_color,
    border_style,
    corner_radii,
    box_shadow,
    text,
    mouse_cursor,
    opacity,
    grid_cols,
    grid_rows,
    grid_location,
}
#[cfg(debug_assertions)]
debug: _,
#[cfg(debug_assertions)]
debug_below: _,
);
refinement!(() TextStyleRefinement, 16 {
    color,
    font_family,
    font_features,
    font_fallbacks,
    font_size,
    line_height,
    font_weight,
    font_style,
    background_color,
    underline,
    strikethrough,
    white_space,
    text_overflow,
    text_align,
    line_clamp,
    retired_letter_spacing,
});
refinement!((T) EdgesRefinement<T>, 4 { top, right, bottom, left });
refinement!((T) SizeRefinement<T>, 2 { width, height });
refinement!((T) PointRefinement<T>, 2 { x, y });
refinement!((T) CornersRefinement<T>, 4 {
    top_left,
    top_right,
    bottom_right,
    bottom_left,
});

pub(super) const EMPTY: [u8; StyleRefinement::FIRST.div_ceil(8)] =
    [0; StyleRefinement::FIRST.div_ceil(8)];

pub(super) fn write(style: &StyleRefinement, out: &mut Vec<u8>) {
    write_refinement(style, out);
}

pub(super) fn read(bytes: &[u8]) -> Result<StyleRefinement, &'static str> {
    read_refinement(bytes)
}

fn write_refinement<T: Refinement>(value: &T, out: &mut Vec<u8>) {
    let mut out = Writer::new(out);
    if value.write_in_place(&mut out) != Placed::Whole {
        value.write_later(false, &mut out);
    }
}

fn read_refinement<T: Refinement>(bytes: &[u8]) -> Result<T, &'static str> {
    let mut input = Reader(bytes);
    let mut value = T::read_in_place(&mut input)?;
    value.read_later(&mut input)?;
    Ok(value)
}

pub(super) fn fields() -> [(&'static str, usize, &'static [&'static str]); 6] {
    [
        (
            "StyleRefinement",
            StyleRefinement::FIRST,
            StyleRefinement::FIELDS,
        ),
        (
            "TextStyleRefinement",
            TextStyleRefinement::FIRST,
            TextStyleRefinement::FIELDS,
        ),
        (
            "EdgesRefinement",
            EdgesRefinement::<Length>::FIRST,
            EdgesRefinement::<Length>::FIELDS,
        ),
        (
            "SizeRefinement",
            SizeRefinement::<Length>::FIRST,
            SizeRefinement::<Length>::FIELDS,
        ),
        (
            "PointRefinement",
            PointRefinement::<Overflow>::FIRST,
            PointRefinement::<Overflow>::FIELDS,
        ),
        (
            "CornersRefinement",
            CornersRefinement::<AbsoluteLength>::FIRST,
            CornersRefinement::<AbsoluteLength>::FIELDS,
        ),
    ]
}

fn put_seven_bit_count(out: &mut Writer, mut count: u64) {
    while count >= 0x80 {
        out.push(count as u8 | 0x80);
        count >>= 7;
    }
    out.push(count as u8);
}

fn get_count(input: &mut Reader) -> Result<u64, &'static str> {
    let mut count = 0;
    for shift in (0..64).step_by(7) {
        let [byte] = input.array()?;
        count |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok(count);
        }
    }
    Err("a style entry's count does not end")
}

fn put_list<T>(out: &mut Writer, items: &[T], put: impl Fn(&T, &mut Writer)) {
    put_seven_bit_count(out, items.len() as u64);
    for item in items {
        put(item, out);
    }
}

fn get_list<T>(
    input: &mut Reader,
    get: impl Fn(&mut Reader) -> Result<T, &'static str>,
) -> Result<Vec<T>, &'static str> {
    let mut items = Vec::new();
    for _ in 0..get_count(input)? {
        items.push(get(input)?);
    }
    Ok(items)
}

impl Value for f32 {
    fn put(&self, out: &mut Writer) {
        out.extend_from_slice(&self.to_le_bytes());
    }
    fn get(input: &mut Reader) -> Result<Self, &'static str> {
        input.array().map(f32::from_le_bytes)
    }
}

impl Value for bool {
    fn put(&self, out: &mut Writer) {
        out.push(u8::from(*self));
    }
    fn get(input: &mut Reader) -> Result<Self, &'static str> {
        match input.array()? {
            [0] => Ok(false),
            [1] => Ok(true),
            _ => Err("a style entry's flag is neither set nor clear"),
        }
    }
}

impl Value for usize {
    fn put(&self, out: &mut Writer) {
        put_seven_bit_count(out, *self as u64);
    }
    fn get(input: &mut Reader) -> Result<Self, &'static str> {
        Ok(usize::try_from(get_count(input)?).unwrap_or(usize::MAX))
    }
}

impl Value for String {
    fn put(&self, out: &mut Writer) {
        put_seven_bit_count(out, self.len() as u64);
        out.extend_from_slice(self.as_bytes());
    }
    fn get(input: &mut Reader) -> Result<Self, &'static str> {
        let len = usize::try_from(get_count(input)?).map_err(|_| CUT)?;
        String::from_utf8(input.take(len)?.to_vec())
            .map_err(|_| "a style entry's text is not UTF-8")
    }
}

impl Value for SharedString {
    fn put(&self, out: &mut Writer) {
        put_seven_bit_count(out, self.len() as u64);
        out.extend_from_slice(self.as_bytes());
    }
    fn get(input: &mut Reader) -> Result<Self, &'static str> {
        String::get(input).map(Into::into)
    }
}

impl Value for Pixels {
    fn put(&self, out: &mut Writer) {
        f32::from(*self).put(out);
    }
    fn get(input: &mut Reader) -> Result<Self, &'static str> {
        f32::get(input).map(px)
    }
}

impl Value for Hsla {
    fn put(&self, out: &mut Writer) {
        for channel in [self.h, self.s, self.l, self.a] {
            channel.put(out);
        }
    }
    fn get(input: &mut Reader) -> Result<Self, &'static str> {
        let [h, s, l, a] = [(); 4].map(|()| f32::get(input));
        let color = Rgba::from(Hsla {
            h: h?,
            s: s?,
            l: l?,
            a: a?,
        });
        let channels = [color.r, color.g, color.b, color.a].map(|c| (c * 255.0).round() as u8);
        Ok(gpui::rgba(u32::from_be_bytes(channels)).into())
    }
}

const PIXELS: u8 = 0;
const REMS: u8 = 1;
const FRACTION: u8 = 2;
const AUTO: u8 = 3;

fn put_length(out: &mut Writer, unit: u8, amount: f32) {
    out.tag(unit, 4);
    amount.put(out);
}

impl Value for AbsoluteLength {
    fn put(&self, out: &mut Writer) {
        match self {
            Self::Pixels(pixels) => put_length(out, PIXELS, f32::from(*pixels)),
            Self::Rems(rems) => put_length(out, REMS, rems.0),
        }
    }
    fn get(input: &mut Reader) -> Result<Self, &'static str> {
        match DefiniteLength::get(input)? {
            DefiniteLength::Absolute(length) => Ok(length),
            DefiniteLength::Fraction(_) => Err("a fraction where a style takes pixels or rems"),
        }
    }
}

impl Value for DefiniteLength {
    fn put(&self, out: &mut Writer) {
        match self {
            Self::Absolute(length) => length.put(out),
            Self::Fraction(fraction) => put_length(out, FRACTION, *fraction),
        }
    }
    fn get(input: &mut Reader) -> Result<Self, &'static str> {
        match Length::get(input)? {
            Length::Definite(length) => Ok(length),
            Length::Auto => Err("auto where a style takes a length"),
        }
    }
}

impl Value for Length {
    fn put(&self, out: &mut Writer) {
        match self {
            Self::Definite(length) => length.put(out),
            Self::Auto => put_length(out, AUTO, 0.),
        }
    }
    fn get(input: &mut Reader) -> Result<Self, &'static str> {
        let [unit] = input.array()?;
        let amount = f32::get(input)?;
        match unit {
            PIXELS => Ok(px(amount).into()),
            REMS => Ok(gpui::rems(amount).into()),
            FRACTION => Ok(gpui::relative(amount).into()),
            AUTO => Ok(Self::Auto),
            _ => Err("a style entry's length has no such unit"),
        }
    }
}

macro_rules! tags {
    ($($type:ident, $first:literal { $($variant:ident),+ $(,)? })+) => {$(
        impl Value for $type {
            fn put(&self, out: &mut Writer) {
                match self {
                    $(Self::$variant => {})+
                }
                out.tag(*self as u8, $first);
            }
            fn get(input: &mut Reader) -> Result<Self, &'static str> {
                let [tag] = input.array()?;
                [$(Self::$variant),+]
                    .into_iter()
                    .find(|variant| *variant as u8 == tag)
                    .ok_or(concat!("a style entry names no ", stringify!($type)))
            }
        }
    )+};
}

tags! {
    Display, 4 { Block, Flex, Grid, None }
    Visibility, 2 { Visible, Hidden }
    Overflow, 4 { Visible, Clip, Hidden, Scroll }
    Position, 2 { Relative, Absolute }
    AlignItems, 7 { Start, End, FlexStart, FlexEnd, Center, Baseline, Stretch }
    AlignContent, 9 {
        Start, End, FlexStart, FlexEnd, Center, Stretch, SpaceBetween, SpaceEvenly, SpaceAround,
    }
    FlexDirection, 4 { Row, Column, RowReverse, ColumnReverse }
    FlexWrap, 3 { NoWrap, Wrap, WrapReverse }
    BorderStyle, 2 { Solid, Dashed }
    FontStyle, 3 { Normal, Italic, Oblique }
    WhiteSpace, 2 { Normal, Nowrap }
    TextAlign, 3 { Left, Center, Right }
    GridTemplateMinSize, 3 { Zero, MinContent, MaxContent }
    ColorSpace, 2 { Srgb, Oklab }
    CursorStyle, 21 {
        Arrow, IBeam, Crosshair, ClosedHand, OpenHand, PointingHand, ResizeLeft, ResizeRight,
        ResizeLeftRight, ResizeUp, ResizeDown, ResizeUpDown, ResizeUpLeftDownRight,
        ResizeUpRightDownLeft, ResizeColumn, ResizeRow, IBeamCursorForVerticalLayout,
        OperationNotAllowed, DragLink, DragCopy, ContextualMenu,
    }
}

impl Value for FontWeight {
    fn put(&self, out: &mut Writer) {
        self.0.put(out);
    }
    fn get(input: &mut Reader) -> Result<Self, &'static str> {
        f32::get(input).map(Self)
    }
}

impl Value for FontFeatures {
    fn put(&self, out: &mut Writer) {
        put_list(out, &self.0, |(tag, value), out| {
            tag.put(out);
            out.extend_from_slice(&value.to_le_bytes());
        });
    }
    fn get(input: &mut Reader) -> Result<Self, &'static str> {
        let features = get_list(input, |input| {
            Ok((String::get(input)?, u32::from_le_bytes(input.array()?)))
        })?;
        Ok(Self(Arc::new(features)))
    }
}

impl Value for FontFallbacks {
    fn put(&self, out: &mut Writer) {
        put_list(out, &self.0, String::put);
    }
    fn get(input: &mut Reader) -> Result<Self, &'static str> {
        Ok(Self(Arc::new(get_list(input, String::get)?)))
    }
}

impl Value for UnderlineStyle {
    fn put(&self, out: &mut Writer) {
        let Self {
            thickness,
            color,
            wavy,
        } = self;
        thickness.put(out);
        wavy.put(out);
        put_presence_and_value(out, color);
    }
    fn get(input: &mut Reader) -> Result<Self, &'static str> {
        Ok(Self {
            thickness: Value::get(input)?,
            wavy: Value::get(input)?,
            color: get_optional(input)?,
        })
    }
}

impl Value for StrikethroughStyle {
    fn put(&self, out: &mut Writer) {
        let Self { thickness, color } = self;
        thickness.put(out);
        put_presence_and_value(out, color);
    }
    fn get(input: &mut Reader) -> Result<Self, &'static str> {
        Ok(Self {
            thickness: Value::get(input)?,
            color: get_optional(input)?,
        })
    }
}

fn put_presence_and_value<T: Value>(out: &mut Writer, value: &Option<T>) {
    value.is_some().put(out);
    if let Some(value) = value {
        value.put(out);
    }
}

fn get_optional<T: Value>(input: &mut Reader) -> Result<Option<T>, &'static str> {
    bool::get(input)?.then(|| T::get(input)).transpose()
}

impl Value for TextOverflow {
    fn put(&self, out: &mut Writer) {
        let (tag, ellipsis) = match self {
            Self::Truncate(ellipsis) => (0, ellipsis),
            Self::TruncateStart(ellipsis) => (1, ellipsis),
            Self::TruncateMiddle(ellipsis) => (2, ellipsis),
        };
        out.tag(tag, 3);
        ellipsis.put(out);
    }
    fn get(input: &mut Reader) -> Result<Self, &'static str> {
        let [tag] = input.array()?;
        let ellipsis = SharedString::get(input)?;
        match tag {
            0 => Ok(Self::Truncate(ellipsis)),
            1 => Ok(Self::TruncateStart(ellipsis)),
            2 => Ok(Self::TruncateMiddle(ellipsis)),
            _ => Err("a style entry names no TextOverflow"),
        }
    }
}

impl Value for Vec<BoxShadow> {
    fn put(&self, out: &mut Writer) {
        put_list(out, self, |shadow, out| {
            let BoxShadow {
                color,
                offset,
                blur_radius,
                spread_radius,
                inset,
            } = shadow;
            color.put(out);
            for length in [offset.x, offset.y, *blur_radius, *spread_radius] {
                length.put(out);
            }
            inset.put(out);
        });
    }
    fn get(input: &mut Reader) -> Result<Self, &'static str> {
        get_list(input, |input| {
            Ok(BoxShadow {
                color: Value::get(input)?,
                offset: gpui::point(Value::get(input)?, Value::get(input)?),
                blur_radius: Value::get(input)?,
                spread_radius: Value::get(input)?,
                inset: Value::get(input)?,
            })
        })
    }
}

const SOLID: u8 = 0;
const LINEAR_GRADIENT: u8 = 1;
const PATTERN: u8 = 2;
const BACKGROUNDS: u8 = 3;

impl Value for Fill {
    fn put(&self, out: &mut Writer) {
        let Self::Color(background) = self;
        if let Some(color) = background.as_solid() {
            out.tag(SOLID, BACKGROUNDS);
            color.put(out);
        } else if let Some((angle, stops, space)) = background.as_linear_gradient() {
            out.tag(LINEAR_GRADIENT, BACKGROUNDS);
            angle.put(out);
            for LinearColorStop { color, percentage } in stops {
                color.put(out);
                percentage.put(out);
            }
            space.put(out);
        } else {
            out.tag(PATTERN, BACKGROUNDS);
        }
    }
    fn get(input: &mut Reader) -> Result<Self, &'static str> {
        let background: Background = match input.array()? {
            [SOLID] => Hsla::get(input)?.into(),
            [LINEAR_GRADIENT] => {
                let angle = f32::get(input)?;
                let [from, to] = [(); 2].map(|()| {
                    Ok::<_, &'static str>(gpui::linear_color_stop(
                        Hsla::get(input)?,
                        f32::get(input)?,
                    ))
                });
                gpui::linear_gradient(angle, from?, to?).color_space(Value::get(input)?)
            }
            [PATTERN] => return Err("a pattern background does not cross the view wire"),
            _ => return Err("a style entry names no background"),
        };
        Ok(Self::Color(background))
    }
}

impl Value for GridTemplate {
    fn put(&self, out: &mut Writer) {
        let Self { repeat, min_size } = self;
        out.extend_from_slice(&repeat.to_le_bytes());
        min_size.put(out);
    }
    fn get(input: &mut Reader) -> Result<Self, &'static str> {
        Ok(Self {
            repeat: u16::from_le_bytes(input.array()?),
            min_size: Value::get(input)?,
        })
    }
}

const LINE: u8 = 0;
const SPAN: u8 = 1;
const PLACED_AUTO: u8 = 2;

impl Value for GridPlacement {
    fn put(&self, out: &mut Writer) {
        let (tag, bytes) = match self {
            Self::Line(line) => (LINE, line.to_le_bytes()),
            Self::Span(span) => (SPAN, span.to_le_bytes()),
            Self::Auto => (PLACED_AUTO, [0; 2]),
        };
        out.tag(tag, 3);
        out.extend_from_slice(&bytes);
    }
    fn get(input: &mut Reader) -> Result<Self, &'static str> {
        let [tag] = input.array()?;
        let bytes = input.array()?;
        match tag {
            LINE => Ok(Self::Line(i16::from_le_bytes(bytes))),
            SPAN => Ok(Self::Span(u16::from_le_bytes(bytes))),
            PLACED_AUTO => Ok(Self::Auto),
            _ => Err("a style entry names no grid placement"),
        }
    }
}

impl Value for GridLocation {
    fn put(&self, out: &mut Writer) {
        let Self { row, column } = self;
        for placement in [row.start, row.end, column.start, column.end] {
            placement.put(out);
        }
    }
    fn get(input: &mut Reader) -> Result<Self, &'static str> {
        let [row_start, row_end, column_start, column_end] =
            [(); 4].map(|()| GridPlacement::get(input));
        Ok(Self {
            row: row_start?..row_end?,
            column: column_start?..column_end?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Shape {
        Round,
        Square,
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum GrownShape {
        Round,
        Square,
        Star,
    }

    tags! {
        Shape, 2 { Round, Square }
        GrownShape, 2 { Round, Square, Star }
    }

    #[derive(Clone, Debug, Default, PartialEq)]
    struct Inner {
        size: Option<f32>,
    }

    #[derive(Clone, Debug, Default, PartialEq)]
    struct GrownInner {
        size: Option<f32>,
        depth: Option<f32>,
    }

    #[derive(Clone, Debug, Default, PartialEq)]
    struct Outer {
        shape: Option<Shape>,
        inner: Inner,
        width: Option<f32>,
    }

    #[derive(Clone, Debug, Default, PartialEq)]
    struct GrownOuter {
        shape: Option<GrownShape>,
        inner: GrownInner,
        width: Option<f32>,
        shine: Option<bool>,
        around: GrownInner,
    }

    refinement!(() Inner, 1 { size });
    refinement!(() GrownInner, 1 { size, depth });
    refinement!(() Outer, 3 { shape, inner, width });
    refinement!(() GrownOuter, 3 { shape, inner, width, shine, around });

    fn grown() -> GrownOuter {
        GrownOuter {
            shape: Some(GrownShape::Star),
            inner: GrownInner {
                size: Some(2.),
                depth: Some(3.),
            },
            width: Some(4.),
            shine: Some(true),
            around: GrownInner {
                size: None,
                depth: Some(5.),
            },
        }
    }

    fn written<T: Refinement>(value: &T) -> Vec<u8> {
        let mut out = Vec::new();
        write_refinement(value, &mut out);
        out
    }

    #[test]
    fn a_reader_built_before_loses_only_the_fields_and_values_that_came_later() {
        let bytes = written(&grown());
        assert_eq!(read_refinement(&bytes), Ok(grown()));
        let before = Outer {
            shape: None,
            inner: Inner { size: Some(2.) },
            width: Some(4.),
        };
        assert_eq!(read_refinement(&bytes), Ok(before));
    }

    #[test]
    fn a_reader_built_after_reads_what_an_earlier_build_wrote() {
        let before = Outer {
            shape: Some(Shape::Square),
            inner: Inner { size: Some(2.) },
            width: Some(4.),
        };
        let after = GrownOuter {
            shape: Some(GrownShape::Square),
            inner: GrownInner {
                size: Some(2.),
                depth: None,
            },
            width: Some(4.),
            ..Default::default()
        };
        assert_eq!(read_refinement(&written(&before)), Ok(after.clone()));
        assert_eq!(written(&after), written(&before));
    }

    #[test]
    fn a_seventeenth_text_field_is_passed_over_and_the_text_style_stands() {
        let mut style = StyleRefinement::default();
        style.text.font_size = Some(px(13.).into());
        style.opacity = Some(0.5);
        let mut bytes = Vec::new();
        write(&style, &mut bytes);
        assert_eq!(StyleRefinement::FIELDS[30], "text");
        assert_eq!(TextStyleRefinement::FIELDS.len(), 16);
        bytes.extend([30, 4, 16, 2, 0xaa, 0xbb]);
        assert_eq!(read(&bytes), Ok(style));
    }

    #[test]
    fn a_later_value_of_a_known_field_is_passed_over_and_a_known_one_is_taken() {
        let mut style = StyleRefinement {
            opacity: Some(0.5),
            ..StyleRefinement::default()
        };
        let mut bytes = Vec::new();
        write(&style, &mut bytes);
        assert_eq!(StyleRefinement::FIELDS[31], "mouse_cursor");
        let with = |cursor: u8| [&bytes[..], &[31, 1, cursor]].concat();
        assert_eq!(read(&with(200)), Ok(style.clone()));
        style.mouse_cursor = Some(CursorStyle::IBeam);
        assert_eq!(read(&with(CursorStyle::IBeam as u8)), Ok(style));
    }

    #[test]
    fn what_came_later_is_refused_out_of_order_or_cut() {
        let empty = EMPTY.to_vec();
        for (tail, refusal) in [
            (
                &[40, 0, 40, 0][..],
                "a style entry names a field twice or out of order",
            ),
            (
                &[41, 0, 40, 0][..],
                "a style entry names a field twice or out of order",
            ),
            (&[40, 3, 1][..], CUT),
        ] {
            assert_eq!(read(&[&empty[..], tail].concat()), Err(refusal), "{tail:?}");
        }
    }
}
