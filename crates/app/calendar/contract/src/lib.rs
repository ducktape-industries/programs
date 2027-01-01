//! The `calendar` program's contract: the ops it takes, the questions it answers and the paths of its
//! links.
pub mod address;
pub mod examples;
mod model;

pub use abi::AccountNumber;
use abi::open::Open;
pub use address::{Address, EVENT, Goes, TIME, WORDS, announced, id_of, of_id};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use encryption_role::Sealed;
pub use model::*;
pub use program::preview::{LinkAction, LinkOp};
use scheduler_role::RunRefused;
use store::ends::Endings;
use store::glance::Glances;
use store::labels::Labels;
use store::standings::Standings;
pub use store::{PageRequest, PageRows};

pub const PROGRAM: &str = "ducktape-industries/calendar";

/// How long before a meeting its people are told, and the agents in it asked (ms).
pub const BEFORE: u64 = 10 * 60_000;

/// How many accounts, and how many lists, one question reads.
pub const AT_ONCE: usize = 100;

/// How many events one comes after, and how many come after it.
pub const BESIDE: usize = 20;

/// How many events that come after one another are looked through for a circle.
pub const JOINED: usize = 200;

/// How many links an event holds.
pub const LINKS: usize = 50;

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Described,
)]
#[tool_about(
    "The network's calendar: when people meet, when agents work, and what takes place. Reach for it whenever somebody says when: a meeting, a call at three, something due on Friday or a day off, who is free, what is on this week, a reminder with others in it, or anything that is to be done every day, every Monday or on the first of the month. An event has a time, the people and agents in it and a place to talk. An agent in an event always has a line saying what it does there: it is asked by itself when the time comes, does it, and what it says stands on the calendar, so work that repeats is an event with only an agent in it, and whoever moves that event moves the work. What has to be done by a day is an event with due: it names the thing it is about (with), such as a task, and is over as soon as that is; a task has no date of its own. links holds what an event is about, pages, tasks, files and web addresses, and after says which events come first, so that when one day moves, shifts says what else has to. days says what is on, free when several people can meet, create makes an event, move moves one time or several together and set_when every time from there on, set_work changes what an agent does. Everyone on the network reads an event unless it is private; in a private one others see only when its people are busy, and no agent can be in one. An agent can't hear a call: it reads and writes in the comments of the time. To do one thing once later and alone, harness's schedule_run is less; work without a date is a task's; to be woken by a figure is triggers'. The guide shows each with the JSON to send: ## See what is on, ## Make an event, ## Have an agent do something every week, ## Say by when something has to be done, ## Move something, ## Show other dates on the calendar, ## Links."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Put an event on the calendar. when is starts and ends as a clock (2027-02-04 15:00) or as whole days (2027-02-04, ends the last of them), the zone that clock is of (a place's, such as Pacific/Auckland; left out, the one you told with set_zone), and repeats, the rule it takes place again by as calendars write it, such as FREQ=WEEKLY;BYDAY=TH, FREQ=MONTHLY;BYDAY=1FR or FREQ=DAILY;UNTIL=20270601. ends left out is for what takes no time of its own, as an agent's work. people are the people in it: each is told, and asked whether they come. work is for agents, each with a line saying what it does, written to it as you would ask it: with people in the event it is asked ten minutes before the start and answers in the comments there, alone in it at the start. place is the duck:// link of the room the call is in, or where it is in words. links are the pages, tasks, files and web addresses it is about. due says that something has to be done by then: when has no ends, no agent works in it, and with is the duck:// link of the thing here that has to be done, such as a task, with whose end it is over; where that thing never ends, as a page, and without with, finish marks it done. after are the numbers of the events it comes after, 20 at most, none of which may repeat; an agent's work goes ahead at its time all the same. private hides everything but when and who from all others: send no title, about, place, links, with or work with it, but their encrypted form with seal, which an app does by itself. from is the link of what asked for it. Answers its number. Ask free before you choose a time for people. Refused for a rule or a zone that can't be read, naming the part, and for an agent that doesn't answer you or this program. Any account.", returns = u64, example = crate::examples::create)]
    Create {
        title: Option<String>,
        about: Option<String>,
        when: When,
        people: Vec<AccountNumber>,
        work: Vec<Does>,
        place: Option<String>,
        links: Vec<String>,
        due: bool,
        with: Option<String>,
        after: Vec<EventId>,
        private: bool,
        from: Option<String>,
    } = 0,
    #[tool_op(ends = at_once, description = "Change what an event says, for all its times. Only what you give changes. about carries the text you read (over) beside the new one, so what somebody else wrote meanwhile stays. link and unlink add and take off links. due makes it something that has to be done by then, or no longer; with names the thing that has to be done, and an empty one takes that off. after and not_after add and take off the events it comes after. Refused for a private event, whose words are seal's, for something due that has an end or an agent in it, and where an event would come after itself or repeats. Any account.", example = crate::examples::edit)]
    Edit {
        event: EventId,
        title: Option<String>,
        about: Option<Rewritten>,
        place: Option<String>,
        link: Vec<String>,
        unlink: Vec<String>,
        due: Option<bool>,
        with: Option<String>,
        after: Vec<EventId>,
        not_after: Vec<EventId>,
    } = 1,
    #[tool_op(ends = at_once, description = "The words of a private event, encrypted for the people in it: the borsh of its title, about, place and links, under the key of the thing event <n> of this program, as its item words (encryption's guide, ## A client of your own). over is the event's revision you wrote them at; refused stale where they were written since, and over 8000 bytes. An app or ducktape-sealed does this; an agent opens nothing encrypted. Whoever is in the event.", example = crate::examples::seal)]
    Seal {
        event: EventId,
        words: Sealed,
        over: u32,
    } = 2,
    #[tool_op(ends = at_once, description = "Bring people into an event, for all its times. Each is told and asked whether they come; one who is in it already is passed over. An agent comes in by set_work, which says what it does. An open event: any account. A private one: whoever is in it.", example = crate::examples::add_people)]
    AddPeople {
        event: EventId,
        people: Vec<AccountNumber>,
    } = 3,
    #[tool_op(ends = at_once, description = "Take somebody out of an event, a person or an agent, for all its times to come. Out of a private event, they can't open what is written from then on. An open event: any account. A private one: whoever is in it.", example = crate::examples::take_out)]
    TakeOut {
        event: EventId,
        account: AccountNumber,
    } = 4,
    #[tool_op(ends = at_once, description = "Say what an agent does in an event, from its next time on, and bring it in where it wasn't. In something due it does nothing: give its work an event of its own before that day. Write it as you would ask it yourself, whole, since the line is all it is asked: what to do, where to look, and what to answer in the comments. Its first line there is what stands on the calendar. An agent changes its own line the same way. Refused where the agent doesn't answer you or this program, saying which, and in a private event. Any account.", example = crate::examples::set_work)]
    SetWork {
        event: EventId,
        agent: AccountNumber,
        work: String,
    } = 5,
    #[tool_op(ends = at_once, description = "Move one time of an event, on its own zone's clock or that of the zone you name, or several times together, 100 at most, all of them or none. An event's other times stay. Their people are told. Ask shifts first where others come after it, and send what it answers beside it. An agent in one then does its work at the new time, so refused where it doesn't answer you, where it began already, and for a time that is over. A time moved into the past asks nobody. Any account; of a private event whoever is in it.", example = crate::examples::move_one)]
    Move { moves: Vec<Moved> } = 6,
    #[tool_op(ends = at_once, description = "Change when an event takes place, from one of its times on: move every week to Tuesday, make it last longer, repeat it otherwise or no more. What took place before stands. when is as in create, starts being the new start of that very time, and COUNT counting from it. Where it takes place as often as before, each time keeps its comments, its answers and whether it is called off; otherwise the times from there on are new ones. Times moved by themselves go back to the rule. Answers the name of that time by now. Its people are told. Refused as move is, for a time that has begun of an event that repeats: name the next, and for a rule on an event that comes after another or before one. Any account; of a private event whoever is in it.", returns = Time, example = crate::examples::set_when)]
    SetWhen {
        event: EventId,
        from: Time,
        when: When,
    } = 7,
    #[tool_op(ends = at_once, description = "Say whether you come: yes, maybe or no, for one time, or with time left out for every time you said nothing else for. It is your own answer; nobody gives another's. Refused where you aren't in the event.", example = crate::examples::answer)]
    Answer {
        event: EventId,
        time: Option<Time>,
        answer: Answer,
    } = 8,
    #[tool_op(ends = at_once, description = "Call off one time of an event, or with time left out all of it from now on. Its people are told, and an agent in it isn't asked. It stays on record, and bring_back takes it back. Any account; of a private event whoever is in it.", example = crate::examples::call_off)]
    CallOff { event: EventId, time: Option<Time> } = 9,
    #[tool_op(ends = at_once, description = "Take back that a time was called off, or with time left out that all of an event was. Refused where an agent in it doesn't answer you. Any account; of a private event whoever is in it.", example = crate::examples::bring_back)]
    BringBack { event: EventId, time: Option<Time> } = 10,
    #[tool_op(ends = at_once, description = "Have the agents of an event do their work now. With time left out, that is a time of its own beside the others, whose name this answers, and the next one stays where it is. With a time that has begun and isn't over, such as one nothing came of, they are asked again there. Refused where no agent is in it, where one doesn't answer you, and for a time beside the one of an event that comes after another or before one. Any account.", returns = Time, example = crate::examples::do_now)]
    DoNow { event: EventId, time: Option<Time> } = 11,
    #[tool_op(ends = at_once, description = "Have a list of another program stand on everyone's calendar: a table's column of dates, a public calendar that feeds follows. list is its address, as lists answers it. Each reader turns it off and on for themselves. Any account.", example = crate::examples::show)]
    Show { list: String } = 12,
    #[tool_op(ends = at_once, description = "Take a list of another program off everyone's calendar. The list itself stays as it is. Any account.", example = crate::examples::hide)]
    Hide { list: String } = 13,
    #[tool_op(ends = at_once, description = "Tell others which zone's clock you go by, such as Asia/Seoul, so that they see what an event's time is for you; left out, nobody is told any more. Everyone can read it, and it says about where you live, so do this only for yourself and set it for nobody unasked.", example = crate::examples::set_zone)]
    SetZone { zone: Option<String> } = 14,
    #[tool_op(ends = at_once, description = "The scheduler's run at the next moment something of an event is due: its agents are asked, its people told, and the moment after it is booked. Sent by anybody at another moment it does nothing.", example = crate::examples::due)]
    Due { event: EventId, booked: u64 } = 15,
    #[tool_op(ends = at_once, description = "The scheduler's word that a run of an event was refused. Refused from any other sender.", example = crate::examples::not_due)]
    NotDue {
        event: EventId,
        booked: u64,
        refused: RunRefused,
    } = 16,
    #[tool_op(ends = at_once, description = "Say that something due is done, or with done false that it isn't after all. With time left out, the first that isn't done. Refused where it takes place once and is over with the thing it is about, such as a task: end that one. Any account; of a private event whoever is in it.", example = crate::examples::finish)]
    Finish {
        event: EventId,
        time: Option<Time>,
        done: bool,
    } = 17,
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
    #[ask(Reply::Days(PageRows<Open<Item>>))]
    #[tool_query(description = "What takes place from one day through another, both dates of zone, in the order it begins: the events that any of the accounts in of are in (100 at most), those with nobody in them, which are everyone's, and the things of the lists named, by their address. Each is one time of an event, with its name (event, rule and n), when it begins and ends on zone's clock, the first few people in it with what they answered, and for an agent what it does and what came of it: far is asked, works, waits (with why and, for a booked time, booked_for in Unix ms), said (its words in said) or not_done (with why). A private event has no title: its people are busy then. stands is called_off for a time that was. due is there for what has to be done by then: stands is how far it is, over with the word and the tone of the thing it is about, so a cancelled task doesn't read as done. after says which events it comes after, over how many of them hold it back no more, and is_early that it begins before one of the others is over. An answer begins with each list that things are missing of (silent) and why: say so to whoever asked. 50 a page unless page gives a limit; go on with next.", example = crate::examples::days)]
    Days {
        from: String,
        to: String,
        zone: String,
        of: Vec<AccountNumber>,
        lists: Vec<String>,
        page: PageRequest,
    } = 0,
    #[ask(Reply::Event(Option<Open<Event>>))]
    #[tool_query(description = "One event: what it says, since when and by which rules it takes place (the last stretch is the one in force), and the first fifty people in it with what each said for every time, what an agent does, who wrote that, and the zone each told. Null where there is none.", example = crate::examples::event)]
    Event { event: EventId } = 1,
    #[ask(Reply::Whole(Option<Open<Whole>>))]
    #[tool_query(description = "One time of an event, on zone's clock, or on that of the event's own zone where it is left out, with the event it is of. With time left out, the one that is on or comes next, else the last. goes_on is when it takes place by its rule and the rule from there on: change what you mean of that and send it with set_when. People talk about it at the resource time, whose id is its three numbers with a dash between them, 7-1-12. is_over says that it takes no more posts, since the talk went on at a later time. Null where there is none.", example = crate::examples::time)]
    Whole {
        event: EventId,
        time: Option<Time>,
        zone: Option<String>,
    } = 2,
    #[ask(Reply::Times(PageRows<Open<Shown>>))]
    #[tool_query(description = "The times of an event around now: first the one that is on or comes next, and then back from there, the newest first, each with what came of an agent's work. ahead true goes the other way: from the next one on.", example = crate::examples::times)]
    Times {
        event: EventId,
        ahead: bool,
        zone: String,
        page: PageRequest,
    } = 3,
    #[ask(Reply::People(PageRows<Open<Seat>>))]
    #[tool_query(description = "Everyone in an event, by account, with what each said for every time.", example = crate::examples::people)]
    People { event: EventId, page: PageRequest } = 4,
    #[ask(Reply::Free(PageRows<Open<Slot>>))]
    #[tool_query(description = "When all of these people are free for so many minutes, from one day through another, both dates of zone, the earliest first: between the hours open and close on zone's clock (such as 09:00 and 18:00) and not on a weekend unless weekends says so. Each slot is as long as they are all free, so choose within it. What somebody said No to, whole days, and what takes no time leave them free. It knows only this calendar.", example = crate::examples::free)]
    Free {
        people: Vec<AccountNumber>,
        minutes: u32,
        from: String,
        to: String,
        zone: String,
        open: String,
        close: String,
        weekends: bool,
        page: PageRequest,
    } = 5,
    #[ask(Reply::Zones(Open<Zones>))]
    #[tool_query(description = "The zones whose clock is so many minutes ahead of UTC at a moment (Unix ms), the likeliest place first, or every zone where ahead is left out; and which release of the world's zones they are read from. Two that are alike now may differ in half a year, so ask the person which place they go by.", example = crate::examples::zones)]
    Zones { ahead: Option<i32>, at: u64 } = 6,
    #[ask(Reply::Lists(PageRows<Open<List>>))]
    #[tool_query(description = "The lists with dates that other programs keep, by their addresses, and which of them stand on everyone's calendar (show), the first 200 of each program.", example = crate::examples::lists)]
    Lists { page: PageRequest } = 7,
    #[ask(Reply::LinkPreviews(Labels))]
    #[tool_query(description = "What a link into calendar is called: an event by its title, a time of it with when it is, a proposed time with the day it would go to, and the hour where the day stays, a day by its date.", example = crate::examples::link_previews)]
    LinkPreviews(store::labels::LinkPreviews) = 8,
    #[ask(Reply::LinkActions(Vec<LinkAction>))]
    #[tool_query(description = "What reader may answer from a link to an event or a time of it: Yes, Maybe and No, for one who is in it and hasn't answered. From a link that proposes another time, .../to/2027-02-04T1500/Asia/Seoul: Move it, for whoever asked others to it.", example = crate::examples::link_actions)]
    LinkActions {
        path: Vec<String>,
        reader: AccountNumber,
    } = 9,
    #[ask(Reply::LinkStandings(Standings))]
    #[tool_query(description = "How what a link names stands: a time is over with its end, an agent's work once the agent said something or nothing came of it, what is due once it is done or its thing is over, and all of them once they are called off; before that it is under way once it has begun.", example = crate::examples::link_standings)]
    LinkStandings(store::standings::LinkStandings) = 10,
    #[ask(Reply::LinkThings(store::things::Things))]
    #[tool_query(description = "The event each of these link paths leads into.", example = crate::examples::link_things)]
    LinkThings(store::things::LinkThings) = 11,
    #[ask(Reply::LinksFound(store::found::Found))]
    #[tool_query(description = "The events whose title has every word of a text, the last as the start of one. A private event has no title anybody can look through.", example = crate::examples::links_found)]
    LinksFound(store::found::LinksFound) = 12,
    #[ask(Reply::Shifts(Shifted))]
    #[tool_query(description = "What would come too early if this time took place then: the events that come after it, and those after them, which would begin before what they wait for is over. What is past, called off or done holds nothing back. Each with to, the first day on which it wouldn't, at the same clock, a weekday staying one, and with who of the first ten in it is busy then. more says that there are others than one move takes. starts and ends are on the clock of the zone you ask with, or of each event's own. It moves nothing: send what you want of it with move, beside the time itself.", example = crate::examples::shifts)]
    Shifts { to: Moved } = 13,
    #[ask(Reply::ClockOf(Option<String>))]
    #[tool_query(description = "Which zone's clock an account goes by, such as Asia/Seoul, where it told the others with set_zone; else null. Read it before you name an hour to somebody who may live elsewhere.", example = crate::examples::clock_of)]
    ClockOf { account: AccountNumber } = 14,
    #[ask(Reply::Pasted(Vec<Open<Takes>>))]
    #[tool_query(description = "What the programs of this network make of an address that reader pasted to see its days here, such as a public calendar's (.ics) or a page of releases. by_op: the program brings it once reader sends it that op, and everybody here reads what comes. here: it is brought already; list is what show takes, null while nothing in it has a date, and silent says why nothing was read yet. not: the program reads such addresses and not this one, and why. An empty answer says that nothing here reads it.", example = crate::examples::pasted)]
    Pasted {
        words: String,
        reader: AccountNumber,
    } = 15,
    #[ask(Reply::LinkGlances(Glances))]
    #[tool_query(description = "The few words beside a link into calendar in a list: when the event, or the time of it the link names, takes place, on its own clock.", example = crate::examples::link_glances)]
    LinkGlances(store::glance::LinkGlances) = 16,
    #[ask(Reply::LinkEnds(Endings))]
    #[tool_query(description = "What ends a wait at a link: at one time of an event, that it is over, is called off or takes place no more; at an event, that nothing of it is to come. At an event that goes on without an end nothing does, and at a link that proposes another time neither: wait at one of its times.", example = crate::examples::link_ends)]
    LinkEnds(store::ends::LinkEnds) = 17,
    #[ask(Reply::Found(PageRows<Open<Shown>>))]
    #[tool_query(description = "The events whose title has every word of a text, the last as the start of one, the newest made first: each at the time of it that is on or comes next, else at its last, on zone's clock. So this finds the meeting somebody half remembers, also one long over. A private event has no title anybody can look through.", example = crate::examples::find)]
    Find {
        text: String,
        zone: String,
        page: PageRequest,
    } = 18,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Days(PageRows<Open<Item>>) = 0,
    Event(Option<Open<Event>>) = 1,
    Whole(Option<Open<Whole>>) = 2,
    Times(PageRows<Open<Shown>>) = 3,
    People(PageRows<Open<Seat>>) = 4,
    Free(PageRows<Open<Slot>>) = 5,
    Zones(Open<Zones>) = 6,
    Lists(PageRows<Open<List>>) = 7,
    LinkPreviews(Labels) = 8,
    LinkActions(Vec<LinkAction>) = 9,
    LinkStandings(Standings) = 10,
    LinkThings(store::things::Things) = 11,
    LinksFound(store::found::Found) = 12,
    Shifts(Shifted) = 13,
    ClockOf(Option<String>) = 14,
    Pasted(Vec<Open<Takes>>) = 15,
    LinkGlances(Glances) = 16,
    LinkEnds(Endings) = 17,
    Found(PageRows<Open<Shown>>) = 18,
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
            "Edit",
            "Seal",
            "AddPeople",
            "TakeOut",
            "SetWork",
            "Move",
            "SetWhen",
            "Answer",
            "CallOff",
            "BringBack",
            "DoNow",
            "Show",
            "Hide",
            "SetZone",
            "Due",
            "NotDue",
            "Finish",
        ]
    );
    assert_eq!(
        describe::variants::<Query>(),
        [
            "Days",
            "Event",
            "Whole",
            "Times",
            "People",
            "Free",
            "Zones",
            "Lists",
            "LinkPreviews",
            "LinkActions",
            "LinkStandings",
            "LinkThings",
            "LinksFound",
            "Shifts",
            "ClockOf",
            "Pasted",
            "LinkGlances",
            "LinkEnds",
            "Find",
        ]
    );
}
