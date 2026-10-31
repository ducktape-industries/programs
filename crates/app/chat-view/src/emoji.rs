//! The picker's emoji: every one Unicode lists (the `emojis` crate, in CLDR order) up to the
//! emoji version the bundled face draws, in the picker's sections, found by name or shortcode,
//! and the list the picker draws them in, one cell tall a line.
use std::sync::LazyLock;

use emojis::{Emoji, EmojiVersion, Group, SkinTone};

/// One section of the picker: its rail glyph, its name and its emoji, each untoned.
pub struct Section {
    pub glyph: &'static str,
    pub name: &'static str,
    pub emoji: Vec<&'static Emoji>,
}

pub const USUAL: [&str; 8] = ["👍", "❤️", "😄", "🎉", "👀", "🙏", "🔥", "✅"];

pub const CUSTOM_GLYPH: &str = "✨";

pub const RECENT: usize = 10;

const DRAWN_UP_TO: EmojiVersion = EmojiVersion::new(17, 0);

const GROUPS: [(Group, &str, &str); 9] = [
    (Group::SmileysAndEmotion, "Smileys", "😀"),
    (Group::PeopleAndBody, "People", "👋"),
    (Group::AnimalsAndNature, "Nature", "🐶"),
    (Group::FoodAndDrink, "Food", "🍕"),
    (Group::Activities, "Activity", "⚽"),
    (Group::TravelAndPlaces, "Travel", "🚗"),
    (Group::Objects, "Objects", "💡"),
    (Group::Symbols, "Symbols", "✅"),
    (Group::Flags, "Flags", "🏁"),
];

pub const TONES: [SkinTone; 6] = [
    SkinTone::Default,
    SkinTone::Light,
    SkinTone::MediumLight,
    SkinTone::Medium,
    SkinTone::MediumDark,
    SkinTone::Dark,
];

const TONE_HAND: &str = "✋";

pub static SECTIONS: LazyLock<Vec<Section>> = LazyLock::new(|| {
    GROUPS
        .iter()
        .map(|&(group, name, glyph)| Section {
            glyph,
            name,
            emoji: group
                .emojis()
                .filter(|emoji| emoji.emoji_version() <= DRAWN_UP_TO)
                .collect(),
        })
        .collect()
});

pub fn toned(emoji: &'static Emoji, tone: usize) -> &'static str {
    let tone = TONES.get(tone).copied().unwrap_or(SkinTone::Default);
    emoji.with_skin_tone(tone).unwrap_or(emoji).as_str()
}

pub fn hand(tone: usize) -> &'static str {
    emojis::get(TONE_HAND).map_or(TONE_HAND, |hand| toned(hand, tone))
}

fn untoned(emoji: &'static Emoji) -> &'static Emoji {
    emoji.with_skin_tone(SkinTone::Default).unwrap_or(emoji)
}

fn answers_to(emoji: &Emoji, query: &str) -> bool {
    let name = emoji.name().to_lowercase();
    let named = name.starts_with(query)
        || name
            .split([' ', ':', '-', ','])
            .any(|word| word.starts_with(query));
    let coded = emoji
        .shortcodes()
        .any(|code| code.starts_with(query) || code.split('_').any(|word| word.starts_with(query)));
    named || coded
}

pub fn search(query: &str, tone: usize) -> Vec<&'static str> {
    let query = query.trim().trim_matches(':').to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    let glyph = emojis::get(&query).map(untoned);
    SECTIONS
        .iter()
        .flat_map(|section| section.emoji.iter().copied())
        .filter(|emoji| Some(*emoji) == glyph || answers_to(emoji, &query))
        .map(|emoji| toned(emoji, tone))
        .collect()
}

pub fn described(emoji: &str) -> Option<(String, &'static str)> {
    let found = emojis::get(emoji)?;
    let worded = found
        .shortcodes()
        .find(|code| code.starts_with(|first: char| first.is_ascii_alphabetic()));
    let title = worded
        .or_else(|| found.shortcode())
        .map_or_else(|| found.name().to_owned(), |code| format!(":{code}:"));
    let group = untoned(found).group();
    let section = GROUPS.iter().find(|(of, ..)| *of == group)?.1;
    Some((title, section))
}

