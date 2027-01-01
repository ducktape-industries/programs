//! The metrics program's contract: the figures this network has, each read every five minutes and kept.
//! What the computers count (`counted`) comes by itself for every program that runs; what only a program
//! knows is a figure (`figure`) made of what it answers, by its own code or by somebody from outside.
mod counted;
mod dashboard;
pub mod examples;
mod figure;

pub use abi::AccountNumber;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use counted::{Count, Counted, Counter, Counts, Spreads, Tally, Told, Whose};
pub use dashboard::{Chart, Charted, Dashboard, DashboardChange, Did};
pub use figure::{
    Changed, Definition, Figure, FigureId, From, Kind, MILLION, Maker, Named, Of, Own, Source,
    Takes, Tongue, Trouble, Unit, at_percentile, figure_and_percentile, is_a_computer,
    on_a_computer, own_figure, part_of, program_in,
};
pub use program::ProgramId;
use scheduler_role::RunRefused;
use store::labels::Labels;
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/metrics";

pub const MINUTE: u64 = 60 * 1_000;
pub const HOUR: u64 = 60 * MINUTE;
pub const DAY: u64 = 24 * HOUR;

pub const EVERY: u64 = 5 * MINUTE;

pub const EACH_FOR: u64 = 2 * DAY;

pub const HOURLY_FOR: u64 = 90 * DAY;

pub const SPREADS_HOURLY_FOR: u64 = 9 * DAY;

pub const GONE_AFTER: u64 = 8 * DAY;

pub const THINGS: usize = 500;

pub const SLOWEST: u8 = 95;

pub const POINTS: usize = 10_000;

pub const READ: &str = "read";

pub const UNREAD: &str = "unread-for";

pub const SILENT: &str = "silent-for";

pub const STOOD: &str = "stood-still";

pub const OF_A_PROGRAM: &str = "program";

pub const MOVED: &str = "moved";

pub const DASHBOARD: &str = "dashboard";

pub const LINES: usize = 8;

/// One thing of a figure, or with an empty `thing` a figure of the network as a whole.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Series {
    pub figure: FigureId,
    pub thing: String,
}

/// How one thing of a figure stands: when it was read last (`read`) and what that said (`newest`: what
/// stood, how many came in the five minutes up to it, or their mean), what it was over the hour and the day
/// up to then, and over the same hour and day a week before. A span in which nothing was read has no
/// value, never a zero, so what is younger than a week has none for the week before. Nobody knows how
/// many came in a span that goes back past the first reading, so what grows has no `day` in its first
/// one. A span with a gap in it has as many as would have come at the pace of what was read.
///
/// A thing stands here for as long as there is one: what a program's answer names, until an answer
/// is read that names it no more; what the computers count, until nothing came of it in `GONE_AFTER`.
/// One that was only not read stays, and `read` says since when.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Standing {
    pub series: Series,
    pub read: u64,
    pub newest: Option<u64>,
    pub hour: Option<u64>,
    pub hour_a_week_before: Option<u64>,
    pub day: Option<u64>,
    pub day_a_week_before: Option<u64>,
}

/// What a thing of a figure was from `from`, for each step, oldest first; null where nothing was read.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Line {
    pub series: Series,
    pub values: Vec<Option<u64>>,
}

/// What one thing of a figure was on a day of UTC, which began at `day`, beside the day before it and the
/// same day a week before. `change` is how far it went from the nearer of the two, in millionths of all
/// there was of that figure.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Moved {
    pub series: Series,
    pub day: u64,
    pub value: u64,
    pub day_before: Option<u64>,
    pub week_before: Option<u64>,
    pub change: u64,
}

/// The last day of UTC, which began at `day`, that was laid beside the day before it and the same day a week
/// before. `had_others` says whether anything of it had either of the two.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Compared {
    pub day: u64,
    pub had_others: bool,
}

/// What a definition would read now: each thing with what was read of it, for a mean its two totals, or
/// in `trouble` why it would not read. `is_whole` is as a figure's `from` says it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Tried {
    pub values: Vec<(String, u64, Option<u64>)>,
    pub is_whole: bool,
    pub trouble: Option<String>,
}

