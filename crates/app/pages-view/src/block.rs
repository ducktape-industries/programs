//! The editor's block in pages' own kinds: what it is, whether a to-do is done, its words, the
//! blocks inside it and a table's cells.
pub(crate) use pages::Kind;

use crate::inline::Inline;

pub(crate) trait Shape {
    fn is_list(&self) -> bool;
    fn indent(&self) -> u8;
    fn has_inline(&self) -> bool;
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
                | Kind::Row
                | Kind::Embed { .. }
        )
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
