//! Markdown embeds are measured by Grida's Stylo/Skia HTML renderer, which the model leaves
//! out: a markdown node with no fixed height measures as zero.
use crate::runtime::font_repository::FontRepository;

pub struct NoImages;

pub fn markdown_to_styled_html(markdown: &str) -> String {
    markdown.to_owned()
}

pub fn measure_content_height(_html: &str, _width: f32, _fonts: &FontRepository, _images: &NoImages) -> Option<f32> {
    None
}
