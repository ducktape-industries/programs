//! The `tables` program's contract: the ops it takes, the questions it answers, and the rules by which a
//! cell is read, a formula worked out and a row picked, which its view goes by too.
pub mod address;
pub mod day;
pub mod each;
pub mod examples;
pub mod formula;
pub mod made;
pub mod model;
pub mod number;
pub mod pick;
pub mod presence;
pub mod sheet;

pub use abi::AccountNumber;
use abi::open::Open;
pub use address::Address;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use each::Each;
pub use model::*;

use store::found::Inside;
use store::labels::Labels;
pub use store::{PageRequest, PageResponse, PageRows};

pub const PROGRAM: &str = "ducktape-industries/tables";

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Described,
)]
#[tool_about(
    "Tables of rows that many people and agents fill in and read together: customers, orders, stock, bookings, a list of anything, thousands of rows long, with columns that know what they hold (text, a number, money, a date, a choice, a person, a file, a link, or a formula over the row). Reach for it whenever somebody speaks of a spreadsheet, a sheet, an Excel or CSV file, a list to keep, a tracker or a database, wants many records found, filtered, sorted, counted or added up, or wants a column filled in for them. tables lists what there is and links_found looks through their names; table answers one's columns and saved views, rows the rows that pass a filter, sums what they come to by group. write changes cells as somebody would type them, add puts rows in, create makes a table, and every change can be taken back with take_back. make_kind makes a kind of column there is none of yet, such as a score drawn as dots or an order number whose page a press opens, for every table here. A cell can say where its value is from, a row has a link that shows it live in a message, a page or a task, and people talk about a table and its rows in its own conversation. Everyone on the network reads and edits every table, so nothing secret goes in one. A text people write together is pages', a drawing sketch's, a file as it is files'. The guide shows each with the JSON to send: ## Find and read rows, ## Change cells, ## Fill in a column for somebody, ## Make a kind of column for somebody, ## Bring in a file, ## Formulas, ## Take something back, ## Links."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Make a table with these columns, in this order; with none, one of text called Name. A column is its name and its kind: text (where kind is left out), number, percent, money by its currency, date, time, yes_no, choice with its choices, person, file, link, calculates with a formula over the other columns of the row, as in {Spent} / {Orders}, or made with the number of a kind somebody made here, which kinds lists. Look through tables first. The answer's table is the number its link ends in. It goes last at the top level of the workspace, seen by everyone at once, until you file it with hierarchy. from is the link of what asked for it, such as a message. Refused for two columns of one name and for a formula that does not read. Any account.", returns = Landed, example = crate::examples::create)]
    Create {
        name: String,
        columns: Vec<NewColumn>,
        from: Option<String>,
    } = 0,
    #[tool_op(ends = at_once, description = "Call a table otherwise. Its links stay. Any account.", returns = Landed, example = crate::examples::rename)]
    Rename {
        table: u64,
        name: String,
        from: Option<String>,
    } = 1,
    #[tool_op(ends = at_once, description = "Take a table off every list. Its links say that it was removed, nothing of it can be changed, and take_back with the change this answers brings it back whole. Any account.", returns = Landed, example = crate::examples::remove)]
    Remove { table: u64, from: Option<String> } = 2,
    #[tool_op(ends = at_once, description = "Add a column, right before the one that before names, or last. Its cells are empty until somebody writes them, and one that calculates is worked out at once for every row. The answer's made is its number: #5 stands for column 5 wherever a column is named, and goes on doing so when it is called otherwise. Refused for a name the table has. Any account.", returns = Landed, example = crate::examples::add_column)]
    AddColumn {
        table: u64,
        column: NewColumn,
        before: Option<String>,
        from: Option<String>,
    } = 3,
    #[tool_op(ends = at_once, description = "Change one thing about a column, by its name or # and its number: its name, its kind, its choices, the total under it, its width, or the column it stands before. A new kind changes no cell: what each holds is read as the new kind takes it, and what it can't take stays as words, which the filter test unread finds. A choice called otherwise is so in every row, and its older name still reads as it. Formulas and saved views go on with a new name by themselves. Refused for a column that was removed, which take_back brings back. Any account.", returns = Landed, example = crate::examples::edit_column)]
    EditColumn {
        table: u64,
        column: String,
        edit: ColumnEdit,
        from: Option<String>,
    } = 4,
    #[tool_op(ends = at_once, description = "Take a column off a table. Its cells are kept: formulas and saved views that read it go on, and take_back brings it back as it was. Any account.", returns = Landed, example = crate::examples::remove_column)]
    RemoveColumn {
        table: u64,
        column: String,
        from: Option<String>,
    } = 5,
    #[tool_op(ends = at_once, description = "Add rows, up to a few thousand at once: columns names what each row's words are of, in their order, and a row may stop early. Words are read as somebody would type them, as in write, and today as there. The answer's made is the first row's number, and the others follow it one by one. unread counts the words that are none of what their column takes: they stay in the cell as they are, marked, so nothing is lost; unread_cells names the first twenty. Refused for a column that calculates and for a row longer than columns. Any account.", returns = Landed, example = crate::examples::add)]
    Add {
        table: u64,
        columns: Vec<String>,
        rows: Vec<Vec<String>>,
        today: Option<String>,
        from: Option<String>,
    } = 6,
    #[tool_op(ends = at_once, description = "Write cells, each by its row's number and its column's name, as somebody would type it: 1,240.50 for money, 2026-08-28 for a date (28/08/2026 is read as the column says), 15% for a percentage, a choice by its name, a person as <@18> or by their whole name, yes or no, a link whole. Write a date with its year. today, the date where whoever you write for is, such as 2026-12-31, is what words that lean on it are read by, such as today, today+7 or 28 Aug; without it they stay as words, since what is written is kept. Nothing empties a cell. note and link say where the value is from, such as the page you read, and are shown on the cell; with nothing in to, note says what came of looking, such as Not found: the cell shows it in grey, and the filter test not_found has it, not empty. All of it lands as one change, or none does. Cells written after since, the table's change you read it at, are left as they stand and counted in kept, the first twenty in kept_cells: give it whenever you thought about what you write for longer than a moment. What a column can't take stays as words, marked, and is named in unread_cells: for a choice the table doesn't have, ask whoever asked you before you add one with edit_column. Refused for a row or a column that is not there or was removed, and for a column that calculates. Any account.", returns = Landed, example = crate::examples::write)]
    Write {
        table: u64,
        rows: Vec<PutRow>,
        since: Option<u64>,
        today: Option<String>,
        from: Option<String>,
    } = 7,
    #[tool_op(ends = at_once, description = "Take rows away, by their numbers. take_back brings them back with the numbers they had. Those that are gone already are passed over. Any account.", returns = Landed, example = crate::examples::delete)]
    Delete {
        table: u64,
        rows: Vec<u64>,
        from: Option<String>,
    } = 8,
    #[tool_op(ends = at_once, description = "Take back what changes did, anybody's, by their numbers: cells are again what they were, rows that were added go, and rows, columns, views and the table itself come back. What somebody wrote since in one of those cells or rows stays: kept counts it, and kept_cells names the first twenty. It is a change of its own, so taking that one back does it all again. changes lists a table's changes, newest first, and with asked the ones a message asked for. Refused for a change that was taken back already. Any account.", returns = Landed, example = crate::examples::take_back)]
    TakeBack {
        table: u64,
        changes: Vec<u64>,
        from: Option<String>,
    } = 9,
    #[tool_op(ends = at_once, description = "Save a way of looking at a table for everyone, a tab beside its others: which rows (pick), in which order, put together by which column (group), and which columns it shows, all of them where columns is left out. view is null for a new one, and the number of one to save over it. The answer's made is its number, which its link ends in. Dates like today-30, month or 2026-08 are worked out whenever somebody looks. drawn is how they are drawn: rows, one under the other; board, as cards in columns, one for each thing group puts them together by, so a board needs a group; or {\"calendar\": {\"by\": \"Next visit\"}}, on the day that a column of dates says. Left out, it stays as the view was, and is rows in a new one. save_screen saves a screen of somebody's own. Any account.", returns = Landed, example = crate::examples::save_view)]
    SaveView {
        table: u64,
        view: Option<u64>,
        name: String,
        pick: Option<Pick>,
        group: Option<Group>,
        columns: Option<Vec<String>>,
        drawn: Option<Drawn>,
        from: Option<String>,
    } = 10,
    #[tool_op(ends = at_once, description = "Take a saved view off a table. No row changes, and take_back brings it back. Any account.", returns = Landed, example = crate::examples::remove_view)]
    RemoveView {
        table: u64,
        view: u64,
        from: Option<String>,
    } = 11,
    #[tool_op(ends = at_once, description = "Save a screen of somebody's own on a table, for everyone: a tab beside its others that draws what they asked for, such as three figures, bars by rep and who to ring first, from the rows as they stand while somebody looks. screen is json-render JSON as a post takes it in a json-render block, here as the text itself: root, elements, and queries, which ask rows_shown and sums of this table (or any query of any program) and lay each answer at a path that elements read with {\"$state\": \"/path\"}. sums answers figures beside sums, bare numbers for a chart, and rows with page {\"limit\": 1} at /rows/found counts. Give today as \"$today\" in each, the date where whoever looks is. Try each query with network_query first. view is null for a new one, and the number of one to save over it. The answer's made is its number, which its link ends in. Refused, saying where, for a screen that does not read whole, names what the catalog lacks or asks what a program would not take. Any account.", returns = Landed, example = crate::examples::save_screen)]
    SaveScreen {
        table: u64,
        view: Option<u64>,
        name: String,
        screen: String,
        from: Option<String>,
    } = 12,
    #[tool_op(ends = at_once, description = "Make a kind of column of this network's own, beside text, number, date and the others, for every table: a roast from 1 to 5 drawn as dots, a phone number of one country, an order number whose page a press opens. kind is what its cells are kept as and sort and add up by (text, number, percent, money, date, time, yes_no or link). takes, shows and opens are formulas over {value}, what a cell holds, in the words the guide's ## Formulas has: takes says yes to a value that fits (what doesn't stays in the cell as words, marked), shows makes the words that stand in its place, and opens the link a press beside it opens, such as \"https://example.org/orders/\" & {value}: a page of the web, a duck:// link or mailto: with an address. offers is the list under a cell, each a value and what it goes by there, which can be typed too. icon is the name of a Lucide icon, whom the account it was made for. A kind never changes: make a mended one, take the older out of the list with offer_kind, and give a column the new one with edit_column. Look through kinds first. The answer's kind is its number, which a column takes as {\"made\": 3}. Refused, saying which, for a rule that does not read and a value the kind offers but does not take. Any account.", returns = KindMade, example = crate::examples::make_kind)]
    MakeKind {
        name: String,
        icon: Option<String>,
        kind: Kind,
        takes: Option<String>,
        shows: Option<String>,
        opens: Option<String>,
        offers: Option<Vec<Offered>>,
        whom: Option<AccountNumber>,
        from: Option<String>,
    } = 13,
    #[tool_op(ends = at_once, description = "Take a kind somebody made out of the list that new columns pick from, or put it back into it: offered says which. Columns that are of it stay as they are. Any account.", returns = KindMade, example = crate::examples::offer_kind)]
    OfferKind { kind: u64, offered: bool } = 14,
    #[tool_op(ends = at_once, description = "Sent by a table's view, once in the table's life: open the live room, table/<its number>, in which whoever has a cell open to write in it says which one. A view publishes a stream track there, at/<its account's number>/<a name of the view's own>, for as long as its person is in a cell, and hears every other account's. An object there is a cell: a u32 length and then, in borsh, the row's number (u64) and the column's (u32); the newest one says where that person is, a track that ends that they left, and bytes past those are a later build's to read. A view says its cell again whenever it is told that who listens changed. Nothing said there touches the chain, it keeps nobody from writing the same cell, and an agent needs none of it: what it writes shows under its name as it lands. Refused for a table that is missing or removed. Any account.", example = crate::examples::prepare_live)]
    PrepareLive { table: u64 } = 15,
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    program::Ask,
    program::Described,
)]
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Tables(PageRows<Open<Listed>>))]
    #[tool_query(description = "The tables of this network, the one made last first: each with its name, how many rows it has, and who changed it last and when. removed true lists those somebody took off, which take_back brings back. links_found finds one by the words of its name.", example = crate::examples::tables)]
    Tables {
        removed: Option<bool>,
        page: PageRequest,
    } = 0,
    #[ask(Reply::Table(Option<Open<Table>>))]
    #[tool_query(description = "One table without its rows: its columns in their order, each with its number, its kind and its choices; its saved views; how many rows it has; and change, the number of its newest change, which write takes as since. Read it before you write, for the names. Null where there is no such table; removed says by which change it was taken off.", example = crate::examples::table)]
    Table { table: u64 } = 1,
    #[ask(Reply::Rows(Open<Found>))]
    #[tool_query(description = "The rows of a table that pass pick, in its order, each cell as somebody would type it, and found, how many there are in all. Give view for a saved view's rows, with pick on top of it. Of a pick's filters all must hold, and of one filter's values any: tests are is, is_not, has, has_not, below, at_most, above, at_least, filled, empty, not_found (nothing in it, since somebody looked and found nothing; empty leaves these out) and unread, dates also go by today-30, week, month-1, 2026-08 or 2026, people by <@18> or their whole name, and formula asks anything else, as in {Spent} / {Orders} > 100. search finds words in any cell. columns names the ones you want: ask for few, since all of them come otherwise. not_found names the cells among these that somebody looked up in vain. today is the date where whoever asks is, the UTC one where it is left out. 20 rows a page unless page gives a limit; go on with next, which goes on after the last row of the page whatever was written meanwhile. Sorting and counting read the whole table, so in one of more than about a million cells (rows times columns) the rows come by their numbers, not sorted, a page may hold few, and found is null.", example = crate::examples::rows)]
    Rows {
        table: u64,
        view: Option<u64>,
        pick: Option<Pick>,
        columns: Option<Vec<String>>,
        today: Option<String>,
        page: PageRequest,
    } = 2,
    #[ask(Reply::Sums(Open<Sums>))]
    #[tool_query(description = "What the rows that pass pick come to, by group: how many say the same in the column group names, and what each of sums comes to for them (sum, average, lowest, highest, filled, different), in figures as bare numbers. said is what a group says as the table shows it, an amount as $18,240.00 and a person by name, though a day as 2026-08-28, and account whose it is. With no group, one line for all of them. A column of dates groups by day, week, month, quarter or year. 20 groups a page unless page gives a limit, and found says how many there are. They stand in the order a sort by that column has, or by the sorts of pick where one names that column or one of sums: largest sum first with down, so that a limit of 5 answers the five who spent most. today is as in rows. Refused for a table of more than about a million cells.", example = crate::examples::sums)]
    Sums {
        table: u64,
        view: Option<u64>,
        pick: Option<Pick>,
        group: Option<Group>,
        sums: Vec<Sum>,
        today: Option<String>,
        page: PageRequest,
    } = 3,
    #[ask(Reply::Row(Option<Open<RowWhole>>))]
    #[tool_query(description = "One row whole, each cell under its column's name, with who added it and who changed it last; not_found names the cells somebody looked up in vain. today is as in rows. Null where it is gone.", example = crate::examples::row)]
    Row {
        table: u64,
        row: u64,
        today: Option<String>,
    } = 4,
    #[ask(Reply::Cell(Option<Open<Read>>))]
    #[tool_query(description = "One cell: what it says, who wrote it, when and at whose request, where they had it from, and what it held before. today is as in rows. Null where the row is gone.", example = crate::examples::cell)]
    Cell {
        table: u64,
        row: u64,
        column: String,
        today: Option<String>,
    } = 5,
    #[ask(Reply::Changes(PageRows<Open<Change>>))]
    #[tool_query(description = "What was done to a table, the newest first: who did it, when, at whose request, and whether it was taken back. asked, the link of a message, leaves only what that message asked for: its numbers are what take_back takes to undo a whole piece of work.", example = crate::examples::changes)]
    Changes {
        table: u64,
        asked: Option<String>,
        page: PageRequest,
    } = 6,
    #[ask(Reply::RowChanges(PageRows<Open<RowChange>>))]
    #[tool_query(description = "What was done to one row, the newest first, each with the cells it wrote, by their column's number, and what they held before.", example = crate::examples::row_changes)]
    RowChanges {
        table: u64,
        row: u64,
        page: PageRequest,
    } = 7,
    #[ask(Reply::Whole(PageRows<(u64, Open<Row>)>))]
    #[tool_query(description = "Every row of a table as it is kept, by number, for a client that holds the table and works on it itself: read table first, then all pages of this, then since from the change that table said. Whoever only wants some rows as words asks rows.", example = crate::examples::whole)]
    Whole { table: u64, page: PageRequest } = 8,
    #[ask(Reply::News(Open<News>))]
    #[tool_query(description = "The rows that changed after change since, as they stand now, null for one that is gone. A page holds as many rows and changes together as its limit says. Go on while next is not null, then ask again from through whenever the table's change has moved past it.", example = crate::examples::since)]
    Since {
        table: u64,
        since: u64,
        page: PageRequest,
    } = 9,
    #[ask(Reply::LinkPreviews(Labels))]
    #[tool_query(description = "What a link into tables is called: a table by its name, a row by its first cell and what stands beside it, a saved view by its name.", example = crate::examples::link_previews)]
    LinkPreviews(store::labels::LinkPreviews) = 10,
    #[ask(Reply::LinkThings(store::things::Things))]
    #[tool_query(description = "The table each of these link paths leads into, and whether it was removed.", example = crate::examples::link_things)]
    LinkThings(store::things::LinkThings) = 11,
    #[ask(Reply::LinksListed(store::things::Listed))]
    #[tool_query(description = "The tables, the one made last first, as lines of a list.", example = crate::examples::links_listed)]
    LinksListed(store::things::LinksListed) = 12,
    #[ask(Reply::LinksFound(store::found::Found))]
    #[tool_query(description = "The tables whose name has every word of a text, the last as the start of one. Rows are found by rows.", example = crate::examples::links_found)]
    LinksFound(store::found::LinksFound) = 13,
    #[ask(Reply::LinksInside(Inside))]
    #[tool_query(description = "The rows of any table that hold one of several texts, for a search over the whole network: it reads through all the tables, and says so where they hold more than one question reads.", example = crate::examples::links_inside)]
    LinksInside(store::found::LinksInside) = 14,
    #[ask(Reply::Screen(Option<String>))]
    #[tool_query(description = "The json-render JSON of a saved view that is a screen somebody made, as save_screen takes it: read it before you change it. Null for a view that is none.", example = crate::examples::screen)]
    Screen { table: u64, view: u64 } = 15,
    #[ask(Reply::Rows(Open<Found>))]
    #[tool_query(description = "The rows that rows answers, asked the same way, each cell in the words the table shows it in: an amount as $18,240.00 and a person by name. A date comes as 2026-08-28 all the same, since each reader has their own way of writing one: in a screen {\"$format\": \"date\", \"style\": \"medium\"} writes it so. For a screen (save_screen) or a message somebody reads; what you write back you read with rows.", example = crate::examples::rows_shown)]
    RowsShown {
        table: u64,
        view: Option<u64>,
        pick: Option<Pick>,
        columns: Option<Vec<String>>,
        today: Option<String>,
        page: PageRequest,
    } = 16,
    #[ask(Reply::Kinds(PageRows<Open<Made>>))]
    #[tool_query(description = "The kinds of column that people and agents made here, the newest first: what each is kept as, takes, shows, opens and offers, who made it and for whom. A column of any table takes one as {\"made\": 3}, by its number. offered false lists those taken out of the list.", example = crate::examples::kinds)]
    Kinds {
        offered: Option<bool>,
        page: PageRequest,
    } = 17,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Tables(PageRows<Open<Listed>>) = 0,
    Table(Option<Open<Table>>) = 1,
    Rows(Open<Found>) = 2,
    Sums(Open<Sums>) = 3,
    Row(Option<Open<RowWhole>>) = 4,
    Cell(Option<Open<Read>>) = 5,
    Changes(PageRows<Open<Change>>) = 6,
    RowChanges(PageRows<Open<RowChange>>) = 7,
    Whole(PageRows<(u64, Open<Row>)>) = 8,
    News(Open<News>) = 9,
    LinkPreviews(Labels) = 10,
    LinkThings(store::things::Things) = 11,
    LinksListed(store::things::Listed) = 12,
    LinksFound(store::found::Found) = 13,
    LinksInside(Inside) = 14,
    Screen(Option<String>) = 15,
    Kinds(PageRows<Open<Made>>) = 16,
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}

