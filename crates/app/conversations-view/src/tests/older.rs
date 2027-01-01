//! A reader at the top of what is held: a page of older rows lands above them, the row they were
//! reading stays where it is, and one page was read. The list is laid out here as the app's gpui
//! list lays it: by the commands the view sends, each row as tall as `Reader::tall` says.
use super::*;
use conversations::frame::{Given, ROWS, Row, Rows, RowsAsk};
use conversations::{Query, Reply};
use view::wire::{ElementIdWire, Event, ListAlignment, ListCommand, ListOffset, ListRequest};
use view::wire::{ListScroll, Node};

mod handover;

const HEIGHT: f32 = 600.;
const UNSENT: f32 = 44.;
const SIZES: [f32; 2] = [44., 160.];
const FRAMES: usize = 60;

const NO_POSTS: &str = "nobody-wrote-it";

pub(super) fn talk_of(roots: u64, replies_each: u64) -> Talk {
    let talk = Talk::new();
    let step = replies_each + 1;
    let root = |at: u64| 1 + at * step;
    *talk.rows.borrow_mut() = (0..roots).map(|at| row(root(at), 7, "a root")).collect();
    *talk.replies.borrow_mut() = (0..roots)
        .flat_map(|at| (1..=replies_each).map(move |of| (root(at), root(at) + of)))
        .map(|(under, seq)| MsgRow {
            thread: Some(under),
            ..row(seq, 8, "a reply")
        })
        .collect();
    talk
}

fn around(talk: &Talk, seq: u64, limit: u64) -> Vec<MsgRow> {
    let mut rows = talk.roots();
    rows.extend(talk.replies.borrow().iter().cloned());
    rows.sort_by_key(|row| row.seq);
    let half = (limit / 2) as usize;
    let at = rows.partition_point(|row| row.seq < seq);
    let from = at.saturating_sub(half);
    let to = (at + limit as usize - half).min(rows.len());
    rows[from..to].to_vec()
}

pub(super) fn answers(talk: &Talk, query: Query) -> Reply {
    match query {
        Query::MessagesAroundAt { seq, page, .. } => {
            Reply::Messages(around(talk, seq, page.limit()))
        }
        Query::Reread { read, held } => {
            conversations::reread::against(answers(talk, read.into()), &held)
        }
        Query::InTimelineAt { mut seqs, .. } => {
            let listed = talk.rows.borrow();
            seqs.retain(|seq| listed.iter().any(|row| row.seq == *seq));
            Reply::InTimeline(seqs)
        }
        Query::TagSearch { tag, .. } if tag == NO_POSTS => Reply::TagHits(page(Vec::new())),
        Query::TagSearch { .. } => Reply::TagHits(page(around(talk, 40, 3))),
        query => talk.answer(query),
    }
}

fn read_around(query: &Query) -> Option<u64> {
    match query {
        Query::MessagesAroundAt { seq, .. } => Some(*seq),
        Query::Reread { read, .. } => read_around(&read.clone().into()),
        _ => None,
    }
}

pub(super) fn room() -> Address {
    Address::of(a_page())
}

pub(super) fn a_reader_of(cx: &mut TestAppContext, talk: &Talk) {
    configure(cx, talk);
    let mut program = person(9, "ci");
    program.control = identity::Control::System {
        program: "ci".into(),
    };
    roster(cx, vec![person(7, "eddy"), person(8, "bo"), program]);
    let answering = talk.clone();
    cx.host()
        .handle::<Ask<::conversations::Conversations>>(move |query| Ok(answers(&answering, query)));
    let kept = Rc::new(RefCell::new(std::collections::BTreeMap::new()));
    let keeping = kept.clone();
    cx.host()
        .handle::<view::methods::StoreSet>(move |(key, value)| {
            keeping.borrow_mut().insert(key, value);
            Ok(())
        });
    cx.host().handle::<view::methods::StoreGet>(move |key| {
        Ok(kept.borrow().get(&key).cloned().flatten())
    });
    cx.host().handle::<view::methods::FrameAsk>(|_| {
        Ok(borsh::to_vec(&conversations::frame::ThreadOpened::Below).expect("an answer encodes"))
    });
}

fn opened_at(at: &Address, talk: &Talk) -> (TestAppContext, Entity<Conversation>) {
    let mut cx = TestAppContext::new();
    a_reader_of(&mut cx, talk);
    let view = cx.open::<Conversation>();
    cx.memo_checks(false);
    cx.host().stream::<HostSession>().send(session());
    cx.host().stream::<HostVisible>().send(true);
    cx.simulate_resize(800., HEIGHT);
    shows(&mut cx, 1);
    routes(&mut cx, at, None);
    (cx, view)
}

fn shows(cx: &mut TestAppContext, visit: u64) {
    let given = conversations::frame::encode(&Given {
        visit,
        ..Given::default()
    });
    cx.host()
        .stream::<view::methods::FramingGiven>()
        .send(view::methods::Framing {
            given,
            hears: true,
            ..Default::default()
        });
}

pub(super) fn routes(cx: &mut TestAppContext, at: &Address, seq: Option<u64>) {
    let route = conversations::link::path(at, seq).join("/");
    cx.host().stream::<HostRoute>().send(route);
}

/// The app's end of one list, and the person at it.
struct Reader {
    pane: &'static str,
    tall: f32,
    path: Vec<ElementIdWire>,
    top_aligned: bool,
    follows: Option<bool>,
    revision: u64,
    measured: Vec<Option<f32>>,
    anchor: Option<(usize, f32)>,
    laid: (usize, f32),
    reported: Option<ListScroll>,
    sensed: Option<(String, f32)>,
}

impl Reader {
    fn at(pane: &'static str, tall: f32) -> Self {
        Self {
            pane,
            tall,
            path: Vec::new(),
            top_aligned: false,
            follows: None,
            revision: 0,
            measured: Vec::new(),
            anchor: None,
            laid: (0, 0.),
            reported: None,
            sensed: None,
        }
    }

    fn count(&self) -> usize {
        self.measured.len()
    }

    fn top(&self) -> (usize, f32) {
        self.anchor.unwrap_or(match self.top_aligned {
            true => (0, 0.),
            false => (self.count(), 0.),
        })
    }

    fn is_following(&self) -> bool {
        self.follows == Some(true)
    }

    fn scrolls(&mut self, command: &ListCommand) {
        match *command {
            ListCommand::ScrollTo(ListOffset {
                item_ix,
                offset_in_item,
            }) => {
                if item_ix < self.count() {
                    self.follows = self.follows.map(|_| false);
                }
                self.anchor = Some((item_ix.min(self.count()), offset_in_item));
            }
            ListCommand::ScrollToEnd => self.anchor = Some((self.count(), 0.)),
            ListCommand::ScrollToRevealItem(at) if at <= self.top().0 => {
                self.anchor = Some((at, 0.));
            }
            ListCommand::SetFollowMode { tail } => {
                self.follows = tail.then_some(true);
                if tail {
                    self.anchor = Some((self.count(), 0.));
                }
            }
            ListCommand::PauseFollowingTail => self.follows = self.follows.map(|_| false),
            ListCommand::ScrollToRevealItem(_)
            | ListCommand::Reset { .. }
            | ListCommand::Splice { .. }
            | ListCommand::Remeasure { .. } => {}
        }
    }

    fn splices(&mut self, start: usize, end: usize, count: usize) {
        self.measured.splice(start..end, vec![None; count]);
        if let Some((at, offset)) = &mut self.anchor {
            if (start..end).contains(at) {
                (*at, *offset) = (start, 0.);
            } else if end <= *at {
                *at = *at - (end - start) + count;
            }
        }
    }

    fn resets(&mut self, count: usize) {
        self.anchor = None;
        self.measured = vec![None; count];
    }

    fn takes(&mut self, cx: &TestAppContext) {
        let Some(Node::List {
            path,
            item_count,
            alignment,
            following_tail,
            revision,
            commands,
            ..
        }) = cx.find(self.pane).and_then(list_in)
        else {
            self.path = Vec::new();
            return;
        };
        if self.path != *path {
            self.path = path.clone();
            self.top_aligned = *alignment == ListAlignment::Top;
            self.resets(*item_count);
            self.follows = following_tail.then_some(true);
            self.reported = None;
            self.sensed = None;
            for command in commands {
                self.scrolls(command);
            }
            self.revision = *revision;
        } else if self.revision != *revision {
            for command in commands {
                match *command {
                    ListCommand::Reset { count } => self.resets(count),
                    ListCommand::Splice { start, end, count } => self.splices(start, end, count),
                    _ => self.scrolls(command),
                }
            }
            self.revision = *revision;
        }
        if self.count() != *item_count {
            self.resets(*item_count);
        }
    }

