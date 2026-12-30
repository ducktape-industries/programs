//! The desktop's documents: [`Block`]s drawn as elements, styled runs over one `StyledText` per
//! paragraph, links pressed through the caller's [`OnLink`], code as one text naming its language
//! on a bordered panel that scrolls sideways, which the host colours.
use std::ops::Range;

use view::prelude::*;
use view::{
    Div, FontStyle, FontWeight, HighlightStyle, Stateful, StrikethroughStyle, UnderlineStyle,
};

use view::wire::{Mark, TextMark};

use crate::{Block, DrawFence, Marker, OnLink, Text, id, marker_sign};

// A list item's marker column: room for a two-digit number and its dot.
const LIST_MARKER_W: Pixels = px(18.);

// Rich text for one paragraph: styled runs, links pressed through `on_link`.
fn rich(element_id: String, text: &Text, theme: &Theme, on_link: &OnLink) -> AnyElement {
    let mut links = Vec::new();
    let mut targets = Vec::new();
    let mut said = Vec::new();
    let mut drawn = Vec::new();
    let highlights: Vec<(Range<usize>, HighlightStyle)> = text
        .runs
        .iter()
        .map(|(range, marks)| {
            let mut style = HighlightStyle::default();
            if marks.bold {
                style.font_weight = Some(FontWeight::SEMIBOLD);
            }
            if marks.italic {
                style.font_style = Some(FontStyle::Italic);
            }
            if marks.strike {
                style.strikethrough = Some(StrikethroughStyle {
                    thickness: px(1.),
                    color: None,
                });
            }
            if marks.quiet {
                style.color = Some(theme.muted);
            }
            if marks.code {
                said.push(TextMark {
                    range: range.clone().into(),
                    mark: Mark::Code,
                });
            }
            if let Some(target) = &marks.link {
                match (on_link.draws)(target, &text.text[range.clone()]) {
                    Some(over) => drawn.push((range.clone(), over)),
                    None => {
                        style.color = Some(theme.link);
                        style.underline = Some(UnderlineStyle {
                            thickness: px(1.),
                            color: Some(theme.link),
                            wavy: false,
                        });
                    }
                }
                links.push(range.clone());
                targets.push(target.clone());
                said.extend((on_link.leads)(target).map(|address| TextMark {
                    range: range.clone().into(),
                    mark: Mark::Link(address),
                }));
            }
            (range.clone(), style)
        })
        .collect();
    let styled = StyledText::new(text.text.clone())
        .with_highlights(highlights)
        .with_marks(said);
    let words = InteractiveText::new(id(element_id), styled);
    let words =
        (drawn.into_iter()).fold(words, |words, (range, over)| words.draw_over(range, over));
    (on_link.heard_on(words, links, targets)).into_any_element()
}

// A markdown body that is not a file (a change's), its links pressed
// through `on_link`.
#[cfg(feature = "parse")]
pub fn render(
    name: &str,
    text: &str,
    theme: &Theme,
    on_link: &OnLink,
    fence: &mut DrawFence<'_>,
) -> AnyElement {
    render_blocks(name, &crate::parse(text), theme, on_link, fence)
}

// Blocks already made, drawn under the element `name`.
pub fn render_blocks(
    name: &str,
    blocks: &[Block],
    theme: &Theme,
    on_link: &OnLink,
    fence: &mut DrawFence<'_>,
) -> AnyElement {
    column(name, blocks, theme, on_link, fence)
        .gap(design::space::SM)
        .text_size(design::text::BODY)
        .text_color(theme.foreground)
        .into_any_element()
}

fn column(
    name: &str,
    blocks: &[Block],
    theme: &Theme,
    on_link: &OnLink,
    fence: &mut DrawFence<'_>,
) -> Stateful<Div> {
    let mut out = div()
        .id(id(name.to_owned()))
        .flex()
        .flex_col()
        .gap(design::space::SM);
    for (at, each) in blocks.iter().enumerate() {
        out = out.child(block(&format!("{name}-{at}"), each, theme, on_link, fence));
    }
    out
}

