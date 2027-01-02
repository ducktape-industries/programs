//! What a table is made of: columns and what each takes, rows of cells, saved views, and what was done.
//! What may gain a field stands in an `Open`, alone or in an `Each`, so that it can.
use abi::AccountNumber;
use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::day::{Day, DayOrder};
use crate::each::Each;
use crate::number::Number;

/// What a cell holds.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Cell {
    #[default]
    Empty = 0,
    Text(String) = 1,
    Number(Number) = 2,
    Day(Day) = 3,
    /// A second of the day.
    Time(u32) = 4,
    Yes(bool) = 5,
    /// A choice of its column's, by number.
    Choice(u32) = 6,
    Person(AccountNumber) = 7,
    /// An address on the web, or the `duck://` link of a thing here.
    Link(String) = 8,
    /// Empty since it was looked for and not found, in the words of whoever looked.
    Missing(String) = 9,
}

/// What the cells of a column are.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Kind {
    #[default]
    Text = 0,
    /// Shown with this many digits after the point, or as many as each has.
    Number {
        places: Option<u8>,
    } = 1,
    Percent {
        places: Option<u8>,
    } = 2,
    /// Of a currency by its three letters, such as `NZD`.
    Money {
        currency: String,
    } = 3,
    /// A day, with a time of that day or without.
    Date {
        order: Option<DayOrder>,
    } = 4,
    Time = 5,
    YesNo = 6,
    /// One of the column's `choices`.
    Choice = 7,
    /// A person or an agent of this network.
    Person = 8,
    /// A file, by its link.
    File = 9,
    Link = 10,
    /// What a formula makes of the other cells of its row.
    Calculates {
        formula: String,
        shown: Option<Shown>,
    } = 11,
    /// One that somebody made here, by its number. A column answers what its cells are kept as and has
    /// the kind itself in `made`.
    Made(u64) = 12,
}

/// How what a formula works out is shown.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Shown {
    Number { places: Option<u8> } = 0,
    Percent { places: Option<u8> } = 1,
    Money { currency: String } = 2,
}

/// One of the answers a column of choices takes. It keeps its number when it is called otherwise, and
/// goes by its older names too.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Choice {
    pub choice: u32,
    pub name: String,
    pub was: Vec<String>,
    /// No longer offered. Cells that say it still do.
    pub removed: bool,
}

/// What stands under a column for the rows shown.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Total {
    #[default]
    None = 0,
    Sum = 1,
    Average = 2,
    Lowest = 3,
    Highest = 4,
    /// How many are filled.
    Filled = 5,
    /// How many different ones there are.
    Different = 6,
}

/// A column. Its number stays when it is called otherwise, moved or removed.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Column {
    pub column: u32,
    pub name: String,
    pub kind: Kind,
    /// Kept when the kind changes, so that changing it back loses nothing.
    pub choices: Each<Choice>,
    pub total: Total,
    /// How wide it is drawn, in points.
    pub width: Option<u16>,
    /// The kind somebody made that its cells are of, whole, beside the `kind` they are kept as.
    pub made: Later<Option<Open<Made>>>,
}

/// One value in the list of a kind somebody made, and what it goes by there.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Offered {
    pub value: String,
    pub says: Option<String>,
}

/// A kind of column somebody made here for every table. It never changes, so each column of it keeps a
/// copy.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Made {
    pub number: u64,
    pub name: String,
    /// Of Lucide, by its name.
    pub icon: Option<String>,
    /// What its cells are kept as.
    pub kind: Kind,
    /// Formulas over `{value}`: whether a cell takes it, what it shows, and the link it opens.
    pub takes: Option<String>,
    pub shows: Option<String>,
    pub opens: Option<String>,
    /// What stands in the list under a cell, in this order.
    pub offers: Vec<Offered>,
    pub by: AccountNumber,
    /// Whom it was made for.
    pub whom: Option<AccountNumber>,
    pub at: u64,
    pub from: Option<String>,
}

/// What came of an op on a kind somebody made: its number.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KindMade {
    pub kind: u64,
}

/// A column to make.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct NewColumn {
    pub name: String,
    /// Text where it is left out.
    pub kind: Option<Kind>,
    pub choices: Option<Vec<String>>,
    pub total: Option<Total>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Test {
    Is = 0,
    IsNot = 1,
    /// Has these words in it, in any case.
    Has = 2,
    HasNot = 3,
    Below = 4,
    AtMost = 5,
    Above = 6,
    AtLeast = 7,
    /// Nothing in it, and nobody has said that there is nothing to find.
    Empty = 8,
    Filled = 9,
    /// Holds words that are none of what its column takes.
    Unread = 10,
    /// Empty, and somebody looked for what goes there and did not find it.
    NotFound = 11,
}