    fn lays(&mut self, cx: &TestAppContext) -> Vec<Event> {
        let Some(Node::List {
            overdraw,
            range_start,
            children,
            request_handler,
            scroll_handler,
            ..
        }) = cx.find(self.pane).and_then(list_in)
        else {
            return Vec::new();
        };
        let count = self.count();
        let sent = *range_start..*range_start + children.len();
        let mut lacks: Option<std::ops::Range<usize>> = None;
        let tall = self.tall;
        let mut height = |measured: &mut Vec<Option<f32>>, at: usize| {
            let height = match sent.contains(&at) {
                true => tall,
                false => {
                    let asked = lacks.clone().unwrap_or(at..at + 1);
                    lacks = Some(asked.start.min(at)..asked.end.max(at + 1));
                    UNSENT
                }
            };
            measured[at] = Some(height);
            height
        };
        if self.is_following() {
            self.anchor = Some((count, 0.));
        }
        let (mut first, mut offset) = self.top();
        if first >= count {
            self.follows = self.follows.map(|_| true);
        }
        let mut below = 0.;
        let mut at = first;
        while at < count && below - offset <= HEIGHT + overdraw {
            below += height(&mut self.measured, at);
            at += 1;
        }
        if below - offset < HEIGHT {
            while below < HEIGHT && first > 0 {
                first -= 1;
                below += height(&mut self.measured, first);
            }
            offset = below - HEIGHT;
            self.anchor = match self.top_aligned {
                true => {
                    offset = offset.max(0.);
                    Some((first, offset))
                }
                false => None,
            };
        }
        self.laid = (first, offset);
        let mut above = offset;
        let mut at = first;
        while above < *overdraw && at > 0 {
            at -= 1;
            above += height(&mut self.measured, at);
        }
        let measured_before = |at: usize| -> f32 { self.measured[..at].iter().flatten().sum() };
        let whole = measured_before(count);
        let is_at_its_foot = measured_before(first) + offset + HEIGHT >= whole - 1.;
        if is_at_its_foot {
            self.follows = self.follows.map(|_| true);
        }
        let mut events = Vec::new();
        if let Some(lacks) = lacks {
            events.push(Event::ListRequest {
                handler: *request_handler,
                request: ListRequest {
                    start: lacks.start,
                    end: lacks.end,
                },
            });
        }
        let (item_ix, offset_in_item) = self.top();
        let (mut at, mut y) = (first, -offset);
        let mut sensed = None;
        while at < count && y < HEIGHT {
            if let Some(row) = at.checked_sub(*range_start).and_then(|at| children.get(at)) {
                sensed = sensed
                    .or_else(|| sensed_in(row, "chat-first-row-").map(|(id, on)| (id, on, y)));
            }
            y += self.measured[at].unwrap_or(UNSENT);
            at += 1;
        }
        let visible_end = at;
        let stands = ListScroll {
            visible_start: item_ix.min(count),
            visible_end,
            count,
            is_scrolled: match self.top_aligned {
                true => (item_ix, offset_in_item) != (0, 0.),
                false => item_ix < count,
            },
            is_following_tail: self.is_following(),
            offset: ListOffset {
                item_ix,
                offset_in_item,
            },
        };
        if self.reported.as_ref() != Some(&stands) {
            self.reported = Some(stands.clone());
            events.push(Event::ListScroll {
                handler: scroll_handler.expect("a list that hears where it stands"),
                event: stands,
            });
        }
        let now = sensed.as_ref().map(|(id, _, y)| (id.clone(), *y));
        if let Some((_, handler, y)) = sensed.filter(|_| now != self.sensed) {
            events.push(Event::Bounds {
                handler,
                x: 0.,
                y,
                width: 800.,
                height: self.tall,
            });
        }
        self.sensed = now;
        events
    }

    fn waits(&mut self, cx: &mut TestAppContext) {
        loop {
            let report = cx.tick(Vec::new());
            self.takes(cx);
            let is_quiet = !report.busy & (report.requests == 0);
            if is_quiet {
                return;
            }
        }
    }

    fn settles(&mut self, cx: &mut TestAppContext, most: usize) -> usize {
        for frame in 0..most {
            self.waits(cx);
            let events = self.lays(cx);
            if events.is_empty() {
                return frame;
            }
            cx.tick(events);
            self.takes(cx);
        }
        most
    }

    fn wheel(&mut self, up: f32) {
        let (at, offset) = self.laid;
        let before: f32 = self.measured[..at].iter().flatten().sum();
        let whole: f32 = self.measured.iter().flatten().sum();
        let most = (whole - HEIGHT).max(0.);
        let to = (before + offset - up).max(0.).min(most);
        if up > 0. {
            self.follows = self.follows.map(|_| false);
        }
        let rests_at_its_end = !self.top_aligned & (to == most);
        if rests_at_its_end {
            self.anchor = None;
            return;
        }
        let mut start = 0.;
        for (at, tall) in self.measured.iter().enumerate() {
            let tall = tall.unwrap_or(0.);
            if start + tall > to {
                self.anchor = Some((at, to - start));
                return;
            }
            start += tall;
        }
        self.anchor = Some((self.count(), 0.));
    }
}

pub(super) fn sensed_in(node: &Node, named: &str) -> Option<(String, u32)> {
    if let Node::Sensor {
        id: ElementIdWire::Name(id),
        on_bounds: Some(on_bounds),
        ..
    } = node
        && id.starts_with(named)
    {
        return Some((id.to_string(), *on_bounds));
    }
    let mut within = node.children().iter();
    within.find_map(|node| sensed_in(node, named))
}

fn keys(view: &Entity<Conversation>, pane: Pane) -> Vec<String> {
    view.read(|chat| chat.drawn(pane).borrow().keys.clone())
}

fn oldest(view: &Entity<Conversation>, pane: Pane) -> u64 {
    view.read(|chat| {
        let row = crate::listing::first_row(chat, pane);
        row.trim_start_matches("chat-first-row-").parse().unwrap()
    })
}

fn row_read(view: &Entity<Conversation>, pane: Pane, reader: &Reader) -> Option<String> {
    let at = match (pane, reader.laid.0) {
        (Pane::Thread(_), 0) => 1,
        (_, at) => at,
    };
    keys(view, pane).get(at).cloned()
}

fn reads_up(
    (cx, view, reader): (&mut TestAppContext, &Entity<Conversation>, &mut Reader),
    pane: Pane,
    pages: usize,
    step: f32,
) {
    for page in 0..pages {
        let held = oldest(view, pane);
        if held <= 1 {
            return;
        }
        for wheels in 0.. {
            assert!(wheels < 2_000, "no page was asked for above {held}");
            reader.wheel(step);
            let events = reader.lays(cx);
            let read = row_read(view, pane, reader);
            cx.tick(events);
            reader.takes(cx);
            reader.waits(cx);
            let landed = oldest(view, pane);
            if landed == held {
                continue;
            }
            assert!(reader.settles(cx, FRAMES) < FRAMES, "it never rests");
            let top = keys(view, pane).get(reader.laid.0).cloned();
            assert_eq!(top, read, "page {page} above {held}, {}", reader.tall);
            assert_eq!(oldest(view, pane), landed, "one page above {held}");
            break;
        }
    }
}

struct Reading {
    cx: TestAppContext,
    view: Entity<Conversation>,
    reader: Reader,
}

impl Reading {
    fn of(talk: Talk, tall: f32) -> Self {
        let (cx, view) = opened_at(&room(), &talk);
        let reader = Reader::at("chat-timeline", tall);
        Self { cx, view, reader }
    }

    fn settled(mut self) -> Self {
        assert!(self.reader.settles(&mut self.cx, FRAMES) < FRAMES);
        self
    }

    fn is_landed(&self) -> bool {
        self.view
            .read(|chat| chat.room.as_ref().is_some_and(|room| room.landed))
    }

    fn far_up(talk: Talk, tall: f32, landed: bool) -> Self {
        let mut reading = Self::of(talk, tall).settled();
        let mut wheels = 0;
        loop {
            let lets_the_newest_go = reading.is_landed() || !landed;
            let is_far_up = wheels >= 5 && lets_the_newest_go;
            if is_far_up {
                return reading;
            }
            assert!(wheels < 400, "it never let go of the newest rows");
            reading.reader.wheel(250.);
            reading.reader.settles(&mut reading.cx, FRAMES);
            wheels += 1;
        }
    }

    fn pane(&self) -> Pane {
        match self.reader.pane {
            "chat-timeline" => Pane::Timeline,
            _ => Pane::Thread(1),
        }
    }

    fn top(&self) -> (Option<String>, f32) {
        let (at, offset) = self.reader.laid;
        (keys(&self.view, self.pane()).get(at).cloned(), offset)
    }

    fn row_holding(&self, read: &str) -> Option<String> {
        self.view.read(|chat| {
            let projected = chat.burst_projection(Pane::Timeline);
            let whole = chat.messages(Pane::Timeline);
            let at = whole.iter().position(|message| message.id == read)?;
            let rows = projected.original_indices.iter().zip(&*projected.messages);
            let mut above = rows.take_while(|(first, _)| **first <= at);
            above.by_ref().last().map(|(_, row)| row.id.clone())
        })
    }

    fn holds(&mut self, act: &str, stood: &(Option<String>, f32)) {
        let frames = self.reader.settles(&mut self.cx, FRAMES);
        let tall = self.reader.tall;
        assert!(frames < FRAMES, "{act}, rows of {tall}: it never rests");
        assert_eq!(&self.top(), stood, "{act}, rows of {tall}");
    }
}

/// What happens to the pane while its reader sits still, far up in it.
type Act<'a> = (&'a str, &'a dyn Fn(&mut TestAppContext));

