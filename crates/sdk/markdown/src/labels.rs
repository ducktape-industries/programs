//! A document's bare links, each a run that reads as its own address, and the document with each
//! of them drawn as the label its program gave it, pressed as before. `redrawn` is the same for any
//! words of a document that are drawn otherwise than they are written.
use crate::{Block, Marks, Text};

pub fn bare_links(blocks: &[Block]) -> Vec<String> {
    let mut links = Vec::new();
    visit(blocks, &mut |text| {
        links.extend(bare(text).map(str::to_owned));
    });
    links
}

pub fn labelled(blocks: &[Block], label: &dyn Fn(&str) -> Option<String>) -> Vec<Block> {
    redrawn(blocks, &|shown, marks| {
        let link = marks.link.as_deref().filter(|link| *link == shown)?;
        label(link)
    })
}

/// The document with each run of its words, marked or not, drawn as what `drawn` gives for it. Its
/// code blocks stay as they are.
pub fn redrawn(blocks: &[Block], drawn: &dyn Fn(&str, &Marks) -> Option<String>) -> Vec<Block> {
    blocks
        .iter()
        .map(|block| match block {
            Block::Heading(level, text) => Block::Heading(*level, text_redrawn(text, drawn)),
            Block::Paragraph(text) => Block::Paragraph(text_redrawn(text, drawn)),
            Block::Item(marker, body) => Block::Item(marker.clone(), redrawn(body, drawn)),
            Block::Quote(body) => Block::Quote(redrawn(body, drawn)),
            Block::Table(rows) => Block::Table(
                rows.iter()
                    .map(|row| row.iter().map(|cell| text_redrawn(cell, drawn)).collect())
                    .collect(),
            ),
            Block::Code(..) | Block::Rule => block.clone(),
        })
        .collect()
}

fn visit(blocks: &[Block], each: &mut dyn FnMut(&Text)) {
    for block in blocks {
        match block {
            Block::Heading(_, text) | Block::Paragraph(text) => each(text),
            Block::Item(_, body) | Block::Quote(body) => visit(body, each),
            Block::Table(rows) => rows.iter().flatten().for_each(&mut *each),
            Block::Code(..) | Block::Rule => {}
        }
    }
}

fn bare(text: &Text) -> impl Iterator<Item = &str> {
    text.runs.iter().filter_map(|(range, marks)| {
        let shown = text.text.get(range.clone())?;
        (marks.link.as_deref() == Some(shown)).then_some(shown)
    })
}

fn text_redrawn(text: &Text, drawn: &dyn Fn(&str, &Marks) -> Option<String>) -> Text {
    let in_order = text
        .runs
        .windows(2)
        .all(|pair| pair[0].0.end <= pair[1].0.start);
    if !in_order {
        return text.clone();
    }
    let mut out = Text::default();
    let mut push = |shown: &str, marks: Marks| {
        let drawn = drawn(shown, &marks);
        out.push(drawn.as_deref().unwrap_or(shown), marks);
    };
    let mut at = 0;
    for (range, marks) in &text.runs {
        let (Some(before), Some(shown)) =
            (text.text.get(at..range.start), text.text.get(range.clone()))
        else {
            return text.clone();
        };
        push(before, Marks::default());
        push(shown, marks.clone());
        at = range.end;
    }
    push(text.text.get(at..).unwrap_or_default(), Marks::default());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Marker;

    const PAGE: &str = "duck://net-1/@o/pages/42";
    const ROOM: &str = "duck://net-1/chat/general";

    fn link(to: &str) -> Marks {
        Marks {
            link: Some(to.to_owned()),
            ..Marks::default()
        }
    }

    fn prose(parts: &[(&str, Marks)]) -> Text {
        let mut text = Text::default();
        for (part, marks) in parts {
            text.push(part, marks.clone());
        }
        text
    }

    fn document() -> Vec<Block> {
        let bold = Marks {
            bold: true,
            ..Marks::default()
        };
        vec![
            Block::Paragraph(prose(&[
                ("see ", Marks::default()),
                (PAGE, link(PAGE)),
                (" and ", Marks::default()),
                ("the room", link(ROOM)),
                (" now", bold.clone()),
            ])),
            Block::Item(
                Marker::Sign("•".into()),
                vec![Block::Quote(vec![Block::Paragraph(prose(&[(
                    ROOM,
                    link(ROOM),
                )]))])],
            ),
            Block::Table(vec![vec![prose(&[(PAGE, link(PAGE))])]]),
            Block::Code("text".into(), PAGE.into()),
        ]
    }

    fn label(link: &str) -> Option<String> {
        (link == PAGE).then(|| "Roadmap".to_owned())
    }

    #[test]
    fn a_bare_link_is_one_that_reads_as_its_own_address() {
        assert_eq!(bare_links(&document()), vec![PAGE, ROOM, PAGE]);
    }

    #[test]
    fn a_labelled_bare_link_draws_its_label_and_still_presses_to_its_address() {
        let blocks = labelled(&document(), &label);
        let Block::Paragraph(text) = &blocks[0] else {
            panic!("{blocks:?}");
        };
        assert_eq!(text.text, "see Roadmap and the room now");
        let runs: Vec<_> = text
            .runs
            .iter()
            .map(|(range, marks)| (&text.text[range.clone()], marks.link.as_deref()))
            .collect();
        assert_eq!(
            runs,
            vec![
                ("Roadmap", Some(PAGE)),
                ("the room", Some(ROOM)),
                (" now", None)
            ]
        );
        assert_eq!(
            blocks[1],
            document()[1],
            "a link with no label keeps its address"
        );
        let Block::Table(rows) = &blocks[2] else {
            panic!("{blocks:?}");
        };
        assert_eq!(rows[0][0].text, "Roadmap");
        assert_eq!(blocks[3], document()[3], "code is drawn as it is");
    }

    #[test]
    fn words_are_drawn_otherwise_wherever_they_stand_but_in_a_code_block() {
        let blocks = redrawn(&document(), &|shown, marks| {
            marks.link.is_none().then(|| shown.replace("now", "today"))
        });
        let Block::Paragraph(text) = &blocks[0] else {
            panic!("{blocks:?}");
        };
        assert_eq!(text.text, format!("see {PAGE} and the room today"));
        let (range, marks) = text.runs.last().expect("its last words are bold");
        assert_eq!(&text.text[range.clone()], " today");
        assert!(marks.bold);
        assert_eq!(blocks[1..], document()[1..]);
    }
}