/// What a cell of `column` has to be for its row to count. Of several `values` any one will do, and for
/// `is_not` and `has_not` none may.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Filter {
    pub column: String,
    pub test: Test,
    pub values: Option<Vec<String>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sort {
    pub column: String,
    /// The largest, the latest or Z first. Empty cells are last either way.
    pub down: Option<bool>,
}

/// Which rows, and in which order.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Pick {
    /// All of them hold.
    pub filters: Option<Vec<Filter>>,
    /// Holds where it comes to yes, or to anything but nought and nothing.
    pub formula: Option<String>,
    /// Words some cell of the row has in it.
    pub search: Option<String>,
    /// The first sorts, and the next those it leaves equal.
    pub sorts: Option<Vec<Sort>>,
}

/// What of a date rows are put together by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Every {
    Day = 0,
    Week = 1,
    Month = 2,
    Quarter = 3,
    Year = 4,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Group {
    pub column: String,
    /// For a column of dates; each day by itself where it is left out.
    pub every: Option<Every>,
}

/// How a saved view draws its rows.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Drawn {
    /// One under the other, a column for each thing they say.
    #[default]
    Rows = 0,
    /// As cards side by side in columns, one for each thing the view's `group` puts them together by.
    Board = 1,
    /// On the days of a month, each where a column of dates says.
    Calendar { by: String } = 2,
    /// As a screen somebody made for the table, the one that change `written` of it wrote.
    Screen { written: u64 } = 3,
}

/// A way of looking at a table that somebody saved for everyone.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct View {
    pub view: u64,
    pub name: String,
    pub pick: Pick,
    pub group: Option<Group>,
    /// The columns it shows, in this order. All of them where it names none.
    pub columns: Vec<String>,
    pub by: AccountNumber,
    /// Whoever can't read how it is drawn shows its rows one under the other.
    pub drawn: Open<Drawn>,
}

impl Default for View {
    fn default() -> View {
        View {
            view: 0,
            name: String::new(),
            pick: Pick::default(),
            group: None,
            columns: Vec::new(),
            by: 0,
            drawn: Drawn::Rows.into(),
        }
    }
}

/// A table as it stands, without its rows.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Table {
    pub table: u64,
    pub name: String,
    pub by: AccountNumber,
    /// When it was made (ms).
    pub made: u64,
    /// In the order they are shown.
    pub columns: Each<Column>,
    /// The removed ones. What formulas and saved views read of them still stands.
    pub gone: Each<Column>,
    pub views: Each<View>,
    pub rows: u64,
    /// The number of its newest change, which `since` counts from.
    pub change: u64,
    pub changed: u64,
    pub changed_by: AccountNumber,
    /// The change that removed it.
    pub removed: Option<u64>,
}

pub fn table_title(table: u64, name: &str) -> String {
    match name.is_empty() {
        true => format!("Table {table}"),
        false => name.to_owned(),
    }
}

impl Table {
    pub fn title(&self) -> String {
        table_title(self.table, &self.name)
    }
}

/// A table in a list of them.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Listed {
    pub table: u64,
    pub name: String,
    pub by: AccountNumber,
    pub rows: u64,
    pub change: u64,
    pub changed: u64,
    pub changed_by: AccountNumber,
}

/// A row as it is kept.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Row {
    /// The cell of the column with number one first. Those past the last are empty, and those of removed
    /// columns stay.
    pub cells: Vec<Cell>,
    /// The changes that added it and that wrote it last.
    pub made: u64,
    pub changed: u64,
    /// The numbers of the columns whose cell says where it is from.
    pub noted: Vec<u32>,
}

/// Where a cell's value is from.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Note {
    pub text: String,
    pub link: Option<String>,
}

/// A cell to write.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Put {
    pub column: String,
    /// As somebody would type it. Nothing empties the cell.
    pub to: String,
    pub note: Option<String>,
    pub link: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PutRow {
    pub row: u64,
    pub cells: Vec<Put>,
}

/// One thing about a column that is to be otherwise.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum ColumnEdit {
    Name(String) = 0,
    /// What it takes from now on. `choices` are added to those it has.
    Kind {
        kind: Kind,
        choices: Option<Vec<String>>,
    } = 1,
    AddChoice(String) = 2,
    NameChoice {
        choice: String,
        name: String,
    } = 3,
    /// Offered no more; cells that say it still do.
    RemoveChoice(String) = 4,
    Total(Total) = 5,
    Width(Option<u16>) = 6,
    /// Shown right before this column, or last.
    Before(Option<String>) = 7,
}

