//! The editor's block in pages' own kinds: what it is, whether a to-do is done, its words, the
//! blocks inside it and a table's cells.
pub(crate) use pages_contract::Kind;

use crate::inline::Inline;

pub(crate) trait Shape {
    fn is_list(&self) -> bool;
    fn indent(&self) -> u8;
    fn has_inline(&self) -> bool;
    fn has_words(&self) -> bool;
    fn is_table(&self) -> bool;
    fn has_field(&self) -> bool;
    fn is_a_picture(&self) -> bool;
    fn takes_the_caret(&self) -> bool;
    fn kept_widths(&self) -> &[u32];
    fn sized(&self, widths: Vec<u32>) -> Option<Kind>;
}

impl Shape for Kind {
    fn is_list(&self) -> bool {
        matches!(
            self,
            Kind::Bullet { .. } | Kind::Numbered { .. } | Kind::Todo { .. }
        )
    }

    fn indent(&self) -> u8 {
        match self {
            Kind::Bullet { indent } | Kind::Numbered { indent, .. } | Kind::Todo { indent } => {
                *indent
            }
            _ => 0,
        }
    }

    fn has_inline(&self) -> bool {
        !matches!(
            self,
            Kind::Code { .. }
                | Kind::Raw
                | Kind::Divider
                | Kind::Table { .. }
                | Kind::SizedTable { .. }
                | Kind::Row
                | Kind::Embed { .. }
        )
    }

    fn has_words(&self) -> bool {
        !matches!(self, Kind::Divider | Kind::Row | Kind::Embed { .. }) && !self.is_table()
    }

    fn is_table(&self) -> bool {
        matches!(self, Kind::Table { .. } | Kind::SizedTable { .. })
    }

    fn has_field(&self) -> bool {
        let is_drawn_alone = matches!(
            self,
            Kind::Divider | Kind::Image { .. } | Kind::Embed { .. } | Kind::Row
        );
        !is_drawn_alone && !self.is_table()
    }

    fn is_a_picture(&self) -> bool {
        matches!(self, Kind::Code { lang } if fence_view::draws(lang))
    }

    fn takes_the_caret(&self) -> bool {
        (self.has_field() & !self.is_a_picture()) | self.is_table()
    }

    fn kept_widths(&self) -> &[u32] {
        match self {
            Kind::SizedTable { widths, .. } => widths,
            _ => &[],
        }
    }

    fn sized(&self, widths: Vec<u32>) -> Option<Kind> {
        match self {
            Kind::Table { aligns } | Kind::SizedTable { aligns, .. } => Some(Kind::SizedTable {
                aligns: aligns.clone(),
                widths,
            }),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Block {
    pub(crate) kind: Kind,
    pub(crate) checked: bool,
    pub(crate) inline: Inline,
    pub(crate) children: Vec<Block>,
    pub(crate) rows: Vec<Vec<Inline>>,
}

impl Block {
    pub(crate) fn new(kind: Kind, inline: Inline) -> Self {
        Self {
            kind,
            checked: false,
            inline,
            children: Vec::new(),
            rows: Vec::new(),
        }
    }
}