pub fn frequent(recent: &[String]) -> Vec<String> {
    let mut row: Vec<String> = recent.iter().take(RECENT).cloned().collect();
    for usual in USUAL {
        if row.len() == RECENT {
            break;
        }
        if !row.iter().any(|emoji| emoji == usual) {
            row.push(usual.into());
        }
    }
    row
}

pub fn remember(recent: &mut Vec<String>, emoji: &str) {
    recent.retain(|seen| seen != emoji);
    recent.insert(0, emoji.into());
    recent.truncate(RECENT);
}

/// One run of the picker's list: a head over its emoji, or over a note where it has none.
pub struct Block {
    pub key: &'static str,
    pub label: String,
    pub emoji: Vec<String>,
    pub note: Option<&'static str>,
}

/// One line of the picker's list, each a cell tall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    /// a block's head
    Head(usize),
    /// what a block with no emoji says
    Note(usize),
    /// up to a line's worth of a block's emoji, from its `from`th
    Cells { block: usize, from: usize },
}

/// The picker's list: its blocks, cut into lines of `columns` cells.
pub struct Sheet {
    pub blocks: Vec<Block>,
    pub lines: Vec<Line>,
    pub columns: usize,
}

impl Sheet {
    pub fn new(blocks: Vec<Block>, columns: usize) -> Self {
        let columns = columns.max(1);
        let mut lines = Vec::new();
        for (index, block) in blocks.iter().enumerate() {
            lines.push(Line::Head(index));
            if block.emoji.is_empty() {
                lines.push(Line::Note(index));
            }
            for from in (0..block.emoji.len()).step_by(columns) {
                lines.push(Line::Cells { block: index, from });
            }
        }
        Self {
            blocks,
            lines,
            columns,
        }
    }

    pub fn cells(&self, line: usize) -> &[String] {
        let Some(Line::Cells { block, from }) = self.lines.get(line).copied() else {
            return &[];
        };
        let emoji = &self.blocks[block].emoji;
        &emoji[from..(from + self.columns).min(emoji.len())]
    }

    pub fn block_of(&self, line: usize) -> usize {
        match self.lines.get(line.min(self.lines.len().saturating_sub(1))) {
            Some(Line::Head(block) | Line::Note(block) | Line::Cells { block, .. }) => *block,
            None => 0,
        }
    }

    pub fn head(&self, block: usize) -> usize {
        self.lines
            .iter()
            .position(|line| *line == Line::Head(block))
            .unwrap_or(0)
    }