/// A cell, by its row and its column's name.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Spot {
    pub row: u64,
    pub column: String,
    pub text: String,
}

/// What came of an op on a table.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Landed {
    pub table: u64,
    /// The change it made, which take_back takes. Nothing changed where it is 0.
    pub change: u64,
    /// The number of the first row, the column or the view it made.
    pub made: Option<u64>,
    /// How many cells keep words that are none of what their column takes, and the first twenty.
    pub unread: u64,
    pub unread_cells: Vec<Spot>,
    /// How many cells were left as they were, since somebody wrote them meanwhile, and the first twenty
    /// as they stand now.
    pub kept: u64,
    pub kept_cells: Vec<Spot>,
}

/// What a change did. A column or a view is named as it was called then.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum What {
    /// The table was made.
    Made = 0,
    Named {
        was: String,
        name: String,
    } = 1,
    Added {
        first: u64,
        rows: u64,
    } = 2,
    Wrote {
        rows: u64,
        cells: u64,
    } = 3,
    Deleted {
        rows: u64,
    } = 4,
    ColumnMade {
        column: u32,
        name: String,
    } = 5,
    ColumnChanged {
        column: u32,
        name: String,
    } = 6,
    ColumnRemoved {
        column: u32,
        name: String,
    } = 7,
    ViewSaved {
        view: u64,
        name: String,
    } = 8,
    ViewRemoved {
        view: u64,
        name: String,
    } = 9,
    TookBack {
        changes: Vec<u64>,
        rows: u64,
    } = 10,
    Removed = 11,
}

/// One change of a table.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Change {
    pub change: u64,
    pub by: AccountNumber,
    pub at: u64,
    /// The link of what asked for it, such as a message.
    pub from: Option<String>,
    pub what: What,
    /// The change that took it back.
    pub taken_back: Later<Option<u64>>,
}

/// One change of a row, with what each cell it wrote held before.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RowChange {
    pub change: Open<Change>,
    pub was: Vec<(u32, String)>,
}

/// A row as words, one a column asked for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RowText {
    pub row: u64,
    pub cells: Vec<String>,
}

/// The rows that were asked for, a page of them.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Found {
    /// The names of the columns the cells are of.
    pub columns: Vec<String>,
    pub rows: Each<RowText>,
    /// The cells among these with nothing in them since somebody looked and did not find it, in their
    /// words.
    pub not_found: Vec<Spot>,
    /// How many there are over all pages. None where the table is longer than one question reads: the
    /// rows then come by their numbers, whatever they were to be sorted by.
    pub found: Option<u64>,
    pub next: Option<Vec<u8>>,
}

/// What a column comes to for the rows of a group.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sum {
    pub column: String,
    pub total: Total,
}

/// The rows that say the same in the column they are put together by.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Tally {
    pub is: String,
    pub rows: u64,
    /// One for each sum asked for, in that order.
    pub sums: Vec<String>,
    /// The same as bare numbers, for a chart to be drawn by.
    pub figures: Later<Vec<String>>,
    /// What they share in the words the table shows it in, a day as 2026-08-28, and for a person whose
    /// account it is.
    pub said: Later<String>,
    pub account: Later<Option<AccountNumber>>,
}

/// What the rows that were asked for come to, a page of their groups.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sums {
    pub groups: Each<Tally>,
    /// How many groups there are over all pages.
    pub found: u64,
    pub next: Option<Vec<u8>>,
}

/// One cell and where it is from.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Read {
    pub text: String,
    /// Who wrote it last, when, by which change, and what asked for it.
    pub by: AccountNumber,
    pub at: u64,
    pub change: u64,
    pub from: Option<String>,
    /// Where it is from. With nothing in the cell, what came of looking for it.
    pub note: Option<Open<Note>>,
    /// What it held before, and none where it came with its row.
    pub was: Option<String>,
}

/// One row, each cell under its column's name.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RowWhole {
    pub row: u64,
    pub name: String,
    pub cells: Vec<(String, String)>,
    /// The columns with nothing in them since somebody looked and did not find it, in their words.
    pub not_found: Vec<(String, String)>,
    pub made: u64,
    pub made_by: AccountNumber,
    pub changed: u64,
    pub changed_by: AccountNumber,
}

/// The rows that changed, as they stand now. Those with none are gone.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct News {
    pub rows: Vec<(u64, Option<Open<Row>>)>,
    /// Who made each change among these.
    pub by: Vec<(u64, AccountNumber)>,
    /// The last change these cover whole, to be sent as `since` once `next` is null.
    pub through: u64,
    pub next: Option<Vec<u8>>,
}