fn sits_through(replies_each: u64, rounds_back_to_the_row: &[&[Act<'_>]]) {
    for (tall, landed) in [(44., true), (44., false), (160., true)] {
        let mut reading = Reading::far_up(talk_of(300, replies_each), tall, landed);
        let stood = reading.top();
        for acts in rounds_back_to_the_row {
            let mut last = "nothing";
            for (act, does) in *acts {
                does(&mut reading.cx);
                reading.reader.settles(&mut reading.cx, FRAMES);
                last = act;
            }
            reading.holds(last, &stood);
        }
    }
}

fn given(cx: &mut TestAppContext, given: Given, hears: bool) {
    cx.host()
        .stream::<view::methods::FramingGiven>()
        .send(view::methods::Framing {
            given: conversations::frame::encode(&given),
            hears,
            ..Default::default()
        });
}

fn visit(visit: u64) -> Given {
    Given {
        visit,
        ..Given::default()
    }
}

fn holding(cx: &mut TestAppContext, account: Option<u64>) {
    cx.host().stream::<HostSession>().send(Session {
        account,
        ..session()
    });
}

const ROW_BY_ROW: f32 = 37.;
const SOME_ROWS_AT_ONCE: f32 = 130.;

fn reads_three_pages_up(replies_each: u64, tall: f32, touch: bool, step: f32) {
    let mut reading = Reading::of(talk_of(100, replies_each), tall);
    reading.cx.simulate_touch(touch);
    let Reading {
        cx, view, reader, ..
    } = &mut reading.settled();
    reads_up((cx, view, reader), Pane::Timeline, 3, step);
}

#[test]
fn a_page_above_a_reader_leaves_their_row_and_is_the_only_one_read() {
    reads_three_pages_up(0, 44., false, ROW_BY_ROW);
}

#[test]
fn a_page_above_a_reader_on_a_phone_leaves_their_row_and_is_the_only_one_read() {
    reads_three_pages_up(1, 160., true, SOME_ROWS_AT_ONCE);
}

#[test]
fn a_page_above_a_reader_among_open_threads_leaves_their_row_and_is_the_only_one_read() {
    reads_three_pages_up(4, 44., false, SOME_ROWS_AT_ONCE);
}

const PAST_THE_TOP: f32 = 10_000.;

// one turn of a wheel stops at the last row the list has measured, short of a page's first
fn goes_up_to_the_first_row(reading: &mut Reading) {
    let held = oldest(&reading.view, Pane::Timeline);
    while reading.reader.laid.0 > 0 && oldest(&reading.view, Pane::Timeline) == held {
        reading.reader.wheel(PAST_THE_TOP);
        let frames = reading.reader.settles(&mut reading.cx, FRAMES);
        assert!(frames < FRAMES, "it never rests");
    }
}

fn lifts_its_top_row(reading: &mut Reading) -> Vec<String> {
    let (top, _) = reading.top();
    let top = top.expect("a row stands at the top");
    let row = format!("chat-message-{top}-row");
    reading.cx.simulate_aux_click(&row);
    assert!(reading.cx.find("chat-lifted").is_some(), "{top} is held");
    keys(&reading.view, Pane::Timeline)
}

fn puts_it_back(reading: &mut Reading) {
    let Node::Overlay {
        on_dismiss: Some(pressed),
        ..
    } = reading.cx.node("chat-lifted-overlay")
    else {
        panic!("a press on the room puts the message back");
    };
    let pressed = Event::Message(*pressed);
    reading.cx.tick(vec![pressed]);
    reading.reader.takes(&reading.cx);
}

#[test]
fn a_message_held_at_the_top_reads_one_page_until_it_is_put_back() {
    for is_on_its_way in [true, false] {
        let talk = talk_of(400, 0);
        let mut reading = Reading::of(talk.clone(), 44.);
        reading.cx.simulate_touch(true);
        let mut reading = reading.settled();
        let opened = oldest(&reading.view, Pane::Timeline);
        goes_up_to_the_first_row(&mut reading);
        let held = oldest(&reading.view, Pane::Timeline);
        let page = opened - held;
        assert!(page > 0, "the first row in sight reads a page");

        let host = reading.cx.host();
        if is_on_its_way {
            host.never::<Ask<::conversations::Conversations>>();
            goes_up_to_the_first_row(&mut reading);
        }
        let listed = lifts_its_top_row(&mut reading);
        if is_on_its_way {
            host.handle::<Ask<::conversations::Conversations>>(move |query| {
                Ok(answers(&talk, query))
            });
            host.answer_held::<Ask<::conversations::Conversations>>();
        } else {
            goes_up_to_the_first_row(&mut reading);
        }
        let mut reading = reading.settled();
        let still = keys(&reading.view, Pane::Timeline);
        assert_eq!(still, listed, "the rows stay as they were");
        assert_eq!(oldest(&reading.view, Pane::Timeline), held - page);

        let stood = reading.top();
        puts_it_back(&mut reading);
        reading.holds("the message is put back", &stood);
        assert_eq!(oldest(&reading.view, Pane::Timeline), held - page);
        goes_up_to_the_first_row(&mut reading);
        let read_on = oldest(&reading.view, Pane::Timeline);
        assert!(read_on < held - page, "paging goes on as it did");
    }
}

fn opened_where_it_stood(talk: &Talk, seq: u64, touch: bool) -> Reading {
    let mut cx = TestAppContext::new();
    a_reader_of(&mut cx, talk);
    cx.host().handle::<view::methods::StoreGet>(move |key| {
        let stood = view::scroll::Anchor {
            id: format!("m{seq}"),
            seq,
            offset: 5.,
        };
        let is_asked = key.starts_with("scroll/");
        Ok(is_asked.then(|| view::methods::encode(&stood)))
    });
    cx.simulate_touch(touch);
    let view = cx.open::<Conversation>();
    cx.memo_checks(false);
    cx.host().stream::<HostVisible>().send(true);
    cx.simulate_resize(800., HEIGHT);
    shows(&mut cx, 1);
    routes(&mut cx, &room(), None);
    let reader = Reader::at("chat-timeline", 44.);
    Reading { cx, view, reader }
}

/// Its embedder's rows all come first, and it has yet to answer them.
fn opened_under_rows_that_come_first(
    talk: &Talk,
    tall: f32,
    touch: bool,
    as_a_flow: bool,
) -> Reading {
    let mut cx = TestAppContext::new();
    a_reader_of(&mut cx, talk);
    cx.host().never::<view::methods::FrameAsk>();
    cx.simulate_touch(touch);
    let view = cx.open::<Conversation>();
    cx.memo_checks(false);
    cx.host().stream::<HostSession>().send(session());
    cx.host().stream::<HostVisible>().send(true);
    cx.simulate_resize(800., HEIGHT);
    let under_rows = Given {
        rows: Some(1),
        rows_come_first: true,
        latest: true,
        at_the_end: as_a_flow.then(Default::default),
        ..visit(1)
    };
    given(&mut cx, under_rows, true);
    routes(&mut cx, &room(), None);
    let reader = Reader::at("chat-timeline", tall);
    Reading { cx, view, reader }.settled()
}

fn are_unseen(reading: &Reading) -> bool {
    reading.cx.find("chat-rows-to-come").is_some()
}

#[test]
fn words_wait_for_a_row_that_comes_first_only_where_it_would_push_them() {
    for touch in [false, true] {
        for (messages, tall, as_a_flow, waits) in [
            (3, 140., true, true),
            (4, 160., true, false),
            (60, 44., true, false),
            (3, 140., false, true),
            (60, 44., false, false),
        ] {
            let case = format!("{messages} of {tall}, touch: {touch}, flow: {as_a_flow}");
            let talk = talk_of(messages, 0);
            let mut reading = opened_under_rows_that_come_first(&talk, tall, touch, as_a_flow);
            assert_eq!(are_unseen(&reading), waits, "{case}");
            let stood = reading.top();
            let rows = Rows {
                items: vec![super::frame::hosted_row("first", 0)],
                ..Rows::default()
            };
            let rows = borsh::to_vec(&rows).expect("rows encode");
            let host = reading.cx.host();
            host.handle::<view::methods::FrameAsk>(move |_| Ok(rows.clone()));
            host.answer_held::<view::methods::FrameAsk>();
            reading.reader.settles(&mut reading.cx, FRAMES);
            assert!(!are_unseen(&reading), "{case}");
            match waits {
                true => assert_eq!(reading.top().0.as_deref(), Some("hosted-first"), "{case}"),
                false => reading.holds("the row that comes first", &stood),
            }
        }
    }
}

#[test]
fn words_that_wait_for_a_row_show_as_they_grow_past_their_pane() {
    let mut reading = opened_under_rows_that_come_first(&talk_of(4, 0), 140., true, true);
    assert!(are_unseen(&reading));
    let shown = reading
        .view
        .read(|chat| chat.timeline_drawn.borrow().shown.clone());
    reading.reader.tall = 160.;
    let reading = reading.settled();
    let still = reading
        .view
        .read(|chat| chat.timeline_drawn.borrow().shown.clone());
    assert_eq!(shown, still, "the same rows are in sight");
    assert!(!are_unseen(&reading));
}

#[test]
fn an_account_known_after_its_rows_leaves_the_reader_at_the_row_they_left() {
    for (touch, replies_each) in [(false, 0), (true, 0), (false, 4)] {
        let mut reading = opened_where_it_stood(&talk_of(300, replies_each), 121, touch);
        let stood = (Some("m121".to_owned()), 5.);
        reading.holds("the rows alone", &stood);
        holding(&mut reading.cx, Some(7));
        reading.holds("the account after them", &stood);
    }
}

#[test]
fn the_reader_of_an_earlier_message_stays_there_as_a_helpers_work_changes_and_ends() {
    for (touch, tall) in [(false, 44.), (true, 160.)] {
        let mut reading = Reading::of(talk_of(60, 0), tall);
        reading.cx.simulate_touch(touch);
        let helper = Rc::new(RefCell::new(Agents {
            works: vec![agents_trait::Work::of(8, 41)],
            now: vec![agents_trait::mock::turned(41, 1, "reading code")],
            ..Agents::default()
        }));
        let work = helper.clone();
        agents_are_at(&reading.cx, move || work.borrow().clone());
        given(
            &mut reading.cx,
            Given {
                said_alone: true,
                at_the_end: Some(conversations::frame::AtTheEnd {
                    conversations: vec![41],
                    ..Default::default()
                }),
                ..visit(1)
            },
            true,
        );
        let mut reading = reading.settled();
        let has_work = |reading: &Reading| {
            reading
                .view
                .read(|chat| chat.listing(Pane::Timeline).unwrap().activity)
        };
        assert!(has_work(&reading));
        let newest = reading.top();
        reading.reader.wheel(250.);
        let mut reading = reading.settled();
        let stood = reading.top();
        assert!(stood.0.is_some() && stood != newest);
        let node = reading.cx.host().stand::<agents_trait::Asked>();
        helper.borrow_mut().now[0] = agents_trait::mock::turned(41, 2, "writing a file");
        node.moved();
        reading.holds("the helper writes", &stood);
        assert!(has_work(&reading));
        helper.borrow_mut().works[0].is_at_work = false;
        node.moved();
        reading.holds("the helper rests", &stood);
        assert!(!has_work(&reading));
        assert!(!reading.reader.is_following());
    }
}

#[test]
fn a_reader_far_up_stays_as_the_field_goes_and_comes_back() {
    let goes: Act<'_> = ("the account goes", &|cx| holding(cx, None));
    let comes: Act<'_> = ("the account comes", &|cx| holding(cx, Some(7)));
    sits_through(0, &[&[goes], &[comes], &[goes, comes]]);
}

#[test]
fn a_tag_shown_and_let_go_gives_the_reader_their_row_back() {
    let shown = Given {
        tag: Some("bug".into()),
        ..visit(1)
    };
    let shows_it: Act<'_> = ("a tag's posts", &|cx| given(cx, shown.clone(), true));
    let lets_go: Act<'_> = ("the tag let go", &|cx| given(cx, visit(1), true));
    sits_through(0, &[&[shows_it, lets_go]]);
}

#[test]
fn a_reader_far_up_stays_as_the_pane_is_hidden_unheard_and_resized() {
    let hidden = Given {
        hidden: true,
        ..visit(1)
    };
    let rounds: [&[Act<'_>]; 4] = [
        &[
            ("hidden", &|cx| given(cx, hidden.clone(), true)),
            ("shown", &|cx| given(cx, visit(1), true)),
        ],
        &[("unheard", &|cx| given(cx, visit(1), false))],
        &[
            ("off the screen", &|cx| {
                cx.host().stream::<HostVisible>().send(false)
            }),
            ("on it", &|cx| cx.host().stream::<HostVisible>().send(true)),
        ],
        &[
            ("narrower", &|cx| cx.simulate_resize(500., 300.)),
            ("as it was", &|cx| cx.simulate_resize(800., HEIGHT)),
        ],
    ];
    sits_through(0, &rounds);
}

const BACK: Act<'_> = ("back", &|cx| {
    shows(cx, 1);
    routes(cx, &room(), None);
});

const A_MESSAGE_HERE: Act<'_> = ("a message here", &|cx| {
    shows(cx, 2);
    routes(cx, &room(), Some(21));
});