// One block under the element `key`, in the body text the caller sets: what
// a view that keeps blocks of its own draws each of them through.
pub fn block(
    key: &str,
    block: &Block,
    theme: &Theme,
    on_link: &OnLink,
    fence: &mut DrawFence<'_>,
) -> AnyElement {
    match block {
        Block::Heading(level, text) => {
            let size = match level {
                1 => design::text::TITLE,
                2 => design::text::SECTION,
                _ => design::text::BODY,
            };
            let mut heading = div()
                .id(id(format!("{key}-h")))
                .text_size(size)
                .font_weight(FontWeight::SEMIBOLD)
                .role(Role::Heading)
                .aria_level(*level)
                .pt(design::space::SM)
                .child(rich(key.to_owned(), text, theme, on_link));
            if *level <= 2 {
                heading = heading
                    .pb(design::space::XXS)
                    .border_b_1()
                    .border_color(theme.border);
            }
            heading.into_any_element()
        }
        Block::Paragraph(text) => rich(key.to_owned(), text, theme, on_link),
        Block::Item(marker, body) => item(key, marker, body, theme, on_link, fence),
        Block::Code(lang, text) => {
            fence(key, lang, text).unwrap_or_else(|| code(key, lang, text, theme))
        }
        Block::Quote(body) => div()
            .id(id(format!("{key}-quote")))
            .role(Role::Blockquote)
            .aria_label(say!(quote))
            .pl(design::space::MD)
            .border_l_1()
            .border_color(theme.border_strong)
            .text_color(theme.muted)
            .child(column(key, body, theme, on_link, fence))
            .into_any_element(),
        Block::Rule => div().h(px(1.)).bg(theme.border).into_any_element(),
        Block::Table(rows) => table(key, rows, theme, on_link),
    }
}

fn item(
    key: &str,
    marker: &Marker,
    body: &[Block],
    theme: &Theme,
    on_link: &OnLink,
    fence: &mut DrawFence<'_>,
) -> AnyElement {
    let is_item = |block: &Block| matches!(block, Block::Item(..));
    let said_until = body.iter().position(is_item).unwrap_or(body.len());
    let (said, under) = body.split_at(said_until);
    let line = div()
        .id(id(format!("{key}-li")))
        .flex()
        .gap(design::space::SM)
        .child(
            div()
                .id(id(format!("{key}-marker")))
                .flex_none()
                .min_w(LIST_MARKER_W)
                .whitespace_nowrap()
                .role(Role::ListMarker)
                .text_color(theme.muted)
                .font_family(design::fonts::FAMILY_MONO)
                .text_size(design::text::SECONDARY)
                .child(marker_sign(marker, theme)),
        )
        .child(
            column(key, said, theme, on_link, fence)
                .gap(design::space::XXS)
                .flex_1()
                .min_w(px(0.)),
        );
    if under.is_empty() {
        return line.into_any_element();
    }
    let under = under.iter().enumerate().map(|(at, each)| {
        let under_key = format!("{key}-under-{at}");
        let drawn = block(&format!("{under_key}-block"), each, theme, on_link, fence);
        match is_item(each) {
            true => div()
                .id(id(under_key))
                .pl(crate::NESTED_LIST_STEP)
                .child(drawn),
            false => div()
                .id(id(under_key))
                .flex()
                .gap(design::space::SM)
                .child(div().min_w(LIST_MARKER_W).flex_none())
                .child(div().flex_1().min_w(px(0.)).child(drawn)),
        }
    });
    div()
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .child(line)
        .children(under)
        .into_any_element()
}

// A fenced block: a bordered panel on `surface`, its text in monospace naming
// `lang` (a file name or a fence's language), scrolling sideways.
pub fn code(key: &str, lang: &str, text: &str, theme: &Theme) -> AnyElement {
    code_with(key, lang, text, None, theme)
}

pub fn code_with(
    key: &str,
    lang: &str,
    text: &str,
    end: Option<AnyElement>,
    theme: &Theme,
) -> AnyElement {
    let source = StyledText::new(text.trim_end_matches('\n').to_owned()).language(lang);
    let scrolled = div()
        .id(id(format!("{key}-code")))
        .role(Role::Group)
        .aria_label(crate::code_said(lang))
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .items_start()
        .p(design::space::SM)
        .overflow_x_scroll()
        .child(
            div()
                .font_family(design::fonts::FAMILY_MONO)
                .text_size(design::text::SECONDARY)
                .text_color(theme.foreground)
                .whitespace_nowrap()
                .child(source),
        );
    div()
        .id(id(format!("{key}-panel")))
        .flex()
        .items_start()
        .border_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .child(scrolled)
        .children(end)
        .into_any_element()
}

