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
    /// It is a picture's place with no picture in it yet.
    fn awaits_its_picture(&self) -> bool;
    fn takes_the_caret(&self) -> bool;
    fn kept_widths(&self) -> &[u32];
    fn sized(&self, widths: Vec<u32>) -> Option<Kind>;
    fn column(&self, at: usize) -> Column;
    fn with_column(&self, at: usize, column: Column) -> Kind;
    fn without_column(&self, at: usize) -> Kind;
}

/// How one column of a table is laid: its align, and its width once the columns were sized.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Column {
    align: String,
    width: Option<u32>,
}

fn put<Each: Clone>(columns: &[Each], at: usize, one: Each) -> Vec<Each> {
    let (before, after) = columns.split_at(at.min(columns.len()));
    [before, &[one], after].concat()
}

fn without<Each: Clone>(columns: &[Each], at: usize) -> Vec<Each> {
    let (before, after) = columns.split_at(at.min(columns.len()));
    [before, &after[after.len().min(1)..]].concat()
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

    fn awaits_its_picture(&self) -> bool {
        matches!(self, Kind::Image { url } if url.is_empty())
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

    fn column(&self, at: usize) -> Column {
        let align = match self {
            Kind::Table { aligns } | Kind::SizedTable { aligns, .. } => aligns.get(at),
            _ => None,
        };
        Column {
            align: align.cloned().unwrap_or_default(),
            width: self.kept_widths().get(at).copied(),
        }
    }

    fn with_column(&self, at: usize, column: Column) -> Kind {
        match self {
            Kind::Table { aligns } => Kind::Table {
                aligns: put(aligns, at, column.align),
            },
            Kind::SizedTable { aligns, widths } => {
                let width = column.width.or(widths.last().copied());
                Kind::SizedTable {
                    aligns: put(aligns, at, column.align),
                    widths: put(widths, at, width.unwrap_or_default()),
                }
            }
            other => other.clone(),
        }
    }

    fn without_column(&self, at: usize) -> Kind {
        match self {
            Kind::Table { aligns } => Kind::Table {
                aligns: without(aligns, at),
            },
            Kind::SizedTable { aligns, widths } => Kind::SizedTable {
                aligns: without(aligns, at),
                widths: without(widths, at),
            },
            other => other.clone(),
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