#[test]
fn a_visit_gone_back_to_stands_at_its_row_and_reads_no_further() {
    let another_place: Act<'_> = ("another place", &|cx| {
        shows(cx, 2);
        routes(cx, &at(), None);
    });
    sits_through(0, &[&[another_place, BACK], &[A_MESSAGE_HERE, BACK]]);
}

#[test]
fn a_visit_gone_back_to_among_open_threads_stands_at_its_row_and_reads_no_further() {
    sits_through(4, &[&[A_MESSAGE_HERE, BACK]]);
}

#[test]
fn a_range_of_rows_is_read_whole_however_many_it_holds() {
    let talk = talk_of(40, 0);
    for last in 10..16 {
        let asked = crate::queries::span(&room().place_key(), Vec::new(), (10, last));
        let Reply::Messages(rows) = answers(&talk, asked.into()) else {
            panic!("a range is read as rows")
        };
        let read: Vec<u64> = rows.iter().map(|row| row.seq).collect();
        assert_eq!(read, (10..=last).collect::<Vec<_>>());
    }
}

#[test]
fn a_reader_who_moves_before_the_rows_under_theirs_land_stays_where_they_went() {
    for moves in [false, true] {
        let stood = 721;
        let talk = talk_of(300, 4);
        let mut reading = opened_where_it_stood(&talk, stood, false);
        let is_slow = Rc::new(std::cell::Cell::new(true));
        let slow = is_slow.clone();
        let host = reading.cx.host();
        host.handle_or_hold::<Ask<::conversations::Conversations>>(move |query| {
            let is_newer = read_around(&query).is_some_and(|seq| seq > stood);
            let is_held = is_newer && slow.get();
            (!is_held).then(|| Ok(answers(&talk, query)))
        });
        assert!(reading.reader.settles(&mut reading.cx, FRAMES) < FRAMES);
        if moves {
            reading.reader.wheel(30.);
            reading.reader.settles(&mut reading.cx, FRAMES);
        }
        let held = reading.reader.count();
        let shown = (reading.reader.reported.as_ref()).map(|told| told.visible_end);
        assert_eq!(shown, Some(held), "its last row is still on the screen");
        let went = match moves {
            true => reading.top(),
            false => (Some(format!("m{stood}")), 5.),
        };
        is_slow.set(false);
        host.answer_held::<Ask<::conversations::Conversations>>();
        reading.holds("the rows under it land", &went);
        assert!(reading.reader.count() > held, "none landed");
    }
}

#[test]
fn a_reader_who_stood_in_a_run_that_is_folded_now_stands_at_its_line() {
    for touch in [false, true] {
        for stood in [121, 130] {
            let talk = told_by_a_program(600, 23);
            let mut reading = opened_where_it_stood(&talk, stood, touch);
            holding(&mut reading.cx, Some(7));
            reading.holds("opened again", &(Some("m121".to_owned()), 5.));
            let runs = (reading.view).read(|chat| chat.burst_projection(Pane::Timeline).groups);
            assert!(!runs["m121"].expanded, "standing there unfolds nothing");
        }
    }
}

#[test]
fn a_thread_shown_alone_reads_its_older_replies_a_page_at_a_time() {
    let row_by_row = 37.;
    let up_to_the_root = 2_000.;
    for (tall, step) in [
        (44., row_by_row),
        (44., up_to_the_root),
        (160., up_to_the_root),
    ] {
        let mut reading = Reading::of(talk_of(1, 200), tall).settled();
        let alone = crate::place::in_thread(&room().place_key(), Some(1));
        shows(&mut reading.cx, 2);
        routes(&mut reading.cx, &alone, None);
        reading.reader = Reader::at("chat-thread-messages", tall);
        let Reading {
            cx, view, reader, ..
        } = &mut reading;
        reader.settles(cx, FRAMES);
        view.read(|chat| {
            let page = chat.messages(Pane::Thread(1));
            assert!(page.len() < 201);
            assert_eq!(page[0].seq, 1);
            assert_eq!(page[0].reply_count, 200);
        });
        reads_up((cx, view, reader), Pane::Thread(1), 4, step);
    }
}

fn told_by_a_program(roots: u64, run: u64) -> Talk {
    let talk = talk_of(roots, 0);
    let of_the_program = |row: &&mut MsgRow| !row.seq.is_multiple_of(run + 1);
    for told in (talk.rows.borrow_mut().iter_mut()).filter(of_the_program) {
        *told = row(told.seq, 9, "a check passed");
    }
    talk
}

#[test]
fn a_run_that_goes_on_into_the_page_above_is_the_row_read_still() {
    for tall in SIZES {
        let talk = told_by_a_program(1_200, 23);
        let mut reading = Reading::far_up(talk, tall, false);
        let is_folded = reading
            .view
            .read(|chat| !chat.burst_projection(Pane::Timeline).groups.is_empty());
        assert!(is_folded, "the program's posts are folded");
        for _ in 0..4 {
            let held = oldest(&reading.view, Pane::Timeline);
            for wheels in 0.. {
                assert!(wheels < 2_000, "no page was asked for above {held}");
                reading.reader.wheel(37.);
                let events = reading.reader.lays(&reading.cx);
                let (read, _) = reading.top();
                reading.cx.tick(events);
                reading.reader.takes(&reading.cx);
                let frames = reading.reader.settles(&mut reading.cx, FRAMES);
                assert!(frames < FRAMES, "it never rests");
                let (top, _) = reading.top();
                assert_eq!(top, read.and_then(|read| reading.row_holding(&read)));
                let settled = oldest(&reading.view, Pane::Timeline);
                if settled < held {
                    let within_a_run = held - settled < 72;
                    assert!(within_a_run, "{held} to {settled}: past the run's start");
                    break;
                }
            }
        }
    }
}

#[test]
fn a_run_folded_at_the_foot_keeps_its_newest_however_long_it_is() {
    let talk = talk_of(400, 0);
    for told in talk.rows.borrow_mut().iter_mut().skip(100) {
        *told = row(told.seq, 9, "a check passed");
    }
    let (mut cx, view) = opened_at(&room(), &talk);
    cx.run_until_parked();
    cx.simulate_viewport(1_000);
    cx.run_until_parked();
    let mut pages = 0;
    while oldest(&view, Pane::Timeline) > 101 {
        assert!(pages < 100, "the run's start was never read");
        let (first, _) = sensed_in(cx.node("chat-timeline"), "chat-first-row-")
            .expect("older rows stand above the first");
        cx.simulate_bounds(&first, (0., 0.), (800., 40.));
        cx.run_until_parked();
        cx.simulate_viewport(1_000);
        cx.run_until_parked();
        pages += 1;
        let held = rows_held(&view, Pane::Timeline);
        assert_eq!(held.last(), Some(&400), "after page {pages}");
    }
    view.read(|chat| {
        let runs = chat.burst_projection(Pane::Timeline).groups;
        assert!(runs.values().any(|run| !run.expanded & (run.count > 100)));
        assert!(!chat.room.as_ref().expect("the room is open").landed);
    });
}

struct DeepInAThread {
    reading: Reading,
    newest: u64,
}

impl DeepInAThread {
    fn on(reply: u64, replies: u64) -> Self {
        let mut reading = Reading::of(talk_of(1, replies), UNSENT).settled();
        let alone = crate::place::in_thread(&room().place_key(), Some(1));
        shows(&mut reading.cx, 2);
        routes(&mut reading.cx, &alone, Some(reply));
        reading.reader = Reader::at("chat-thread-messages", UNSENT);
        let newest = replies + 1;
        let mut deep = Self { reading, newest };
        deep.settles();
        deep
    }