// A grid with a hairline around and between its cells, the header row first
// on `surface` and semibold. Each column is as wide as its words where they all
// fit; where one would be left less than its least, the table scrolls sideways.
fn table(key: &str, rows: &[Vec<Text>], theme: &Theme, on_link: &OnLink) -> AnyElement {
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let cells = rows.iter().enumerate().flat_map(|(r, row)| {
        (0..width).map(move |c| {
            let text = crate::cell(row, c);
            let drawn = div().id(id(format!("{key}-{r}-{c}-cell")));
            let head = &crate::cell(&rows[0], c).text;
            design::table_cell(drawn, (r, c), head, &text.text)
                .min_w(px(0.))
                .px(design::space::SM)
                .py(design::space::XXS)
                .when(r > 0, |cell| cell.border_t_1().border_color(theme.border))
                .when(c > 0, |cell| cell.border_l_1().border_color(theme.border))
                .when(r == 0, |cell| {
                    cell.bg(theme.surface).font_weight(FontWeight::SEMIBOLD)
                })
                .child(rich(format!("{key}-{r}-{c}"), text, theme, on_link))
        })
    });
    let insets = design::space::SM * 2.;
    let said = crate::ruled::said(rows);
    let least = design::least_table(said, design::POINTER.body, insets);
    let grid = div()
        .id(id(format!("{key}-table-grid")))
        .min_w(px(0.))
        .grid()
        .grid_cols_max_content(width as u16)
        .border_1()
        .border_color(theme.border)
        .children(cells.collect::<Vec<_>>());
    let table = design::table(div().id(id(format!("{key}-table"))), rows.len(), width);
    design::scrolled_table(table, &design::POINTER)
        .flex()
        .child(div().flex_1().min_w(least).flex().child(grid))
        .into_any_element()
}

/// A table between two rules (`ruled.rs`), its words as this design draws them.
pub fn ruled_table(key: &str, rows: &[Vec<Text>], theme: &Theme, on_link: &OnLink) -> AnyElement {
    let cell = |key: &str, words: &Text| rich(key.to_owned(), words, theme, on_link);
    crate::ruled::table(key, rows, cell, &design::POINTER, theme)
}

#[cfg(all(test, feature = "parse"))]
mod view_tests {
    use view::design;
    use view::testing::TestAppContext;
    use view::{
        Context, InteractiveElement, IntoElement, ParentElement, Render, Styled, View, Window,
    };

    // A document that keeps each destination its `OnLink` is handed.
    #[derive(Default, serde::Serialize, serde::Deserialize)]
    struct Doc {
        pressed: Vec<String>,
        held: Vec<String>,
    }

    impl View for Doc {
        const NAME: &'static str = "Doc";
    }

