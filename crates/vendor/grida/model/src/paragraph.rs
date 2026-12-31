//! Stands in for Grida's Skia paragraph cache: layout asks it to measure text, and the host's
//! `TextMeasure` answers. Without one, text measures as zero.
use crate::cg::types::{AttributedString, TextAlign, TextStyleRec};
use crate::node::schema::NodeId;
use crate::runtime::font_repository::FontRepository;

#[derive(Clone, Copy, Debug, Default)]
pub struct LayoutMeasurements {
    pub height: f32,
    pub max_width: f32,
}

pub trait TextMeasure {
    fn measure(&mut self, text: &str, style: &TextStyleRec, align: &TextAlign, max_lines: Option<usize>, width: Option<f32>) -> LayoutMeasurements;
    fn measure_attributed(&mut self, attr: &AttributedString, align: &TextAlign, max_lines: Option<usize>, width: Option<f32>) -> LayoutMeasurements;
}

#[derive(Default)]
pub struct ParagraphCache {
    measure: Option<Box<dyn TextMeasure>>,
}

impl ParagraphCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(measure: Box<dyn TextMeasure>) -> Self {
        Self { measure: Some(measure) }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn measure(
        &mut self,
        text: &str,
        style: &TextStyleRec,
        align: &TextAlign,
        max_lines: &Option<usize>,
        _ellipsis: &Option<String>,
        width: Option<f32>,
        _fonts: &FontRepository,
        _id: Option<&NodeId>,
    ) -> LayoutMeasurements {
        self.measure
            .as_mut()
            .map(|m| m.measure(text, style, align, *max_lines, width))
            .unwrap_or_default()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn measure_attributed(
        &mut self,
        attr: &AttributedString,
        align: &TextAlign,
        max_lines: &Option<usize>,
        _ellipsis: &Option<String>,
        width: Option<f32>,
        _fonts: &FontRepository,
        _id: Option<&NodeId>,
    ) -> LayoutMeasurements {
        self.measure
            .as_mut()
            .map(|m| m.measure_attributed(attr, align, *max_lines, width))
            .unwrap_or_default()
    }
}