    fn settles(&mut self) {
        let Reading { cx, reader, .. } = &mut self.reading;
        assert!(reader.settles(cx, FRAMES) < FRAMES, "it never rests");
    }

    fn replies_asked(&self) -> usize {
        replies_asked(&self.reading.cx)
    }

    fn held(&self) -> Vec<u64> {
        replies_held(&self.reading.view)
    }

    fn top(&self) -> Option<String> {
        self.reading.top().0
    }
}

fn replies_asked(cx: &TestAppContext) -> usize {
    let asked = cx.host().requests::<Ask<::conversations::Conversations>>();
    let of_replies = |query: &&Query| {
        let Query::Reread { read, .. } = query else {
            return false;
        };
        use conversations::Rows;
        matches!(read, Rows::Replies { .. } | Rows::RepliesFrom { .. })
    };
    asked.iter().filter(of_replies).count()
}

fn replies_held(view: &Entity<Conversation>) -> Vec<u64> {
    view.read(|chat| {
        let thread = chat.thread(1).expect("the thread is open");
        let replies = thread.replies.ready().expect("its replies are read");
        replies.iter().map(|row| row.seq).collect()
    })
}

pub(super) fn rows_held(view: &Entity<Conversation>, pane: Pane) -> Vec<u64> {
    let Pane::Timeline = pane else {
        return replies_held(view);
    };
    view.read(|chat| {
        let room = chat.room.as_ref().expect("the place is open");
        let rows = room.messages.ready().expect("its messages are read");
        rows.iter().map(|row| row.seq).collect()
    })
}

struct LaidOutWhole {
    cx: TestAppContext,
    view: Entity<Conversation>,
    talk: Talk,
    pane: Pane,
}

impl LaidOutWhole {
    fn on_an_old_one(pane: Pane, count: u64, came_since_by: u64) -> Self {
        let talk = match pane {
            Pane::Timeline => talk_of(count, 0),
            Pane::Thread(_) => talk_of(1, count),
        };
        let rows = match pane {
            Pane::Timeline => &talk.rows,
            Pane::Thread(_) => &talk.replies,
        };
        for held in rows.borrow_mut().iter_mut().skip(100) {
            *held = MsgRow {
                thread: held.thread,
                ..row(held.seq, came_since_by, "one since")
            };
        }
        let (mut cx, view) = opened_at(&room(), &talk);
        cx.run_until_parked();
        cx.host()
            .stream::<view::methods::FramingGiven>()
            .send(view::methods::Framing {
                given: conversations::frame::encode(&visit(2)),
                hears: true,
                layout: view::methods::FrameLayout::Flow,
            });
        let at = match pane {
            Pane::Timeline => room(),
            Pane::Thread(root) => crate::place::in_thread(&room().place_key(), Some(root)),
        };
        routes(&mut cx, &at, Some(100));
        cx.run_until_parked();
        let whole = Self {
            cx,
            view,
            talk,
            pane,
        };
        assert!(whole.held().contains(&99) & whole.held().contains(&101));
        whole
    }

    fn held(&self) -> Vec<u64> {
        rows_held(&self.view, self.pane)
    }

    fn pages_asked(&self) -> usize {
        let asked = (self.cx.host()).requests::<Ask<::conversations::Conversations>>();
        let pages = |query: &&Query| matches!(query, Query::Reread { .. });
        asked.iter().filter(pages).count()
    }

    fn is_laid_out(&mut self) {
        self.cx.simulate_viewport(1_000);
        self.cx.run_until_parked();
    }

    fn last_row(&mut self) -> Option<String> {
        self.is_laid_out();
        let list = match self.pane {
            Pane::Timeline => "chat-timeline",
            Pane::Thread(_) => "chat-thread-messages",
        };
        sensed_in(self.cx.node(list), "chat-last-row-").map(|(id, _)| id)
    }

    fn sees_its_last_row_at(&mut self, y: f32) {
        let last = self.last_row().expect("more follow its last row");
        self.cx.simulate_bounds(&last, (0., y), (800., 40.));
        self.cx.run_until_parked();
    }
}

const A_PERSON: u64 = 8;
const A_PROGRAM: u64 = 9;

#[test]
fn a_pane_laid_out_whole_opens_around_an_old_message_and_reads_no_further_out_of_sight() {
    for pane in [Pane::Timeline, Pane::Thread(1)] {
        for author in [A_PERSON, A_PROGRAM] {
            let opened = |count: u64| {
                let mut whole = LaidOutWhole::on_an_old_one(pane, count, author);
                let held = whole.held();
                whole.is_laid_out();
                let after = whole.held();
                assert_eq!(after, held, "its foot is laid out, and nobody came to it");
                (held, whole.pages_asked())
            };
            let short = opened(400);
            assert!(!short.0.contains(&400), "the newest is not read for it");
            assert_eq!(opened(1_200), short);
        }
    }
}

fn reads_on_from_the_last_row_to_the_newest(pane: Pane, author: u64) {
    let mut whole = LaidOutWhole::on_an_old_one(pane, 400, author);
    let folds = (whole.view).read(|chat| !chat.burst_projection(pane).groups.is_empty());
    assert_eq!(folds, author == A_PROGRAM);

    let held = whole.held();
    let host = whole.cx.host();
    host.refuse::<Ask<::conversations::Conversations>>("unavailable", "no node answered");
    whole.sees_its_last_row_at(500.);
    assert_eq!(whole.held(), held, "a refused read takes no message");
    let refused = whole.pages_asked();
    whole.sees_its_last_row_at(500.);
    assert_eq!(whole.pages_asked(), refused, "nor asked again by itself");

    let talk = whole.talk.clone();
    host.handle::<Ask<::conversations::Conversations>>(move |query| Ok(answers(&talk, query)));
    whole.sees_its_last_row_at(499.);
    let more = whole.held();
    assert!(more.starts_with(&held) & (more.len() > held.len()));

    let mut pages = 1;
    while whole.last_row().is_some() {
        assert!(pages < 100, "the newest was never read");
        whole.sees_its_last_row_at(499.);
        pages += 1;
    }
    assert!(pages > 2, "a page at a time");
    let newest = match pane {
        Pane::Timeline => 400,
        Pane::Thread(root) => root + 400,
    };
    assert_eq!(whole.held().last(), Some(&newest));
}

#[test]
fn a_reader_at_the_last_row_of_a_timeline_laid_out_whole_reads_on_to_the_newest() {
    reads_on_from_the_last_row_to_the_newest(Pane::Timeline, A_PERSON);
}

#[test]
fn a_reader_at_the_last_row_of_a_timeline_that_folds_runs_reads_on_to_the_newest() {
    reads_on_from_the_last_row_to_the_newest(Pane::Timeline, A_PROGRAM);
}

#[test]
fn a_reader_at_the_last_row_of_a_thread_laid_out_whole_reads_on_to_the_newest() {
    reads_on_from_the_last_row_to_the_newest(Pane::Thread(1), A_PERSON);
}

#[test]
fn a_reader_at_the_last_row_of_a_thread_that_folds_runs_reads_on_to_the_newest() {
    reads_on_from_the_last_row_to_the_newest(Pane::Thread(1), A_PROGRAM);
}

#[test]
fn a_message_held_in_a_pane_laid_out_whole_reads_one_page_down_until_it_is_put_back() {
    let mut whole = LaidOutWhole::on_an_old_one(Pane::Timeline, 400, 8);
    whole.cx.simulate_touch(true);
    let last = whole.last_row();
    assert!(last.is_some(), "more follow its last row");
    whole.cx.simulate_aux_click("chat-message-m100-row");
    assert!(whole.cx.find("chat-lifted").is_some(), "it is held");
    let held = whole.held().len();
    whole.sees_its_last_row_at(500.);
    assert!(
        whole.held().len() > held,
        "its last row in sight reads a page"
    );
    assert_eq!(
        whole.last_row(),
        last,
        "the row that was heard, not one more"
    );
    whole.cx.simulate_dismiss("chat-lifted-overlay-modal");
    let laid = whole.last_row();
    assert!(
        laid.is_some() & (laid != last),
        "it reads on from the new one"
    );
}

#[test]
fn a_reply_deep_in_a_thread_opens_with_the_ones_around_it_however_many_came_since() {
    let opened = |replies: u64| {
        let deep = DeepInAThread::on(100, replies);
        assert_eq!(deep.top().as_deref(), Some("m100"));
        (deep.held(), deep.replies_asked())
    };
    let (held, asked) = opened(400);
    assert!(held.contains(&99) & held.contains(&101));
    assert!(!held.contains(&401), "the newest is not read for it");
    assert_eq!(opened(1_200), (held, asked));
}

#[test]
fn a_reader_going_down_from_a_reply_deep_in_its_thread_reads_on_to_the_newest_and_loses_no_place() {
    let mut deep = DeepInAThread::on(100, 200);
    let mut pages = 0;
    for wheels in 0.. {
        assert!(wheels < 2_000, "the newest reply was never read");
        let held = deep.held();
        if held.last() == Some(&deep.newest) {
            break;
        }
        let Reading { cx, reader, .. } = &mut deep.reading;
        reader.wheel(-37.);
        let events = reader.lays(cx);
        let read = deep.top();
        deep.reading.cx.tick(events);
        deep.reading.reader.takes(&deep.reading.cx);
        deep.settles();
        if deep.held() != held {
            pages += 1;
            assert_eq!(deep.top(), read, "page {pages}");
        }
    }
    assert!(pages > 1, "a page at a time");
    let held = deep.held();
    assert_eq!(held, (held[0]..=deep.newest).collect::<Vec<_>>());
    deep.reading.reader.wheel(-9_000.);
    deep.settles();
    assert!(
        deep.reading.reader.is_following(),
        "its foot follows from there on"
    );
}