    impl Render for Doc {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = *cx.global::<view::Theme>();
            let doc = cx.weak_entity();
            let on_link = crate::OnLink::new(move |dest, _, cx| {
                doc.update(cx, |doc, cx| {
                    doc.pressed.push(dest.clone());
                    cx.notify();
                })
                .unwrap();
            });
            let doc = cx.weak_entity();
            let on_link = on_link.holding(move |dest, _, _, cx| {
                doc.update(cx, |doc, cx| {
                    doc.held.push(dest.clone());
                    cx.notify();
                })
                .unwrap();
            });
            super::render(
                "doc",
                "# Title\n\nSee [rfcs](duck://net-1/forge/rfcs), [local](../a.md) or https://x.example",
                &theme,
                &on_link,
                &mut crate::as_code,
            )
        }
    }

    // Every link of a paragraph presses, a bare URL among them, and hands
    // the caller its destination as written: where it goes (the host, or a
    // file of the repository) is the caller's to decide.
    #[test]
    fn a_pressed_link_hands_its_destination_to_the_caller() {
        let mut cx = TestAppContext::new();
        let doc = cx.open::<Doc>();
        cx.run_until_parked();
        assert!(cx.has_text("Title"));
        for index in 0..3 {
            cx.simulate_rich_click("doc-1", index);
        }
        assert_eq!(
            doc.read(|doc| doc.pressed.clone()),
            ["duck://net-1/forge/rfcs", "../a.md", "https://x.example"]
        );
    }

    #[test]
    fn a_held_link_hands_its_destination_to_the_caller_and_opens_nothing() {
        let mut cx = TestAppContext::new();
        let doc = cx.open::<Doc>();
        cx.run_until_parked();
        cx.simulate_rich_aux_click("doc-1", 1, &view::ClickEvent::default());
        let heard = doc.read(|doc| (doc.held.clone(), doc.pressed.clone()));
        assert_eq!(heard, (vec!["../a.md".to_owned()], Vec::new()));
    }

    #[test]
    fn a_links_words_are_marked_with_what_it_leads_to() {
        let mut cx = TestAppContext::new();
        cx.open::<Doc>();
        cx.run_until_parked();
        let view::wire::Node::RichText { text, marks, .. } = cx.node("doc-1") else {
            panic!("a paragraph is one run of words");
        };
        let marked = |link: &view::wire::TextMark| {
            let words = link.range.start as usize..link.range.end as usize;
            match &link.mark {
                view::wire::Mark::Link(leads) => Some((text[words].to_owned(), leads.clone())),
                _ => None,
            }
        };
        let links: Vec<_> = marks.iter().filter_map(marked).collect();
        let link = |words: &str, leads: &str| (words.to_owned(), leads.to_owned());
        assert_eq!(
            links,
            [
                link("rfcs", "duck://net-1/forge/rfcs"),
                link("local", "../a.md"),
                link("https://x.example", "https://x.example"),
            ]
        );
    }

    #[derive(Default, serde::Serialize, serde::Deserialize)]
    struct Nested;

    impl View for Nested {
        const NAME: &'static str = "Nested";
    }

    impl Render for Nested {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = *cx.global::<view::Theme>();
            let on_link = crate::OnLink::new(|_, _, _| {});
            super::render(
                "nested",
                "- a\n  - b\n\n  more about a",
                &theme,
                &on_link,
                &mut crate::as_code,
            )
        }
    }

    #[test]
    fn a_nested_item_steps_in_and_a_block_after_it_keeps_its_items_text_inset() {
        let mut cx = TestAppContext::new();
        cx.open::<Nested>();
        cx.run_until_parked();
        assert!(cx.has_text("more about a"), "{:?}", cx.texts());
        let mut stepped = view::div().pl(crate::NESTED_LIST_STEP);
        assert_eq!(
            cx.style("nested-0-under-0").padding.left,
            stepped.style().padding.left
        );
        let after = cx.node("nested-0-under-1");
        assert_eq!(
            after.children().len(),
            2,
            "a marker-wide gutter, then the block"
        );
        assert_eq!(cx.style("nested-0-under-1").padding.left, None);
    }

    #[derive(Default, serde::Serialize, serde::Deserialize)]
    struct Sheet;

    impl View for Sheet {
        const NAME: &'static str = "Sheet";
    }

    impl Render for Sheet {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = *cx.global::<view::Theme>();
            let on_link = crate::OnLink::new(|_, _, _| {});
            super::render(
                "sheet",
                "| # | Prefer this shape |\n|---|---|\n| 1 | A feature kind has one home; the registry only collects |",
                &theme,
                &on_link,
                &mut crate::as_code,
            )
        }
    }

    #[test]
    fn a_tables_columns_fit_their_content_and_its_cells_wrap() {
        let mut cx = TestAppContext::new();
        cx.open::<Sheet>();
        cx.run_until_parked();
        let mut max_content_columns = view::div().grid_cols_max_content(2);
        assert_eq!(
            cx.style("sheet-0-table-grid").grid_cols,
            max_content_columns.style().grid_cols
        );
        let cell_white_space: Vec<_> = cx
            .node("sheet-0-table-grid")
            .children()
            .iter()
            .map(|cell| {
                cell.style()
                    .map(|style| cx.styles()[style].text.white_space)
            })
            .collect();
        assert_eq!(cell_white_space, vec![Some(None); 4]);
        let around = cx.node("sheet-0-table").children()[0].style();
        let least = cx.styles()[around.expect("a style")].min_size.width;
        let long_column = design::least_column(design::POINTER.body).0 * design::ROOT as f32;
        assert!(view::testing::drawn_px(least) > Some(long_column));
    }

    #[test]
    fn a_table_says_how_much_it_holds_and_a_cell_its_columns_name() {
        let mut cx = TestAppContext::new();
        cx.open::<Sheet>();
        cx.run_until_parked();
        let heard = |key: &str| {
            let at = cx.interactivity(key);
            (
                at.role.unwrap(),
                at.aria.label.as_deref().map(str::to_owned),
            )
        };
        let said = |words: &str| Some(words.to_owned());
        assert_eq!(
            heard("sheet-0-table"),
            (view::Role::Table, said("1 row, 2 columns"))
        );
        assert_eq!(heard("sheet-0-0-1-cell").0, view::Role::ColumnHeader);
        assert_eq!(heard("sheet-0-1-0-cell"), (view::Role::Cell, said("1")));
        assert_eq!(
            heard("sheet-0-1-1-cell"),
            (
                view::Role::Cell,
                said("Prefer this shape: A feature kind has one home; the registry only collects")
            )
        );
    }

    #[derive(Default, serde::Serialize, serde::Deserialize)]
    struct Shapes;

    impl View for Shapes {
        const NAME: &'static str = "Shapes";
    }

    impl Render for Shapes {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = *cx.global::<view::Theme>();
            let on_link = crate::OnLink::new(|_, _, _| {});
            let doc = "```rust\nfn a() {}\n```\n\n> said once";
            let blocks = crate::parse(doc);
            let desktop =
                super::render_blocks("desktop", &blocks, &theme, &on_link, &mut crate::as_code);
            let phone = crate::phone::markdown(
                "phone",
                &blocks,
                &on_link,
                &mut crate::as_code,
                &view::design::TOUCH,
                &theme,
            );
            view::div().child(desktop).child(phone)
        }
    }

    #[test]
    fn a_code_panel_and_a_quote_say_what_they_are_on_both_designs() {
        let mut cx = TestAppContext::new();
        cx.open::<Shapes>();
        cx.run_until_parked();
        for design in ["desktop", "phone"] {
            let said = |part: &str| {
                cx.interactivity(&format!("{design}-{part}"))
                    .aria
                    .label
                    .clone()
            };
            assert_eq!(said("0-code").as_deref(), Some("Code, rust"));
            assert_eq!(said("1-quote").as_deref(), Some(view::say!(quote)));
        }
    }

    #[derive(Default, serde::Serialize, serde::Deserialize)]
    struct Copied;

    impl View for Copied {
        const NAME: &'static str = "Copied";
    }

    impl Render for Copied {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let page = view::Theme::light();
            let copy = |key: &'static str| Some(view::div().id(key).into_any_element());
            let boxed = |key: &str, end, theme: &view::Theme| {
                let touch = &view::design::TOUCH;
                crate::phone::code_box_with(key, "rust", "fn a() {}", end, touch, theme)
            };
            view::div()
                .child(boxed("copied", copy("copy"), &page))
                .child(boxed("bare", None, &page))
                .child(boxed("said", copy("copy-said"), &page.on_any_ground()))
        }
    }

    #[test]
    fn a_phones_code_takes_the_panels_width_and_what_ends_its_first_line_lies_over_it() {
        let mut cx = TestAppContext::new();
        cx.open::<Copied>();
        cx.run_until_parked();
        let over = cx.style("copied-end").position;
        assert_eq!(over, view::div().absolute().style().position);
        assert!(cx.find("copy").is_some());
        assert!(cx.find("bare-end").is_none());
        let after = |key: &str| {
            let after = cx.style(key).padding.right;
            view::testing::drawn_px(after.map(Into::into)).expect("in pixels")
        };
        let hit = view::design::TOUCH.hit.0 * view::design::ROOT as f32;
        assert_eq!(after("copied-code"), hit, "the line scrolls clear of it");
        assert!(after("bare-code") < hit);
        let page = view::Theme::light();
        assert_eq!(page.background.a, 1., "no letter shows through it");
        for key in ["copied", "said"] {
            let ground = cx.style(&format!("{key}-end-ground"));
            assert_eq!(ground.background, Some(page.background.into()), "{key}");
            assert!(ground.border_color.is_some(), "{key}: an edge");
        }
    }

    #[derive(Default, serde::Serialize, serde::Deserialize)]
    struct Fenced;

    impl View for Fenced {
        const NAME: &'static str = "Fenced";
    }

    impl Render for Fenced {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = *cx.global::<view::Theme>();
            let on_link = crate::OnLink::new(|_, _, _| {});
            let mut fence = |key: &str, lang: &str, text: &str| {
                let drawn = || view::div().child(format!("{key} drawn from {text}"));
                (lang == "mermaid").then(|| drawn().into_any_element())
            };
            let doc = "```mermaid\npie\n```\n\n- a\n\n  ```mermaid\n  gantt\n  ```\n\n> ```rust\n> fn a() {}\n> ```";
            let desktop = super::render("desktop", doc, &theme, &on_link, &mut fence);
            let phone = crate::phone::markdown(
                "phone",
                &crate::parse(doc),
                &on_link,
                &mut fence,
                &view::design::TOUCH,
                &theme,
            );
            view::div().child(desktop).child(phone)
        }
    }

    #[test]
    fn a_fence_the_caller_draws_stands_for_its_code_wherever_the_document_holds_it() {
        let mut cx = TestAppContext::new();
        cx.open::<Fenced>();
        cx.run_until_parked();
        let texts = cx.texts();
        let drawn = |design: &str| {
            let of = |text: &&String| text.starts_with(design) && text.contains("drawn from");
            texts.iter().filter(of).count()
        };
        assert_eq!((drawn("desktop"), drawn("phone")), (2, 2), "{texts:?}");
        let code = texts.iter().filter(|text| *text == "fn a() {}").count();
        assert_eq!(code, 2, "a fence it leaves is its code: {texts:?}");
    }
}