/// What metrics does by itself, a piece in each run and each told where it was refused, so that none
/// holds up another.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Work {
    /// Begins a round and books the next.
    Round = 0,
    /// Says how long ago each source was read, and goes on to the first figure.
    Unread { round: u32 } = 1,
    /// Reads one figure, and goes on to the next one that this round has not read.
    Read { round: u32, figure: FigureId } = 2,
    /// Finds which programs changed since this was done last, and goes on to look at them.
    Changes = 3,
    /// Asks one program that changed which figures it says of its own answers, and goes on to the next.
    Look { program: ProgramId } = 4,
    /// Lays the next shelf's day beside the days before, and goes on to the one after it.
    Compare = 5,
    /// Takes out some of what was kept of a figure that ended.
    Sweep { shelf: u32 } = 6,
    /// Takes out some of what was changed on a dashboard that ended.
    SweepChanges { dashboard: u32 } = 7,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "The network's figures in one place, read every five minutes and kept: how the network, each program, each of its computers and anything a program keeps are doing now, went, and were a week before. Reach for it when somebody asks how something is doing, says that it got slower, dearer or worse, or wants to see whether a change helped, and look yourself before you say that it did. Any program that runs has figures here with nobody preparing anything: its ops by name with how many, refused and how long, its tables with rows added and deleted, its time in blocks, its queries. What only that program knows (orders that wait, money owed) you make a figure of with one op, define: a query it answers already, and the place in the answer. program answers all there is of one program, moved what changed most yesterday on the whole network. What people look at every day stands on a dashboard, charts beside each other: put one on it when somebody wants to keep an eye on something. It judges nothing and wakes nobody. Guide: ## See how something is doing, ## Make a figure, ## Put charts beside each other, ## What comes by itself."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Makes a figure of what a program answers already: what people read, the unit, what it is of, and where it is: one of the program's queries as JSON text and the place in the reply. A number there is itself and a list is how many it holds; with thing, each of a list is a thing of its own, at most 500. takes says whether what is read stands (standing), only grows (growing), is two growing totals (mean, with per), is such a total and how many were how large (spread, with per at a list of [bucket, count]) or is a time (since). It is read every five minutes from then on, with one question, and stays read when the program changes, as long as the place is still there. Refused, saying what is there instead, where the query or the place is none of the program's, and where the answer goes on past its page: ask try first, which shows what it would read and keeps nothing. Look in figures before, since somebody may have made it. Any account. Returns the figure's number, by which standings, lines and any condition on it name it.", returns = FigureId, example = crate::examples::define)]
    Define {
        program: ProgramId,
        figure: Definition,
    } = 0,
    #[tool_op(ends = at_once, description = "Puts other words on a figure somebody made: its title, its meaning and both in other languages. What it reads stays. Whoever made it, or a member of the network's owners.", example = crate::examples::reword)]
    Reword {
        figure: FigureId,
        title: String,
        meaning: String,
        also: Vec<Tongue>,
    } = 1,
    #[tool_op(ends = at_once, description = "Says where a figure stands now that its place is gone from the program's answer, or that asking for it broke off: the same thing at another place, or by a cheaper query. The figure keeps its number and what was kept of it, and says since when it is read so. Only while it is in trouble: one that reads well is another figure once it reads something else, so make that with define. Whoever made it, or a member of the network's owners.", example = crate::examples::mend)]
    Mend { figure: FigureId, source: Source } = 2,
    #[tool_op(ends = at_once, description = "Ends a figure somebody made: it is read no more, what was kept of it goes, and nothing else ever gets its number. Whoever made it, or a member of the network's owners. One that a program's own code says only an owner ends: what was kept goes, and while the code says it, it begins anew at once. What the computers count cannot be ended.", example = crate::examples::end)]
    End { figure: FigureId } = 3,
    #[tool_op(ends = at_once, description = "Nobody has to send it: metrics books each piece of its own work itself. Send round where figures stand still, which begins one unless this one was begun. Any account.", example = crate::examples::work)]
    Work { work: Work } = 4,
    #[tool_op(ends = at_once, description = "Only the scheduler sends it: a piece of work was refused, so metrics says why on the figure it was of and goes on with the next.", example = crate::examples::work_refused)]
    WorkRefused { work: Work, refused: RunRefused } = 5,
    #[tool_op(ends = at_once, description = "What a computer that runs older code of metrics sends in place of tally: the same without how its means are made up.", example = crate::examples::tell)]
    Tell {
        node: Option<Counts>,
        halo: Option<Counts>,
    } = 6,
    #[tool_op(ends = at_once, description = "Only a computer that metrics is placed on sends it, a member of the network or one that gets metrics' work from it by halo's send_work, once a round: what its node and its halo counted, as totals since each of them started, and of what they tell a mean of, how many were how large.", example = crate::examples::tally)]
    Tally { tally: Open<Tally> } = 7,
    #[tool_op(ends = at_once, description = "Makes a dashboard: a page of charts beside each other for what somebody looks at often. title is what people read, in their own words, and stays as written in every language. charts stand on it from the start, in this order, each as put_chart takes one, and none makes it empty. Look in dashboards before, since one may be there that only lacks a chart. Refused whole where one of the charts would show nothing. Any account. Returns its number, by which everything else names it and duck://<network>/@ducktape-industries/metrics/dashboard/<number> opens it.", returns = u32, example = crate::examples::make_dashboard)]
    MakeDashboard { title: String, charts: Vec<Chart> } = 8,
    #[tool_op(ends = at_once, description = "Calls a dashboard something else, in one's own words, in every language. dashboard_changes says what it was called before. Any account.", example = crate::examples::rename_dashboard)]
    RenameDashboard { dashboard: u32, title: String } = 9,
    #[tool_op(ends = at_once, description = "Ends a dashboard: it is gone with what was on it and all its changes, and nothing else ever gets its number. The figures on it stay as they are. Whoever made it, or a member of the network's owners.", example = crate::examples::end_dashboard)]
    EndDashboard { dashboard: u32 } = 10,
    #[tool_op(ends = at_once, description = "Puts a chart on a dashboard, in front of the chart before names or, with none, as the last. things draws the things of one figure that are named, called as standings calls them, up to 8, each a line of its own; it names none for a figure of the network as a whole. most draws whichever how_many things of a figure, 1 to 8, are most in the time that is looked at, so a program that is new tomorrow stands there by itself. figure is any id figures answers, op-time@95 too. chart_lines first shows what it would draw. Refused, saying which, where the figure, a thing of it, the dashboard or the chart in before is not there. Any account. Returns the chart's number on that dashboard.", returns = u32, example = crate::examples::put_chart)]
    PutChart {
        dashboard: u32,
        chart: Chart,
        before: Option<u32>,
    } = 11,
    #[tool_op(ends = at_once, description = "Moves a chart of a dashboard in front of the one before names, or with none to the end. Any account.", example = crate::examples::move_chart)]
    MoveChart {
        dashboard: u32,
        number: u32,
        before: Option<u32>,
    } = 12,
    #[tool_op(ends = at_once, description = "Takes a chart off a dashboard. Its figure stays as it is. dashboard_changes keeps the chart and where it stood, which put_chart takes to put it back. Any account.", example = crate::examples::take_chart)]
    TakeChart { dashboard: u32, number: u32 } = 13,
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Described,
    ::program::Ask,
)]
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Figures(PageResponse<Open<Figure>>))]
    #[tool_query(description = "Every figure this network has, a page at a time: its id, what it is called and means, its unit (count, millionths of a whole, microseconds or bytes), what it is of, how it is taken over a time (standing: the mean, growing: how many came, mean: the mean of what came, spread: that mean, and by the figure's id with @95 after it what 95 of 100 stayed under, since: how long ago), and where it comes from: the computers, a program's own code or somebody's definition. trouble says why one is not read now, changed when how it is read was changed last. standings answers what they are.", example = crate::examples::figures)]
    Figures { page: PageRequest } = 0,
    #[ask(Reply::Figure(Option<Open<Figure>>))]
    #[tool_query(description = "One figure by its id, as figures answers it. One that takes a spread also goes by its id and a number from 1 to 99, here and wherever a figure is named: op-time@95 is what 95 of 100 stayed under, so what a few slow ones do to a program shows there while the mean stands still. null for none: one that ended is gone, and its number is nobody else's.", example = crate::examples::figure)]
    Figure { figure: FigureId } = 1,
    #[ask(Reply::Standings(PageResponse<Open<Standing>>))]
    #[tool_query(description = "How a figure stands, for each thing it is of or for those named in things, what was most first, over the last day, or while there is no day of it over the last hour, or else in the newest reading: what the newest reading said and when, what it is over the last hour and the last day, and what it was over the same hour and day a week before. Growing figures say how many came in that time. A null is a time in which nothing was read, or for a growing figure one that goes back past its first reading, as day does until it was read for a whole one. It is never a zero.", example = crate::examples::standings)]
    Standings {
        figure: FigureId,
        things: Vec<String>,
        page: PageRequest,
    } = 2,
    #[ask(Reply::Standings(PageResponse<Open<Standing>>))]
    #[tool_query(description = "Everything known of one program, a page at a time, as standings answers it: the figures made of its answers, and what the computers count of it, of each of its ops, of each of its tables, and then of what it is asked, each of its queries by name with how many were answered and how much work one takes, in that order, and of each of these in the order of standings. Beside each mean that has a spread stands what 95 of 100 stayed under, as op-time@95. Ask it first when somebody says that a program is slow, fails or behaves differently.", example = crate::examples::program)]
    Program {
        program: ProgramId,
        page: PageRequest,
    } = 3,
    #[ask(Reply::Lines(Vec<Line>))]
    #[tool_query(description = "How things of figures went from one time to another, in steps of step ms, 300000 or more: one value a step, oldest first, null where nothing was read. Each reading is kept for two days, one an hour for ninety, one a day for good, so a finer step than that is mostly null; what so many of 100 stayed under (op-time@95) is kept by the hour for nine days. What landed in that time is in programs landed, and a bend where a program's code changed is worth reading against it.", example = crate::examples::lines)]
    Lines {
        series: Vec<Series>,
        from: u64,
        to: u64,
        step: u64,
    } = 4,
    #[ask(Reply::Moved(PageResponse<Open<Moved>>))]
    #[tool_query(description = "What moved most on a day of UTC, the last whole one or the one that holds day (ms), on the whole network and largest first: every thing of a figure that was far from what it was both the day before and the same day a week before, where there are such days. change is how far, in millionths of all there was of that figure, so a program that went from 1% to 30% of the time in blocks stands before an op that came three times in place of once; less than 1% is left out. What 95 of 100 stayed under is laid beside its days too, as op-time@95. A day is laid beside the others in the first minutes after it, and kept for eight days. A good first question on any morning.", example = crate::examples::moved)]
    Moved { day: Option<u64>, page: PageRequest } = 5,
    #[ask(Reply::Tried(Open<Tried>))]
    #[tool_query(description = "What a definition would read now, keeping nothing: each thing with its value, or in trouble why it does not read, naming what the program's answer has in its place. is_whole false says that a list came which is no page, so nobody can tell whether it is all there is. Ask it before define and mend.", example = crate::examples::try_it)]
    Try {
        program: ProgramId,
        figure: Definition,
    } = 6,
    #[ask(Reply::LinkPreviews(Labels))]
    #[tool_query(description = "What a link here is called: to a figure (<figure>), to one thing of it (<figure>/<thing>), to all there is of a program (program/<program>), to what moved most yesterday (moved), or to a dashboard (dashboard/<number>).", example = crate::examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews) = 7,
    #[ask(Reply::Dashboards(PageResponse<Open<Dashboard>>))]
    #[tool_query(description = "Every dashboard, a page at a time, oldest first: its number, what it is called, who made it (none for the one metrics brings) and its charts in order, each with its number, its figure and which things of it. What a chart shows is asked with chart_lines.", example = crate::examples::dashboards)]
    Dashboards { page: PageRequest } = 8,
    #[ask(Reply::Dashboard(Option<Open<Dashboard>>))]
    #[tool_query(description = "One dashboard by its number, as dashboards answers it. null for none: one that ended is gone.", example = crate::examples::dashboard)]
    Dashboard { dashboard: u32 } = 9,
    #[ask(Reply::DashboardChanges(PageResponse<Open<DashboardChange>>))]
    #[tool_query(description = "What was changed on a dashboard, a page at a time, newest first: when, by which account, and what: put a chart on it, moved one, took one off or renamed it, each with what stood there until then. To put something back, send that: put_chart with the chart and the before of a took, move_chart with the before of a moved, take_chart of what was put, rename_dashboard with from. Refused where there is no such dashboard.", example = crate::examples::dashboard_changes)]
    DashboardChanges { dashboard: u32, page: PageRequest } = 10,
    #[ask(Reply::Lines(Vec<Line>))]
    #[tool_query(description = "What a chart shows from one time to another, whether it is on a dashboard or not, as lines answers it: one line for each thing, those named in their order, and for most those that were most in that time, first the one that was most. A thing nothing was ever read of has a line of nulls here, and put_chart refuses it. Refused otherwise as put_chart refuses the chart, and as lines refuses the time.", example = crate::examples::chart_lines)]
    ChartLines {
        chart: Chart,
        from: u64,
        to: u64,
        step: u64,
    } = 11,
    #[ask(Reply::Compared(Option<Open<Compared>>))]
    #[tool_query(description = "The last day of UTC (when it began, in ms) that was laid beside the day before it and the same day a week before, which is the one moved answers of when it is asked for no day. had_others false says that nothing of it had either of the two, as on a network's first day: then moved answers nothing since there was nothing to compare, and not since nothing moved. null until a first day was laid beside others.", example = crate::examples::compared)]
    Compared = 12,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Figures(PageResponse<Open<Figure>>) = 0,
    Figure(Option<Open<Figure>>) = 1,
    Standings(PageResponse<Open<Standing>>) = 2,
    Lines(Vec<Line>) = 3,
    Moved(PageResponse<Open<Moved>>) = 4,
    Tried(Open<Tried>) = 5,
    LinkPreviews(Labels) = 6,
    Dashboards(PageResponse<Open<Dashboard>>) = 7,
    Dashboard(Option<Open<Dashboard>>) = 8,
    DashboardChanges(PageResponse<Open<DashboardChange>>) = 9,
    Compared(Option<Open<Compared>>) = 10,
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
            "Define",
            "Reword",
            "Mend",
            "End",
            "Work",
            "WorkRefused",
            "Tell",
            "Tally",
            "MakeDashboard",
            "RenameDashboard",
            "EndDashboard",
            "PutChart",
            "MoveChart",
            "TakeChart"
        ]
    );
    assert_eq!(
        describe::variants::<Work>(),
        [
            "Round",
            "Unread",
            "Read",
            "Changes",
            "Look",
            "Compare",
            "Sweep",
            "SweepChanges"
        ]
    );
    assert_eq!(
        describe::variants::<Query>(),
        [
            "Figures",
            "Figure",
            "Standings",
            "Program",
            "Lines",
            "Moved",
            "Try",
            "LinkPreviews",
            "Dashboards",
            "Dashboard",
            "DashboardChanges",
            "ChartLines",
            "Compared"
        ]
    );
}

#[test]
fn what_the_computers_count_has_a_name_each() {
    let mut names: Vec<_> = Counted::ALL.iter().map(|counted| counted.name()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), Counted::ALL.len());
    assert!(!names.contains(&OF_A_PROGRAM));
    assert!(!names.contains(&MOVED));
    assert!(!names.contains(&DASHBOARD));
    assert_eq!(
        program_in(&part_of("acme/orders", "place order")),
        "acme/orders"
    );
}