fn answered_from_here(
    reading: &mut Reading,
    answer: impl Fn(Query) -> Option<Result<Reply, view::host::Error>> + 'static,
) {
    let host = reading.cx.host();
    host.handle_or_hold::<Ask<::conversations::Conversations>>(answer);
    host.answer_held::<Ask<::conversations::Conversations>>();
}

#[test]
fn a_reader_far_up_stays_at_their_row_until_the_newest_they_pressed_for_are_read() {
    let talk = talk_of(400, 0);
    let answered = |refused: Option<view::host::Error>| {
        let answering = talk.clone();
        move |query: Query| {
            let reads_rows = matches!(query, Query::Reread { .. });
            let refused = refused.clone().filter(|_| reads_rows);
            Some(refused.map_or_else(|| Ok(answers(&answering, query)), Err))
        }
    };
    let mut reading = Reading::far_up(talk.clone(), 44., true);
    let stood = reading.top();
    let answering = talk.clone();
    answered_from_here(&mut reading, move |query| {
        let reads_rows = matches!(query, Query::Reread { .. });
        (!reads_rows).then(|| Ok(answers(&answering, query)))
    });
    reading.cx.simulate_click("chat-jump-latest-button");
    reading.holds("the newest are on their way", &stood);
    let refused = view::host::Error::new("unavailable", "no node answered");
    answered_from_here(&mut reading, answered(Some(refused)));
    reading.holds("the newest could not be read", &stood);
    answered_from_here(&mut reading, answered(None));
    reading.cx.simulate_click("chat-jump-latest-button");
    assert!(reading.reader.settles(&mut reading.cx, FRAMES) < FRAMES);
    assert_eq!(rows_held(&reading.view, Pane::Timeline).last(), Some(&400));
    let shown = reading.reader.reported.expect("where the list stands");
    assert_eq!(shown.visible_end, shown.count, "at the newest message");
}

#[test]
fn why_older_messages_were_not_read_stands_where_they_come_in_until_they_are_asked_for_again() {
    let talk = talk_of(400, 0);
    let (mut cx, view) = opened_at(&room(), &talk);
    cx.run_until_parked();
    let host = cx.host();
    host.refuse::<Ask<::conversations::Conversations>>("unavailable", "no node answered");
    let held = oldest(&view, Pane::Timeline);
    cx.update(&view, |chat, _, cx| chat.load_older(cx));
    cx.run_until_parked();
    let why = words::unreadable_room("no node answered");
    assert!(cx.has_text(&why), "{:?}", cx.texts());
    assert!(cx.find("chat-room-notice").is_none(), "it is no notice");
    cx.simulate_seconds(15);
    assert!(cx.find("chat-older-failed").is_some(), "{:?}", cx.texts());
    let answering = talk.clone();
    host.handle::<Ask<::conversations::Conversations>>(move |query| Ok(answers(&answering, query)));
    cx.simulate_click("chat-older-again");
    cx.run_until_parked();
    assert!(cx.find("chat-older-failed").is_none(), "{:?}", cx.texts());
    assert!(oldest(&view, Pane::Timeline) < held);
}

/// The reader sends words the network never lists, so they stay on their way.
fn posts(reading: &mut Reading, talk: &Talk) -> String {
    let draft = format!("draft-{}", room().place_key());
    (reading.cx).simulate_input(&format!("{draft}/editor"), "on its way");
    reading.cx.simulate_click(&format!("{draft}/send"));
    reading.reader.settles(&mut reading.cx, FRAMES);
    let posted = talk.posted.borrow().iter().find_map(|op| match op {
        conversations::Op::Post { message_id, .. } => Some(message_id.clone()),
        _ => None,
    });
    posted.expect("the words were posted")
}

#[test]
fn a_post_sent_from_among_older_ones_is_shown_under_the_newest_and_never_under_those() {
    let talk = talk_of(400, 0);
    let mut reading = Reading::far_up(talk.clone(), 44., true);
    let stood = reading.top();
    let answering = talk.clone();
    answered_from_here(&mut reading, move |query| {
        let reads_rows = matches!(query, Query::Reread { .. });
        (!reads_rows).then(|| Ok(answers(&answering, query)))
    });
    let post = posts(&mut reading, &talk);
    reading.holds("the newest are on their way", &stood);
    assert!(!keys(&reading.view, Pane::Timeline).contains(&post));
    let answering = talk.clone();
    answered_from_here(&mut reading, move |query| {
        Some(Ok(answers(&answering, query)))
    });
    assert!(reading.reader.settles(&mut reading.cx, FRAMES) < FRAMES);
    assert_eq!(rows_held(&reading.view, Pane::Timeline).last(), Some(&400));
    assert_eq!(keys(&reading.view, Pane::Timeline).last(), Some(&post));
    let shown = reading.reader.reported.expect("where the list stands");
    assert_eq!(shown.visible_end, shown.count, "at the reader's post");
}

#[test]
fn a_post_still_sending_stays_under_the_newest_as_a_link_names_a_message_held() {
    let talk = talk_of(400, 0);
    let mut reading = Reading::of(talk.clone(), 44.).settled();
    let post = posts(&mut reading, &talk);
    assert_eq!(keys(&reading.view, Pane::Timeline).last(), Some(&post));
    let held = rows_held(&reading.view, Pane::Timeline);
    let named = held[held.len() / 4];
    routes(&mut reading.cx, &room(), Some(named));
    assert!(reading.reader.settles(&mut reading.cx, FRAMES) < FRAMES);
    let listed = keys(&reading.view, Pane::Timeline);
    let row = listed.iter().position(|key| *key == format!("m{named}"));
    let shown = reading.reader.reported.expect("where the list stands");
    let shown = shown.visible_start..shown.visible_end;
    assert!(
        row.is_some_and(|row| shown.contains(&row)),
        "{row:?} {shown:?}"
    );
    assert_eq!(rows_held(&reading.view, Pane::Timeline).last(), Some(&400));
    assert_eq!(listed.last(), Some(&post));
}

fn says_who_wrote(view: &Entity<Conversation>, pane: Pane, seq: u64) -> bool {
    view.read(|chat| {
        let messages = chat.messages(pane);
        let message = messages.iter().find(|message| message.seq == seq);
        message.expect("it is among the rows").show_author
    })
}

#[test]
fn a_message_a_link_names_says_who_wrote_it_though_its_run_began_above() {
    const NAMED: u64 = 200;
    for touch in [false, true] {
        let mut reading = opened_by_a_link(&talk_of(400, 0), NAMED, touch, None);
        let named = |seq: u64| (Some(format!("m{seq}")), 0.);
        reading.holds("the link is pressed", &named(NAMED));
        assert!(says_who_wrote(&reading.view, Pane::Timeline, NAMED));
        for beside in [NAMED - 1, NAMED + 1] {
            assert!(!says_who_wrote(&reading.view, Pane::Timeline, beside));
        }
        routes(&mut reading.cx, &room(), Some(NAMED + 3));
        reading.holds("a link names one in sight", &named(NAMED));
        assert!(!says_who_wrote(&reading.view, Pane::Timeline, NAMED + 3));
        assert!(says_who_wrote(&reading.view, Pane::Timeline, NAMED));
        routes(&mut reading.cx, &room(), Some(NAMED - 5));
        reading.holds("a link names one above", &named(NAMED - 5));
        assert!(says_who_wrote(&reading.view, Pane::Timeline, NAMED - 5));
        assert!(!says_who_wrote(&reading.view, Pane::Timeline, NAMED));
    }
}

#[test]
fn a_reply_a_link_names_says_who_wrote_it_though_its_run_began_above() {
    let deep = DeepInAThread::on(100, 400);
    let view = &deep.reading.view;
    assert_eq!(deep.top().as_deref(), Some("m100"));
    assert!(says_who_wrote(view, Pane::Thread(1), 100));
    assert!(!says_who_wrote(view, Pane::Thread(1), 101));
}

#[test]
fn a_reader_deep_in_a_thread_goes_to_its_newest_reply_at_once() {
    let mut deep = DeepInAThread::on(100, 400);
    let asked = deep.replies_asked();
    deep.reading.cx.update(&deep.reading.view, |chat, _, cx| {
        assert!(chat.latest_offered(Pane::Thread(1)));
        chat.jump_latest(Pane::Thread(1), cx);
    });
    deep.settles();
    assert_eq!(deep.held().last(), Some(&deep.newest));
    assert!(deep.reading.reader.is_following());
    let the_newest_and_what_stands_over_them = 2;
    let since = deep.replies_asked() - asked;
    assert!(since <= the_newest_and_what_stands_over_them, "{since}");
}

const APART: u64 = 10;

pub(super) fn talk_among(roots: u64, every: u64) -> Talk {
    let talk = talk_of(roots, 0);
    for row in talk.rows.borrow_mut().iter_mut() {
        row.time = row.seq * every + APART / 2;
    }
    talk
}

fn supplied(count: u64, ask: &RowsAsk) -> Rows {
    let from = (ask.after.as_deref()).map_or(count, |after| {
        conversations::frame::decode(after).expect("a cursor these rows gave")
    });
    let past_since = |since: u64| since.div_ceil(APART).saturating_sub(2);
    let to = from
        .saturating_sub(ask.limit)
        .min(ask.since.map_or(from, past_since));
    let row = |number: u64| Row {
        key: number.to_string(),
        time: number * APART,
        ..Row::default()
    };
    Rows {
        items: (to + 1..=from).rev().map(row).collect(),
        next: (to > 0).then(|| conversations::frame::encode(&to)),
        reached: Some(to + 1),
        time: Some((to + 1) * APART),
        ..Rows::default()
    }
}

fn with_rows(at: u64) -> Given {
    Given {
        rows: Some(1),
        ..visit(at)
    }
}