    pub fn settle(&self, from: usize, to: usize) -> usize {
        let holds = |line: &usize| matches!(self.lines.get(*line), Some(Line::Cells { .. }));
        let count = self.lines.len();
        let forward = to >= from;
        let found = match forward {
            true => (to..count)
                .find(holds)
                .or_else(|| (0..to).rev().find(holds)),
            false => (0..=to.min(count))
                .rev()
                .find(holds)
                .or_else(|| (to..count).find(holds)),
        };
        found.unwrap_or(from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sections_hold_every_drawn_emoji_once_and_untoned() {
        let all: Vec<&Emoji> = SECTIONS
            .iter()
            .flat_map(|section| section.emoji.iter().copied())
            .collect();
        assert!(all.len() > 1800, "the whole set, {}", all.len());
        let mut seen = std::collections::HashSet::new();
        for emoji in &all {
            assert!(seen.insert(emoji.as_str()), "{} twice", emoji.as_str());
            let tone = emoji.skin_tone();
            assert!(
                matches!(tone, None | Some(SkinTone::Default)),
                "{}",
                emoji.as_str()
            );
            assert!(emoji.emoji_version() <= DRAWN_UP_TO);
        }
        let flags = &SECTIONS[8];
        assert_eq!(flags.name, "Flags");
        assert!(flags.emoji.iter().any(|emoji| emoji.as_str() == "🇰🇷"));
        assert!(
            all.iter().any(|emoji| emoji.as_str() == "🏳️‍🌈"),
            "joined sequences"
        );
    }

    #[test]
    fn a_tone_gives_the_modifier_sequence_where_the_emoji_takes_one() {
        let thumbs = emojis::get("👍").unwrap();
        assert_eq!(toned(thumbs, 3), "👍🏽");
        assert_eq!(toned(thumbs, 0), "👍");
        assert_eq!(toned(emojis::get("😎").unwrap(), 3), "😎");
        assert_eq!(hand(5), "✋🏿");
        assert_eq!(TONES.len(), 6);
    }

    #[test]
    fn search_matches_names_and_shortcodes_once_each_in_the_tone() {
        let thumbs = search("thumbs", 0);
        assert_eq!(&thumbs[..2], ["👍", "👎"]);
        assert!(search("thumbsup", 0).contains(&"👍"), "a shortcode");
        assert!(search("  DUCK ", 0).contains(&"🦆"));
        assert_eq!(search("🦆", 0), vec!["🦆"]);
        assert_eq!(search("👍🏽", 0), vec!["👍"], "a toned glyph finds its emoji");
        assert!(search("thumb", 3).contains(&"👍🏽"));
        assert!(search(":fire:", 0).contains(&"🔥"));
        assert!(search("zzzzqx", 0).is_empty());
        assert!(search(" ", 0).is_empty());
    }

    #[test]
    fn described_names_the_shortcode_and_the_section() {
        assert_eq!(described("🦆"), Some((":duck:".into(), "Nature")));
        assert_eq!(
            described("👍").map(|(title, _)| title),
            Some(":thumbsup:".into())
        );
        assert_eq!(described("👍🏽").map(|(_, section)| section), Some("People"));
        assert_eq!(described(":partyduck:"), None);
    }

    #[test]
    fn frequent_leads_with_the_readers_own_and_fills_from_the_usual() {
        assert_eq!(frequent(&[]), USUAL.map(String::from).to_vec());
        let row = frequent(&["🦆".into(), "🔥".into()]);
        assert_eq!(&row[..3], ["🦆", "🔥", "👍"]);
        assert_eq!(row.iter().filter(|emoji| *emoji == "🔥").count(), 1);
        let many: Vec<String> = SECTIONS[0].emoji[..12]
            .iter()
            .map(|e| e.as_str().into())
            .collect();
        assert_eq!(frequent(&many).len(), RECENT);
    }

    #[test]
    fn remembering_moves_to_the_front_and_keeps_a_row() {
        let mut recent: Vec<String> = SECTIONS[0].emoji[..RECENT]
            .iter()
            .map(|emoji| emoji.as_str().into())
            .collect();
        remember(&mut recent, "🦆");
        assert_eq!(recent[0], "🦆");
        assert_eq!(recent.len(), RECENT);
        remember(&mut recent, "🦆");
        assert_eq!(recent.iter().filter(|emoji| *emoji == "🦆").count(), 1);
    }

    fn block(key: &'static str, count: usize) -> Block {
        Block {
            key,
            label: key.into(),
            emoji: (0..count).map(|at| format!("{key}{at}")).collect(),
            note: None,
        }
    }

    #[test]
    fn a_sheet_cuts_its_blocks_into_lines_of_its_columns() {
        let sheet = Sheet::new(vec![block("a", 5), block("b", 0), block("c", 2)], 4);
        assert_eq!(
            sheet.lines,
            [
                Line::Head(0),
                Line::Cells { block: 0, from: 0 },
                Line::Cells { block: 0, from: 4 },
                Line::Head(1),
                Line::Note(1),
                Line::Head(2),
                Line::Cells { block: 2, from: 0 },
            ]
        );
        assert_eq!(sheet.cells(2), ["a4"]);
        assert!(sheet.cells(0).is_empty());
        assert_eq!(
            (sheet.head(2), sheet.block_of(4), sheet.block_of(99)),
            (5, 1, 2)
        );
    }

    #[test]
    fn a_move_rests_on_a_line_of_emoji_the_way_it_went() {
        let sheet = Sheet::new(vec![block("a", 5), block("b", 0), block("c", 2)], 4);
        assert_eq!(sheet.settle(0, 0), 1, "the first line of emoji");
        assert_eq!(sheet.settle(2, 3), 6, "down past a head and a note");
        assert_eq!(sheet.settle(6, 5), 2, "up past them");
        assert_eq!(sheet.settle(1, 0), 1, "nothing above: it stays");
        assert_eq!(Sheet::new(Vec::new(), 4).settle(0, 0), 0);
    }
}