#[test]
fn variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Create",
            "Rename",
            "Remove",
            "AddColumn",
            "EditColumn",
            "RemoveColumn",
            "Add",
            "Write",
            "Delete",
            "TakeBack",
            "SaveView",
            "RemoveView",
            "SaveScreen",
            "MakeKind",
            "OfferKind",
            "PrepareLive",
        ]
    );
    assert_eq!(
        describe::variants::<Query>(),
        [
            "Tables",
            "Table",
            "Rows",
            "Sums",
            "Row",
            "Cell",
            "Changes",
            "RowChanges",
            "Whole",
            "Since",
            "LinkPreviews",
            "LinkThings",
            "LinksListed",
            "LinksFound",
            "LinksInside",
            "Screen",
            "RowsShown",
            "Kinds",
        ]
    );
    assert_eq!(
        describe::variants::<Cell>(),
        [
            "Empty", "Text", "Number", "Day", "Time", "Yes", "Choice", "Person", "Link", "Missing",
        ]
    );
    assert_eq!(
        describe::variants::<Kind>(),
        [
            "Text",
            "Number",
            "Percent",
            "Money",
            "Date",
            "Time",
            "YesNo",
            "Choice",
            "Person",
            "File",
            "Link",
            "Calculates",
            "Made",
        ]
    );
    assert_eq!(
        describe::variants::<What>(),
        [
            "Made",
            "Named",
            "Added",
            "Wrote",
            "Deleted",
            "ColumnMade",
            "ColumnChanged",
            "ColumnRemoved",
            "ViewSaved",
            "ViewRemoved",
            "TookBack",
            "Removed",
        ]
    );
}