pub(super) fn supplies(cx: &TestAppContext, count: u64) -> Rc<RefCell<Vec<RowsAsk>>> {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let heard = asked.clone();
    cx.host().handle::<view::methods::FrameAsk>(move |asking| {
        if asking.kind != ROWS {
            let below = conversations::frame::ThreadOpened::Below;
            return Ok(conversations::frame::encode(&below));
        }
        let ask = conversations::frame::decode(&asking.body).expect("a rows ask decodes");
        let rows = supplied(count, &ask);
        heard.borrow_mut().push(ask);
        Ok(conversations::frame::encode(&rows))
    });
    asked
}

fn asked_of_an_embedder_with(reading: &mut Reading, count: u64) -> Rc<RefCell<Vec<RowsAsk>>> {
    let asked = supplies(&reading.cx, count);
    given(&mut reading.cx, with_rows(1), true);
    asked
}

fn in_order(roots: u64, every: u64, count: u64) -> Vec<String> {
    let messages = (1..=roots).map(|seq| (seq * every + APART / 2, format!("m{seq}")));
    let rows = (1..=count).map(|number| (number * APART, format!("hosted-{number}")));
    let mut all: Vec<(u64, String)> = messages.chain(rows).collect();
    all.sort();
    all.into_iter().map(|(_, key)| key).collect()
}

#[test]
fn supplied_rows_are_read_and_listed_as_far_as_the_screen_reaches_however_many_there_are() {
    let opened = [100, 800].map(|count| {
        let mut reading = Reading::of(talk_among(10, count), 44.);
        let asked = asked_of_an_embedder_with(&mut reading, count);
        let reading = reading.settled();
        let asks = asked.borrow().len();
        (asks, reading.reader.count())
    });
    assert_eq!(opened[0], opened[1], "asks and rows, of 100 and of 800");
    let (asks, _) = opened[1];
    assert_eq!(asks, 2, "a screenful, and one above it");
}

#[test]
fn a_tag_no_post_has_reads_no_supplied_row_and_letting_it_go_reads_on() {
    let mut reading = Reading::of(talk_among(10, 800), 44.);
    let asked = asked_of_an_embedder_with(&mut reading, 800);
    let mut reading = reading.settled();
    let before = asked.borrow().len();
    let shown = Given {
        tag: Some(NO_POSTS.into()),
        ..with_rows(1)
    };
    given(&mut reading.cx, shown, true);
    reading.reader.settles(&mut reading.cx, FRAMES);
    assert_eq!(asked.borrow().len(), before, "there is no place for a row");
    given(&mut reading.cx, with_rows(1), true);
    reading.reader.settles(&mut reading.cx, FRAMES);
    for _ in 0..8 {
        reading.reader.wheel(250.);
        reading.reader.settles(&mut reading.cx, FRAMES);
    }
    assert!(asked.borrow().len() > before, "the rows go on as they did");
}

#[test]
fn a_message_held_asks_for_no_supplied_row_until_it_is_put_back() {
    let mut reading = Reading::of(talk_among(10, 800), 44.);
    let asked = asked_of_an_embedder_with(&mut reading, 800);
    reading.cx.simulate_touch(true);
    let mut reading = reading.settled();
    reading.cx.simulate_aux_click("chat-message-m10-row");
    assert!(reading.cx.find("chat-lifted").is_some(), "it is held");
    let before = asked.borrow().len();
    reading.reader.wheel(PAST_THE_TOP);
    let mut reading = reading.settled();
    assert_eq!(asked.borrow().len(), before, "what would land is not laid");
    puts_it_back(&mut reading);
    reading.settled();
    assert!(asked.borrow().len() > before, "the rows go on as they did");
}

fn goes_up_and_misses_no_row(reading: &mut Reading, whole: &[String]) {
    for wheels in 0.. {
        assert!(wheels < 2_000, "it never came to the oldest row");
        let listed = keys(&reading.view, Pane::Timeline);
        let top = reading.reader.laid.0;
        let shown = &listed[top..];
        let from = whole.iter().position(|key| *key == shown[0]);
        let from = from.expect("a place of the timeline");
        assert_eq!(shown, &whole[from..from + shown.len()], "none is missing");
        if (top, from) == (0, 0) {
            break;
        }
        reading.reader.wheel(250.);
        let events = reading.reader.lays(&reading.cx);
        let read = reading.top();
        reading.cx.tick(events);
        reading.reader.takes(&reading.cx);
        reading.holds("what is above lands", &read);
    }
}

fn goes_up_among_supplied_rows(roots: u64, every: u64, count: u64) {
    let mut reading = Reading::of(talk_among(roots, every), 44.);
    let asked = asked_of_an_embedder_with(&mut reading, count);
    let mut reading = reading.settled();
    let whole = in_order(roots, every, count);
    goes_up_and_misses_no_row(&mut reading, &whole);
    let asked = asked.borrow();
    assert!(asked.iter().all(|ask| ask.since.is_none()));
    let pages = count.div_ceil(asked[0].limit);
    assert_eq!(asked.len() as u64, pages, "each page is asked once");
}

#[test]
fn a_reader_going_up_finds_each_supplied_row_in_its_place_and_stays_where_they_read() {
    goes_up_among_supplied_rows(300, 10, 300);
}

#[test]
fn a_reader_going_up_finds_each_supplied_row_in_its_place_where_few_messages_are_among_them() {
    goes_up_among_supplied_rows(10, 800, 800);
}

#[test]
fn a_reader_opened_on_an_old_message_reads_down_to_it_in_one_ask() {
    for count in [100, 800] {
        let mut reading = opened_where_it_stood(&talk_among(10, count), 3, false);
        let asked = asked_of_an_embedder_with(&mut reading, count);
        reading.holds("the rows land", &(Some("m3".to_owned()), 5.));
        let around = |keys: &[String]| {
            let at = keys.iter().position(|key| key == "m3");
            let at = at.expect("it is listed");
            keys[at - 5..at + 5].to_vec()
        };
        let listed = keys(&reading.view, Pane::Timeline);
        assert_eq!(around(&listed), around(&in_order(10, count, count)));
        let asks = asked.borrow().len();
        assert!(asks <= 5, "{asks} asks of {count} rows");
    }
}

#[test]
fn a_visit_gone_back_to_stands_at_the_supplied_row_it_left() {
    let mut reading = Reading::of(talk_among(10, 800), 44.);
    asked_of_an_embedder_with(&mut reading, 800);
    let mut reading = reading.settled();
    for _ in 0..5 {
        reading.reader.wheel(250.);
        reading.reader.settles(&mut reading.cx, FRAMES);
    }
    let stood = reading.top();
    let row = stood.0.as_deref().unwrap_or_default();
    assert!(row.starts_with("hosted-"), "{row}");
    given(&mut reading.cx, with_rows(2), true);
    routes(&mut reading.cx, &room(), Some(9));
    reading.reader.settles(&mut reading.cx, FRAMES);
    assert_ne!(reading.top(), stood);
    given(&mut reading.cx, with_rows(1), true);
    routes(&mut reading.cx, &room(), None);
    reading.holds("back", &stood);
}

const LINKED: u64 = 136;

fn told_among_notices(newest: u64, is_said: fn(u64) -> bool) -> Talk {
    let talk = Talk::new();
    let told = |seq: u64| match is_said(seq) {
        true => row(seq, 7, "some words"),
        false => super::said_alone::notice(seq),
    };
    let placed = |row: MsgRow| MsgRow {
        time: row.seq * APART + APART / 2,
        ..row
    };
    *talk.rows.borrow_mut() = (1..=newest).map(told).map(placed).collect();
    talk
}

fn words_alone() -> Given {
    Given {
        said_alone: true,
        ..with_rows(1)
    }
}

fn reads_the_words_alone(talk: Talk, supplied: u64, touch: bool) -> Reading {
    let mut reading = Reading::of(talk, 44.);
    reading.cx.simulate_touch(touch);
    asked_of_an_embedder_with(&mut reading, supplied);
    given(&mut reading.cx, words_alone(), true);
    reading.settled()
}

fn opened_by_a_link(talk: &Talk, seq: u64, touch: bool, supplied: Option<Supplied>) -> Reading {
    entered_by_a_link(talk, seq, touch, supplied).settled()
}

fn entered_by_a_link(talk: &Talk, seq: u64, touch: bool, supplied: Option<Supplied>) -> Reading {
    let mut cx = TestAppContext::new();
    a_reader_of(&mut cx, talk);
    cx.simulate_touch(touch);
    let given_there = match supplied {
        Some(Supplied::AtOnce(count)) => {
            supplies(&cx, count);
            words_alone()
        }
        Some(Supplied::Later) => {
            cx.host().never::<view::methods::FrameAsk>();
            words_alone()
        }
        None => visit(1),
    };
    let view = cx.open::<Conversation>();
    cx.memo_checks(false);
    cx.host().stream::<HostSession>().send(session());
    cx.host().stream::<HostVisible>().send(true);
    cx.simulate_resize(800., HEIGHT);
    given(&mut cx, given_there, true);
    routes(&mut cx, &room(), Some(seq));
    let reader = Reader::at("chat-timeline", 44.);
    Reading { cx, view, reader }
}

/// When the rows an embedder supplies come: with the messages, or after they are read.
#[derive(Clone, Copy)]
enum Supplied {
    AtOnce(u64),
    Later,
}

#[test]
fn a_link_lands_on_the_message_it_names_though_notices_alone_stand_above_it() {
    let each_design_without_and_with_supplied_rows =
        [(false, 0), (true, 0), (false, 330), (true, 330)];
    for (touch, supplied) in each_design_without_and_with_supplied_rows {
        let talk = told_among_notices(330, |seq| seq == 5 || seq >= LINKED);
        let mut reading = reads_the_words_alone(talk, supplied, touch);
        routes(&mut reading.cx, &room(), Some(LINKED));
        let landed = (Some(format!("m{LINKED}")), 0.);
        reading.holds("the link is pressed", &landed);
    }
}

#[test]
fn a_reader_going_down_from_a_link_passes_the_notices_to_the_newest_words() {
    for touch in [false, true] {
        let talk = told_among_notices(400, |seq| seq == LINKED || seq >= 380);
        let mut reading = reads_the_words_alone(talk, 0, touch);
        routes(&mut reading.cx, &room(), Some(LINKED));
        for _ in 0..20 {
            reading.reader.settles(&mut reading.cx, FRAMES);
            reading.reader.wheel(-250.);
        }
        let listed = keys(&reading.view, Pane::Timeline);
        assert_eq!(listed.last().map(String::as_str), Some("m400"));
        assert!(!reading.is_landed(), "nothing newer is left to read");
    }
}

fn goes_up_past_the_notices(touch: bool, supplied: u64) {
    let is_said = |seq: u64| seq <= 6 || seq >= 300;
    let mut reading = reads_the_words_alone(told_among_notices(330, is_said), supplied, touch);
    let mut whole = in_order(330, APART, supplied);
    whole.retain(|key| {
        let message = key.strip_prefix('m').and_then(|seq| seq.parse().ok());
        message.is_none_or(is_said)
    });
    goes_up_and_misses_no_row(&mut reading, &whole);
}

#[test]
fn a_reader_going_up_passes_the_notices_to_the_oldest_words_and_misses_no_row() {
    goes_up_past_the_notices(false, 0);
}

#[test]
fn a_reader_going_up_on_a_phone_passes_the_notices_and_misses_no_row() {
    goes_up_past_the_notices(true, 0);
}

#[test]
fn a_reader_going_up_among_supplied_rows_passes_the_notices_and_misses_no_row() {
    goes_up_past_the_notices(false, 330);
}

#[test]
fn a_reader_going_up_among_supplied_rows_on_a_phone_passes_the_notices_and_misses_no_row() {
    goes_up_past_the_notices(true, 330);
}

#[test]
fn a_reader_stands_again_at_the_row_they_left_though_it_is_the_oldest_one_read() {
    for touch in [false, true] {
        let talk = talk_of(100, 0);
        let mut first_visit = Reading::of(talk.clone(), 44.).settled();
        let view = first_visit.view.clone();
        let page = (first_visit.cx).update(&view, |_, _, cx| crate::room::screenful(cx) as u64);
        let oldest_read = 100 - page + 1;
        let mut reading = opened_where_it_stood(&talk, oldest_read, touch);
        let left = (Some(format!("m{oldest_read}")), 5.);
        reading.holds("the room opens", &left);
    }
}

const SUPPLIED_PAST_THE_NEWEST_WORDS: u64 = 360;

fn newest_place(reading: &Reading) -> Option<String> {
    keys(&reading.view, Pane::Timeline).last().cloned()
}

fn newest_supplied() -> String {
    format!("hosted-{SUPPLIED_PAST_THE_NEWEST_WORDS}")
}

#[test]
fn a_link_to_a_recent_message_stands_on_it_whenever_the_rows_supplied_below_it_come() {
    let whose_foot_is_in_sight_with_and_without_notices_after_the_newest_words =
        [(330, 330), (330, 327), (335, 330), (335, 327)];
    for touch in [false, true] {
        for (newest, linked) in
            whose_foot_is_in_sight_with_and_without_notices_after_the_newest_words
        {
            let talk = told_among_notices(newest, |seq| (300..=330).contains(&seq));
            let stands = (Some(format!("m{linked}")), 0.);
            let at_once = Supplied::AtOnce(SUPPLIED_PAST_THE_NEWEST_WORDS);
            let mut early = opened_by_a_link(&talk, linked, touch, Some(at_once));
            early.holds("the rows came with the messages", &stands);
            let mut late = opened_by_a_link(&talk, linked, touch, Some(Supplied::Later));
            supplies(&late.cx, SUPPLIED_PAST_THE_NEWEST_WORDS);
            (late.cx.host()).answer_held::<view::methods::FrameAsk>();
            late.holds("the rows come after them", &stands);
            for reading in [&early, &late] {
                assert!(!reading.is_landed(), "{linked} of {newest} is at the head");
                assert_eq!(newest_place(reading), Some(newest_supplied()));
            }
        }
    }
}

fn goes_down_to_the_newest(touch: bool) {
    let talk = told_among_notices(340, |seq| (LINKED..=330).contains(&seq));
    let supplied = Supplied::AtOnce(SUPPLIED_PAST_THE_NEWEST_WORDS);
    let mut reading = opened_by_a_link(&talk, LINKED, touch, Some(supplied));
    reads_down_and_loses_no_place(&mut reading);
    assert_eq!(newest_place(&reading), Some(newest_supplied()));
}

fn reads_down_and_loses_no_place(reading: &mut Reading) {
    for wheels in 0.. {
        assert!(wheels < 400, "it never came to the newest message");
        if !reading.is_landed() {
            return;
        }
        reading.reader.wheel(-250.);
        let events = reading.reader.lays(&reading.cx);
        let read = reading.top();
        reading.cx.tick(events);
        reading.reader.takes(&reading.cx);
        reading.holds("what is below lands", &read);
    }
}

#[test]
fn a_reader_going_down_again_to_the_newest_they_left_far_below_loses_no_place() {
    let mut reading = Reading::far_up(talk_of(400, 0), 44., true);
    reads_down_and_loses_no_place(&mut reading);
    assert_eq!(newest_place(&reading).as_deref(), Some("m400"));
}

/// The view lets go of the newest rows by what it last heard of the list, and by then the wheel has
/// turned further up.
#[test]
fn a_wheel_that_turns_on_as_the_newest_rows_are_let_go_of_is_not_taken_back() {
    for touch in [false, true] {
        let mut reading = Reading::of(talk_of(400, 0), 44.);
        reading.cx.simulate_touch(touch);
        let mut reading = reading.settled();
        let mut turned_on = false;
        for wheels in 0.. {
            assert!(wheels < 400, "it never let go of the newest rows");
            if reading.is_landed() {
                break;
            }
            reading.reader.wheel(250.);
            let told = reading.reader.lays(&reading.cx);
            let heard_at = reading.top();
            reading.reader.wheel(30.);
            reading.reader.lays(&reading.cx);
            let stands = reading.top();
            turned_on = stands != heard_at;
            reading.cx.tick(told);
            reading.reader.takes(&reading.cx);
            (reading.reader.reported, reading.reader.sensed) = (None, None);
            reading.holds("the wheel turned on", &stands);
        }
        assert!(turned_on, "the wheel stood still as they went");
    }
}

/// Each picture of a room until it rests shows it at its newest: nothing drops as that is found out,
/// and nothing offers the way there.
fn shows_its_newest_in_every_picture(reading: &mut Reading, newest: &str) {
    for _ in 0..FRAMES {
        reading.reader.waits(&mut reading.cx);
        let place = newest_place(reading);
        assert!(
            place.as_deref().is_none_or(|place| place == newest),
            "{place:?}"
        );
        assert!(reading.cx.find("chat-landed-rows").is_none());
        assert!(reading.cx.find("chat-jump-latest-button").is_none());
        let events = reading.reader.lays(&reading.cx);
        if events.is_empty() {
            assert_eq!(place.as_deref(), Some(newest));
            return;
        }
        reading.cx.tick(events);
        reading.reader.takes(&reading.cx);
    }
    panic!("it never rests");
}

#[test]
fn a_short_room_entered_at_a_message_stands_at_its_newest_from_its_first_picture() {
    for touch in [false, true] {
        let talk = told_among_notices(3, |_| true);
        let past_the_newest_words = Some(Supplied::AtOnce(5));
        let mut reading = entered_by_a_link(&talk, 2, touch, past_the_newest_words);
        shows_its_newest_in_every_picture(&mut reading, "hosted-5");
        routes(&mut reading.cx, &room(), Some(1));
        shows_its_newest_in_every_picture(&mut reading, "hosted-5");
    }
}

#[test]
fn a_reader_going_down_to_the_newest_message_stays_where_they_are_as_the_rows_below_it_show() {
    goes_down_to_the_newest(false);
}

#[test]
fn a_reader_going_down_to_the_newest_message_on_a_phone_stays_where_they_are() {
    goes_down_to_the_newest(true);
}

#[test]
fn a_room_opened_at_a_recent_message_follows_what_is_written_next() {
    for touch in [false, true] {
        for linked in [100, 95] {
            let talk = talk_of(100, 0);
            let mut reading = opened_by_a_link(&talk, linked, touch, None);
            assert!(reading.reader.is_following(), "every row is in sight");
            (talk.rows.borrow_mut()).push(row(101, 8, "one more"));
            let host = reading.cx.host();
            host.stand::<::conversations::Conversations>().moved();
            assert!(reading.reader.settles(&mut reading.cx, FRAMES) < FRAMES);
            assert_eq!(newest_place(&reading).as_deref(), Some("m101"));
            assert!(reading.reader.is_following());
        }
    }
}

#[test]
fn a_reader_who_goes_to_the_newest_while_rows_are_on_their_way_is_not_taken_back() {
    let talk = told_among_notices(330, |seq| (300..=330).contains(&seq));
    let mut reading = opened_by_a_link(&talk, 325, false, Some(Supplied::Later));
    (reading.cx).update(&reading.view, |chat, _, cx| chat.jump_to_newest(cx));
    reading.reader.settles(&mut reading.cx, FRAMES);
    supplies(&reading.cx, SUPPLIED_PAST_THE_NEWEST_WORDS);
    (reading.cx.host()).answer_held::<view::methods::FrameAsk>();
    assert!(reading.reader.settles(&mut reading.cx, FRAMES) < FRAMES);
    assert_eq!(newest_place(&reading), Some(newest_supplied()));
    assert!(reading.reader.is_following());
}
